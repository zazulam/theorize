//! Agent sessions, permissions, proposals and the activity log (technical design §8.3).
//!
//! Every agent action goes through [`Engine::allow`] and is recorded with
//! [`Engine::log_activity`]. Edits under `edit = "propose"` become [`Proposal`]s that a
//! person accepts or rejects (whole or per hunk); before that, the engine previews the
//! proposal by evaluating the patched document's native cells in a sandbox, so the agent
//! learns at once whether a proposed claim holds.

use super::{DocState, Engine, analyse, now, plan};
use crate::docs;
use crate::error::{Error, Result};
use crate::native::{self, Env, Value};
use std::collections::BTreeMap;
use theorize_schema::agents::{
    Activity, ActivityAction, ActivityTarget, AgentClient, AgentSession, EditPermission, Effects,
    Hunk, Permissions, Preview, PreviewCheck, Proposal, ProposalStatus, RunPermission,
    SessionState,
};
use theorize_schema::document::{Block, CellLang, TextEdit, TextRange};
use theorize_schema::protocol::{Decision, EngineMsg};
use theorize_schema::records::{Actor, Provenance};
use theorize_schema::session::ParamValue;
use theorize_schema::{AgentSessionId, DocId, ProposalId};

/// A capability an agent action needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Read,
    Query,
    Params,
    /// Propose an edit (allowed unless `edit = "never"`).
    Propose,
    /// Run code on a host.
    Run,
}

const CONTEXT: usize = 64;

impl Engine {
    // ── sessions ─────────────────────────────────────────────────────────────

    /// Start an agent session with the workspace's default permissions, or `permissions`.
    pub fn start_session(
        &mut self,
        name: &str,
        version: Option<&str>,
        client: AgentClient,
        permissions: Option<Permissions>,
    ) -> Result<AgentSession> {
        let session = AgentSession {
            id: AgentSessionId::new(),
            client,
            name: name.to_owned(),
            version: version.map(str::to_owned),
            started: now(),
            workspace: self.ws.id().clone(),
            permissions: permissions.unwrap_or_else(|| self.ws.config.agents.clone()),
            state: SessionState::Connected,
        };
        self.records.put_session(&session)?;
        self.sessions.insert(session.id.clone(), session.clone());
        self.emit(EngineMsg::AgentSessionMsg {
            session: session.clone(),
        });
        self.log_activity(
            &session.actor(),
            ActivityAction::Session,
            "connect",
            ActivityTarget::default(),
            serde_json::json!({ "permissions": session.permissions }),
        );
        Ok(session)
    }

    /// Rename a session once the agent has introduced itself.
    pub fn rename_session(
        &mut self,
        id: &AgentSessionId,
        name: &str,
        version: Option<&str>,
    ) -> Result<()> {
        let s = self
            .sessions
            .get_mut(id)
            .ok_or_else(|| Error::Protocol(format!("no session {id}")))?;
        s.name = name.to_owned();
        s.version = version.map(str::to_owned);
        let s = s.clone();
        self.records.put_session(&s)?;
        self.emit(EngineMsg::AgentSessionMsg { session: s });
        Ok(())
    }

    pub fn end_session(&mut self, id: &AgentSessionId) -> Result<()> {
        if let Some(s) = self.sessions.get_mut(id) {
            s.state = SessionState::Disconnected;
            let s = s.clone();
            self.records.put_session(&s)?;
            self.emit(EngineMsg::AgentSessionMsg { session: s });
        }
        Ok(())
    }

    /// Change a session's permissions (e.g. "allow running for this session").
    pub fn set_session_permissions(&mut self, id: &AgentSessionId, p: Permissions) -> Result<()> {
        let s = self
            .sessions
            .get_mut(id)
            .ok_or_else(|| Error::Denied(format!("no agent session {id}")))?;
        s.permissions = p;
        let s = s.clone();
        self.records.put_session(&s)?;
        self.emit(EngineMsg::AgentSessionMsg { session: s });
        Ok(())
    }

    pub fn session(&self, id: &AgentSessionId) -> Option<&AgentSession> {
        self.sessions.get(id)
    }

