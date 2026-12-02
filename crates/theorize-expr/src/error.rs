//! Error and diagnostic types. Every error carries a byte span into the source
//! it came from (an empty span marks a position).

use std::ops::Range;

use serde::{Deserialize, Serialize};

/// A tokenizer or parser error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[error("{message} (at byte {})", span.start)]
pub struct ParseError {
    pub message: String,
    pub span: Range<usize>,
}

impl ParseError {
    pub fn new(message: impl Into<String>, span: Range<usize>) -> Self {
        ParseError {
            message: message.into(),
            span,
        }
    }

    /// Byte position of the error.
    pub fn pos(&self) -> usize {
        self.span.start
    }
}

/// An error compiling an expression to an evaluator.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[error("{message}")]
pub struct CompileError {
    pub message: String,
    pub span: Range<usize>,
}

impl CompileError {
    pub fn new(message: impl Into<String>, span: Range<usize>) -> Self {
        CompileError {
            message: message.into(),
            span,
        }
    }
}

/// An error generating shader code.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
pub enum CodegenError {
    #[error("{message}")]
    Unsupported { message: String, span: Range<usize> },
    #[error("{0} code generation is not implemented yet")]
    NotImplemented(String),
}

/// Severity of a [`Diagnostic`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

/// A problem found while parsing a `th` cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub span: Range<usize>,
}

impl From<ParseError> for Diagnostic {
    fn from(e: ParseError) -> Self {
        Diagnostic {
            severity: Severity::Error,
            message: e.message,
            span: e.span,
        }
    }
}
