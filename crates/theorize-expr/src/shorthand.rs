//! The Theorize shorthand (data model §3.6): a compact, Typst-like maths
//! notation compiled to LaTeX.
//!
//! It shares the tokenizer with the maths parser (in shorthand mode: `_` is a
//! subscript, `<-`, `+-`, `-+` are symbols) but has its own, more permissive
//! grammar, because it describes notation rather than computations:
//!
//! - A formula is a chain of *runs* separated by operators and relations
//!   (`+ - = < -> => <=> |-> ~= == != <= >= +- -+ in !in sub sube cup cap xx ox
//!   oplus …`), printed in order.
//! - A run is a juxtaposition of *units*; a unit is an atom with scripts
//!   (`x_i^2`, `sum_(i=1)^n`, `f'`).
//! - Fractions: a tight `/` (no space on one side or both) takes the unit on
//!   each side, so `a b/c d` is `a \frac{b}{c} d` and `(x+1)/(x-1)` drops its
//!   parentheses; a loose `/` (spaces on both sides) takes the whole run on
//!   each side, so `partial f / partial x` is one fraction. Letters typed
//!   together form one unit: `d/dx` is `\frac{d}{dx}`.
//! - `G/H` between two single capital letters is a quotient, not a fraction;
//!   `frac(G, H)` forces a fraction and `G slash H` a quotient; `G \\ X` is
//!   `G \setminus X`.
//! - Known words keep their meaning (Greek, `RR ZZ QQ CC NN HH FF`, `oo`,
//!   `ell`, operator names, big operators, function forms such as `sqrt(x)`,
//!   `root(3, x)`, `abs norm floor ceil vec hat bar dot tilde mat det cases
//!   frac binom op`, and `grad div curl partial`); unknown words split into
//!   italic letters (`foo` is `f o o`). Write `"text"` for upright text.
//! - `<x, y>` in operand position is an inner product; `|x|` and `||x||` are
//!   absolute value and norm.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use crate::builtins::{GREEK, greek_tex};
use crate::error::ParseError;
use crate::latex::escape_text;
use crate::token::{Token, TokenKind, TokenizeOptions, tokenize};

/// Infix operator words.
const OP_WORDS: &[(&str, &str)] = &[
    ("in", "\\in"),
    ("sub", "\\subset"),
    ("sube", "\\subseteq"),
    ("supset", "\\supset"),
    ("supe", "\\supseteq"),
    ("cup", "\\cup"),
    ("cap", "\\cap"),
    ("xx", "\\times"),
    ("ox", "\\otimes"),
    ("oplus", "\\oplus"),
    ("slash", "/"),
    ("mod", "\\bmod"),
    ("and", "\\land"),
    ("or", "\\lor"),
    ("not", "\\neg"),
    ("iff", "\\iff"),
    ("implies", "\\implies"),
    ("setminus", "\\setminus"),
    ("approx", "\\approx"),
    ("equiv", "\\equiv"),
    ("prop", "\\propto"),
    ("perp", "\\perp"),
    ("mid", "\\mid"),
    ("to", "\\to"),
    ("circ", "\\circ"),
    ("cdot", "\\cdot"),
    ("dots", "\\dots"),
    ("cdots", "\\cdots"),
    ("forall", "\\forall"),
    ("exists", "\\exists"),
];

/// Atom words.
const SYMBOL_WORDS: &[(&str, &str)] = &[
    ("oo", "\\infty"),
    ("ell", "\\ell"),
    ("nabla", "\\nabla"),
    ("partial", "\\partial"),
    ("emptyset", "\\emptyset"),
    ("hbar", "\\hbar"),
    ("aleph", "\\aleph"),
    ("grad", "\\nabla"),
    ("div", "\\nabla \\cdot"),
    ("curl", "\\nabla \\times"),
    ("sum", "\\sum"),
    ("prod", "\\prod"),
    ("coprod", "\\coprod"),
    ("int", "\\int"),
    ("iint", "\\iint"),
    ("iiint", "\\iiint"),
    ("oint", "\\oint"),
    ("lim", "\\lim"),
    ("bigcup", "\\bigcup"),
    ("bigcap", "\\bigcap"),
    ("bigoplus", "\\bigoplus"),
    ("bigotimes", "\\bigotimes"),
    ("RR", "\\mathbb{R}"),
    ("ZZ", "\\mathbb{Z}"),
    ("QQ", "\\mathbb{Q}"),
    ("CC", "\\mathbb{C}"),
    ("NN", "\\mathbb{N}"),
    ("HH", "\\mathbb{H}"),
    ("FF", "\\mathbb{F}"),
    ("PP", "\\mathbb{P}"),
    ("epsilon", "\\varepsilon"),
    ("phi", "\\varphi"),
];

