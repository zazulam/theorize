//! `theorize-expr`: Theorize's expression language.
//!
//! One tokenizer ([`tokenize`]) feeds three front ends:
//! - [`parse_expr`]: single formulas, as typed in the explore modules' boxes
//!   (v1 rules: implicit multiplication, identifier splitting against known
//!   names, bare function application `sin 2x`);
//! - [`parse_cell`]: statements of native `th` cells (bindings, functions,
//!   discrete maps, checks), recovering line by line;
//! - [`shorthand_to_latex`]: the Typst-like maths shorthand used in prose.
//!
//! Parsed expressions are [`Node`]s: an [`Expr`] plus the byte span of its
//! source (see [`ast`] for the span convention). From a `Node` you can
//! - evaluate numerically: [`compile_real`], [`compile_real_vec`],
//!   [`compile_complex`] build closure trees with parameters resolved to slots;
//! - differentiate: [`diff`], [`gradient`], [`jacobian`], [`hessian`],
//!   [`simplify`];
//! - print: [`to_latex`], [`stmt_to_latex`], [`to_glsl`] (complex `vec2` code
//!   ported from v1, or real `float` code); [`to_wgsl`] is a stub.
//!
//! The crate is pure Rust with no I/O, and builds for `wasm32-unknown-unknown`.
//! Nothing here panics on user input: problems come back as [`ParseError`],
//! [`CompileError`], [`CodegenError`] or cell [`Diagnostic`]s.

pub mod ast;
pub mod builtins;
pub mod cell;
pub mod error;
pub mod eval;
pub mod functions;
pub mod glsl;
pub mod latex;
pub mod parser;
pub mod shorthand;
pub mod symbolic;
pub mod token;

pub use ast::{BinaryOp, Expr, Node, UnaryOp};
pub use cell::{
    Anchor, Over, Stmt, TypeHint, defined_name, defined_names, free_names, parse_anchor,
    parse_cell, prose_anchors,
};
pub use error::{CodegenError, CompileError, Diagnostic, ParseError, Severity};
pub use eval::{ComplexFn, RealFn, RealVecFn, compile_complex, compile_real, compile_real_vec};
pub use glsl::{GLSL_LIB, GLSL_REAL_LIB, GlslMode, GlslOptions, to_glsl, to_wgsl};
pub use latex::{stmt_to_latex, to_latex};
pub use parser::{ParseOptions, parse_expr};
pub use shorthand::shorthand_to_latex;
pub use symbolic::{diff, gradient, hessian, jacobian, simplify};
pub use token::{Token, TokenKind, TokenizeOptions, tokenize};

/// Names an expression reads that are not in `bound`, not built-in constants
/// and not built-in functions (v1 `params`, in order of first appearance).
pub fn params(node: &Node, bound: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    node.walk(&mut |n| {
        if let Expr::Ident(s) = &n.expr
            && !bound.contains(&s.as_str())
            && !builtins::is_builtin_constant(s)
            && !out.contains(s)
        {
            out.push(s.clone());
        }
    });
    out
}

#[cfg(test)]
mod tests;
