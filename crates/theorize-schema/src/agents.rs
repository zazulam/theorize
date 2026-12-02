//! Agents: sessions, permissions, proposals and the activity log
//! (data model §4.10, §4.11, §6.5).

use crate::document::TextEdit;
use crate::records::{Actor, Provenance};
use crate::{AgentSessionId, CellId, CheckId, DocId, ObjectId, ProposalId, WorkspaceId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum EditPermission {
    Never,
    #[default]
    Propose,
    Direct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum RunPermission {
    Never,
    #[default]
    Ask,
    Allowed,
}

/// What an agent session may do. Native (`th`) cells are pure computation and run under
/// `query`; `run` governs code that runs on a host (Python).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Permissions {
    #[serde(default = "yes")]
    pub read: bool,
    #[serde(default = "yes")]
    pub query: bool,
    #[serde(default = "yes")]
    pub params: bool,
    #[serde(default)]
    pub edit: EditPermission,
    #[serde(default)]
    pub run: RunPermission,
}

fn yes() -> bool {
    true
}

impl Default for Permissions {
    fn default() -> Self {
        Self {
            read: true,
            query: true,
            params: true,
            edit: EditPermission::Propose,
            run: RunPermission::Ask,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum AgentClient {
    Mcp,
    Acp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    Connected,
    Idle,
    Disconnected,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AgentSession {
    pub id: AgentSessionId,
    pub client: AgentClient,
    /// As the agent reports it (`clientInfo.name` in MCP).
    pub name: String,
    pub version: Option<String>,
    pub started: String,
    pub workspace: WorkspaceId,
    pub permissions: Permissions,
    pub state: SessionState,
}

impl AgentSession {
    pub fn actor(&self) -> Actor {
        Actor::Agent {
            session: self.id.clone(),
            name: self.name.clone(),
            client: match self.client {
                AgentClient::Mcp => "mcp".into(),
                AgentClient::Acp => "acp".into(),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "kebab-case")]
pub enum ProposalStatus {
    Open,
    Accepted,
    PartiallyAccepted,
    Rejected,
    Stale,
}

/// One hunk of a proposal: a text edit plus what it replaced, so it can be re-anchored
/// if the document changed elsewhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Hunk {
    pub edit: TextEdit,
    /// The text the edit replaces, at proposal time.
    pub before: String,
    /// Up to 64 bytes of text just before the edit, at proposal time.
    pub context: String,
    pub decided: Option<bool>,
}

/// Results of evaluating the document as it would be with the proposal applied
/// (native cells only; nothing is recorded).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema, TS)]
pub struct Preview {
    pub checks: Vec<PreviewCheck>,
    pub errors: Vec<String>,
    pub objects: Vec<String>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PreviewCheck {
    pub label: String,
    pub status: crate::records::CheckStatus,
    pub lhs: Option<String>,
    pub rhs: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema, TS)]
pub struct Effects {
    pub cells: Vec<CellId>,
    pub checks: Vec<CheckId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Proposal {
    pub id: ProposalId,
    pub session: AgentSessionId,
    pub agent: String,
    pub doc: DocId,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
    pub hunks: Vec<Hunk>,
    pub summary: String,
    pub rationale: Option<String>,
    pub effects: Effects,
    pub preview: Preview,
    pub status: ProposalStatus,
    pub created: String,
    pub decided: Option<Provenance>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "kebab-case")]
pub enum ActivityAction {
    Session,
    Read,
    Query,
    #[serde(rename = "param.set")]
    ParamSet,
    Proposal,
    Edit,
    Run,
    Check,
    Snapshot,
    Denied,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema, TS)]
pub struct ActivityTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<CellId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oid: Option<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal: Option<ProposalId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<CheckId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Activity {
    pub at: String,
    pub actor: Actor,
    pub action: ActivityAction,
    /// The tool or message that caused it, e.g. `propose_edit`.
    pub tool: String,
    pub target: ActivityTarget,
    #[serde(default)]
    pub detail: serde_json::Value,
}

/// An agent the app can start in its panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    /// The command line, for display.
    pub command: String,
    pub available: bool,
    /// Why it isn't available, or how it runs.
    pub note: Option<String>,
}

/// A question for the user: may the agent do this?
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PermissionAsk {
    pub id: String,
    /// "Claude Code wants to run 2 cells in hopf.md"
    pub title: String,
    pub detail: Option<String>,
    /// "run", "write", "execute", …
    pub kind: String,
    pub options: Vec<PermissionChoice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PermissionChoice {
    pub id: String,
    pub name: String,
    /// allow_once | allow_always | reject_once | reject_always
    pub kind: String,
}

/// An ACP agent configured in `theorize.toml` (`[[acp]]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AcpAgent {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
}
