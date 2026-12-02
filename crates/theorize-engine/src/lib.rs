//! The Theorize engine: the single source of truth for a workspace (technical design §6).

pub mod docs;
pub mod engine;
pub mod error;
pub use theorize_native as native;
pub mod records;
pub mod server;
pub mod workspace;

pub use engine::{Engine, Outgoing};
pub use error::{Error, Result};
