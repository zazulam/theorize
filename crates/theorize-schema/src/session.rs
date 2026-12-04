//! Session layer: objects, params, queries and results (data model §4–5).

use crate::{AnalysisId, CellId, DocId, HostId, ObjectId, ParamId, QueryId, RunId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// A mathematical type with parameters, e.g. `LinearMap{n: 3, m: 3, ring: "R"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct TypeRef {
    pub name: String,
    #[serde(default)]
    pub params: BTreeMap<String, serde_json::Value>,
}

impl TypeRef {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            params: BTreeMap::new(),
        }
    }
    pub fn with(mut self, key: &str, value: impl Into<serde_json::Value>) -> Self {
        self.params.insert(key.to_owned(), value.into());
        self
    }
}

/// Where an object's value lives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(untagged)]
pub enum ObjectHome {
    Host(HostId),
    /// `"engine"`: a native object computed by the engine itself.
    Engine(EngineHome),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum EngineHome {
    Engine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum ObjectStatus {
    Ok,
    Stale,
    Error,
    Computing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ObjectProvenance {
    pub doc: DocId,
    pub cell: CellId,
    pub line: u32,
    pub run: Option<RunId>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", content = "id", rename_all = "lowercase")]
pub enum Dep {
    Param(ParamId),
    Object(ObjectId),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ObjectRecord {
    pub id: ObjectId,
    pub names: Vec<String>,
    pub home: ObjectHome,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    pub version: u64,
    pub summary: String,
    pub latex: Option<String>,
    pub backend: String,
    pub provenance: ObjectProvenance,
    pub deps: Vec<Dep>,
    pub status: ObjectStatus,
    pub error: Option<crate::records::ErrorInfo>,
    #[serde(default)]
    pub facts: Vec<Fact>,
    /// View kinds that can show this object, best first.
    #[serde(default)]
    pub views: Vec<String>,
    /// Query kinds this object answers.
    #[serde(default)]
    pub queries: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum ParamKind {
    Real,
    Int,
    Complex,
    Vector,
    Choice,
    Bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum Scale {
    #[default]
    Linear,
    Log,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ParamDomain {
    Interval {
        lo: f64,
        hi: f64,
        #[serde(default)]
        scale: Scale,
        step: Option<f64>,
    },
    Integers {
        lo: i64,
        hi: i64,
    },
    Disc {
        radius: f64,
    },
    #[serde(rename = "box")]
    Boxed {
        lo: Vec<f64>,
        hi: Vec<f64>,
    },
    Options {
        options: Vec<serde_json::Value>,
    },
}

/// `number | [re, im] | number[] | string | boolean`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(untagged)]
pub enum ParamValue {
    Bool(bool),
    Number(f64),
    Vector(Vec<f64>),
    Text(String),
}

impl ParamValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            ParamValue::Number(x) => Some(*x),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ParamOwner {
    pub doc: DocId,
    pub cell: CellId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Param {
    pub id: ParamId,
    pub name: String,
    pub kind: ParamKind,
    pub domain: ParamDomain,
    pub value: ParamValue,
    pub default: ParamValue,
    pub owner: ParamOwner,
    /// For a slider that came with `from lib/x import …`: the scratchpad it comes
    /// from. It is this scratchpad's own copy; its default is the library's value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Interactive,
    #[default]
    Visible,
    Background,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Region {
    pub lo: Vec<f64>,
    pub hi: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    pub id: QueryId,
    pub oid: ObjectId,
    pub at_version: u64,
    /// e.g. `sample.grid2d`, `trajectory`, `analysis.fixedPoints`, `structure.table`.
    pub kind: String,
    #[serde(default)]
    pub args: serde_json::Value,
    pub region: Option<Region>,
    pub resolution: Option<Vec<u32>>,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub progressive: bool,
    pub coalesce_key: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum ResultStatus {
    Partial,
    Final,
    Cancelled,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum ArrayDType {
    F64,
    F32,
    C128,
    C64,
    I64,
    I32,
    U8,
    Bool,
}

/// A binary array carried in the message's frames, referenced from the JSON payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArrayRef {
    pub buffer: u32,
    pub dtype: ArrayDType,
    /// C order.
    pub shape: Vec<u64>,
    #[serde(default)]
    pub byte_offset: u64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Timing {
    pub queued_ms: f64,
    pub compute_ms: f64,
    pub transfer_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum CacheStatus {
    Hit,
    Miss,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct QueryResult {
    pub query: QueryId,
    pub oid: ObjectId,
    pub version: u64,
    pub status: ResultStatus,
    pub payload: serde_json::Value,
    #[serde(default)]
    pub buffers: Vec<ArrayRef>,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub timing: Timing,
    pub cache: CacheStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Exact,
    Numeric,
    Heuristic,
}

/// A cheap, always-shown property (`order = 24`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Fact {
    pub key: String,
    pub label: String,
    pub value: serde_json::Value,
    pub latex: Option<String>,
    pub confidence: Confidence,
    pub tol: Option<f64>,
}

impl Fact {
    pub fn exact(key: &str, label: &str, value: impl Into<serde_json::Value>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value: value.into(),
            latex: None,
            confidence: Confidence::Exact,
            tol: None,
        }
    }
    pub fn numeric(key: &str, label: &str, value: impl Into<serde_json::Value>, tol: f64) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value: value.into(),
            latex: None,
            confidence: Confidence::Numeric,
            tol: Some(tol),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Method {
    pub name: String,
    #[serde(default)]
    pub params: serde_json::Value,
    pub backend: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AnalysisItem {
    pub key: String,
    pub label: String,
    pub data: serde_json::Value,
    #[serde(default)]
    pub facts: Vec<Fact>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Analysis {
    pub id: AnalysisId,
    pub oid: ObjectId,
    pub version: u64,
    pub kind: String,
    pub method: Method,
    pub items: Vec<AnalysisItem>,
    pub complete: bool,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "kebab-case")]
pub enum RelationKind {
    ElementOf,
    SubgroupOf,
    QuotientOf,
    DerivedFrom,
    RestrictionOf,
    ImageOf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Relation {
    pub kind: RelationKind,
    pub from: ObjectId,
    pub to: ObjectId,
}

/// A host process holding object values (data model §4.7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct HostInfo {
    pub id: HostId,
    pub language: String,
    pub doc: Option<DocId>,
    pub state: HostState,
    /// Interpreter version, e.g. "3.12.7".
    pub version: String,
    pub executable: String,
    pub pid: u32,
    #[serde(default)]
    pub backends: Vec<Backend>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum HostState {
    Starting,
    Idle,
    Busy,
    Restarting,
    Dead,
}

/// A numeric or exact backend a host can use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Backend {
    pub name: String,
    pub available: bool,
    pub version: Option<String>,
    pub devices: Option<Vec<String>>,
    pub reason: Option<String>,
}
