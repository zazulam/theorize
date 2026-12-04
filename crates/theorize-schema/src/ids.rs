//! Prefixed, ULID-based identifiers (data model §2).
//!
//! IDs are random and sortable by creation time; never derived from names, so renames
//! never break links. Each kind has its own newtype so they can't be mixed up.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// Error returned when a string does not carry the expected ID prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadId {
    pub expected: &'static str,
    pub got: String,
}

impl fmt::Display for BadId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "expected an ID starting with `{}`, got `{}`",
            self.expected, self.got
        )
    }
}
impl std::error::Error for BadId {}

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident, $prefix:literal) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema, TS)]
        #[serde(try_from = "String", into = "String")]
        #[ts(type = "string")]
        pub struct $name(String);

        impl $name {
            pub const PREFIX: &'static str = $prefix;

            /// A fresh random ID.
            #[cfg(feature = "ids")]
            pub fn new() -> Self {
                Self(format!("{}{}", $prefix, ulid::Ulid::generate()))
            }

            /// Parse an existing ID, checking its prefix.
            pub fn parse(s: impl Into<String>) -> Result<Self, BadId> {
                let s = s.into();
                if s.len() > $prefix.len() && s.starts_with($prefix) {
                    Ok(Self(s))
                } else {
                    Err(BadId { expected: $prefix, got: s })
                }
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        #[cfg(feature = "ids")]
        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl TryFrom<String> for $name {
            type Error = BadId;
            fn try_from(s: String) -> Result<Self, BadId> {
                Self::parse(s)
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> String {
                id.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

id_type!(
    /// Workspace (`ws_`), stored in `theorize.toml`.
    WorkspaceId,
    "ws_"
);
id_type!(
    /// Document (`doc_`), stored in front matter.
    DocId,
    "doc_"
);
id_type!(
    /// Cell (`c_`), written into the document text.
    CellId,
    "c_"
);
id_type!(
    /// View block (`v_`), written into the document text.
    ViewId,
    "v_"
);
id_type!(
    /// Figure block (`f_`).
    FigureId,
    "f_"
);
id_type!(
    /// Ink block (`ink_`): handwriting, stored as strokes in `ink/<id>.json`.
    InkId,
    "ink_"
);
id_type!(
    /// Host process (`h_`), new per process.
    HostId,
    "h_"
);
id_type!(
    /// Agent session (`ag_`).
    AgentSessionId,
    "ag_"
);
id_type!(
    /// Proposal (`pr_`).
    ProposalId,
    "pr_"
);
id_type!(
    /// Param (`p_`), stable per (defining cell, name).
    ParamId,
    "p_"
);
id_type!(
    /// Object (`o_`), stable per (document, defining cell, name).
    ObjectId,
    "o_"
);
id_type!(
    /// Query (`q_`), chosen by the client.
    QueryId,
    "q_"
);
id_type!(
    /// Analysis (`a_`).
    AnalysisId,
    "a_"
);
id_type!(
    /// Run (`run_`).
    RunId,
    "run_"
);
id_type!(
    /// Check / claim (`chk_`).
    CheckId,
    "chk_"
);
id_type!(
    /// Snapshot (`snap_`).
    SnapshotId,
    "snap_"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_are_checked() {
        let c = CellId::new();
        assert!(c.as_str().starts_with("c_"));
        assert_eq!(c.as_str().len(), 2 + 26);
        assert!(CellId::parse("v_01JDZ9B7").is_err());
        assert!(CellId::parse("c_").is_err());
        assert!(CellId::parse("c_01JDZ9A2").is_ok());
    }

    #[test]
    fn serde_round_trip_validates() {
        let id = ObjectId::new();
        let s = serde_json::to_string(&id).unwrap();
        assert_eq!(serde_json::from_str::<ObjectId>(&s).unwrap(), id);
        assert!(serde_json::from_str::<ObjectId>("\"p_x\"").is_err());
    }
}