    /// Check a session may do `need`; a refusal is logged and explains how to allow it.
    pub fn allow(&self, id: &AgentSessionId, need: Need, tool: &str) -> Result<()> {
        let s = self
            .sessions
            .get(id)
            .ok_or_else(|| Error::Denied(format!("no agent session {id}")))?;
        let p = &s.permissions;
        let refusal = match need {
            Need::Read if !p.read => Some("reading is turned off for agents in this workspace"),
            Need::Query if !p.query => Some("queries are turned off for agents in this workspace"),
            Need::Params if !p.params => {
                Some("moving params is turned off for agents in this workspace")
            }
            Need::Propose if p.edit == EditPermission::Never => Some(
                "edits are turned off for agents (set `[agents] edit = \"propose\"` in theorize.toml)",
            ),
            Need::Run if p.run == RunPermission::Never => {
                Some("running code is turned off for agents in this workspace")
            }
            Need::Run if p.run == RunPermission::Ask => Some(
                "running code needs approval each time; nobody can approve it in a headless session (set `[agents] run = \"allowed\"` in theorize.toml, or use the app)",
            ),
            _ => None,
        };
        match refusal {
            None => Ok(()),
            Some(why) => {
                self.log_activity(
                    &s.actor(),
                    ActivityAction::Denied,
                    tool,
                    ActivityTarget::default(),
                    serde_json::json!({ "reason": why }),
                );
                Err(Error::Denied(why.into()))
            }
        }
    }

    /// Record an action in the activity log and tell clients.
    pub fn log_activity(
        &self,
        actor: &Actor,
        action: ActivityAction,
        tool: &str,
        target: ActivityTarget,
        detail: serde_json::Value,
    ) {
        let a = Activity {
            at: now(),
            actor: actor.clone(),
            action,
            tool: tool.into(),
            target,
            detail,
        };
        if let Err(e) = self.records.put_activity(&a) {
            tracing::warn!("activity not recorded: {e}");
        }
        self.emit(EngineMsg::ActivityMsg { activity: a });
    }

    // ── proposals ────────────────────────────────────────────────────────────

    /// Propose `edits` to a document on behalf of an agent. With `edit = "direct"` the
    /// proposal is accepted at once. `base_hash`, if given, must be the current hash.
    pub fn propose_edit(
        &mut self,
        sid: &AgentSessionId,
        doc: &DocId,
        edits: Vec<TextEdit>,
        base_hash: Option<&str>,
        summary: &str,
        rationale: Option<&str>,
    ) -> Result<Proposal> {
        self.allow(sid, Need::Propose, "propose_edit")?;
        let session = self
            .sessions
            .get(sid)
            .cloned()
            .ok_or_else(|| Error::Denied(format!("no agent session {sid}")))?;
        // Cells the agent writes carry `by="agent:<name>"` (shown in the gutter).
        let edits: Vec<TextEdit> = edits
            .into_iter()
            .map(|mut e| {
                e.text = mark_agent_cells(&e.text, &session.name);
                e
            })
            .collect();
        self.refresh_from_disk(doc)?;
        let st = self
            .docs
            .get(doc)
            .ok_or_else(|| Error::NoDocument(doc.to_string()))?;
        if let Some(h) = base_hash
            && h != st.ix.doc.hash
        {
            return Err(Error::StaleEdit {
                expected: h.into(),
                found: st.ix.doc.hash.clone(),
            });
        }
        if edits.is_empty() {
            return Err(Error::BadEdit("a proposal needs at least one edit".into()));
        }
        let patched = docs::apply_edits(&st.text, &edits).map_err(Error::BadEdit)?;
        let hunks: Vec<Hunk> = edits
            .iter()
            .map(|e| {
                let start = floor_boundary(&st.text, e.range.start.saturating_sub(CONTEXT));
                Hunk {
                    edit: e.clone(),
                    before: st.text[e.range.start..e.range.end].to_owned(),
                    context: st.text[start..e.range.start].to_owned(),
                    decided: None,
                }
            })
            .collect();
        let effects = effects_of(st, &edits);
        let preview = self.preview(doc, &st.ix.doc.path.clone(), &patched);
        let mut proposal = Proposal {
            id: ProposalId::new(),
            session: sid.clone(),
            agent: session.name.clone(),
            doc: doc.clone(),
            base_hash: self.docs[doc].ix.doc.hash.clone(),
            hunks,
            summary: summary.to_owned(),
            rationale: rationale.map(str::to_owned),
            effects,
            preview,
            status: ProposalStatus::Open,
            created: now(),
            decided: None,
        };
        self.records.put_proposal(&proposal)?;
        self.emit(EngineMsg::ProposalNew {
            proposal: proposal.clone(),
        });
        self.log_activity(
            &session.actor(),
            ActivityAction::Proposal,
            "propose_edit",
            ActivityTarget {
                doc: Some(doc.clone()),
                proposal: Some(proposal.id.clone()),
                ..Default::default()
            },
            serde_json::json!({ "summary": summary, "hunks": proposal.hunks.len() }),
        );
        if session.permissions.edit == EditPermission::Direct {
            proposal =
                self.decide_proposal(&proposal.id, Decision::Accept, None, session.actor())?;
        }
        Ok(proposal)
    }