/// Operator names with a LaTeX command.
const STD_OPS: &[&str] = &[
    "sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh", "coth", "arcsin", "arccos",
    "arctan", "exp", "log", "ln", "lg", "det", "dim", "ker", "deg", "gcd", "min", "max", "sup",
    "inf", "arg", "hom", "Pr", "limsup", "liminf",
];

/// Operator names printed with `\operatorname`.
const NAMED_OPS: &[(&str, &str)] = &[
    ("asin", "\\arcsin"),
    ("acos", "\\arccos"),
    ("atan", "\\arctan"),
    ("Hom", "\\operatorname{Hom}"),
    ("Aut", "\\operatorname{Aut}"),
    ("End", "\\operatorname{End}"),
    ("Gal", "\\operatorname{Gal}"),
    ("im", "\\operatorname{im}"),
    ("tr", "\\operatorname{tr}"),
    ("Tr", "\\operatorname{Tr}"),
    ("rank", "\\operatorname{rank}"),
    ("span", "\\operatorname{span}"),
    ("lcm", "\\operatorname{lcm}"),
    ("sgn", "\\operatorname{sgn}"),
    ("sign", "\\operatorname{sign}"),
    ("id", "\\operatorname{id}"),
    ("diag", "\\operatorname{diag}"),
    ("Re", "\\operatorname{Re}"),
    ("Im", "\\operatorname{Im}"),
    ("Var", "\\operatorname{Var}"),
    ("Cov", "\\operatorname{Cov}"),
];

/// Function forms with their own layout.
const FORMS: &[&str] = &[
    "sqrt",
    "root",
    "abs",
    "norm",
    "floor",
    "ceil",
    "vec",
    "hat",
    "bar",
    "dot",
    "tilde",
    "overline",
    "underline",
    "mat",
    "cases",
    "frac",
    "binom",
    "op",
];

/// One-argument forms.
const PREFIX_FORMS: &[&str] = &[
    "sqrt",
    "abs",
    "norm",
    "floor",
    "ceil",
    "vec",
    "hat",
    "bar",
    "dot",
    "tilde",
    "overline",
    "underline",
];

/// One-argument forms that may also be applied without brackets (`hat x`);
/// not `dot`, which reads as a product.
const BARE_FORMS: &[&str] = &[
    "sqrt",
    "abs",
    "norm",
    "floor",
    "ceil",
    "vec",
    "hat",
    "bar",
    "tilde",
    "overline",
    "underline",
];

fn known_sets() -> &'static (BTreeSet<String>, BTreeSet<String>) {
    static SETS: OnceLock<(BTreeSet<String>, BTreeSet<String>)> = OnceLock::new();
    SETS.get_or_init(|| {
        let mut known = BTreeSet::new();
        let mut prefixes = BTreeSet::new();
        for g in GREEK {
            known.insert(g.0.to_string());
            prefixes.insert(g.0.to_string());
        }
        for (w, _) in OP_WORDS.iter().chain(SYMBOL_WORDS).chain(NAMED_OPS) {
            known.insert(w.to_string());
        }
        for w in STD_OPS.iter().chain(FORMS) {
            known.insert(w.to_string());
        }
        // words that may be peeled off the front of a longer unknown word
        for w in [
            "sin", "cos", "tan", "sinh", "cosh", "tanh", "exp", "log", "ln", "sqrt", "sum", "prod",
            "int", "lim", "partial", "nabla", "det",
        ] {
            prefixes.insert(w.to_string());
        }
        (known, prefixes)
    })
}

