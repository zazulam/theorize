//! The agent hub: agents running in the app's panel (technical design §8.1).
//!
//! The app is the ACP client. Starting an agent creates an engine agent session, spawns
//! the agent, and opens an ACP session whose MCP server is Theorize itself (over local
//! HTTP, on this engine), so the agent's tool calls, proposals and activity are
//! attributed to the panel session. The hub streams the agent's updates to clients as
//! `agent.update` events, keeps a transcript, and routes permission questions (from the
//! agent over ACP, or from Theorize when an agent wants to run new code) to the user.

use crate::acp::{self, Incoming, Peer};
use crate::mcp_http::{self, McpEndpoint};
use crate::registry::{self, AgentSpec};
use serde_json::{Value as Json, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use theorize_engine::{Engine, Extension, Outgoing};
use theorize_mcp::RunDecision;
use theorize_schema::AgentSessionId;
use theorize_schema::agents::{AgentClient, PermissionAsk, PermissionChoice};
use theorize_schema::protocol::{ClientMsg, DocRef, EngineMsg};
use tokio::sync::{broadcast, oneshot};

/// One agent running in the panel.
struct PanelSession {
    id: AgentSessionId,
    name: String,
    peer: Arc<Peer>,
    /// The agent's own session id.
    acp: String,
    transcript: Mutex<Vec<Json>>,
}

pub struct AgentHub {
    engine: Arc<Mutex<Engine>>,
    events: broadcast::Sender<Outgoing>,
    root: PathBuf,
    rt: tokio::runtime::Handle,
    mcp: McpEndpoint,
    sessions: Mutex<HashMap<AgentSessionId, Arc<PanelSession>>>,
    /// Open permission questions: request id → (session, where the answer goes).
    asks: Mutex<HashMap<String, (AgentSessionId, oneshot::Sender<String>)>>,
}

impl AgentHub {
    /// Start the hub (and its MCP endpoint) on the current Tokio runtime.
    pub async fn start(engine: Arc<Mutex<Engine>>) -> std::io::Result<Arc<AgentHub>> {
        let (events, root) = {
            let e = engine.lock().expect("engine");
            (e.event_sender(), e.workspace().root.clone())
        };
        // The MCP side asks through the hub, which exists only after this returns.
        let slot: Arc<Mutex<Option<std::sync::Weak<AgentHub>>>> = Arc::new(Mutex::new(None));
        let s2 = slot.clone();
        let asker: theorize_mcp::Asker = Arc::new(move |sid, title, detail| {
            let hub = s2.lock().expect("slot").as_ref().and_then(|w| w.upgrade());
            match hub {
                Some(h) => h.ask_run(sid, title, detail),
                None => RunDecision::Deny,
            }
        });
        let mcp = mcp_http::serve(engine.clone(), asker).await?;
        let hub = Arc::new(AgentHub {
            engine,
            events,
            root,
            rt: tokio::runtime::Handle::current(),
            mcp,
            sessions: Mutex::new(HashMap::new()),
            asks: Mutex::new(HashMap::new()),
        });
        *slot.lock().expect("slot") = Some(Arc::downgrade(&hub));
        Ok(hub)
    }

    /// The MCP endpoint (for tests and diagnostics).
    pub fn mcp(&self) -> &McpEndpoint {
        &self.mcp
    }

    fn emit(&self, msg: EngineMsg) {
        let _ = self.events.send(msg.into());
    }

    fn record(&self, s: &PanelSession, mut update: Json) {
        // When it happened (ms since the epoch), for durations and ordering after reloads.
        if let Some(o) = update.as_object_mut() {
            let ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            o.entry("_at").or_insert(json!(ms));
        }
        s.transcript
            .lock()
            .expect("transcript")
            .push(update.clone());
        self.emit(EngineMsg::AgentUpdate {
            session: s.id.clone(),
            update,
        });
    }

    fn session(&self, id: &AgentSessionId) -> Result<Arc<PanelSession>, String> {
        self.sessions
            .lock()
            .expect("sessions")
            .get(id)
            .cloned()
            .ok_or_else(|| format!("no agent session {id} in the panel"))
    }

    fn specs(&self) -> Vec<AgentSpec> {
        let cfg = self
            .engine
            .lock()
            .expect("engine")
            .workspace()
            .config
            .clone();
        registry::agents(&cfg)
    }

    // ── permission questions ────────────────────────────────────────────────

    /// Put a question to the user; resolves with the chosen option id ("" if withdrawn).
    fn ask(
        &self,
        session: &AgentSessionId,
        title: String,
        detail: Option<String>,
        kind: &str,
        options: Vec<PermissionChoice>,
    ) -> oneshot::Receiver<String> {
        let id = format!("perm_{}", ulid::Ulid::generate().to_string().to_lowercase());
        let (tx, rx) = oneshot::channel();
        self.asks
            .lock()
            .expect("asks")
            .insert(id.clone(), (session.clone(), tx));
        if let Ok(s) = self.session(session) {
            self.record(&s, json!({ "sessionUpdate": "permission", "request": id, "title": title, "kind": kind }));
        }
        self.emit(EngineMsg::AgentPermission {
            session: session.clone(),
            request: PermissionAsk {
                id,
                title,
                detail,
                kind: kind.into(),
                options,
            },
        });
        rx
    }

    /// From Theorize's MCP tools: may the agent run new Python? (Blocking.)
    fn ask_run(&self, sid: &AgentSessionId, title: &str, detail: &str) -> RunDecision {
        // Agents connected from a terminal (not the panel) have nobody to ask here.
        if self.session(sid).is_err() {
            return RunDecision::Deny;
        }
        let rx = self.ask(
            sid,
            title.to_owned(),
            Some(detail.to_owned()),
            "run",
            vec![
                choice("allow_once", "Allow once", "allow_once"),
                choice("allow_session", "Allow for this session", "allow_always"),
                choice("deny", "Deny", "reject_once"),
            ],
        );
        let answer = rx.blocking_recv().unwrap_or_default();
        let decision = match answer.as_str() {
            "allow_once" => RunDecision::AllowOnce,
            "allow_session" => RunDecision::AllowSession,
            _ => RunDecision::Deny,
        };
        // The question and its answer go in the session's activity log.
        {
            let e = self.engine.lock().expect("engine");
            if let Some(s) = e.session(sid) {
                let action = if decision == RunDecision::Deny {
                    theorize_schema::agents::ActivityAction::Denied
                } else {
                    theorize_schema::agents::ActivityAction::Run
                };
                e.log_activity(
                    &s.actor(),
                    action,
                    "permission",
                    Default::default(),
                    json!({ "asked": title, "answer": if answer.is_empty() { "withdrawn" } else { answer.as_str() }, "by": "user" }),
                );
            }
        }
        decision
    }

    fn answer(&self, request: &str, option: &str) -> bool {
        let hit = self.asks.lock().expect("asks").remove(request);
        let ok = match hit {
            Some((_, tx)) => tx.send(option.to_owned()).is_ok(),
            None => false,
        };
        self.emit(EngineMsg::AgentPermissionClosed {
            request: request.to_owned(),
        });
        ok
    }

    /// Withdraw every open question of a session (turn cancelled, agent stopped).
    fn withdraw(&self, session: &AgentSessionId) {
        let ids: Vec<String> = self
            .asks
            .lock()
            .expect("asks")
            .iter()
            .filter(|(_, (s, _))| s == session)
            .map(|(k, _)| k.clone())
            .collect();
        for id in ids {
            self.answer(&id, "");
        }
    }

    // ── sessions ────────────────────────────────────────────────────────────

    async fn start_agent(
        self: &Arc<Self>,
        agent: &str,
    ) -> Result<theorize_schema::agents::AgentSession, String> {
        let spec = self
            .specs()
            .into_iter()
            .find(|s| s.id == agent)
            .ok_or_else(|| format!("no agent `{agent}`"))?;
        if !spec.available {
            return Err(format!(
                "{} isn't available: {}",
                spec.name,
                spec.note.unwrap_or_default()
            ));
        }
        let session = {
            let mut e = self.engine.lock().expect("engine");
            e.start_session(&spec.name, None, AgentClient::Acp, None)
                .map_err(|e| e.to_string())?
        };
        let sid = session.id.clone();
        let mut cmd = tokio::process::Command::new(&spec.program);
        cmd.args(&spec.args)
            .current_dir(&self.root)
            .env("PATH", registry::user_path());
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: the app has no console
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
        let weak = Arc::downgrade(self);
        let sid2 = sid.clone();
        let peer = Peer::spawn(cmd, move |m| {
            if let Some(hub) = weak.upgrade() {
                let sid = sid2.clone();
                let h = hub.clone();
                hub.rt.spawn(async move { h.incoming(&sid, m).await });
            }
        })
        .map_err(|e| {
            let _ = self.engine.lock().expect("engine").end_session(&sid);
            format!("couldn't start {}: {e}", spec.name)
        })?;
        let fail = |msg: String| {
            let peer = peer.clone();
            let engine = self.engine.clone();
            let sid = sid.clone();
            async move {
                let tail = peer.stderr_tail();
                peer.kill().await;
                let _ = engine.lock().expect("engine").end_session(&sid);
                if tail.is_empty() {
                    msg
                } else {
                    format!("{msg}\n{tail}")
                }
            }
        };
        let init = peer
            .request(
                "initialize",
                json!({
                    "protocolVersion": acp::PROTOCOL_VERSION,
                    "clientCapabilities": { "fs": { "readTextFile": true, "writeTextFile": true }, "terminal": false },
                    "clientInfo": { "name": "theorize", "title": "Theorize", "version": env!("CARGO_PKG_VERSION") },
                }),
            )
            .await;
        let init = match init {
            Ok(r) => r,
            Err(e) => {
                return Err(fail(format!(
                    "{} didn't start: {}",
                    spec.name,
                    acp::error_text(&e)
                ))
                .await);
            }
        };
        let http = init["agentCapabilities"]["mcpCapabilities"]["http"] == true;
        let mcp_server = if http {
            json!({ "type": "http", "name": "theorize", "url": self.mcp.url_for(&sid),
                    "headers": [{ "name": "Authorization", "value": format!("Bearer {}", self.mcp.token) }] })
        } else {
            // Agents without HTTP MCP reach the same endpoint through `theorize mcp --proxy`.
            let cli = registry::which("theorize")
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "theorize".into());
            json!({ "name": "theorize", "command": cli, "args": ["mcp", "--proxy", self.mcp.url_for(&sid)],
                    "env": [{ "name": "THEORIZE_MCP_TOKEN", "value": self.mcp.token }] })
        };
        let new = peer
            .request(
                "session/new",
                json!({ "cwd": self.root.display().to_string(), "mcpServers": [mcp_server] }),
            )
            .await;
        let acp_id = match new {
            Ok(r) => r["sessionId"].as_str().unwrap_or_default().to_owned(),
            Err(e) => {
                let msg = acp::error_text(&e);
                let hint = if msg.to_lowercase().contains("auth") {
                    " (sign in to the agent in a terminal first)"
                } else {
                    ""
                };
                return Err(fail(format!(
                    "{} couldn't open a session: {msg}{hint}",
                    spec.name
                ))
                .await);
            }
        };
        let agent_info = init.get("agentInfo").cloned().unwrap_or(Json::Null);
        if let Some(v) = agent_info.get("version").and_then(Json::as_str) {
            let _ = self
                .engine
                .lock()
                .expect("engine")
                .rename_session(&sid, &spec.name, Some(v));
        }
        let ps = Arc::new(PanelSession {
            id: sid.clone(),
            name: spec.name.clone(),
            peer,
            acp: acp_id,
            transcript: Mutex::new(vec![]),
        });
        self.sessions
            .lock()
            .expect("sessions")
            .insert(sid.clone(), ps.clone());
        let prompt_caps = init["agentCapabilities"]["promptCapabilities"].clone();
        self.record(&ps, json!({ "sessionUpdate": "session_started", "agent": spec.name, "agentInfo": agent_info, "promptCapabilities": prompt_caps, "mcp": if http { "http" } else { "stdio" } }));
        let s = self.engine.lock().expect("engine").session(&sid).cloned();
        s.ok_or_else(|| "session vanished".into())
    }

    fn prompt(self: &Arc<Self>, sid: &AgentSessionId, prompt: Vec<Json>) -> Result<(), String> {
        let s = self.session(sid)?;
        self.record(
            &s,
            json!({ "sessionUpdate": "user_message", "content": prompt }),
        );
        self.record(&s, json!({ "sessionUpdate": "turn_start" }));
        let hub = self.clone();
        self.rt.spawn(async move {
            let r = s
                .peer
                .request(
                    "session/prompt",
                    json!({ "sessionId": s.acp, "prompt": prompt }),
                )
                .await;
            match r {
                Ok(r) => hub.record(
                    &s,
                    json!({ "sessionUpdate": "turn_end", "stopReason": r["stopReason"] }),
                ),
                Err(e) => {
                    hub.record(
                        &s,
                        json!({ "sessionUpdate": "error", "message": acp::error_text(&e) }),
                    );
                    hub.record(
                        &s,
                        json!({ "sessionUpdate": "turn_end", "stopReason": "error" }),
                    );
                }
            }
        });
        Ok(())
    }

    fn cancel(&self, sid: &AgentSessionId) -> Result<(), String> {
        let s = self.session(sid)?;
        self.withdraw(sid);
        let peer = s.peer.clone();
        let acp_id = s.acp.clone();
        self.rt.spawn(async move {
            peer.notify("session/cancel", json!({ "sessionId": acp_id }))
                .await
        });
        Ok(())
    }

    fn stop(&self, sid: &AgentSessionId) -> Result<(), String> {
        let s = self.sessions.lock().expect("sessions").remove(sid);
        self.withdraw(sid);
        if let Some(s) = s {
            let peer = s.peer.clone();
            self.rt.spawn(async move { peer.kill().await });
        }
        let _ = self.engine.lock().expect("engine").end_session(sid);
        self.emit(EngineMsg::AgentEnded {
            session: sid.clone(),
            message: None,
        });
        Ok(())
    }

    /// Stop every panel agent (the window is closing).
    pub fn stop_all(&self) {
        let ids: Vec<AgentSessionId> = self
            .sessions
            .lock()
            .expect("sessions")
            .keys()
            .cloned()
            .collect();
        for id in ids {
            let _ = self.stop(&id);
        }
    }

    // ── what the agent sends ────────────────────────────────────────────────

    async fn incoming(self: Arc<Self>, sid: &AgentSessionId, m: Incoming) {
        let Ok(s) = self.session(sid) else {
            return;
        };
        match m {
            Incoming::Notification { method, params } => {
                if method == "session/update" {
                    self.record(&s, params["update"].clone());
                }
            }
            Incoming::Request { id, method, params } => {
                let r = match method.as_str() {
                    "session/request_permission" => self.agent_permission(&s, &params).await,
                    "fs/read_text_file" => self.read_file(&params),
                    "fs/write_text_file" => self.write_file(&s, &params).await,
                    _ => Err((-32601, format!("Theorize doesn't support `{method}`"))),
                };
                s.peer.respond(id, r).await;
            }
            Incoming::Closed => {
                let was_open = self
                    .sessions
                    .lock()
                    .expect("sessions")
                    .remove(sid)
                    .is_some();
                if was_open {
                    let tail = s.peer.stderr_tail();
                    self.withdraw(sid);
                    let _ = self.engine.lock().expect("engine").end_session(sid);
                    self.emit(EngineMsg::AgentEnded {
                        session: sid.clone(),
                        message: Some(if tail.is_empty() {
                            format!("{} exited", s.name)
                        } else {
                            format!("{} exited:\n{tail}", s.name)
                        }),
                    });
                }
            }
        }
    }

    async fn agent_permission(&self, s: &PanelSession, p: &Json) -> Result<Json, (i64, String)> {
        let tool = &p["toolCall"];
        let title = tool["title"]
            .as_str()
            .unwrap_or("The agent wants to act")
            .to_owned();
        let detail = tool.get("rawInput").filter(|v| !v.is_null()).map(|v| {
            let t = serde_json::to_string_pretty(v).unwrap_or_default();
            if t.len() > 1200 {
                format!("{}…", &t[..t.floor_char_boundary(1200)])
            } else {
                t
            }
        });
        let options: Vec<PermissionChoice> = p["options"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|o| {
                choice(
                    o["optionId"].as_str().unwrap_or(""),
                    o["name"].as_str().unwrap_or("?"),
                    o["kind"].as_str().unwrap_or("allow_once"),
                )
            })
            .collect();
        let kind = tool["kind"].as_str().unwrap_or("other").to_owned();
        let rx = self.ask(
            &s.id,
            format!("{}: {title}", s.name),
            detail,
            &kind,
            options,
        );
        Ok(match rx.await {
            Ok(o) if !o.is_empty() => {
                json!({ "outcome": { "outcome": "selected", "optionId": o } })
            }
            _ => json!({ "outcome": { "outcome": "cancelled" } }),
        })
    }

    fn inside(&self, path: &str) -> Result<PathBuf, (i64, String)> {
        let p = Path::new(path);
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.root.join(p)
        };
        // Resolve `..` lexically: the file may not exist yet.
        let mut norm = PathBuf::new();
        for c in abs.components() {
            match c {
                std::path::Component::ParentDir => {
                    norm.pop();
                }
                std::path::Component::CurDir => {}
                c => norm.push(c),
            }
        }
        let root = self
            .root
            .canonicalize()
            .unwrap_or_else(|_| self.root.clone());
        let norm_c = norm.canonicalize().unwrap_or_else(|_| norm.clone());
        if norm_c.starts_with(&root) || norm.starts_with(&self.root) {
            Ok(norm)
        } else {
            Err((
                -32002,
                format!(
                    "{path} is outside the workspace; Theorize only lets agents touch files inside it"
                ),
            ))
        }
    }

    fn rel(&self, abs: &Path) -> Option<String> {
        let root = self
            .root
            .canonicalize()
            .unwrap_or_else(|_| self.root.clone());
        let a = abs.canonicalize().unwrap_or_else(|_| abs.to_path_buf());
        a.strip_prefix(&root)
            .ok()
            .or_else(|| abs.strip_prefix(&self.root).ok())
            .map(|r| {
                r.components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            })
    }

    fn read_file(&self, p: &Json) -> Result<Json, (i64, String)> {
        let path = p["path"]
            .as_str()
            .ok_or((-32602, "path is required".to_string()))?;
        let abs = self.inside(path)?;
        // Scratchpads: the engine's text (it may have edits not yet saved).
        let mut text = None;
        if let Some(rel) = self.rel(&abs).filter(|r| r.ends_with(".md")) {
            let mut e = self.engine.lock().expect("engine");
            if let Ok(id) = e.open_document(&DocRef::Path { path: rel }) {
                text = e.document_text(&id).map(str::to_owned);
            }
        }
        let text = match text {
            Some(t) => t,
            None => std::fs::read_to_string(&abs).map_err(|e| (-32002, format!("{path}: {e}")))?,
        };
        let line = p["line"].as_u64().map(|l| l.max(1) as usize);
        let limit = p["limit"].as_u64().map(|l| l as usize);
        let content = if line.is_some() || limit.is_some() {
            let start = line.unwrap_or(1) - 1;
            text.lines()
                .skip(start)
                .take(limit.unwrap_or(usize::MAX))
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            text
        };
        Ok(json!({ "content": content }))
    }

    async fn write_file(&self, s: &PanelSession, p: &Json) -> Result<Json, (i64, String)> {
        let path = p["path"]
            .as_str()
            .ok_or((-32602, "path is required".to_string()))?;
        let content = p["content"]
            .as_str()
            .ok_or((-32602, "content is required".to_string()))?;
        let abs = self.inside(path)?;
        let rel = self.rel(&abs).unwrap_or_else(|| path.to_owned());
        // Scratchpads: the write becomes a proposal the user reviews.
        if rel.ends_with(".md") && abs.exists() {
            let proposal = {
                let mut e = self.engine.lock().expect("engine");
                let id = e
                    .open_document(&DocRef::Path { path: rel.clone() })
                    .map_err(|e| (-32002, e.to_string()))?;
                let _ = e.refresh_from_disk(&id);
                let old = e.document_text(&id).unwrap_or_default().to_owned();
                let edits = crate::diff::line_edits(&old, content);
                if edits.is_empty() {
                    return Ok(Json::Null);
                }
                let hash = e.document(&id).map(|d| d.hash.clone());
                e.propose_edit(
                    &s.id,
                    &id,
                    edits,
                    hash.as_deref(),
                    &format!("edit {rel}"),
                    None,
                )
                .map_err(|e| (-32002, e.to_string()))?
            };
            return Err((
                -32002,
                format!(
                    "Theorize turned this write into proposal {} ({} change{}) for the user to review; {rel} is unchanged until they accept it. Prefer the theorize MCP tools (propose_edit, add_cell, add_check) for scratchpads.",
                    proposal.id,
                    proposal.hunks.len(),
                    if proposal.hunks.len() == 1 { "" } else { "s" }
                ),
            ));
        }
        // Other files: ask first.
        let rx = self.ask(
            &s.id,
            format!("{} wants to write {rel}", s.name),
            Some(format!("{} bytes", content.len())),
            "edit",
            vec![
                choice("allow", "Allow", "allow_once"),
                choice("deny", "Deny", "reject_once"),
            ],
        );
        match rx.await.as_deref() {
            Ok("allow") => {
                if let Some(d) = abs.parent() {
                    std::fs::create_dir_all(d).map_err(|e| (-32002, e.to_string()))?;
                }
                std::fs::write(&abs, content).map_err(|e| (-32002, e.to_string()))?;
                Ok(Json::Null)
            }
            _ => Err((-32002, format!("the user declined writing {rel}"))),
        }
    }
}