    /// Accept or reject a proposal, whole or for some hunks. Accepted hunks are
    /// re-anchored if the document changed elsewhere; if one cannot be, the proposal
    /// becomes stale and nothing is applied.
    pub fn decide_proposal(
        &mut self,
        id: &ProposalId,
        decision: Decision,
        hunks: Option<&[usize]>,
        by: Actor,
    ) -> Result<Proposal> {
        let mut p = self
            .records
            .proposal(id)?
            .ok_or_else(|| Error::Proposal(format!("no proposal {id}")))?;
        // A stale proposal can still be dismissed.
        let dismissing_stale = p.status == ProposalStatus::Stale && decision == Decision::Reject;
        if p.status != ProposalStatus::Open && !dismissing_stale {
            return Err(Error::Proposal(
                format!("proposal {id} is already {:?}", p.status).to_lowercase(),
            ));
        }
        let chosen: Vec<usize> = match hunks {
            Some(h) => {
                if let Some(bad) = h.iter().find(|i| **i >= p.hunks.len()) {
                    return Err(Error::Proposal(format!("proposal {id} has no hunk {bad}")));
                }
                h.to_vec()
            }
            None => (0..p.hunks.len()).collect(),
        };
        self.refresh_from_disk(&p.doc)?;
        if decision == Decision::Accept {
            let st = self
                .docs
                .get(&p.doc)
                .ok_or_else(|| Error::NoDocument(p.doc.to_string()))?;
            let mut edits = Vec::new();
            for &i in &chosen {
                match rebase(&st.text, &p.hunks[i], st.ix.doc.hash == p.base_hash) {
                    Some(e) => edits.push(e),
                    None => {
                        p.status = ProposalStatus::Stale;
                        self.records.put_proposal(&p)?;
                        self.emit(EngineMsg::ProposalUpdate {
                            proposal: p.clone(),
                        });
                        return Err(Error::Proposal(format!(
                            "proposal {id} is stale: the text it edits changed (hunk {i}); ask the agent to propose again"
                        )));
                    }
                }
            }
            // Handwriting this transcribes: text inserted right after an ink block. Once
            // the user accepts it, that handwriting counts as reviewed.
            let transcribed: Vec<theorize_schema::InkId> = if by == Actor::User {
                st.ix
                    .doc
                    .blocks
                    .iter()
                    .filter_map(|b| match b {
                        theorize_schema::document::Block::Ink(k)
                            if edits.iter().any(|e| {
                                e.range.start == e.range.end
                                    && e.range.start + 1 >= k.range.end
                                    && e.range.start <= k.range.end + 1
                            }) =>
                        {
                            Some(k.id.clone())
                        }
                        _ => None,
                    })
                    .collect()
            } else {
                vec![]
            };
            let hash = st.ix.doc.hash.clone();
            let (prev_actor, prev_via) = (self.actor.clone(), self.via);
            self.actor = by.clone();
            let applied = self
                .edit_document(&p.doc, &edits, &hash)
                .and_then(|_| self.save_document(&p.doc));
            self.actor = prev_actor;
            self.via = prev_via;
            applied?;
            for k in &transcribed {
                self.mark_ink_reviewed(k)?;
            }
        }
        for &i in &chosen {
            p.hunks[i].decided = Some(decision == Decision::Accept);
        }
        let any_accepted = p.hunks.iter().any(|h| h.decided == Some(true));
        let all_decided = hunks.is_none() || p.hunks.iter().all(|h| h.decided.is_some());
        p.status = match (decision, any_accepted, all_decided) {
            (_, true, true) if p.hunks.iter().all(|h| h.decided == Some(true)) => {
                ProposalStatus::Accepted
            }
            (_, true, true) => ProposalStatus::PartiallyAccepted,
            (_, false, true) => ProposalStatus::Rejected,
            _ => ProposalStatus::Open,
        };
        if p.status != ProposalStatus::Open {
            p.decided = Some(Provenance {
                actor: by.clone(),
                at: now(),
                via: self.via,
            });
        }
        self.records.put_proposal(&p)?;
        self.emit(EngineMsg::ProposalUpdate {
            proposal: p.clone(),
        });
        self.log_activity(
            &by,
            ActivityAction::Edit,
            "proposal.decide",
            ActivityTarget {
                doc: Some(p.doc.clone()),
                proposal: Some(p.id.clone()),
                ..Default::default()
            },
            serde_json::json!({ "decision": decision, "hunks": chosen, "status": p.status }),
        );
        Ok(p)
    }

