//! The app's agent panel (technical design §8): agents run as ACP subprocesses with
//! Theorize's MCP tools attached, on the app's own engine.

pub mod acp;
pub mod diff;
pub mod hub;
pub mod mcp_http;
pub mod proxy;
pub mod registry;

pub use hub::AgentHub;
