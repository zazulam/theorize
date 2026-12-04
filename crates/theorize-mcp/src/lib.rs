//! Theorize as an MCP server (technical design §8): any MCP agent can open a workspace,
//! read scratchpads, propose edits, run native cells, query and snapshot objects, move
//! params and check claims.
//!
//! Transport: JSON-RPC 2.0, one message per line on stdin/stdout (the MCP stdio
//! transport). Logging goes to stderr. Each connection is one agent session; every tool
//! call is checked against the session's permissions and logged as activity.

mod edits;
mod tools;

use serde_json::{Value as Json, json};
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use theorize_engine::Engine;
use theorize_schema::AgentSessionId;
use theorize_schema::agents::{AgentClient, Permissions};

/// Protocol revisions this server speaks, newest first.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub const INSTRUCTIONS: &str = include_str!("instructions.md");

/// The user's answer to "may the agent run this?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunDecision {
    AllowOnce,
    AllowSession,
    Deny,
}

/// Asks the user whether an agent may run new code (`title`, `detail`); blocks until
/// answered. Called without the engine lock.
pub type Asker = Arc<dyn Fn(&AgentSessionId, &str, &str) -> RunDecision + Send + Sync>;

/// One MCP connection: an agent session on a shared engine.
pub struct McpServer {
    engine: Arc<Mutex<Engine>>,
    permissions: Option<Permissions>,
    session: Option<AgentSessionId>,
    protocol: &'static str,
    asker: Option<Asker>,
    /// The session existed before this connection (an app panel session): keep it open.
    borrowed: bool,
}

impl McpServer {
    /// `permissions` overrides the workspace's `[agents]` defaults for this connection.
    pub fn new(engine: Arc<Mutex<Engine>>, permissions: Option<Permissions>) -> McpServer {
        McpServer {
            engine,
            permissions,
            session: None,
            protocol: PROTOCOL_VERSIONS[0],
            asker: None,
            borrowed: false,
        }
    }

    /// A connection for an existing agent session (the app's agent panel), which asks
    /// the user before running new code when the session's `run` permission is "ask".
    pub fn for_session(
        engine: Arc<Mutex<Engine>>,
        session: AgentSessionId,
        asker: Option<Asker>,
    ) -> McpServer {
        McpServer {
            engine,
            permissions: None,
            session: Some(session),
            protocol: PROTOCOL_VERSIONS[0],
            asker,
            borrowed: true,
        }
    }

