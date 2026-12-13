//! Record layer: actors, runs, executions, outputs and checks (data model §4.8–4.9, §6).

use crate::{AgentSessionId, CellId, CheckId, DocId, ObjectId, RunId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Actor {
    User,
    Agent {
        session: AgentSessionId,
        name: String,
        client: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    App,
    Mcp,
    Acp,
    Cli,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Provenance {
    pub actor: Actor,
    /// RFC 3339.
    pub at: String,
    pub via: Via,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum RunStatus {
    Running,
    Ok,
    Error,
    Crashed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Run {
    pub id: RunId,
    pub doc: DocId,
    pub started: String,
    pub ended: Option<String>,
    pub status: RunStatus,
    /// Hash of the document text the run executed.
    pub doc_hash: String,
    pub provenance: Provenance,
    /// Starred in the run history (kept when old runs are pruned).
    pub pinned: bool,
    /// A name for the run ("after the limit-cycle fix").
    #[serde(default)]
    pub label: Option<String>,
    /// Claims that passed / failed or errored, once the run ended.
    #[serde(default)]
    pub passed: Option<u32>,
    #[serde(default)]
    pub failed: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum ExecStatus {
    Queued,
    Running,
    Ok,
    Error,
    Cancelled,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct CellExecution {
    pub run: RunId,
    pub cell: CellId,
    pub seq: u32,
    pub status: ExecStatus,
    /// Hash of the cell source executed.
    pub source_hash: String,
    pub duration_ms: f64,
    pub outputs: Vec<CellOutput>,
    pub defines: Vec<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Frame {
    pub file: String,
    pub line: u32,
    pub function: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ErrorInfo {
    pub name: String,
    pub message: String,
    #[serde(default)]
    pub traceback: Vec<Frame>,
    pub cell: Option<CellId>,
    pub line: Option<u32>,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum Stream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum CellOutput {
    Text {
        stream: Stream,
        text: String,
    },
    Value {
        repr: String,
        latex: Option<String>,
        oid: Option<ObjectId>,
    },
    Check {
        check: CheckId,
    },
    Error {
        error: ErrorInfo,
    },
    Rich {
        mime: String,
        data: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Pass,
    Fail,
    Error,
    Stale,
    /// Not an example: an `assume` before it doesn't hold, or no member of its family
    /// meets its condition. Neither passing nor failing.
    Unmet,
}

/// A claim (`check …`), evaluated on every run that reaches it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Check {
    pub id: CheckId,
    pub doc: DocId,
    pub cell: CellId,
    pub label: String,
    /// Source text of the claim.
    pub expr: String,
    pub status: CheckStatus,
    pub lhs: Option<String>,
    pub rhs: Option<String>,
    pub err: Option<f64>,
    pub tol: Option<f64>,
    pub run: Option<RunId>,
    pub message: Option<String>,
    pub provenance: Provenance,
    /// The paper statements it cites, as written after `@` (`lemma-2.1`, `paper:eq-4`).
    #[serde(default)]
    pub anchors: Vec<String>,
    /// Whether it is an assumption (`assume …`) rather than a claim.
    #[serde(default)]
    pub assume: bool,
}
