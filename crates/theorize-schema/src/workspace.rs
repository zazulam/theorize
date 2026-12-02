//! Workspace settings: the `theorize.toml` file (data model §3.1).

use crate::WorkspaceId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Contents of `theorize.toml`. Unknown keys are kept out of this struct on purpose:
/// the engine edits the file textually, so comments and extra keys survive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct WorkspaceFile {
    pub workspace: WorkspaceMeta,
    #[serde(default)]
    pub numeric: NumericSettings,
    #[serde(default)]
    pub exact: ExactSettings,
    #[serde(default)]
    pub execution: ExecutionSettings,
    #[serde(default)]
    pub records: RecordSettings,
    /// Default permissions for agent sessions (`[agents]`).
    #[serde(default)]
    pub agents: crate::agents::Permissions,
    /// The Python environment for hosts (`[python]`).
    #[serde(default)]
    pub python: PythonSettings,
    /// Extra agents for the app's panel (`[[acp]] name = "…", command = "…"`).
    #[serde(default)]
    pub acp: Vec<crate::agents::AcpAgent>,
}

/// Which Python runs the workspace's Python cells.
///
/// By default the engine manages an environment with `uv` (shared between workspaces
/// with the same packs). `executable` uses an existing interpreter instead, e.g. a conda
/// env that already has torch; it needs `numpy` installed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PythonSettings {
    #[serde(default)]
    pub executable: Option<String>,
    /// Python version for the managed environment.
    #[serde(default = "default_python")]
    pub version: String,
    /// Packs for the managed environment: `core` (numpy, sympy, python-flint), `torch`,
    /// `jax`, `sage` (passagemath), or extra PyPI requirements such as `"scipy>=1.13"`.
    #[serde(default = "default_packs")]
    pub packs: Vec<String>,
}

impl Default for PythonSettings {
    fn default() -> Self {
        Self {
            executable: None,
            version: default_python(),
            packs: default_packs(),
        }
    }
}

fn default_python() -> String {
    "3.12".into()
}

fn default_packs() -> Vec<String> {
    vec!["core".into()]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct WorkspaceMeta {
    pub id: WorkspaceId,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum NumericBackend {
    #[default]
    Torch,
    Numpy,
    Jax,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum DType {
    #[default]
    Float64,
    Float32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum Device {
    #[default]
    Auto,
    Cpu,
    Cuda,
    Mps,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema, TS)]
pub struct NumericSettings {
    #[serde(default)]
    pub backend: NumericBackend,
    #[serde(default)]
    pub dtype: DType,
    #[serde(default)]
    pub device: Device,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum ExactBackend {
    #[default]
    Light,
    Sage,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema, TS)]
pub struct ExactSettings {
    #[serde(default)]
    pub backend: ExactBackend,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum ExecutionMode {
    #[default]
    Reactive,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ExecutionSettings {
    #[serde(default)]
    pub mode: ExecutionMode,
    #[serde(default = "yes")]
    pub autorun_on_open: bool,
}

impl Default for ExecutionSettings {
    fn default() -> Self {
        Self {
            mode: ExecutionMode::Reactive,
            autorun_on_open: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct RecordSettings {
    /// How many runs to keep per document; `None` keeps all.
    #[serde(default)]
    pub keep_runs: Option<u32>,
    #[serde(default = "yes")]
    pub snapshot_on_run: bool,
}

impl Default for RecordSettings {
    fn default() -> Self {
        Self {
            keep_runs: None,
            snapshot_on_run: true,
        }
    }
}

fn yes() -> bool {
    true
}