    /// Evaluate a document's text (native cells only) without touching any state:
    /// claims, errors and objects as they would be. Params keep their current values.
    pub fn preview(&self, doc: &DocId, path: &str, text: &str) -> Preview {
        let ix = docs::index_as(path, text, Some(doc));
        let mut out = Preview {
            diagnostics: ix.diagnostics.iter().map(|d| d.message.clone()).collect(),
            ..Default::default()
        };
        let mut st = DocState::new(text.to_owned(), ix);
        analyse(&mut st);
        out.diagnostics
            .extend(st.graph_diags.iter().map(|d| d.message.clone()));
        let ids: Vec<_> = st.cells().map(|c| c.id.clone()).collect();
        let order = plan(&st, &ids, false);
        let current: BTreeMap<String, ParamValue> = self
            .docs
            .get(doc)
            .map(|d| {
                d.params
                    .iter()
                    .map(|(n, p)| (n.clone(), p.param.value.clone()))
                    .collect()
            })
            .unwrap_or_default();
        // Names the previewed native cells don't define resolve to the live document
        // (e.g. objects from Python cells, which previews never run).
        let live: BTreeMap<String, Value> = self
            .docs
            .get(doc)
            .map(|d| {
                d.objects
                    .iter()
                    .filter_map(|(n, e)| e.native().map(|v| (n.clone(), v)))
                    .collect()
            })
            .unwrap_or_default();
        if st.cells().any(|c| c.lang == CellLang::Python) {
            out.diagnostics.push(
                "Python cells are not run in previews; claims that use their objects see the current values".into(),
            );
        }
        let moved: BTreeMap<String, ParamValue> = self
            .docs
            .get(doc)
            .map(|d| {
                d.params
                    .iter()
                    .filter(|(_, p)| p.param.from.is_some() && p.param.value != p.param.default)
                    .map(|(n, p)| (n.clone(), p.param.value.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let mut env = Sandbox {
            objects: BTreeMap::new(),
            params: BTreeMap::new(),
            current,
            live,
            imports: Default::default(),
        };
        for (n, cell_id) in order.iter().enumerate() {
            let Some(cell) = st.cell(cell_id) else {
                continue;
            };
            if cell.lang != CellLang::Th {
                continue;
            }
            // A preview doesn't start Python: imports that need it say so.
            let mut cx =
                super::imports::ImportCtx::new(super::imports::import_path(path), &moved, None);
            env.imports = self.resolve_imports(
                &super::libraries::Root::Workspace,
                &cell.source,
                None,
                &mut cx,
            );
            let eval = native::run_cell(&cell.source, &env);
            for p in eval.params {
                let v = env
                    .current
                    .get(&p.name)
                    .filter(|v| native::param_in_domain(v, &p.domain))
                    .cloned()
                    .unwrap_or(p.default);
                env.params.insert(p.name, v);
            }
            for o in eval.objects {
                out.objects.push(format!("{} : {}", o.name, o.info.summary));
                env.objects.insert(o.name, o.value);
            }
            for c in eval.checks {
                out.checks.push(PreviewCheck {
                    label: c.label,
                    status: c.status,
                    lhs: c.lhs,
                    rhs: c.rhs,
                    message: c.message,
                });
            }
            if let Some(e) = eval.error {
                out.errors.push(format!(
                    "cell {} (line {}): {}",
                    n + 1,
                    e.line.unwrap_or(0),
                    e.message
                ));
            }
        }
        out
    }

    /// Re-read a document from disk if it changed there and has no unsaved engine edits.
    pub fn refresh_from_disk(&mut self, id: &DocId) -> Result<bool> {
        let Some(st) = self.docs.get(id) else {
            return Ok(false);
        };
        if st.dirty {
            return Ok(false);
        }
        let abs = self.ws.resolve(&st.ix.doc.path)?;
        let Ok(text) = std::fs::read_to_string(&abs) else {
            return Ok(false);
        };
        if docs::sha256_hex(text.as_bytes()) == st.ix.doc.hash {
            return Ok(false);
        }
        let path = st.ix.doc.path.clone();
        let mut ix = docs::index_as(&path, &text, Some(id));
        let text = if ix.id_edits.is_empty() {
            text
        } else {
            let t = docs::apply_edits(&text, &ix.id_edits).map_err(Error::BadEdit)?;
            std::fs::write(&abs, &t)?;
            ix = docs::index_as(&path, &t, Some(id));
            t
        };
        let st = self.docs.get_mut(id).expect("checked");
        st.text = text;
        st.ix = ix;
        analyse(st);
        let hash = st.ix.doc.hash.clone();
        self.emit(EngineMsg::DocChanged {
            doc: id.clone(),
            hash,
            edits: None,
        });
        Ok(true)
    }
}

struct Sandbox {
    objects: BTreeMap<String, Value>,
    params: BTreeMap<String, ParamValue>,
    current: BTreeMap<String, ParamValue>,
    live: BTreeMap<String, Value>,
    imports: super::imports::ImportMap,
}

impl Env for Sandbox {
    fn param(&self, name: &str) -> Option<ParamValue> {
        // Params declared by Python cells keep their live values.
        self.params
            .get(name)
            .or_else(|| self.current.get(name))
            .cloned()
    }
    fn object(&self, name: &str) -> Option<Value> {
        self.objects
            .get(name)
            .or_else(|| self.live.get(name))
            .cloned()
    }
    fn import(
        &self,
        path: &str,
        names: &[String],
    ) -> std::result::Result<theorize_native::Imported, String> {
        super::imports::lookup(&self.imports, path, names)
    }
}

/// Cells and claims a set of edits touches.
fn effects_of(st: &DocState, edits: &[TextEdit]) -> Effects {
    let overlaps = |r: &TextRange| {
        edits
            .iter()
            .any(|e| e.range.start <= r.end && e.range.end >= r.start)
    };
    let mut out = Effects::default();
    for b in &st.ix.doc.blocks {
        if let Block::Cell(c) = b
            && overlaps(&c.range)
        {
            out.cells.push(c.id.clone());
            out.checks.extend(
                st.checks
                    .values()
                    .filter(|k| k.cell == c.id)
                    .map(|k| k.id.clone()),
            );
        }
    }
    out
}

/// Where a hunk applies in `text` now: unchanged document → as proposed; otherwise
/// find the unique place where its context and replaced text still are.
fn rebase(text: &str, h: &Hunk, unchanged: bool) -> Option<TextEdit> {
    if unchanged {
        return Some(h.edit.clone());
    }
    let needle = format!("{}{}", h.context, h.before);
    let mut found = text.match_indices(&needle);
    let (at, _) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let start = at + h.context.len();
    Some(TextEdit {
        range: TextRange {
            start,
            end: start + h.before.len(),
        },
        text: h.edit.text.clone(),
    })
}

fn floor_boundary(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Add `by="agent:<name>"` to the opening fence of every cell in `text` that has no `by`.
fn mark_agent_cells(text: &str, agent: &str) -> String {
    let by = format!("by=\"agent:{}\"", agent.replace('"', "'"));
    let mut out = String::with_capacity(text.len() + 32);
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let nl = &line[body.len()..];
        let rest = body.trim_start().strip_prefix("```");
        let opening =
            rest.is_some_and(|r| r.chars().next().is_some_and(|c| c.is_ascii_alphabetic()));
        if !opening || body.contains("by=") {
            out.push_str(line);
            continue;
        }
        match body.rfind('}') {
            Some(i) if body.contains('{') => {
                out.push_str(body[..i].trim_end());
                out.push(' ');
                out.push_str(&by);
                out.push_str(&body[i..]);
            }
            _ => {
                out.push_str(body);
                out.push_str(&format!(" {{{by}}}"));
            }
        }
        out.push_str(nl);
    }
    out
}

#[cfg(test)]
mod mark_tests {
    #[test]
    fn marks_opening_fences_only() {
        let t = "\n```th\ncheck x == 1\n```\n```python {#c_01 name=\"s\"}\nx=1\n```\n```th {by=\"agent:Other\"}\n```\n";
        let m = super::mark_agent_cells(t, "Claude Code");
        assert!(m.contains("```th {by=\"agent:Claude Code\"}\ncheck"), "{m}");
        assert!(
            m.contains("```python {#c_01 name=\"s\" by=\"agent:Claude Code\"}"),
            "{m}"
        );
        assert!(m.contains("```th {by=\"agent:Other\"}"), "{m}");
        assert_eq!(m.matches("```\n").count(), 3, "{m}");
    }
}
