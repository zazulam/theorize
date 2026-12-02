//! Client protocol: app / CLI ↔ engine (data model §8.1).
//!
//! Every message is an [`Envelope`]: `{ "type": …, "id": …, "re"?: …, …body }`.
//! Replies carry `re` = the request's `id`. Binary arrays referenced by
//! [`ArrayRef`](crate::session::ArrayRef) travel as extra frames
//! (`[u32 header_len][JSON header][u32 n][u64 len, bytes]*`).

use crate::document::{Diagnostic, Document, TextEdit};
use crate::records::{CellExecution, CellOutput, Check, ExecStatus, Run};
use crate::session::{ObjectRecord, Param, ParamValue, Query, QueryResult, Relation};
use crate::{CellId, DocId, ObjectId, ParamId, QueryId, WorkspaceId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Envelope<M> {
    /// Client-chosen for requests, engine-chosen for events.
    pub id: String,
    /// The request this replies to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub re: Option<String>,
    #[serde(flatten)]
    pub msg: M,
}

/// Messages a client sends to the engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "type")]
pub enum ClientMsg {
    #[serde(rename = "hello")]
    Hello {
        protocol: u32,
        client: String,
        /// Contents of `.theorize/engine.token`; required on attached connections.
        #[serde(default)]
        token: Option<String>,
    },
    #[serde(rename = "doc.list")]
    DocList {},
    #[serde(rename = "doc.open")]
    DocOpen { doc: DocRef },
    #[serde(rename = "doc.edit")]
    DocEdit {
        doc: DocId,
        edits: Vec<TextEdit>,
        #[serde(rename = "baseHash")]
        base_hash: String,
    },
    #[serde(rename = "doc.save")]
    DocSave { doc: DocId },
    #[serde(rename = "doc.run")]
    DocRun { doc: DocId },
    #[serde(rename = "cell.run")]
    CellRun { doc: DocId, cell: CellId },
    #[serde(rename = "param.set")]
    ParamSet { pid: ParamId, value: ParamValue },
    #[serde(rename = "query")]
    Query { query: Query },
    #[serde(rename = "query.cancel")]
    QueryCancel { query: QueryId },
    #[serde(rename = "objects.subscribe")]
    ObjectsSubscribe { doc: DocId },
}

/// A document by ID or by workspace-relative path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(untagged)]
pub enum DocRef {
    Id(DocId),
    Path { path: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct DocSummary {
    pub id: DocId,
    pub path: String,
    pub title: String,
}

/// Messages the engine sends to a client: replies and events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "type")]
pub enum EngineMsg {
    #[serde(rename = "welcome")]
    Welcome {
        protocol: u32,
        workspace: WorkspaceId,
        name: String,
        engine: String,
    },
    #[serde(rename = "ok")]
    Ok {},
    #[serde(rename = "error")]
    Error { message: String, code: String },
    #[serde(rename = "doc.list")]
    DocList { docs: Vec<DocSummary> },
    #[serde(rename = "doc.opened")]
    DocOpened {
        doc: Document,
        diagnostics: Vec<Diagnostic>,
    },
    #[serde(rename = "doc.changed")]
    DocChanged {
        doc: DocId,
        hash: String,
        edits: Option<Vec<TextEdit>>,
    },
    #[serde(rename = "cell.status")]
    CellStatus {
        doc: DocId,
        cell: CellId,
        status: ExecStatus,
    },
    #[serde(rename = "cell.output")]
    CellOutputMsg {
        doc: DocId,
        cell: CellId,
        output: CellOutput,
    },
    #[serde(rename = "cell.done")]
    CellDone {
        doc: DocId,
        execution: CellExecution,
    },
    #[serde(rename = "objects.snapshot")]
    ObjectsSnapshot {
        doc: DocId,
        objects: Vec<ObjectRecord>,
        relations: Vec<Relation>,
        params: Vec<Param>,
    },
    #[serde(rename = "object.upsert")]
    ObjectUpsert { object: ObjectRecord },
    #[serde(rename = "object.remove")]
    ObjectRemove { oid: ObjectId },
    #[serde(rename = "param.upsert")]
    ParamUpsert { param: Param },
    #[serde(rename = "result")]
    Result(QueryResult),
    #[serde(rename = "check.update")]
    CheckUpdate { check: Check },
    #[serde(rename = "run.started")]
    RunStarted { run: Run },
    #[serde(rename = "run.ended")]
    RunEnded { run: Run },
    #[serde(rename = "diagnostics")]
    Diagnostics {
        doc: DocId,
        diagnostics: Vec<Diagnostic>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_shape() {
        let m = Envelope {
            id: "1".into(),
            re: None,
            msg: ClientMsg::DocList {},
        };
        let s = serde_json::to_string(&m).unwrap();
        assert_eq!(s, r#"{"id":"1","type":"doc.list"}"#);
        let back: Envelope<ClientMsg> = serde_json::from_str(&s).unwrap();
        assert_eq!(back, m);
        let open: Envelope<ClientMsg> = serde_json::from_str(
            r#"{"id":"2","type":"doc.open","doc":{"path":"scratch/hopf.md"}}"#,
        )
        .unwrap();
        assert!(matches!(
            open.msg,
            ClientMsg::DocOpen {
                doc: DocRef::Path { .. }
            }
        ));
    }
}