    /// Serve until stdin closes.
    pub fn run_stdio(&mut self) -> std::io::Result<()> {
        let stdin = std::io::stdin();
        let mut stdout = std::io::stdout().lock();
        for line in stdin.lock().lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            for reply in self.handle_line(&line) {
                writeln!(stdout, "{reply}")?;
                stdout.flush()?;
            }
        }
        self.close();
        Ok(())
    }

    /// End the agent session (unless it belongs to someone else, e.g. the app's panel).
    pub fn close(&mut self) {
        if self.borrowed {
            self.session = None;
            return;
        }
        if let Some(s) = self.session.take() {
            let _ = self.engine.lock().expect("engine lock").end_session(&s);
        }
    }

    /// Handle one line of input (a message or a batch); returns the replies to write.
    pub fn handle_line(&mut self, line: &str) -> Vec<Json> {
        match serde_json::from_str::<Json>(line) {
            Ok(Json::Array(batch)) => batch.into_iter().filter_map(|m| self.handle(m)).collect(),
            Ok(msg) => self.handle(msg).into_iter().collect(),
            Err(e) => vec![error_reply(
                Json::Null,
                -32700,
                &format!("parse error: {e}"),
            )],
        }
    }

    /// Handle one JSON-RPC message; `None` for notifications and responses.
    pub fn handle(&mut self, msg: Json) -> Option<Json> {
        let id = msg.get("id").cloned();
        let Some(method) = msg.get("method").and_then(Json::as_str) else {
            // A response to something we sent (we send no requests yet), or junk.
            return id
                .filter(|_| msg.get("result").is_none() && msg.get("error").is_none())
                .map(|id| error_reply(id, -32600, "invalid request"));
        };
        let params = msg.get("params").cloned().unwrap_or(Json::Null);
        let id = id?; // notifications (`notifications/initialized`, `notifications/cancelled`) need no reply
        let result = match method {
            "initialize" => self.initialize(&params),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools::catalogue() })),
            "tools/call" => self.call_tool(&params),
            "resources/list" => self.resources_list(),
            "resources/read" => self.resources_read(&params),
            "resources/templates/list" => Ok(json!({ "resourceTemplates": [
                { "uriTemplate": "theorize://doc/{path}", "name": "Scratchpad", "mimeType": "text/markdown" }
            ] })),
            "prompts/list" => Ok(json!({ "prompts": [{
                "name": "quiz",
                "title": "Quiz me on a lesson",
                "description": "An adaptive quiz on a Theorize lesson, checked by the engine, then an oral-exam style review of what you missed; each round adapts to your answers.",
                "arguments": [{ "name": "lesson", "description": "lesson path, e.g. courses/linear-algebra/01-vectors.md", "required": false }]
            }, {
                "name": "tutor",
                "title": "Help me with an exercise",
                "description": "A tutor for a Theorize lesson's exercises: guides with questions and hints, and never gives the final answer.",
                "arguments": [{ "name": "lesson", "description": "lesson path, e.g. courses/linear-algebra/01-vectors.md", "required": false }]
            }, {
                "name": "handwriting",
                "title": "Transcribe my handwriting",
                "description": "Turn handwriting in a scratchpad's ink blocks into typeset maths, a runnable cell or notes, proposed for your review.",
                "arguments": []
            }] })),
            "prompts/get" => {
                let name = params["name"].as_str().unwrap_or("");
                let lesson = params["arguments"]["lesson"].as_str();
                match theorize_engine::engine::quiz::skill(name, lesson) {
                    Some(text) => Ok(json!({
                        "description": match name {
                            "tutor" => "Tutor for a lesson's exercises",
                            "handwriting" => "Transcribe handwriting",
                            _ => "Quiz on a lesson",
                        },
                        "messages": [{ "role": "user", "content": { "type": "text", "text": text } }]
                    })),
                    None => Err((-32602, format!("no prompt `{name}`"))),
                }
            }
            "logging/setLevel" => Ok(json!({})),
            _ => Err((-32601, format!("unknown method `{method}`"))),
        };
        Some(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err((code, m)) => error_reply(id, code, &m),
        })
    }

    fn initialize(&mut self, params: &Json) -> Result<Json, (i64, String)> {
        let asked = params
            .get("protocolVersion")
            .and_then(Json::as_str)
            .unwrap_or(PROTOCOL_VERSIONS[0]);
        self.protocol = PROTOCOL_VERSIONS
            .iter()
            .find(|v| **v == asked)
            .copied()
            .unwrap_or(PROTOCOL_VERSIONS[0]);
        let info = params.get("clientInfo");
        let name = info
            .and_then(|i| i.get("title").or(i.get("name")))
            .and_then(Json::as_str)
            .unwrap_or("agent");
        let version = info.and_then(|i| i.get("version")).and_then(Json::as_str);
        let mut engine = self.engine.lock().expect("engine lock");
        match &self.session {
            // A panel session keeps the name the app gave it ("Claude Code").
            Some(_) if self.borrowed => {}
            Some(s) => engine.rename_session(s, name, version).map_err(internal)?,
            None => {
                let s = engine
                    .start_session(name, version, AgentClient::Mcp, self.permissions.clone())
                    .map_err(internal)?;
                self.session = Some(s.id);
            }
        }
        let ws = engine.workspace();
        Ok(json!({
            "protocolVersion": self.protocol,
            "capabilities": { "tools": { "listChanged": false }, "prompts": { "listChanged": false }, "resources": { "subscribe": false, "listChanged": false }, "logging": {} },
            "serverInfo": { "name": "theorize", "title": format!("Theorize · {}", ws.meta().name), "version": env!("CARGO_PKG_VERSION") },
            "instructions": INSTRUCTIONS,
        }))
    }

    fn call_tool(&mut self, params: &Json) -> Result<Json, (i64, String)> {
        let name = params
            .get("name")
            .and_then(Json::as_str)
            .ok_or((-32602, "tools/call needs `name`".to_string()))?;
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        if self.session.is_none() {
            // Clients that skip initialize still get a session.
            self.initialize(&json!({}))?;
        }
        let sid = self.session.clone().expect("session started");
        let run_once = self.ask_to_run(&sid, name, &args);
        let mut engine = self.engine.lock().expect("engine lock");
        match tools::call_with(&mut engine, &sid, name, &args, run_once) {
            Ok(out) => Ok(out.into_json()),
            Err(tools::ToolError::Unknown) => Err((-32602, format!("unknown tool `{name}`"))),
            Err(tools::ToolError::Failed(msg)) => {
                Ok(json!({ "content": [{ "type": "text", "text": msg }], "isError": true }))
            }
        }
    }

    /// For tools that would run new Python while `run` is "ask": ask the user (if there
    /// is someone to ask). Returns whether this one call may run new code.
    fn ask_to_run(&self, sid: &AgentSessionId, tool: &str, args: &Json) -> bool {
        let Some(asker) = &self.asker else {
            return false;
        };
        if !tools::may_run_python(tool) {
            return false;
        }
        let (name, what) = {
            let mut e = self.engine.lock().expect("engine lock");
            let Some(s) = e.session(sid) else {
                return false;
            };
            if s.permissions.run != theorize_schema::agents::RunPermission::Ask {
                return false;
            }
            let name = s.name.clone();
            match tools::doc_has_python(&mut e, args) {
                Some(w) => (name, w),
                None => return false,
            }
        };
        match asker(
            sid,
            &format!("{name} wants to run {what}"),
            &format!("tool `{tool}`"),
        ) {
            RunDecision::AllowOnce => true,
            RunDecision::AllowSession => {
                let mut e = self.engine.lock().expect("engine lock");
                if let Some(mut p) = e.session(sid).map(|s| s.permissions.clone()) {
                    p.run = theorize_schema::agents::RunPermission::Allowed;
                    let _ = e.set_session_permissions(sid, p);
                }
                true
            }
            RunDecision::Deny => false,
        }
    }

    fn resources_list(&self) -> Result<Json, (i64, String)> {
        let mut engine = self.engine.lock().expect("engine lock");
        let docs = engine.list_documents().map_err(internal)?;
        Ok(json!({ "resources": docs.iter().map(|d| json!({
            "uri": format!("theorize://doc/{}", d.path),
            "name": d.path,
            "title": d.title,
            "mimeType": "text/markdown",
        })).collect::<Vec<_>>() }))
    }

    fn resources_read(&self, params: &Json) -> Result<Json, (i64, String)> {
        let uri = params
            .get("uri")
            .and_then(Json::as_str)
            .ok_or((-32602, "resources/read needs `uri`".to_string()))?;
        let path = uri
            .strip_prefix("theorize://doc/")
            .ok_or((-32002, format!("unknown resource {uri}")))?;
        let mut engine = self.engine.lock().expect("engine lock");
        if let Some(s) = &self.session {
            engine
                .allow(s, theorize_engine::Need::Read, "resources/read")
                .map_err(|e| (-32603, e.to_string()))?;
        }
        let id = engine
            .open_document(&theorize_schema::protocol::DocRef::Path {
                path: path.to_owned(),
            })
            .map_err(|e| (-32002, e.to_string()))?;
        let _ = engine.refresh_from_disk(&id);
        let text = engine.agent_text(&id).unwrap_or_default();
        Ok(json!({ "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": text }] }))
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.close();
    }
}

fn internal(e: theorize_engine::Error) -> (i64, String) {
    (-32603, e.to_string())
}

fn error_reply(id: Json, code: i64, message: &str) -> Json {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}
