//! Papers a reader works from (product design §14.4): stored in the workspace under
//! `papers/<slug>/`, never uploaded anywhere.
//!
//! ```text
//! papers/<slug>/paper.toml        PaperMeta
//! papers/<slug>/paper.pdf         the PDF, when there is one
//! papers/<slug>/source/           the LaTeX source, when there is one
//! papers/<slug>/statements.toml   [[statement]]: the statement map
//! ```

use crate::records::CheckStatus;
use crate::{CellId, CheckId, DocId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `paper.toml`: what a paper is and where it came from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PaperMeta {
    pub title: String,
    #[serde(default)]
    pub authors: Vec<String>,
    /// The arXiv identifier it was added from (`2101.00001v2`).
    #[serde(default)]
    pub arxiv: Option<String>,
    /// The link it was downloaded from.
    #[serde(default)]
    pub url: Option<String>,
    /// The name of the local file it was added from.
    #[serde(default)]
    pub file: Option<String>,
    /// When it was added (`YYYY-MM-DD`).
    pub added: String,
    /// The PDF's file name in the paper's folder, if it has one.
    #[serde(default)]
    pub pdf: Option<String>,
    /// The main LaTeX file, relative to `source/`, if the paper has its source.
    #[serde(default)]
    pub main_tex: Option<String>,
}

/// Where a statement in the map came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum StatementOrigin {
    /// Found in the LaTeX source.
    #[default]
    Latex,
    /// Added (or corrected) by the reader.
    Reader,
}

/// A statement of a paper: a theorem-like environment, a numbered equation or a
/// section. One `[[statement]]` of `statements.toml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Statement {
    /// What anchors cite (`lemma-2.1`): `<kind>-<number>`, lowercased. Stable once
    /// created, even if the number is corrected later.
    pub id: String,
    /// Short kind used in ids: `theorem`, `lemma`, `def`, `eq`, `section`, …
    pub kind: String,
    /// The paper's own name for it: `Lemma`, `Definition`, `Equation`, …
    pub name: String,
    /// The paper's number (`2.1`); empty when unnumbered.
    #[serde(default)]
    pub number: String,
    /// Its optional title: `\begin{theorem}[Title]`, or a section's heading.
    #[serde(default)]
    pub title: Option<String>,
    /// Its `\label`, if any.
    #[serde(default)]
    pub label: Option<String>,
    /// The source text, verbatim (LaTeX, or text selected in the PDF).
    #[serde(default)]
    pub text: String,
    /// The PDF page it is on (1-based), when known.
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub origin: StatementOrigin,
    /// Marked read by the reader.
    #[serde(default)]
    pub read: bool,
    /// The statements it uses (ids): those its text and proof refer to (`\ref`,
    /// `\cref`, `\eqref`, …, or "by Lemma 2.1"), plus `depends_added`, minus
    /// `depends_removed`.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// Dependencies the reader added: kept when the map is filled again.
    #[serde(default)]
    pub depends_added: Vec<String>,
    /// Dependencies found automatically that the reader removed: not added again when
    /// the map is filled again.
    #[serde(default)]
    pub depends_removed: Vec<String>,
}

/// A status a statement has earned. A statement can have several. More come later
/// (formalized, proved here), so clients should ignore ones they don't know.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "snake_case")]
pub enum StatementStatus {
    /// Marked read by the reader.
    Read,
    /// It has a concrete example: an `assume` citing it holds, or a cell cites it.
    Instantiated,
    /// The claims citing it pass (across their families), and none fails.
    Checked,
    /// Another statement of the paper depends on it directly, and it has no status
    /// beyond read: a fact the reading takes on trust. Definitions, notation and
    /// sections are never relied on.
    ReliedOn,
}

/// How a scratchpad cites a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum CitationKind {
    /// `check … @id`
    Claim,
    /// `assume … @id`
    Assumption,
    /// `{@id}` in prose
    Prose,
}

/// A place in the workspace's scratchpads that cites a statement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Citation {
    pub kind: CitationKind,
    pub doc: DocId,
    /// The scratchpad's path in the workspace.
    pub path: String,
    pub cell: Option<CellId>,
    /// The claim, once it has run.
    pub check: Option<CheckId>,
    /// The claim's label, or the citing line.
    pub label: String,
    /// The claim's latest status; `None` before it runs, and for prose.
    pub status: Option<CheckStatus>,
    /// Byte offset of the citation in the scratchpad.
    pub at: u32,
}

/// A statement with what the workspace has done with it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct StatementInfo {
    pub statement: Statement,
    pub statuses: Vec<StatementStatus>,
    pub citations: Vec<Citation>,
}

/// What re-reading a paper's source changed in its statement map.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct MapReport {
    pub slug: String,
    /// Ids of statements new to the map.
    pub added: Vec<String>,
    /// Statements no longer in the source (citations to them now name nothing).
    pub removed: Vec<Statement>,
    /// Ids of statements the reader added that took their text from the source
    /// (adding source to a paper that had none).
    pub merged: Vec<String>,
}

/// A paper of the workspace, with its statement map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PaperInfo {
    /// Its folder under `papers/`, and how anchors name it (`@<slug>:lemma-2.1`).
    pub slug: String,
    pub meta: PaperMeta,
    pub has_pdf: bool,
    pub has_source: bool,
    pub statements: Vec<StatementInfo>,
}
