//! Statements of native `th` cells (spec 04).
//!
//! One statement per logical line; `\` at a line end continues it; `#` starts
//! a comment. Each line is parsed on its own, so a bad line yields a
//! [`Diagnostic`] and the other lines still parse.
//!
//! ```text
//! name = expr                          Bind
//! f(x, y) = expr      f(z: CC) = expr  Func (discrete: false)
//! f(n) := expr                         Func (discrete: true)
//! check expr [, key=value]* ["label"]  Check, e.g. `check a ~= b, tol=1e-6 "close"`
//! check expr … @lemma-2.1 @def-1       Check citing statements of a paper (anchors)
//! from lib/dynamics import F, hopf as H Import (path from the workspace root, no `.md`)
//! ```
//!
//! Inside cells identifiers are never split (`mu` is one name), any name may
//! be called (`F(1, 2)`, `D(4)`), and function application needs brackets.
//! In a function body the parameters are variables, so `x(y + 1)` multiplies.

use std::collections::BTreeSet;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::ast::{Expr, Node};
use crate::builtins;
use crate::error::{Diagnostic, ParseError, Severity};
use crate::parser::{ParseOptions, Parser};
use crate::token::{Token, TokenKind, TokenizeOptions, tokenize};

/// Declared type of a function parameter: `f(z: CC)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeHint {
    /// `RR`
    Real,
    /// `CC`
    Complex,
    /// `ZZ`
    Int,
    /// Any other type name, kept verbatim.
    Named(String),
}

impl TypeHint {
    fn from_name(s: &str) -> Self {
        match s {
            "RR" => TypeHint::Real,
            "CC" => TypeHint::Complex,
            "ZZ" => TypeHint::Int,
            s => TypeHint::Named(s.into()),
        }
    }
}

/// A `th` cell statement. `span` is the byte range of the whole logical line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Stmt {
    /// `name = value`
    Bind {
        name: String,
        value: Node,
        span: Range<usize>,
    },
    /// `f(x, y) = body`, or `f(n) := body` when `discrete`.
    Func {
        name: String,
        params: Vec<(String, Option<TypeHint>)>,
        body: Node,
        discrete: bool,
        span: Range<usize>,
    },
    /// `check expr`, with keyword options such as `tol=1e-6`, an optional family
    /// (`for G in groups(8) if abelian(G)`) and an optional trailing string label.
    /// `assume expr` is the same with `assume` set: when it is false, the claims
    /// after it describe something that isn't an example.
    Check {
        expr: Node,
        label: Option<String>,
        kwargs: Vec<(String, Node)>,
        over: Option<Box<Over>>,
        assume: bool,
        /// The paper statements it cites: trailing `@lemma-2.1` (or `@paper:lemma-2.1`).
        anchors: Vec<Anchor>,
        span: Range<usize>,
    },
    /// `from lib/dynamics import F, hopf as H`: definitions from another
    /// scratchpad. `path` is from the workspace root, without `.md`; `names`
    /// pairs each imported name with the name it gets here.
    Import {
        path: String,
        names: Vec<(String, String)>,
        span: Range<usize>,
    },
}

/// The family a claim runs over: `for var in list if filter`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Over {
    pub var: String,
    pub list: Node,
    pub filter: Option<Node>,
}

/// A citation of a statement in a paper: `@lemma-2.1`, or `@paper-slug:lemma-2.1` when
/// several papers have that statement. `span` is the byte range of the whole `@…`
/// (in prose, of the whole `{@…}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub paper: Option<String>,
    pub id: String,
    pub span: Range<usize>,
}

impl Anchor {
    /// As written, without the `@`: `lemma-2.1` or `paper:lemma-2.1`.
    pub fn key(&self) -> String {
        match &self.paper {
            Some(p) => format!("{p}:{}", self.id),
            None => self.id.clone(),
        }
    }
}

/// Parse an anchor without its `@`: `lemma-2.1` → (None, "lemma-2.1"),
/// `notes:eq-4` → (Some("notes"), "eq-4"). An id starts with a letter and holds
/// letters, digits, `-`, `_` and `.` (not last); a paper slug holds letters,
/// digits, `-` and `_`.
pub fn parse_anchor(s: &str) -> Option<(Option<String>, String)> {
    let (paper, id) = match s.split_once(':') {
        Some((p, i)) => (Some(p), i),
        None => (None, s),
    };
    let id_ok = id.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && !id.ends_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let paper_ok = paper.is_none_or(|p| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    });
    (id_ok && paper_ok).then(|| (paper.map(str::to_owned), id.to_owned()))
}

