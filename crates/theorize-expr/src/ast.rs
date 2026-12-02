//! The expression AST.
//!
//! Spans: every [`Node`] pairs an [`Expr`] with the byte range of the source it
//! came from. Children are `Node`s too, so every sub-expression has a span.
//! Nodes built by the symbolic code (derivatives, simplification) carry the
//! span of the source node they derive from, or `0..0` when there is none.
//! Spans are metadata: `Node`'s `PartialEq` compares only the expression tree.

use std::ops::Range;

use serde::{Deserialize, Serialize};

/// An expression with its source span.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub expr: Expr,
    pub span: Range<usize>,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.expr == other.expr
    }
}

/// Unary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnaryOp {
    /// `-x`
    Neg,
}

/// Binary operators: arithmetic and comparisons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    /// `×` or `xx`: direct product of groups; multiplication on numbers.
    Cross,
    /// `==`
    Eq,
    /// `~=` (approximately equal)
    Approx,
    /// `!=`
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl BinaryOp {
    /// Whether this is a comparison (`== ~= != < <= > >=`).
    pub fn is_comparison(self) -> bool {
        use BinaryOp::*;
        matches!(self, Eq | Approx | Ne | Lt | Le | Gt | Ge)
    }

    /// Source symbol.
    pub fn symbol(self) -> &'static str {
        use BinaryOp::*;
        match self {
            Add => "+",
            Sub => "-",
            Mul => "*",
            Div => "/",
            Pow => "^",
            Cross => "×",
            Eq => "==",
            Approx => "~=",
            Ne => "!=",
            Lt => "<",
            Le => "<=",
            Gt => ">",
            Ge => ">=",
        }
    }
}

/// An expression.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Expr {
    /// Integer literal (`2`). Synthesized integers may be negative.
    Int(i64),
    /// Real literal (`2.5`, `1e-3`).
    Real(f64),
    /// String literal (`"label"`), used in arguments and check labels.
    Str(String),
    /// A name: variable, constant (`pi`, `e`, `i`, `oo`) or parameter.
    Ident(String),
    Unary {
        op: UnaryOp,
        arg: Box<Node>,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<Node>,
        rhs: Box<Node>,
    },
    /// `f(a, b, tol=1e-3)`. A call with `;` in its arguments (other than
    /// `mat`) has a single [`Expr::Matrix`] argument: `det(1, 2; 3, 4)`.
    Call {
        func: String,
        args: Vec<Node>,
        kwargs: Vec<(String, Node)>,
    },
    /// `(a, b, …)`; `()` is the empty tuple.
    Tuple(Vec<Node>),
    /// `mat(a, b; c, d)`, rows of entries.
    Matrix(Vec<Vec<Node>>),
    /// Permutation in cycle notation: `(1 2 3)(4 5)` is `[[1, 2, 3], [4, 5]]`.
    Cycles(Vec<Vec<i64>>),
    /// `|x|`
    Abs(Box<Node>),
    /// `ZZ[i]`
    Index {
        base: Box<Node>,
        args: Vec<Node>,
    },
    /// `x^2 + 1 over GF(5)`
    Over {
        expr: Box<Node>,
        ring: Box<Node>,
    },
}

impl Node {
    pub fn new(expr: Expr, span: Range<usize>) -> Self {
        Node { expr, span }
    }
    pub fn int(n: i64) -> Self {
        Node::new(Expr::Int(n), 0..0)
    }
    pub fn real(x: f64) -> Self {
        Node::new(Expr::Real(x), 0..0)
    }
    pub fn ident(name: &str) -> Self {
        Node::new(Expr::Ident(name.into()), 0..0)
    }
    pub fn negate(arg: Node) -> Self {
        let span = arg.span.clone();
        Node::new(
            Expr::Unary {
                op: UnaryOp::Neg,
                arg: Box::new(arg),
            },
            span,
        )
    }
    pub fn binary(op: BinaryOp, lhs: Node, rhs: Node) -> Self {
        let span = join(&lhs.span, &rhs.span);
        Node::new(
            Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            },
            span,
        )
    }
    pub fn call(func: &str, args: Vec<Node>) -> Self {
        let span = args
            .iter()
            .map(|a| a.span.clone())
            .reduce(|a, b| join(&a, &b))
            .unwrap_or(0..0);
        Node::new(
            Expr::Call {
                func: func.into(),
                args,
                kwargs: Vec::new(),
            },
            span,
        )
    }
    /// Replace the span (builder style).
    pub fn with_span(mut self, span: Range<usize>) -> Self {
        self.span = span;
        self
    }

    /// The name, if this is an identifier.
    pub fn as_ident(&self) -> Option<&str> {
        match &self.expr {
            Expr::Ident(s) => Some(s),
            _ => None,
        }
    }

    /// Visit this node and every descendant, parents first.
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Node)) {
        f(self);
        for c in self.children() {
            c.walk(f);
        }
    }

    /// Direct children in source order.
    pub fn children(&self) -> Vec<&Node> {
        match &self.expr {
            Expr::Int(_) | Expr::Real(_) | Expr::Str(_) | Expr::Ident(_) | Expr::Cycles(_) => {
                vec![]
            }
            Expr::Unary { arg, .. } | Expr::Abs(arg) => vec![arg],
            Expr::Binary { lhs, rhs, .. } => vec![lhs, rhs],
            Expr::Call { args, kwargs, .. } => {
                args.iter().chain(kwargs.iter().map(|(_, v)| v)).collect()
            }
            Expr::Tuple(xs) => xs.iter().collect(),
            Expr::Matrix(rows) => rows.iter().flatten().collect(),
            Expr::Index { base, args } => std::iter::once(&**base).chain(args.iter()).collect(),
            Expr::Over { expr, ring } => vec![expr, ring],
        }
    }

    /// Whether the identifier `name` occurs anywhere in this tree.
    pub fn mentions(&self, name: &str) -> bool {
        let mut found = false;
        self.walk(&mut |n| {
            if n.as_ident() == Some(name) {
                found = true;
            }
        });
        found
    }
}

/// Smallest range covering both.
pub(crate) fn join(a: &Range<usize>, b: &Range<usize>) -> Range<usize> {
    if a.is_empty() && a.start == 0 {
        return b.clone();
    }
    if b.is_empty() && b.start == 0 {
        return a.clone();
    }
    a.start.min(b.start)..a.end.max(b.end)
}