fn choice(id: &str, name: &str, kind: &str) -> PermissionChoice {
    PermissionChoice {
        id: id.into(),
        name: name.into(),
        kind: kind.into(),
    }
}

/// The hub as a transport extension: it answers the `agent.*` messages.
pub struct HubExtension(pub Arc<AgentHub>);

impl AgentHub {
    pub fn extension(self: &Arc<Self>) -> Arc<dyn Extension> {
        Arc::new(HubExtension(self.clone()))
    }
}

impl Extension for HubExtension {
    fn handle(&self, msg: &ClientMsg) -> Option<theorize_engine::Result<Outgoing>> {
        let hub = &self.0;
        let err = |m: String| Err(theorize_engine::Error::Protocol(m));
        let ok = || Ok(EngineMsg::Ok {}.into());
        Some(match msg {
            ClientMsg::AgentList {} => {
                // Re-announce live panel sessions, so a reloaded UI can reopen them.
                let live: Vec<AgentSessionId> = hub
                    .sessions
                    .lock()
                    .expect("sessions")
                    .keys()
                    .cloned()
                    .collect();
                for sid in live {
                    if let Some(session) = hub.engine.lock().expect("engine").session(&sid).cloned()
                    {
                        hub.emit(EngineMsg::AgentSessionMsg { session });
                    }
                }
                Ok(EngineMsg::AgentAvailable {
                    agents: hub.specs().iter().map(AgentSpec::info).collect(),
                }
                .into())
            }
            ClientMsg::AgentStart { agent } => match hub.rt.block_on(hub.start_agent(agent)) {
                Ok(session) => Ok(EngineMsg::AgentSessionMsg { session }.into()),
                Err(m) => err(m),
            },
            ClientMsg::AgentPrompt { session, prompt } => match hub.prompt(session, prompt.clone())
            {
                Ok(()) => ok(),
                Err(m) => err(m),
            },
            ClientMsg::AgentCancel { session } => hub.cancel(session).map_or_else(err, |_| ok()),
            ClientMsg::AgentStop { session } => hub.stop(session).map_or_else(err, |_| ok()),
            ClientMsg::AgentTranscript { session } => Ok(EngineMsg::AgentTranscriptMsg {
                session: session.clone(),
                entries: hub
                    .session(session)
                    .map(|s| s.transcript.lock().expect("transcript").clone())
                    .unwrap_or_default(),
            }
            .into()),
            ClientMsg::AgentPermissionReply { request, option } => {
                if hub.answer(request, option) {
                    ok()
                } else {
                    err(format!("no open question {request}"))
                }
            }
            _ => return None,
        })
    }
}