/// The anchors at the end of a line's code (before any comment), and where the code
/// before them ends. Offsets are within `text`.
fn trailing_anchors(text: &str) -> (usize, Vec<Anchor>) {
    // The code ends at a `#` outside a string.
    let b = text.as_bytes();
    let mut end = b.len();
    let mut in_str = false;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'#' if !in_str => {
                end = i;
                break;
            }
            _ => {}
        }
        i += 1;
    }
    let mut anchors = Vec::new();
    loop {
        let code = text[..end].trim_end();
        let start = code
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_whitespace())
            .map_or(0, |(k, c)| k + c.len_utf8());
        let word = &code[start..];
        let Some((paper, id)) = word.strip_prefix('@').and_then(parse_anchor) else {
            break;
        };
        anchors.push(Anchor {
            paper,
            id,
            span: start..code.len(),
        });
        end = start;
    }
    anchors.reverse();
    if !anchors.is_empty() {
        // A continuation `\` before anchors on the next line.
        let code = text[..end].trim_end();
        end = code.strip_suffix('\\').unwrap_or(code).len();
    }
    (end, anchors)
}

/// The anchors written in prose as `{@lemma-2.1}`, each with `span` the byte range of
/// the whole `{@…}`.
pub fn prose_anchors(text: &str) -> Vec<Anchor> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(k) = text[from..].find("{@") {
        let start = from + k;
        let rest = &text[start + 2..];
        let Some(close) = rest.find('}') else { break };
        if let Some((paper, id)) = parse_anchor(&rest[..close]) {
            let end = start + 2 + close + 1;
            out.push(Anchor {
                paper,
                id,
                span: start..end,
            });
            from = end;
        } else {
            from = start + 2;
        }
    }
    out
}

impl Stmt {
    /// Byte range of the statement's line.
    pub fn span(&self) -> &Range<usize> {
        match self {
            Stmt::Bind { span, .. }
            | Stmt::Func { span, .. }
            | Stmt::Check { span, .. }
            | Stmt::Import { span, .. } => span,
        }
    }
}

/// The name a statement defines (`None` for checks; the first name for imports).
pub fn defined_name(stmt: &Stmt) -> Option<&str> {
    defined_names(stmt).into_iter().next()
}

/// Every name a statement defines: one for a definition, each local name of an import.
pub fn defined_names(stmt: &Stmt) -> Vec<&str> {
    match stmt {
        Stmt::Bind { name, .. } | Stmt::Func { name, .. } => vec![name],
        Stmt::Check { .. } => vec![],
        Stmt::Import { names, .. } => names.iter().map(|(_, local)| local.as_str()).collect(),
    }
}

/// Names a statement reads: identifiers in value position that are not
/// built-in constants (`pi e i oo Q8 ZZ QQ RR CC NN`) or function parameters,
/// and called names that are not built-in functions. Keyword-argument names
/// are not reads; bare flag words after the third argument of `param(…)`
/// (`log`, `int`) are not reads either.
///
/// Group generator names such as `r` in `subgroup(D(4), r^2)` are reported as
/// reads; the engine resolves them in context.
pub fn free_names(stmt: &Stmt) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    match stmt {
        Stmt::Bind { value, .. } => collect(value, &BTreeSet::new(), &mut out),
        Stmt::Func { params, body, .. } => {
            let bound = params.iter().map(|p| p.0.clone()).collect();
            collect(body, &bound, &mut out);
        }
        Stmt::Check {
            expr, kwargs, over, ..
        } => {
            let mut bound = BTreeSet::new();
            if let Some(o) = over {
                collect(&o.list, &BTreeSet::new(), &mut out);
                bound.insert(o.var.clone());
                if let Some(f) = &o.filter {
                    collect(f, &bound, &mut out);
                }
            }
            collect(expr, &bound, &mut out);
            for (_, v) in kwargs {
                collect(v, &bound, &mut out);
            }
        }
        Stmt::Import { .. } => {}
    }
    out
}