/// Compile shorthand to LaTeX.
pub fn shorthand_to_latex(src: &str) -> Result<String, ParseError> {
    let (known, prefixes) = known_sets();
    let toks = tokenize(
        src,
        &TokenizeOptions {
            known: Some(known),
            prefixes: Some(prefixes),
            shorthand: true,
        },
    )?;
    let mut p = Sh {
        toks: &toks,
        pos: 0,
        src,
        abs_depth: 0,
        angle_depth: 0,
    };
    let out = p.chain(false)?;
    if p.peek().kind != TokenKind::End {
        return Err(p.unexpected());
    }
    Ok(out)
}

#[derive(Debug, Clone, Default)]
struct Unit {
    tex: String,
    /// Contents of a bracket group, used when the brackets are dropped
    /// (fractions, scripts).
    inner: Option<String>,
    /// A plain symbol from one identifier token, with no scripts (may glue to
    /// the next letters typed without a space).
    word: bool,
    /// A single capital Latin letter (for the quotient rule).
    single_cap: bool,
    /// Typed right after the previous unit, both plain symbols.
    glued: bool,
}

impl Unit {
    fn plain(tex: String) -> Self {
        Unit {
            tex,
            ..Unit::default()
        }
    }
    fn body(&self) -> &str {
        self.inner.as_deref().unwrap_or(&self.tex)
    }
}

fn join_units(us: &[Unit]) -> String {
    let mut s = String::new();
    for (k, u) in us.iter().enumerate() {
        if k > 0 && (!u.glued || us[k - 1].tex.starts_with('\\')) {
            s.push(' ');
        }
        s.push_str(&u.tex);
    }
    s
}

