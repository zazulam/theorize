//! The maths parser: tokens to [`Node`]s.
//!
//! Grammar, loosest binding first:
//!
//! ```text
//! expr    := over (cmp over)?            cmp: == ~= != < <= > >=  (no chains)
//! over    := sum ("over" sum)?           x^2 + 1 over GF(5)
//! sum     := term (("+" | "-") term)*
//! term    := unary (("*" | "/" | "×" | "xx") unary | power)*   (juxtaposition)
//! unary   := "-" unary | "+" unary | power
//! power   := postfix ("^" unary)?        right-associative: 2^3^2 = 2^9
//! postfix := primary ("[" args "]")*     ZZ[i]
//! primary := number | string | name | call | "(" … ")" | "|" expr "|" | cycles
//! ```
//!
//! So `-x^2` is `-(x^2)`, `2x^2` is `2·(x^2)` and `x -y` is a subtraction (v1
//! rules). Juxtaposition starts at a number, a name, `(`, or `|` when not
//! inside `|…|`.
//!
//! Names: `name(…)` is a call when `name` is a known function, or, with
//! [`ParseOptions::call_unknown`] (cells), any name that is not a variable or
//! constant. Otherwise `x(…)` is a product. When `call_unknown` is off
//! (explore boxes), v1 functions may also be applied without brackets: the
//! argument is the following run of juxtaposed factors, stopping at the next
//! function name, so `sin 2x` is `sin(2x)`, `sin x^2` is `sin(x^2)` and
//! `sin x cos x` is `sin(x)·cos(x)`. Two-argument functions always need
//! brackets.
//!
//! Inside call brackets, `name = value` is a keyword argument, and `;`
//! separates matrix rows: `mat(1, 2; 3, 4)` is an [`Expr::Matrix`].
//!
//! A bracketed run of two or more integers separated only by whitespace is a
//! permutation cycle, and juxtaposed cycles form one permutation:
//! `(1 2 3)(4 5)` is `Cycles([[1, 2, 3], [4, 5]])`.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::ast::{BinaryOp, Expr, Node, UnaryOp};
use crate::builtins::{self, GREEK, KEYWORDS};
use crate::error::ParseError;
use crate::token::{Token, TokenKind, TokenizeOptions, tokenize};

/// What the parser knows about names (v1 `{vars, consts, funcs}`).
#[derive(Debug, Clone, Default)]
pub struct ParseOptions {
    /// Variables (never called, never split further).
    pub vars: Vec<String>,
    /// Constants such as `pi`, `e`, `i`.
    pub consts: Vec<String>,
    /// Function names that may be called.
    pub funcs: Vec<String>,
    /// Split unknown identifiers against the known names (`xy` → `x y`).
    pub split_idents: bool,
    /// Treat `name(…)` as a call for any name that is not a variable or
    /// constant (cells), and require brackets for function application.
    pub call_unknown: bool,
}

impl ParseOptions {
    /// Real formulas in the given variables (v1 real mode: consts `pi e`,
    /// functions [`builtins::RFUN`], identifier splitting on).
    pub fn real(vars: &[&str]) -> Self {
        ParseOptions {
            vars: vars.iter().map(|s| s.to_string()).collect(),
            consts: vec!["pi".into(), "e".into()],
            funcs: builtins::RFUN.iter().map(|s| s.to_string()).collect(),
            split_idents: true,
            call_unknown: false,
        }
    }

    /// Complex formulas in one variable (v1 complex mode: consts `i pi e`,
    /// functions [`builtins::CFUN`], identifier splitting on).
    pub fn complex(var: &str) -> Self {
        ParseOptions {
            vars: vec![var.into()],
            consts: vec!["i".into(), "pi".into(), "e".into()],
            funcs: builtins::CFUN.iter().map(|s| s.to_string()).collect(),
            split_idents: true,
            call_unknown: false,
        }
    }

