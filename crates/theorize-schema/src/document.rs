//! Documents (scratchpads) and their blocks (data model §3.2–3.5).
//!
//! The engine never re-serialises a document: blocks are an index over the text,
//! with byte ranges, and edits are text patches.

use crate::{CellId, DocId, FigureId, InkId, ObjectId, SnapshotId, ViewId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// Byte range in the document text, `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct TextRange {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Document {
    pub id: DocId,
    /// Relative to the workspace root, `/`-separated.
    pub path: String,
    pub title: String,
    pub format: u32,
    pub blocks: Vec<Block>,
    /// Last-used param values from front matter, by param name.
    #[serde(default)]
    pub params: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// For a quiz: the lesson it tests (front matter `quiz: courses/…/01-vectors.md`).
    #[serde(default)]
    pub quiz: Option<String>,
    /// Hex SHA-256 of the file bytes.
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Block {
    Prose(ProseBlock),
    Cell(CellBlock),
    View(ViewBlock),
    Figure(FigureBlock),
    /// `::: exercise {#name title="…"}`: a lesson exercise's prompt.
    Exercise(ExerciseBlock),
    /// `::: hint`: a hint for the exercise before it (or `for="name"`), shown on request.
    Hint(ExerciseNote),
    /// `::: solution`: a worked solution, shown on request. Its first code fence is the
    /// answer cell's source when lessons are checked (`theorize lessons check`).
    Solution(ExerciseNote),
    /// `::: ink {#ink_… height=360}`: handwriting (Apple Pencil, a stylus, a mouse),
    /// stored as strokes in `ink/<id>.json`; the body is an optional caption.
    Ink(InkBlock),
}

/// A lesson exercise (lessons; data model §3.6). The learner fills in the cell marked
/// `answer=name`; cells marked `check=name` (usually `hide=code`) hold the claims that
/// decide it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ExerciseBlock {
    /// Author-chosen name, unique in the document (`det-2x2`).
    pub id: String,
    pub title: Option<String>,
    /// The prompt (Markdown).
    pub body: String,
    pub range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ExerciseNote {
    /// The exercise it belongs to.
    pub exercise: Option<String>,
    /// Markdown.
    pub body: String,
    pub range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ProseBlock {
    pub range: TextRange,
    pub math: Vec<MathSpan>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum MathSyntax {
    Latex,
    Shorthand,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct MathSpan {
    pub range: TextRange,
    pub display: bool,
    pub syntax: MathSyntax,
    pub source: String,
}

/// Language of a cell. `th` cells are native (no host); see `04-native-language.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum CellLang {
    Th,
    Python,
    /// Any other fenced language: shown, never run.
    #[serde(untagged)]
    Other(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum RunPolicy {
    #[default]
    Auto,
    Manual,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum HidePolicy {
    #[default]
    None,
    Code,
    Output,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema, TS)]
pub struct CellOptions {
    #[serde(default)]
    pub run: RunPolicy,
    #[serde(default)]
    pub hide: HidePolicy,
    #[serde(default)]
    pub timeout_s: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct CellBlock {
    pub id: CellId,
    pub lang: CellLang,
    pub name: Option<String>,
    pub source: String,
    pub options: CellOptions,
    /// Range of the whole fenced block, fences included.
    pub range: TextRange,
    /// Range of the source between the fences.
    pub source_range: TextRange,
    /// Set while an agent-written cell is unreviewed (`by="agent:…"`).
    pub by: Option<String>,
    /// `answer=name`: the learner's answer to an exercise. While its source still holds
    /// the placeholder `???` it isn't run, and the exercise's checks wait.
    #[serde(default)]
    pub answer_for: Option<String>,
    /// `check=name`: claims that decide an exercise.
    #[serde(default)]
    pub check_for: Option<String>,
    /// From static analysis; not stored in the file.
    #[serde(default)]
    pub defines: Vec<String>,
    #[serde(default)]
    pub reads: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Binding {
    pub role: String,
    pub name: String,
    /// Resolved at runtime; never stored in the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oid: Option<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ViewBlock {
    pub id: ViewId,
    pub bindings: Vec<Binding>,
    pub view_kind: String,
    pub height: Option<u32>,
    /// The YAML body as parsed JSON, or `{"external": true}`.
    pub state: serde_json::Value,
    pub range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct FigureBlock {
    pub id: FigureId,
    pub from: Option<ViewId>,
    pub snapshot: Option<SnapshotId>,
    pub caption: String,
    pub range: TextRange,
}

/// Handwriting in a document (`::: ink {#ink_… height=360}`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct InkBlock {
    pub id: InkId,
    /// Height of the drawing area in ink units (the width is always 1000).
    pub height: u32,
    pub caption: String,
    pub range: TextRange,
}

/// The strokes of an ink block (`ink/<id>.json`). Coordinates are in ink units: the
/// drawing area is 1000 wide and `height` (from the block) tall, whatever its size on
/// screen.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema, TS)]
pub struct Ink {
    /// Format version (1).
    pub v: u32,
    pub strokes: Vec<InkStroke>,
    /// A fingerprint of the strokes when the user last accepted a transcription of them
    /// (or said none was needed). Different from the strokes' own: not reviewed since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reviewed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct InkStroke {
    /// Colour, `#rrggbb`.
    pub color: String,
    /// Base width in ink units; pressure scales it.
    pub width: f32,
    /// Points `[x, y, pressure]`, pressure in 0..1 (0.5 when the device has none).
    pub points: Vec<[f32; 3]>,
}

/// A text patch against a document version (`baseHash`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct TextEdit {
    pub range: TextRange,
    pub text: String,
}

/// A problem found while indexing a document or analysing a cell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub range: Option<TextRange>,
    pub cell: Option<CellId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}