fn lookup(table: &[(&str, &'static str)], w: &str) -> Option<&'static str> {
    table.iter().find(|e| e.0 == w).map(|e| e.1)
}

struct Sh<'t> {
    toks: &'t [Token],
    pos: usize,
    src: &'t str,
    abs_depth: usize,
    angle_depth: usize,
}

type R<T> = Result<T, ParseError>;

impl<'t> Sh<'t> {
    fn peek(&self) -> &'t Token {
        &self.toks[self.pos.min(self.toks.len() - 1)]
    }
    fn peek_at(&self, k: usize) -> &'t Token {
        &self.toks[(self.pos + k).min(self.toks.len() - 1)]
    }
    fn next(&mut self) -> &'t Token {
        let t = self.peek();
        if t.kind != TokenKind::End {
            self.pos += 1;
        }
        t
    }
    fn unexpected(&self) -> ParseError {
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
    fn expect(&mut self, k: TokenKind) -> R<()> {
        if self.peek().kind == k {
            self.next();
            Ok(())
        } else if self.peek().kind == TokenKind::End {
            Err(ParseError::new(
                format!("Missing “{}”", k.describe()),
                self.peek().span.clone(),
            ))
        } else {
            Err(self.unexpected())
        }
    }

    fn is_op_word(t: &Token) -> bool {
        matches!(&t.kind, TokenKind::Ident(w) if lookup(OP_WORDS, w).is_some())
    }

    fn starts_unit(&self, prev_operand: bool) -> bool {
        let t = self.peek();
        match &t.kind {
            TokenKind::Int(_) | TokenKind::Real(_) | TokenKind::Str(_) => true,
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => true,
            TokenKind::Ident(_) => !Self::is_op_word(t),
            TokenKind::Pipe => !(prev_operand && self.abs_depth > 0),
            TokenKind::Lt => !prev_operand,
            _ => false,
        }
    }

    /// Operator at the current token (consumed), if any.
    fn op(&mut self, prev_operand: bool) -> Option<&'static str> {
        use TokenKind as K;
        let t = self.peek();
        let s = match &t.kind {
            K::Plus => "+",
            K::Minus => "-",
            K::Star => "\\cdot",
            K::Times => "\\times",
            K::Slash => "/",
            K::Eq => "=",
            K::EqEq => "\\equiv",
            K::Approx => "\\cong",
            K::Ne => "\\neq",
            K::Lt if prev_operand => "<",
            K::Le => "\\leq",
            K::Gt => ">",
            K::Ge => "\\geq",
            K::Arrow => "\\to",
            K::DArrow => "\\Rightarrow",
            K::LArrow => "\\leftarrow",
            K::Iff => "\\Leftrightarrow",
            K::MapsTo => "\\mapsto",
            K::PlusMinus => "\\pm",
            K::MinusPlus => "\\mp",
            K::Ellipsis => "\\dots",
            K::Backslash2 => "\\setminus",
            K::Comma => ",",
            K::Semi => ";",
            K::Colon => ":",
            K::ColonEq => "\\coloneqq",
            K::Prime => "'",
            K::Bang => {
                if matches!(&self.peek_at(1).kind, K::Ident(w) if w == "in") {
                    self.next();
                    "\\notin"
                } else {
                    "!"
                }
            }
            K::Ident(w) => lookup(OP_WORDS, w)?,
            _ => return None,
        };
        self.next();
        Some(s)
    }

    /// A chain of runs and operators. With `args`, stops at `,` and `;`.
    fn chain(&mut self, args: bool) -> R<String> {
        use TokenKind as K;
        let mut out = String::new();
        let mut prev_operand = false;
        let mut attach = false; // next operand attaches without a space
        loop {
            let t = self.peek();
            match t.kind {
                K::End | K::RParen | K::RBracket | K::RBrace => break,
                K::Comma | K::Semi if args => break,
                K::Pipe if prev_operand && self.abs_depth > 0 => break,
                K::Gt if prev_operand && self.angle_depth > 0 => break,
                _ => {}
            }
            if self.starts_unit(prev_operand) {
                let run = self.run()?;
                if !out.is_empty() && !attach {
                    out.push(' ');
                }
                out.push_str(&run);
                prev_operand = true;
                attach = false;
                continue;
            }
            let Some(op) = self.op(prev_operand) else {
                return Err(self.unexpected());
            };
            match op {
                "," | ";" => {
                    out.truncate(out.trim_end().len());
                    out.push_str(op);
                    attach = true;
                }
                "'" | "!" => out.push_str(op),
                "-" | "+" | "\\pm" | "\\mp" | "\\neg" | "\\forall" | "\\exists"
                    if !prev_operand =>
                {
                    if !out.is_empty() && !attach {
                        out.push(' ');
                    }
                    out.push_str(op);
                    attach = !op.starts_with('\\');
                    if !attach {
                        out.push(' ');
                        attach = true;
                    }
                }
                _ => {
                    if !out.is_empty() && !attach {
                        out.push(' ');
                    }
                    out.push_str(op);
                    out.push(' ');
                    attach = true;
                }
            }
            if op != "'" && op != "!" {
                prev_operand = false;
            }
        }
        Ok(out.trim_end().to_string())
    }

    /// A juxtaposition of units, with fractions.
    fn run(&mut self) -> R<String> {
        let mut units: Vec<Unit> = Vec::new();
        loop {
            let t = self.peek();
            if t.kind == TokenKind::Slash && !units.is_empty() {
                let loose = t.space_before && self.peek_at(1).space_before;
                self.next();
                if loose {
                    let num = join_units(&units);
                    let den = self.run()?;
                    units = vec![Unit::plain(format!("\\frac{{{num}}}{{{den}}}"))];
                    continue;
                }
                let mut k = units.len() - 1;
                while k > 0 && units[k].glued {
                    k -= 1;
                }
                let num = units.split_off(k);
                let den = self.word_group(true)?;
                let quotient = num.len() == 1 && num[0].single_cap && den.single_cap;
                let tex = if quotient {
                    format!("{}/{}", num[0].tex, den.tex)
                } else {
                    let n = if num.len() == 1 {
                        num[0].body().to_string()
                    } else {
                        join_units(&num)
                    };
                    format!("\\frac{{{n}}}{{{}}}", den.body())
                };
                units.push(Unit::plain(tex));
                continue;
            }
            if !self.starts_unit(!units.is_empty()) {
                break;
            }
            let glued = units.last().is_some_and(|u| u.word)
                && !t.space_before
                && matches!(&t.kind, TokenKind::Ident(_));
            let mut u = self.scripted()?;
            u.glued = glued && u.word;
            units.push(u);
        }
        Ok(join_units(&units))
    }

    /// A unit plus following letters typed without a space (`dx`, `ij`).
    fn word_group(&mut self, scripts: bool) -> R<Unit> {
        let first = if scripts {
            self.scripted()?
        } else {
            self.atom()?
        };
        if !first.word {
            return Ok(first);
        }
        let mut us = vec![first];
        while matches!(&self.peek().kind, TokenKind::Ident(_))
            && !self.peek().space_before
            && !Self::is_op_word(self.peek())
            && us.last().is_some_and(|u| u.word)
        {
            let mut u = if scripts {
                self.scripted()?
            } else {
                self.atom()?
            };
            u.glued = u.word;
            if !u.glued {
                us.push(u);
                break;
            }
            us.push(u);
        }
        if us.len() == 1 {
            return Ok(us.pop().unwrap_or_default());
        }
        Ok(Unit::plain(join_units(&us)))
    }

    /// An atom with `_`, `^` and `'` scripts.
    fn scripted(&mut self) -> R<Unit> {
        let mut u = self.atom()?;
        loop {
            match self.peek().kind {
                TokenKind::Underscore => {
                    self.next();
                    let a = self.script_arg(false)?;
                    u = Unit::plain(format!("{}_{{{a}}}", u.tex));
                }
                TokenKind::Caret => {
                    self.next();
                    let a = self.script_arg(true)?;
                    u = Unit::plain(format!("{}^{{{a}}}", u.tex));
                }
                TokenKind::Prime if !self.peek().space_before => {
                    self.next();
                    u = Unit::plain(format!("{}'", u.tex));
                }
                // factorial binds to its unit: `x^k/k!`
                TokenKind::Bang
                    if !self.peek().space_before
                        && !matches!(&self.peek_at(1).kind, TokenKind::Ident(w) if w == "in") =>
                {
                    self.next();
                    u = Unit::plain(format!("{}!", u.tex));
                }
                _ => return Ok(u),
            }
        }
    }

    fn script_arg(&mut self, sup: bool) -> R<String> {
        match self.peek().kind {
            TokenKind::Minus | TokenKind::Plus => {
                let sign = if self.next().kind == TokenKind::Minus {
                    "-"
                } else {
                    "+"
                };
                Ok(format!("{sign}{}", self.script_arg(sup)?))
            }
            TokenKind::LParen => {
                self.next();
                let inner = self.group_inner()?;
                self.expect(TokenKind::RParen)?;
                let mut s = inner;
                if sup && self.peek().kind == TokenKind::Caret {
                    self.next();
                    s = format!("\\left({s}\\right)^{{{}}}", self.script_arg(true)?);
                }
                Ok(s)
            }
            _ => {
                let g = self.word_group(false)?;
                let mut s = g.tex;
                if sup && self.peek().kind == TokenKind::Caret {
                    self.next();
                    s = format!("{s}^{{{}}}", self.script_arg(true)?);
                }
                Ok(s)
            }
        }
    }

    /// Contents of a bracket group: a chain with the `|…|` and `<…>` state reset.
    fn group_inner(&mut self) -> R<String> {
        let saved = (self.abs_depth, self.angle_depth);
        self.abs_depth = 0;
        self.angle_depth = 0;
        let s = self.chain(false);
        (self.abs_depth, self.angle_depth) = saved;
        s
    }

    /// Bracketed argument rows: `(a, b; c, d)`.
    fn arg_rows(&mut self) -> R<Vec<Vec<String>>> {
        self.expect(TokenKind::LParen)?;
        let saved = (self.abs_depth, self.angle_depth);
        self.abs_depth = 0;
        self.angle_depth = 0;
        let mut rows = vec![vec![]];
        if self.peek().kind != TokenKind::RParen {
            loop {
                let a = self.chain(true)?;
                if let Some(r) = rows.last_mut() {
                    r.push(a);
                }
                match self.peek().kind {
                    TokenKind::Comma => {
                        self.next();
                    }
                    TokenKind::Semi => {
                        self.next();
                        rows.push(vec![]);
                    }
                    _ => break,
                }
            }
        }
        (self.abs_depth, self.angle_depth) = saved;
        self.expect(TokenKind::RParen)?;
        Ok(rows)
    }

    fn atom(&mut self) -> R<Unit> {
        use TokenKind as K;
        if !matches!(
            self.peek().kind,
            K::Int(_)
                | K::Real(_)
                | K::Str(_)
                | K::LParen
                | K::LBracket
                | K::LBrace
                | K::Pipe
                | K::Lt
                | K::Ident(_)
        ) {
            return Err(self.unexpected());
        }
        let t = self.next();
        Ok(match &t.kind {
            K::Int(_) | K::Real(_) => {
                let text = &self.src[t.span.clone()];
                match text.find(['e', 'E']) {
                    Some(k) => {
                        let (m, e) = (&text[..k], &text[k + 1..]);
                        let e = e.strip_prefix('+').unwrap_or(e);
                        Unit::plain(format!("{m} \\times 10^{{{e}}}"))
                    }
                    None => Unit::plain(text.to_string()),
                }
            }
            K::Str(s) => Unit::plain(format!("\\text{{{}}}", escape_text(s))),
            K::LParen | K::LBracket | K::LBrace => {
                let (open, close, closer) = match t.kind {
                    K::LParen => ("\\left(", "\\right)", K::RParen),
                    K::LBracket => ("\\left[", "\\right]", K::RBracket),
                    _ => ("\\left\\{", "\\right\\}", K::RBrace),
                };
                let inner = self.group_inner()?;
                self.expect(closer)?;
                Unit {
                    tex: format!("{open}{inner}{close}"),
                    inner: Some(inner),
                    ..Unit::default()
                }
            }
            K::Pipe => {
                let norm = self.peek().kind == K::Pipe && !self.peek().space_before;
                if norm {
                    self.next();
                }
                self.abs_depth += 1;
                let inner = self.chain(false)?;
                self.abs_depth -= 1;
                self.expect(K::Pipe)?;
                if norm {
                    self.expect(K::Pipe)?;
                    Unit::plain(format!("\\left\\lVert {inner}\\right\\rVert"))
                } else {
                    Unit::plain(format!("\\left\\lvert {inner}\\right\\rvert"))
                }
            }
            K::Lt => {
                self.angle_depth += 1;
                let inner = self.chain(false)?;
                self.angle_depth -= 1;
                self.expect(K::Gt)?;
                Unit::plain(format!("\\left\\langle {inner}\\right\\rangle"))
            }
            K::Ident(w) => self.word(w)?,
            _ => return Err(self.unexpected()),
        })
    }

    fn call_paren_follows(&self) -> bool {
        self.peek().kind == TokenKind::LParen && !self.peek().space_before
    }

    fn word(&mut self, w: &str) -> R<Unit> {
        if FORMS.contains(&w) && self.peek().kind == TokenKind::LParen {
            return self.form(w);
        }
        if BARE_FORMS.contains(&w) && self.starts_unit(false) {
            let arg = self.scripted()?;
            return Ok(Unit::plain(one_arg_form(w, arg.body())));
        }
        if w == "det" && self.peek().kind == TokenKind::LParen {
            let rows = self.arg_rows()?;
            if rows.len() > 1 {
                return Ok(Unit::plain(matrix("vmatrix", &rows)));
            }
            let args = rows.concat().join(",");
            return Ok(Unit::plain(format!("\\det\\left({args}\\right)")));
        }
        let (tex, word) = if let Some(s) = lookup(SYMBOL_WORDS, w) {
            (s.to_string(), false)
        } else if let Some(g) = greek_tex(w) {
            (g.to_string(), true)
        } else if STD_OPS.contains(&w) {
            (format!("\\{w}"), false)
        } else if let Some(s) = lookup(NAMED_OPS, w) {
            (s.to_string(), false)
        } else {
            let letters = w.trim_end_matches(|c: char| c.is_ascii_digit());
            if letters.len() < w.len() && !letters.is_empty() {
                (format!("{letters}_{{{}}}", &w[letters.len()..]), false)
            } else if w.chars().count() == 1 {
                (w.to_string(), true)
            } else {
                (format!("\\mathrm{{{w}}}"), false)
            }
        };
        let single_cap = w.len() == 1 && w.as_bytes()[0].is_ascii_uppercase();
        // function application: `f(x)`, `sin(x)` form one unit
        if self.call_paren_follows()
            && (word || STD_OPS.contains(&w) || lookup(NAMED_OPS, w).is_some())
        {
            self.next();
            let inner = self.group_inner()?;
            self.expect(TokenKind::RParen)?;
            return Ok(Unit::plain(format!("{tex}\\left({inner}\\right)")));
        }
        Ok(Unit {
            tex,
            inner: None,
            word,
            single_cap,
            glued: false,
        })
    }

    fn form(&mut self, w: &str) -> R<Unit> {
        if w == "op" {
            self.expect(TokenKind::LParen)?;
            let name = match &self.peek().kind {
                TokenKind::Str(s) => {
                    let s = escape_text(s);
                    self.next();
                    s
                }
                _ => self.group_inner()?,
            };
            self.expect(TokenKind::RParen)?;
            return Ok(Unit::plain(format!("\\operatorname{{{name}}}")));
        }
        let start = self.peek().span.start;
        let rows = self.arg_rows()?;
        let tex = match (w, rows.as_slice()) {
            ("mat", _) => matrix("pmatrix", &rows),
            ("cases", _) => {
                let body: Vec<String> = rows
                    .iter()
                    .map(|r| match r.as_slice() {
                        [v, c] => format!("{v} & {c}"),
                        r => r.join(" & "),
                    })
                    .collect();
                format!("\\begin{{cases}} {} \\end{{cases}}", body.join(" \\\\ "))
            }
            (_, [r]) => match (w, r.as_slice()) {
                ("root", [n, x]) => format!("\\sqrt[{n}]{{{x}}}"),
                ("frac", [a, b]) => format!("\\frac{{{a}}}{{{b}}}"),
                ("binom", [a, b]) => format!("\\binom{{{a}}}{{{b}}}"),
                (_, [a]) if PREFIX_FORMS.contains(&w) => one_arg_form(w, a),
                _ => {
                    return Err(ParseError::new(
                        format!(
                            "{w} doesn’t take {} argument{}",
                            r.len(),
                            if r.len() == 1 { "" } else { "s" }
                        ),
                        start..self.peek().span.start,
                    ));
                }
            },
            _ => {
                return Err(ParseError::new(
                    format!("{w} doesn’t take rows"),
                    start..self.peek().span.start,
                ));
            }
        };
        Ok(Unit::plain(tex))
    }
}

fn one_arg_form(w: &str, a: &str) -> String {
    match w {
        "sqrt" => format!("\\sqrt{{{a}}}"),
        "abs" => format!("\\left\\lvert {a}\\right\\rvert"),
        "norm" => format!("\\left\\lVert {a}\\right\\rVert"),
        "floor" => format!("\\left\\lfloor {a}\\right\\rfloor"),
        "ceil" => format!("\\left\\lceil {a}\\right\\rceil"),
        w => format!("\\{w}{{{a}}}"),
    }
}

fn matrix(env: &str, rows: &[Vec<String>]) -> String {
    let body: Vec<String> = rows.iter().map(|r| r.join(" & ")).collect();
    format!("\\begin{{{env}}} {} \\end{{{env}}}", body.join(" \\\\ "))
}
