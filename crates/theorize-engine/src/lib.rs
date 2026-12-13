//! The Theorize engine: the single source of truth for a workspace (technical design §6).

pub mod addons;
pub mod blobs;
pub mod docs;
pub mod engine;
pub mod error;
pub mod export;
pub mod history;
pub mod hosts;
pub mod latex_map;
pub mod lean_decls;
pub mod local;
pub mod papers;
pub mod pyenv;
pub use theorize_native as native;
pub mod records;
pub mod server;
pub mod workspace;

pub use engine::{Engine, Extension, Need, Outgoing};
pub use error::{Error, Result};
