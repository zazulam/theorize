//! Every type that crosses a boundary in Theorize: engine ↔ app, engine ↔ host,
//! engine ↔ agents (MCP), and the files and records on disk.
//!
//! This crate is the single source of truth (data model §11). JSON Schema comes from
//! `schemars`, TypeScript from `ts-rs` (`cargo test -p theorize-schema export_bindings`
//! writes them; see `tools/codegen`).

pub mod addons;
pub mod agents;
pub mod document;
pub mod ids;
pub mod papers;
pub mod protocol;
pub mod records;
pub mod session;
pub mod workspace;

pub use ids::*;

/// Version of the client and host protocols (handshake `protocol` field).
pub const PROTOCOL_VERSION: u32 = 1;
/// Version of the document format (`theorize:` in front matter).
pub const DOCUMENT_FORMAT: u32 = 1;