fn collect(n: &Node, bound: &BTreeSet<String>, out: &mut BTreeSet<String>) {
    match &n.expr {
        Expr::Ident(s) => {
            if !bound.contains(s) && !builtins::is_builtin_constant(s) {
                out.insert(s.clone());
            }
        }
        Expr::Call { func, args, kwargs } => {
            if !bound.contains(func) && !builtins::is_builtin_function(func) {
                out.insert(func.clone());
            }
            for (k, a) in args.iter().enumerate() {
                if func == "param" && k >= 3 && a.as_ident().is_some() {
                    continue;
                }
                collect(a, bound, out);
            }
            for (_, v) in kwargs {
                collect(v, bound, out);
            }
        }
        _ => {
            for c in n.children() {
                collect(c, bound, out);
            }
        }
    }
}

/// Split a cell into logical lines (byte ranges), joining `\` continuations.
fn logical_lines(src: &str) -> Vec<Range<usize>> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let mut in_str = false;
    let mut in_comment = false;
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            // continuation if the last non-space byte before the newline is `\`
            // outside a comment or string
            let mut j = i;
            while j > start && matches!(b[j - 1], b' ' | b'\t' | b'\r') {
                j -= 1;
            }
            let cont = !in_comment
                && !in_str
                && j > start
                && b[j - 1] == b'\\'
                && !(j >= 2 && b[j - 2] == b'\\');
            in_str = false;
            in_comment = false;
            if !cont {
                out.push(start..i);
                start = i + 1;
            }
        } else if in_str {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' {
                in_str = false;
            }
        } else if !in_comment {
            if c == b'"' {
                in_str = true;
            } else if c == b'#' {
                in_comment = true;
            }
        }
        i += 1;
    }
    out.push(start..b.len());
    out
}

/// Parse a `th` cell. Returns the statements that parsed and diagnostics for
/// the lines that did not (plus warnings, e.g. a name defined twice).
pub fn parse_cell(src: &str) -> (Vec<Stmt>, Vec<Diagnostic>) {
    let mut stmts = Vec::new();
    let mut diags = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for line in logical_lines(src) {
        let text = &src[line.clone()];
        if let Some(res) = parse_import(text, line.start) {
            match res {
                Ok(stmt) => {
                    for name in defined_names(&stmt) {
                        if !seen.insert(name.to_string()) {
                            diags.push(Diagnostic {
                                severity: Severity::Error,
                                message: format!("“{name}” is already defined in this cell"),
                                span: stmt.span().clone(),
                            });
                        }
                    }
                    stmts.push(stmt);
                }
                Err(e) => diags.push(e.into()),
            }
            continue;
        }
        let (code_end, mut anchors) = trailing_anchors(text);
        for a in &mut anchors {
            a.span = a.span.start + line.start..a.span.end + line.start;
        }
        let text = &text[..code_end];
        let toks = match tokenize(text, &TokenizeOptions::default()) {
            Ok(t) => shift(t, line.start),
            Err(e) => {
                diags.push(shift_err(e, line.start).into());
                continue;
            }
        };
        if toks.len() == 1 {
            if let Some(a) = anchors.first() {
                diags.push(anchor_not_on_claim(a));
            }
            continue; // blank or comment-only line
        }
        let span = toks[0].span.start..toks[toks.len() - 2].span.end;
        match parse_stmt(&toks, span) {
            Ok(mut stmt) => {
                match &mut stmt {
                    Stmt::Check { anchors: a, .. } => *a = anchors,
                    _ if !anchors.is_empty() => {
                        diags.push(anchor_not_on_claim(&anchors[0]));
                        continue;
                    }
                    _ => {}
                }
                if let Some(name) = defined_name(&stmt)
                    && !seen.insert(name.to_string())
                {
                    diags.push(Diagnostic {
                        severity: Severity::Error,
                        message: format!("“{name}” is already defined in this cell"),
                        span: stmt.span().clone(),
                    });
                    continue;
                }
                stmts.push(stmt);
            }
            Err(e) => diags.push(e.into()),
        }
    }
    (stmts, diags)
}

fn anchor_not_on_claim(a: &Anchor) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        message: "Only a claim or an assumption cites a statement: check … @lemma-2.1".into(),
        span: a.span.clone(),
    }
}

