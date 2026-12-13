//! Add-ons (product design §14.6.1): optional parts of Theorize that ship separately and
//! live in their own folder in the app data (`addons/<id>/`), never in a workspace.
//! Lean is the first. Lean companions (§14.6, L0) are workspace configuration and are
//! described here too.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Whether an add-on is on this computer. More states come with later parts (checking).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum AddonState {
    NotAdded,
    Added,
}

/// A part of an add-on that is added (and removed) on its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AddonPart {
    pub id: String,
    pub name: String,
    /// What it gives.
    pub gives: String,
    /// What adding it downloads.
    pub downloads: String,
    /// Whether this version of Theorize can add it yet.
    pub available: bool,
    pub installed: bool,
}

/// An add-on, as Settings › Add-ons shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AddonInfo {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub state: AddonState,
    pub parts: Vec<AddonPart>,
    /// Space its folder uses, in bytes.
    pub bytes: u64,
    /// Its folder (`…/addons/<id>`), whether or not it exists.
    pub folder: String,
    /// When it was added (`YYYY-MM-DD`).
    pub added: Option<String>,
}

/// A declaration read from a Lean companion's sources (as text: nothing is run).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct LeanDecl {
    /// Its full name, with the namespaces it is in: `Boxes.small_fits`.
    pub name: String,
    /// `theorem`, `lemma`, `def`, `abbrev`, `structure`, `class`, `inductive`, `instance`.
    pub kind: String,
    /// Its file, relative to the companion.
    pub file: String,
    /// The line its header is on (1-based).
    pub line: u32,
    /// The first line of its docstring or attributes, and its last line.
    pub start: u32,
    pub end: u32,
    /// The statements it names with a `-- paper: lemma-2.1` comment, or a `paper:` line
    /// in its docstring (as written).
    #[serde(default)]
    pub paper: Vec<String>,
}

/// A paper's Lean companion: the repository or folder its formalization is in, from
/// `[[lean.companions]]` in `theorize.toml` and `lean.lock`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct LeanCompanionInfo {
    /// `github:owner/repo[/dir][@ref]`, or a folder.
    pub source: String,
    /// The commit it is pinned to (GitHub only).
    pub commit: Option<String>,
    pub fetched: Option<String>,
    /// False after a clone, until it is downloaded.
    pub downloaded: bool,
    /// The repository at that commit, on GitHub.
    pub url: Option<String>,
    /// How many `.lean` files were read, and how many declarations they hold.
    pub files: u32,
    pub declarations: u32,
    /// Files left unread (over the size or count limits).
    pub skipped: u32,
}

/// A declaration's source, to read beside the paper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct LeanSource {
    pub decl: LeanDecl,
    /// The whole file.
    pub text: String,
    /// The declaration on GitHub at the pinned commit.
    pub url: Option<String>,
}