    /// Expressions inside `th` cells: identifiers are whole, any name can be
    /// called, `vars` are the enclosing function's parameters.
    pub fn cell(vars: &[&str]) -> Self {
        let mut funcs: Vec<String> = builtins::RFUN.iter().map(|s| s.to_string()).collect();
        for f in builtins::CFUN.iter().chain(builtins::CELL_FUNCS) {
            if !funcs.iter().any(|g| g == f) {
                funcs.push(f.to_string());
            }
        }
        ParseOptions {
            vars: vars.iter().map(|s| s.to_string()).collect(),
            consts: builtins::CONSTANTS.iter().map(|s| s.to_string()).collect(),
            funcs,
            split_idents: false,
            call_unknown: true,
        }
    }

    /// Names that identifier splitting keeps whole.
    pub fn known_names(&self) -> BTreeSet<String> {
        let mut k: BTreeSet<String> = self
            .vars
            .iter()
            .chain(&self.consts)
            .chain(&self.funcs)
            .cloned()
            .collect();
        k.extend(GREEK.iter().map(|g| g.0.to_string()));
        k
    }
}

/// Parse a single formula.
pub fn parse_expr(src: &str, opts: &ParseOptions) -> Result<Node, ParseError> {
    if src.trim().is_empty() {
        return Err(ParseError::new("Type a formula", 0..0));
    }
    let known = opts.known_names();
    let toks = tokenize(
        src,
        &TokenizeOptions {
            known: opts.split_idents.then_some(&known),
            prefixes: None,
            shorthand: false,
        },
    )?;
    let mut p = Parser::new(&toks, 0, opts);
    let node = p.expr()?;
    p.expect_end()?;
    Ok(node)
}

/// Parser state over a token slice that ends with [`TokenKind::End`].
pub(crate) struct Parser<'t> {
    toks: &'t [Token],
    pub(crate) pos: usize,
    vars: BTreeSet<String>,
    consts: BTreeSet<String>,
    funcs: BTreeSet<String>,
    call_unknown: bool,
    abs_depth: usize,
    prev_end: usize,
}

type PResult<T> = Result<T, ParseError>;

fn cmp_op(k: &TokenKind) -> Option<BinaryOp> {
    Some(match k {
        TokenKind::EqEq => BinaryOp::Eq,
        TokenKind::Approx => BinaryOp::Approx,
        TokenKind::Ne => BinaryOp::Ne,
        TokenKind::Lt => BinaryOp::Lt,
        TokenKind::Le => BinaryOp::Le,
        TokenKind::Gt => BinaryOp::Gt,
        TokenKind::Ge => BinaryOp::Ge,
        _ => return None,
    })
}

impl<'t> Parser<'t> {
    pub(crate) fn new(toks: &'t [Token], pos: usize, opts: &ParseOptions) -> Self {
        Parser {
            toks,
            pos,
            vars: opts.vars.iter().cloned().collect(),
            consts: opts.consts.iter().cloned().collect(),
            funcs: opts.funcs.iter().cloned().collect(),
            call_unknown: opts.call_unknown,
            abs_depth: 0,
            prev_end: toks.get(pos).map_or(0, |t| t.span.start),
        }
    }

