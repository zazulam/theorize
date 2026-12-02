//! Engine errors.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("workspace: {0}")]
    Workspace(String),
    #[error("another engine already holds this workspace (pid {0})")]
    Locked(String),
    #[error("records: {0}")]
    Records(#[from] rusqlite::Error),
    #[error("no document {0}")]
    NoDocument(String),
    #[error("no cell {0}")]
    NoCell(String),
    #[error("no param {0}")]
    NoParam(String),
    #[error("no object {0}")]
    NoObject(String),
    #[error("the document changed since this edit was made (expected {expected}, found {found})")]
    StaleEdit { expected: String, found: String },
    #[error("bad edit: {0}")]
    BadEdit(String),
    #[error("query: {0}")]
    Query(String),
    #[error("{0}")]
    Protocol(String),
    #[error("not allowed: {0}")]
    Denied(String),
    #[error("proposal: {0}")]
    Proposal(String),
    #[error("python: {0}")]
    Host(String),
}

impl Error {
    /// Short machine-readable code for the client protocol's `error` message.
    pub fn code(&self) -> &'static str {
        match self {
            Error::Io(_) => "io",
            Error::Workspace(_) => "workspace",
            Error::Locked(_) => "locked",
            Error::Records(_) => "records",
            Error::NoDocument(_) => "no-document",
            Error::NoCell(_) => "no-cell",
            Error::NoParam(_) => "no-param",
            Error::NoObject(_) => "no-object",
            Error::StaleEdit { .. } => "stale-edit",
            Error::BadEdit(_) => "bad-edit",
            Error::Query(_) => "query",
            Error::Protocol(_) => "protocol",
            Error::Denied(_) => "denied",
            Error::Proposal(_) => "proposal",
            Error::Host(_) => "host",
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