/// `from <path> import <name> [as <local>], …` (optionally in brackets), or
/// `None` if the line isn't an import. `at` is the line's offset in the cell.
fn parse_import(text: &str, at: usize) -> Option<Result<Stmt, ParseError>> {
    // Drop a trailing comment and line continuations.
    let code = match text.find('#') {
        Some(k) => &text[..k],
        None => text,
    };
    let code = code.replace("\\\r\n", " ").replace("\\\n", " ");
    let lead = code.len() - code.trim_start().len();
    let body = code.trim();
    let rest = body.strip_prefix("from")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let start = at + lead;
    let span = start..start + body.len();
    let fail = |m: &str| Some(Err(ParseError::new(m, span.clone())));
    let Some((path, names)) = split_import(rest) else {
        if rest.contains('=') {
            return None; // `from = …` defines a name called `from`
        }
        return fail("Write an import as: from lib/dynamics import F, G");
    };
    let path = path.trim().trim_end_matches(".md").trim_end_matches('/');
    let path_ok = !path.is_empty()
        && !path.starts_with('/')
        && path
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
        && path
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'));
    if !path_ok {
        return fail(
            "Name the scratchpad by its path from the workspace root, without .md: from lib/dynamics import F",
        );
    }
    let names = names.trim();
    let names = names
        .strip_prefix('(')
        .and_then(|n| n.strip_suffix(')'))
        .unwrap_or(names);
    let mut out: Vec<(String, String)> = Vec::new();
    for item in names.split(',') {
        let words: Vec<&str> = item.split_whitespace().collect();
        let (name, local) = match words.as_slice() {
            [n] => (*n, *n),
            [n, "as", l] => (*n, *l),
            [] if !out.is_empty() => continue, // a trailing comma
            _ => return fail("List the names to import: from lib/dynamics import F, G as H"),
        };
        if *name == *"*" {
            return fail(
                "Name what you import (from lib/dynamics import F, G), so it's clear where each name comes from",
            );
        }
        for n in [name, local] {
            if !is_ident(n) {
                return fail(&format!("“{n}” isn't a name"));
            }
        }
        out.push((name.into(), local.into()));
    }
    if out.is_empty() {
        return fail("List the names to import: from lib/dynamics import F, G");
    }
    Some(Ok(Stmt::Import {
        path: path.into(),
        names: out,
        span,
    }))
}

/// `" lib/x import a, b"` → (`"lib/x"`, `"a, b"`).
fn split_import(rest: &str) -> Option<(&str, &str)> {
    let mut from = 0;
    while let Some(k) = rest[from..].find("import") {
        let k = from + k;
        let before = rest[..k].chars().next_back();
        let after = rest[k + 6..].chars().next();
        if before.is_some_and(char::is_whitespace) && after.is_some_and(char::is_whitespace) {
            return Some((&rest[..k], &rest[k + 6..]));
        }
        from = k + 6;
    }
    None
}

fn is_ident(s: &str) -> bool {
    let mut cs = s.chars();
    cs.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && cs.all(|c| c.is_alphanumeric() || c == '_')
}

fn shift(mut toks: Vec<Token>, by: usize) -> Vec<Token> {
    for t in &mut toks {
        t.span = t.span.start + by..t.span.end + by;
    }
    toks
}

fn shift_err(mut e: ParseError, by: usize) -> ParseError {
    e.span = e.span.start + by..e.span.end + by;
    e
}