    pub(crate) fn peek(&self) -> &'t Token {
        let i = self.pos.min(self.toks.len() - 1);
        &self.toks[i]
    }

    fn peek_at(&self, k: usize) -> &'t Token {
        let i = (self.pos + k).min(self.toks.len() - 1);
        &self.toks[i]
    }

    pub(crate) fn next(&mut self) -> &'t Token {
        let t = self.peek();
        if t.kind != TokenKind::End {
            self.pos += 1;
        }
        self.prev_end = t.span.end;
        t
    }

    pub(crate) fn at(&self, k: &TokenKind) -> bool {
        &self.peek().kind == k
    }

    pub(crate) fn unexpected(&self) -> ParseError {
        let t = self.peek();
        if t.kind == TokenKind::End {
            ParseError::new("The formula ends too soon", t.span.clone())
        } else {
            ParseError::new(
                format!("Unexpected “{}”", t.kind.describe()),
                t.span.clone(),
            )
        }
    }

    pub(crate) fn expect(&mut self, k: TokenKind) -> PResult<&'t Token> {
        if self.at(&k) {
            return Ok(self.next());
        }
        let t = self.peek();
        let sym = k.describe();
        Err(if t.kind == TokenKind::End {
            ParseError::new(format!("Missing “{sym}”"), t.span.clone())
        } else {
            ParseError::new(
                format!("Expected “{sym}” before “{}”", t.kind.describe()),
                t.span.clone(),
            )
        })
    }

    pub(crate) fn expect_end(&mut self) -> PResult<()> {
        if self.at(&TokenKind::End) {
            Ok(())
        } else {
            Err(self.unexpected())
        }
    }

    fn span_from(&self, start: usize) -> Range<usize> {
        start..self.prev_end.max(start)
    }

    fn is_keyword(&self, t: &Token, kw: &str) -> bool {
        matches!(&t.kind, TokenKind::Ident(s) if s == kw)
    }

    fn starts_operand(&self, t: &Token) -> bool {
        match &t.kind {
            TokenKind::Int(_) | TokenKind::Real(_) | TokenKind::LParen => true,
            TokenKind::Ident(s) => !KEYWORDS.contains(&s.as_str()),
            TokenKind::Pipe => self.abs_depth == 0,
            _ => false,
        }
    }

    /// `expr := over (cmp over)?`
    pub(crate) fn expr(&mut self) -> PResult<Node> {
        let lhs = self.over()?;
        if let Some(op) = cmp_op(&self.peek().kind) {
            self.next();
            let rhs = self.over()?;
            if cmp_op(&self.peek().kind).is_some() {
                return Err(ParseError::new(
                    "Chained comparisons aren’t supported; write two checks",
                    self.peek().span.clone(),
                ));
            }
            return Ok(Node::binary(op, lhs, rhs));
        }
        Ok(lhs)
    }

    fn over(&mut self) -> PResult<Node> {
        let start = self.peek().span.start;
        let e = self.sum()?;
        if self.is_keyword(self.peek(), "over") {
            self.next();
            let ring = self.sum()?;
            return Ok(Node::new(
                Expr::Over {
                    expr: Box::new(e),
                    ring: Box::new(ring),
                },
                self.span_from(start),
            ));
        }
        Ok(e)
    }

    fn sum(&mut self) -> PResult<Node> {
        let mut a = self.term()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => return Ok(a),
            };
            self.next();
            let b = self.term()?;
            a = Node::binary(op, a, b);
        }
    }

    fn term(&mut self) -> PResult<Node> {
        let mut a = self.unary()?;
        loop {
            let t = self.peek();
            let op = match &t.kind {
                TokenKind::Star => Some(BinaryOp::Mul),
                TokenKind::Slash => Some(BinaryOp::Div),
                TokenKind::Times => Some(BinaryOp::Cross),
                TokenKind::Ident(s) if s == "xx" => Some(BinaryOp::Cross),
                _ => None,
            };
            if let Some(op) = op {
                self.next();
                let b = self.unary()?;
                a = Node::binary(op, a, b);
            } else if self.starts_operand(t) {
                let b = self.power()?;
                a = Node::binary(BinaryOp::Mul, a, b);
            } else {
                return Ok(a);
            }
        }
    }

    fn unary(&mut self) -> PResult<Node> {
        let start = self.peek().span.start;
        match self.peek().kind {
            TokenKind::Minus => {
                self.next();
                let a = self.unary()?;
                Ok(Node::new(
                    Expr::Unary {
                        op: UnaryOp::Neg,
                        arg: Box::new(a),
                    },
                    self.span_from(start),
                ))
            }
            TokenKind::Plus => {
                self.next();
                let a = self.unary()?;
                Ok(a.with_span(self.span_from(start)))
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> PResult<Node> {
        let start = self.peek().span.start;
        let base = self.postfix()?;
        if self.at(&TokenKind::Caret) {
            self.next();
            let e = self.unary()?;
            let span = self.span_from(start);
            return Ok(Node::new(
                Expr::Binary {
                    op: BinaryOp::Pow,
                    lhs: Box::new(base),
                    rhs: Box::new(e),
                },
                span,
            ));
        }
        Ok(base)
    }

    fn postfix(&mut self) -> PResult<Node> {
        let start = self.peek().span.start;
        let mut a = self.primary()?;
        while self.at(&TokenKind::LBracket) {
            self.next();
            let saved = std::mem::replace(&mut self.abs_depth, 0);
            let mut args = vec![self.expr()?];
            while self.at(&TokenKind::Comma) {
                self.next();
                args.push(self.expr()?);
            }
            self.abs_depth = saved;
            self.expect(TokenKind::RBracket)?;
            a = Node::new(
                Expr::Index {
                    base: Box::new(a),
                    args,
                },
                self.span_from(start),
            );
        }
        Ok(a)
    }

    /// A `( int int … )` group starting at token index `at`.
    fn cycle_at(&self, at: usize) -> Option<(Vec<i64>, usize)> {
        if self.toks.get(at)?.kind != TokenKind::LParen {
            return None;
        }
        let mut xs = Vec::new();
        let mut j = at + 1;
        while let Some(TokenKind::Int(n)) = self.toks.get(j).map(|t| &t.kind) {
            xs.push(*n);
            j += 1;
        }
        (xs.len() >= 2 && self.toks.get(j)?.kind == TokenKind::RParen).then_some((xs, j + 1))
    }

    fn primary(&mut self) -> PResult<Node> {
        let t = self.peek();
        let start = t.span.start;
        match &t.kind {
            TokenKind::Int(n) => {
                self.next();
                Ok(Node::new(Expr::Int(*n), t.span.clone()))
            }
            TokenKind::Real(x) => {
                self.next();
                Ok(Node::new(Expr::Real(*x), t.span.clone()))
            }
            TokenKind::Str(s) => {
                self.next();
                Ok(Node::new(Expr::Str(s.clone()), t.span.clone()))
            }
            TokenKind::LParen => {
                if let Some((first, mut end)) = self.cycle_at(self.pos) {
                    let mut cycles = vec![first];
                    while let Some((c, e)) = self.cycle_at(end) {
                        cycles.push(c);
                        end = e;
                    }
                    self.pos = end;
                    self.prev_end = self.toks[end - 1].span.end;
                    return Ok(Node::new(Expr::Cycles(cycles), self.span_from(start)));
                }
                self.next();
                let saved = std::mem::replace(&mut self.abs_depth, 0);
                let node = if self.at(&TokenKind::RParen) {
                    None
                } else {
                    let e = self.expr()?;
                    if self.at(&TokenKind::Comma) {
                        let mut items = vec![e];
                        while self.at(&TokenKind::Comma) {
                            self.next();
                            if self.at(&TokenKind::RParen) {
                                break;
                            }
                            items.push(self.expr()?);
                        }
                        Some(Expr::Tuple(items))
                    } else {
                        Some(e.expr)
                    }
                };
                self.abs_depth = saved;
                self.expect(TokenKind::RParen)?;
                Ok(Node::new(
                    node.unwrap_or(Expr::Tuple(vec![])),
                    self.span_from(start),
                ))
            }
            TokenKind::Pipe => {
                self.next();
                self.abs_depth += 1;
                let e = self.expr()?;
                self.expect(TokenKind::Pipe)?;
                self.abs_depth -= 1;
                Ok(Node::new(Expr::Abs(Box::new(e)), self.span_from(start)))
            }
            TokenKind::Ident(name) => {
                if KEYWORDS.contains(&name.as_str()) {
                    return Err(self.unexpected());
                }
                self.next();
                let callable = self.funcs.contains(name)
                    || (self.call_unknown
                        && !self.vars.contains(name)
                        && !self.consts.contains(name));
                if callable && self.at(&TokenKind::LParen) {
                    return self.call(name, start);
                }
                if !self.call_unknown && self.funcs.contains(name) {
                    if builtins::arity(name).unwrap_or(1) > 1 {
                        return Err(ParseError::new(
                            format!("{name} needs brackets: {name}(a, b)"),
                            t.span.clone(),
                        ));
                    }
                    let next = self.peek();
                    if !self.starts_operand(next)
                        && !matches!(next.kind, TokenKind::Minus | TokenKind::Plus)
                    {
                        return Err(ParseError::new(
                            format!("{name} needs an argument"),
                            t.span.clone(),
                        ));
                    }
                    let arg = self.bare_arg()?;
                    return Ok(Node::new(
                        Expr::Call {
                            func: name.clone(),
                            args: vec![arg],
                            kwargs: vec![],
                        },
                        self.span_from(start),
                    ));
                }
                Ok(Node::new(Expr::Ident(name.clone()), t.span.clone()))
            }
            _ => Err(self.unexpected()),
        }
    }

    fn is_func_token(&self, t: &Token) -> bool {
        matches!(&t.kind, TokenKind::Ident(s) if self.funcs.contains(s))
    }

    /// Argument of a function applied without brackets.
    fn bare_arg(&mut self) -> PResult<Node> {
        let start = self.peek().span.start;
        match self.peek().kind {
            TokenKind::Minus => {
                self.next();
                let a = self.bare_arg()?;
                return Ok(Node::new(
                    Expr::Unary {
                        op: UnaryOp::Neg,
                        arg: Box::new(a),
                    },
                    self.span_from(start),
                ));
            }
            TokenKind::Plus => {
                self.next();
                return self.bare_arg();
            }
            _ => {}
        }
        let mut a = self.power()?;
        while self.starts_operand(self.peek()) && !self.is_func_token(self.peek()) {
            let b = self.power()?;
            a = Node::binary(BinaryOp::Mul, a, b);
        }
        Ok(a)
    }

    fn call(&mut self, func: &str, start: usize) -> PResult<Node> {
        self.expect(TokenKind::LParen)?;
        let saved = std::mem::replace(&mut self.abs_depth, 0);
        let mut rows: Vec<Vec<Node>> = vec![vec![]];
        let mut kwargs = Vec::new();
        let mut semi = false;
        if !self.at(&TokenKind::RParen) {
            loop {
                if let (TokenKind::Ident(k), TokenKind::Eq) =
                    (&self.peek().kind, &self.peek_at(1).kind)
                {
                    self.next();
                    self.next();
                    kwargs.push((k.clone(), self.expr()?));
                } else {
                    if !kwargs.is_empty() {
                        return Err(ParseError::new(
                            "Positional arguments must come before keyword arguments",
                            self.peek().span.clone(),
                        ));
                    }
                    let e = self.expr()?;
                    if let Some(row) = rows.last_mut() {
                        row.push(e);
                    }
                }
                match self.peek().kind {
                    TokenKind::Comma => {
                        self.next();
                    }
                    TokenKind::Semi => {
                        self.next();
                        semi = true;
                        rows.push(vec![]);
                    }
                    TokenKind::RParen => break,
                    TokenKind::End => {
                        return Err(ParseError::new("Missing “)”", self.peek().span.clone()));
                    }
                    _ => {
                        return Err(ParseError::new(
                            format!(
                                "Expected “,” or “)” before “{}”",
                                self.peek().kind.describe()
                            ),
                            self.peek().span.clone(),
                        ));
                    }
                }
            }
        }
        self.abs_depth = saved;
        self.expect(TokenKind::RParen)?;
        let span = self.span_from(start);
        if semi || func == "mat" {
            if let Some(w) = rows.first().map(Vec::len)
                && rows.iter().any(|r| r.len() != w)
            {
                return Err(ParseError::new(
                    "Every matrix row needs the same number of entries",
                    span,
                ));
            }
            let m = Node::new(Expr::Matrix(rows), span.clone());
            if func == "mat" {
                return Ok(m);
            }
            return Ok(Node::new(
                Expr::Call {
                    func: func.into(),
                    args: vec![m],
                    kwargs,
                },
                span,
            ));
        }
        let args = rows.pop().unwrap_or_default();
        if let Some(want) = builtins::arity(func)
            && self.funcs.contains(func)
            && args.len() != want
            && kwargs.is_empty()
        {
            let what = if want == 1 {
                "one argument".to_string()
            } else {
                format!("{want} arguments")
            };
            return Err(ParseError::new(format!("{func} takes {what}"), span));
        }
        Ok(Node::new(
            Expr::Call {
                func: func.into(),
                args,
                kwargs,
            },
            span,
        ))
    }
}