fn parse_stmt(toks: &[Token], span: Range<usize>) -> Result<Stmt, ParseError> {
    use TokenKind as K;
    let first = &toks[0];
    let name = match &first.kind {
        K::Ident(s) => s.clone(),
        _ => return Err(not_a_statement(first)),
    };
    match &toks[1].kind {
        K::Eq => {
            let mut p = Parser::new(toks, 2, &ParseOptions::cell(&[]));
            let value = p.expr()?;
            p.expect_end()?;
            return Ok(Stmt::Bind { name, value, span });
        }
        K::ColonEq => {
            return Err(ParseError::new(
                "“:=” defines a discrete map and needs parameters: f(n) := …",
                toks[1].span.clone(),
            ));
        }
        K::LParen => {
            if let Some(stmt) = try_func(toks, &name, span.clone())? {
                return Ok(stmt);
            }
        }
        _ => {}
    }
    if name == "check" || name == "assume" {
        let assume = name == "assume";
        let mut p = Parser::new(toks, 1, &ParseOptions::cell(&[]));
        let expr = p.expr()?;
        let mut kwargs = Vec::new();
        while p.at(&K::Comma) {
            p.next();
            let k = p.next();
            let K::Ident(key) = &k.kind else {
                return Err(ParseError::new(
                    "Expected an option such as tol=1e-6 after “,”",
                    k.span.clone(),
                ));
            };
            p.expect(K::Eq)?;
            kwargs.push((key.clone(), p.expr()?));
        }
        let over = if p.at(&K::Ident("for".into())) {
            let kw = p.next().span.clone();
            if assume {
                return Err(ParseError::new(
                    "An assumption is about one example; to pick members of a family, \
                     write check … for x in … if …",
                    kw,
                ));
            }
            let t = p.next();
            let K::Ident(var) = &t.kind else {
                return Err(ParseError::new(
                    "Expected a name after “for”: check … for G in groups(8)",
                    t.span.clone(),
                ));
            };
            let var = var.clone();
            let t = p.next();
            if !matches!(&t.kind, K::Ident(s) if s == "in") {
                return Err(ParseError::new(
                    "Expected “in” and a list: check … for G in groups(8)",
                    t.span.clone(),
                ));
            }
            let list = p.expr()?;
            let filter = if p.at(&K::Ident("if".into())) {
                p.next();
                Some(p.expr()?)
            } else {
                None
            };
            Some(Box::new(Over { var, list, filter }))
        } else {
            None
        };
        let label = match &p.peek().kind {
            K::Str(s) => {
                let s = s.clone();
                p.next();
                Some(s)
            }
            _ => None,
        };
        p.expect_end()?;
        return Ok(Stmt::Check {
            expr,
            label,
            kwargs,
            over,
            assume,
            anchors: Vec::new(),
            span,
        });
    }
    Err(not_a_statement(first))
}

fn not_a_statement(t: &Token) -> ParseError {
    ParseError::new(
        "A line must be a definition (x = …, f(x) = …, f(n) := …), a claim (check …) or an assumption (assume …)",
        t.span.clone(),
    )
}

/// `name(params) = body` or `name(params) := body`; `Ok(None)` if the line is
/// not shaped like a function definition.
fn try_func(toks: &[Token], name: &str, span: Range<usize>) -> Result<Option<Stmt>, ParseError> {
    use TokenKind as K;
    // find the matching `)`
    let mut depth = 0;
    let mut close = None;
    for (k, t) in toks.iter().enumerate().skip(1) {
        match t.kind {
            K::LParen => depth += 1,
            K::RParen => {
                depth -= 1;
                if depth == 0 {
                    close = Some(k);
                    break;
                }
            }
            K::End => break,
            _ => {}
        }
    }
    let Some(close) = close else { return Ok(None) };
    let discrete = match toks[close + 1].kind {
        K::Eq => false,
        K::ColonEq => true,
        _ => return Ok(None),
    };
    let mut params: Vec<(String, Option<TypeHint>)> = Vec::new();
    let mut k = 2;
    while k < close {
        let K::Ident(p) = &toks[k].kind else {
            return Err(ParseError::new(
                "Function parameters must be names: f(x, y) = …",
                toks[k].span.clone(),
            ));
        };
        if params.iter().any(|q| &q.0 == p) {
            return Err(ParseError::new(
                format!("Parameter “{p}” appears twice"),
                toks[k].span.clone(),
            ));
        }
        k += 1;
        let mut hint = None;
        if toks[k].kind == K::Colon {
            let K::Ident(ty) = &toks[k + 1].kind else {
                return Err(ParseError::new(
                    "Expected a type such as RR or CC after “:”",
                    toks[k + 1].span.clone(),
                ));
            };
            hint = Some(TypeHint::from_name(ty));
            k += 2;
        }
        params.push((p.clone(), hint));
        match toks[k].kind {
            K::Comma => k += 1,
            _ if k == close => {}
            _ => {
                return Err(ParseError::new(
                    "Expected “,” between parameters",
                    toks[k].span.clone(),
                ));
            }
        }
    }
    let vars: Vec<&str> = params.iter().map(|p| p.0.as_str()).collect();
    let mut p = Parser::new(toks, close + 2, &ParseOptions::cell(&vars));
    let body = p.expr()?;
    p.expect_end()?;
    Ok(Some(Stmt::Func {
        name: name.into(),
        params,
        body,
        discrete,
        span,
    }))
}
