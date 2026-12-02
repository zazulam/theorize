//! The tokenizer shared by the maths parser, `th` cells and the shorthand
//! LaTeX compiler.
//!
//! Rules (v1 plus extensions):
//! - numbers: `12` (integer), `1.5`, `.5`, `2.`, `1e-3`, `2.5E+4` (real). An
//!   `e` after digits is an exponent only when digits follow it (`2e` is `2·e`).
//!   Integers that overflow `i64` become reals.
//! - identifiers: `[A-Za-z_][A-Za-z0-9_]*` (in shorthand mode `_` is a separate
//!   token, for subscripts). With a set of known names, an identifier that is
//!   not itself known is split v1-style: greedily into the longest known
//!   multi-letter names, else single letters with trailing digits (`x1`), and
//!   digit runs become numbers (`sin2x` → `sin 2 x`, `xy` → `x y`). Words that
//!   contain `_` and words of one letter plus digits are never split.
//! - unicode: `−` `–` are minus, `·` is `*`, `×` is [`TokenKind::Times`], `π`
//!   and the other Greek letters become their names, `∞` is `oo`, and `≤ ≥ ≠ ≈
//!   →` are the matching operators.
//! - `**` is `^`; comparison tokens `== ~= != <= >= < >`; `:=`, `:`, `=`, `;`,
//!   brackets, string literals `"…"` (escapes `\"` and `\\`); `#` starts a
//!   comment to the end of the line; `\` at a line end continues the line.
//! - arrows and shorthand-only symbols: `->`, `=>`, `<=>`, `|->`, `...` and
//!   `\\` always; `<-`, `+-`, `-+` only in shorthand mode (in maths `a<-1` and
//!   `a+-b` keep their arithmetic meaning).
//!
//! Every token records its byte span in the original source and whether
//! whitespace (or a comment) preceded it, which the shorthand compiler uses to
//! tell `a b / c d` from `a b/c d`.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::builtins::greek_from_char;
use crate::error::ParseError;

/// Kind of a token.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// Integer literal.
    Int(i64),
    /// Real literal (has a `.` or an exponent, or overflowed `i64`).
    Real(f64),
    /// Identifier (after splitting).
    Ident(String),
    /// String literal, unescaped.
    Str(String),
    Plus,
    Minus,
    /// `*` or `·`.
    Star,
    /// `×` (direct product / cross; multiplication on numbers).
    Times,
    Slash,
    /// `^` or `**`.
    Caret,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Semi,
    Colon,
    /// `:=`
    ColonEq,
    /// `=`
    Eq,
    /// `==`
    EqEq,
    /// `~=` or `≈`
    Approx,
    /// `!=` or `≠`
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// `|`
    Pipe,
    /// `!`
    Bang,
    /// `'`
    Prime,
    /// `_` (shorthand mode only)
    Underscore,
    /// `->` or `→`
    Arrow,
    /// `=>`
    DArrow,
    /// `<-` (shorthand mode only)
    LArrow,
    /// `<=>`
    Iff,
    /// `|->`
    MapsTo,
    /// `+-` (shorthand mode only)
    PlusMinus,
    /// `-+` (shorthand mode only)
    MinusPlus,
    /// `...`
    Ellipsis,
    /// `\\`
    Backslash2,
    /// End of input (always the last token).
    End,
}

impl TokenKind {
    /// Short human-readable form for error messages.
    pub fn describe(&self) -> String {
        match self {
            TokenKind::Int(n) => n.to_string(),
            TokenKind::Real(x) => x.to_string(),
            TokenKind::Ident(s) => s.clone(),
            TokenKind::Str(s) => format!("\"{s}\""),
            TokenKind::End => "end".into(),
            k => k.symbol().into(),
        }
    }

    fn symbol(&self) -> &'static str {
        use TokenKind::*;
        match self {
            Plus => "+",
            Minus => "-",
            Star => "*",
            Times => "×",
            Slash => "/",
            Caret => "^",
            LParen => "(",
            RParen => ")",
            LBracket => "[",
            RBracket => "]",
            LBrace => "{",
            RBrace => "}",
            Comma => ",",
            Semi => ";",
            Colon => ":",
            ColonEq => ":=",
            Eq => "=",
            EqEq => "==",
            Approx => "~=",
            Ne => "!=",
            Lt => "<",
            Le => "<=",
            Gt => ">",
            Ge => ">=",
            Pipe => "|",
            Bang => "!",
            Prime => "'",
            Underscore => "_",
            Arrow => "->",
            DArrow => "=>",
            LArrow => "<-",
            Iff => "<=>",
            MapsTo => "|->",
            PlusMinus => "+-",
            MinusPlus => "-+",
            Ellipsis => "...",
            Backslash2 => "\\\\",
            Int(_) | Real(_) | Ident(_) | Str(_) | End => "",
        }
    }
}

/// A token with its byte span in the source.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Range<usize>,
    /// Whitespace, a comment or the start of input comes right before it.
    pub space_before: bool,
}

/// Tokenizer options.
#[derive(Debug, Clone, Copy, Default)]
pub struct TokenizeOptions<'a> {
    /// Known names for v1 identifier splitting; `None` keeps identifiers whole.
    pub known: Option<&'a BTreeSet<String>>,
    /// Names that splitting may peel off as prefixes of an unknown word;
    /// defaults to `known`. (Shorthand keeps `oo` whole but splits `foo`
    /// into `f o o`, not `f oo`.)
    pub prefixes: Option<&'a BTreeSet<String>>,
    /// Shorthand mode: `_` is its own token, and `<-`, `+-`, `-+` are symbols.
    pub shorthand: bool,
}

/// Tokenize `src`. The result always ends with a [`TokenKind::End`] token.
pub fn tokenize(src: &str, opts: &TokenizeOptions) -> Result<Vec<Token>, ParseError> {
    Lexer {
        src,
        bytes: src.as_bytes(),
        pos: 0,
        opts,
        out: Vec::new(),
        last_end: None,
    }
    .run()
}

struct Lexer<'s, 'o> {
    src: &'s str,
    bytes: &'s [u8],
    pos: usize,
    opts: &'o TokenizeOptions<'o>,
    out: Vec<Token>,
    last_end: Option<usize>,
}

impl Lexer<'_, '_> {
    fn push(&mut self, kind: TokenKind, span: Range<usize>) {
        let space_before = self.last_end.is_none_or(|e| e < span.start);
        self.last_end = Some(span.end);
        self.out.push(Token {
            kind,
            span,
            space_before,
        });
    }

    fn at(&self, i: usize) -> u8 {
        self.bytes.get(i).copied().unwrap_or(0)
    }

    fn starts(&self, s: &str) -> bool {
        self.src[self.pos..].starts_with(s)
    }

    fn run(mut self) -> Result<Vec<Token>, ParseError> {
        use TokenKind::*;
        while self.pos < self.bytes.len() {
            let start = self.pos;
            let Some(c) = self.src[start..].chars().next() else {
                break;
            };
            if c.is_whitespace() {
                self.pos += c.len_utf8();
                continue;
            }
            if c == '#' {
                while self.pos < self.bytes.len() && self.at(self.pos) != b'\n' {
                    self.pos += 1;
                }
                continue;
            }
            if c.is_ascii_digit() || (c == '.' && self.at(start + 1).is_ascii_digit()) {
                self.number();
                continue;
            }
            if c.is_ascii_alphabetic() || (c == '_' && !self.opts.shorthand) {
                self.word();
                continue;
            }
            if c == '"' {
                self.string()?;
                continue;
            }
            if c == '\\' {
                if self.at(start + 1) == b'\\' {
                    self.pos += 2;
                    self.push(Backslash2, start..start + 2);
                    continue;
                }
                // line continuation: `\` followed by spaces and a newline (or the end)
                let mut j = start + 1;
                while matches!(self.at(j), b' ' | b'\t' | b'\r') {
                    j += 1;
                }
                if j >= self.bytes.len() || self.at(j) == b'\n' {
                    self.pos = (j + 1).min(self.bytes.len());
                    continue;
                }
                return Err(ParseError::new("I don’t understand “\\”", start..start + 1));
            }
            // multi-character symbols, longest first
            let sh = self.opts.shorthand;
            let multi: &[(&str, TokenKind, bool)] = &[
                ("<=>", Iff, false),
                ("|->", MapsTo, false),
                ("...", Ellipsis, false),
                ("**", Caret, false),
                ("==", EqEq, false),
                ("~=", Approx, false),
                ("!=", Ne, false),
                ("<=", Le, false),
                (">=", Ge, false),
                (":=", ColonEq, false),
                ("->", Arrow, false),
                ("=>", DArrow, false),
                ("<-", LArrow, true),
                ("+-", PlusMinus, true),
                ("-+", MinusPlus, true),
            ];
            if let Some((s, k, _)) = multi
                .iter()
                .find(|(s, _, only_sh)| (sh || !only_sh) && self.starts(s))
            {
                self.pos += s.len();
                self.push(k.clone(), start..self.pos);
                continue;
            }
            let kind = match c {
                '+' => Plus,
                '-' | '−' | '–' => Minus,
                '*' | '·' => Star,
                '×' => Times,
                '/' => Slash,
                '^' => Caret,
                '(' => LParen,
                ')' => RParen,
                '[' => LBracket,
                ']' => RBracket,
                '{' => LBrace,
                '}' => RBrace,
                ',' => Comma,
                ';' => Semi,
                ':' => Colon,
                '=' => Eq,
                '<' => Lt,
                '>' => Gt,
                '|' => Pipe,
                '!' => Bang,
                '\'' => Prime,
                '_' => Underscore,
                '≤' => Le,
                '≥' => Ge,
                '≠' => Ne,
                '≈' => Approx,
                '→' => Arrow,
                '∞' => Ident("oo".into()),
                c => match greek_from_char(c) {
                    Some(name) => Ident(name.into()),
                    None => {
                        return Err(ParseError::new(
                            format!("I don’t understand “{c}”"),
                            start..start + c.len_utf8(),
                        ));
                    }
                },
            };
            self.pos += c.len_utf8();
            self.push(kind, start..self.pos);
        }
        let n = self.bytes.len();
        self.out.push(Token {
            kind: End,
            span: n..n,
            space_before: true,
        });
        Ok(self.out)
    }

    fn digits(&mut self) {
        while self.at(self.pos).is_ascii_digit() {
            self.pos += 1;
        }
    }

    fn number(&mut self) {
        let start = self.pos;
        let mut real = false;
        self.digits();
        // a dot belongs to the number unless it starts `..`
        if self.at(self.pos) == b'.' && self.at(self.pos + 1) != b'.' {
            real = true;
            self.pos += 1;
            self.digits();
        }
        if matches!(self.at(self.pos), b'e' | b'E') {
            let mut j = self.pos + 1;
            if matches!(self.at(j), b'+' | b'-') {
                j += 1;
            }
            if self.at(j).is_ascii_digit() {
                real = true;
                self.pos = j;
                self.digits();
            }
        }
        let text = &self.src[start..self.pos];
        let kind = if real {
            TokenKind::Real(text.parse().unwrap_or(f64::NAN))
        } else {
            match text.parse::<i64>() {
                Ok(n) => TokenKind::Int(n),
                Err(_) => TokenKind::Real(text.parse().unwrap_or(f64::INFINITY)),
            }
        };
        self.push(kind, start..self.pos);
    }

    fn word(&mut self) {
        let start = self.pos;
        let sh = self.opts.shorthand;
        while self.at(self.pos).is_ascii_alphanumeric() || (!sh && self.at(self.pos) == b'_') {
            self.pos += 1;
        }
        let word = &self.src[start..self.pos];
        match self.opts.known {
            Some(known) => {
                let prefixes = self.opts.prefixes.unwrap_or(known);
                for (kind, span) in split_word(word, start, known, prefixes) {
                    self.push(kind, span);
                }
            }
            None => self.push(TokenKind::Ident(word.into()), start..self.pos),
        }
    }

    fn string(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let mut s = String::new();
        let mut it = self.src[start + 1..].char_indices();
        while let Some((k, c)) = it.next() {
            match c {
                '"' => {
                    self.pos = start + 1 + k + 1;
                    self.push(TokenKind::Str(s), start..self.pos);
                    return Ok(());
                }
                '\\' => match it.next() {
                    Some((_, e @ ('"' | '\\'))) => s.push(e),
                    Some((_, 'n')) => s.push('\n'),
                    Some((_, e)) => {
                        s.push('\\');
                        s.push(e);
                    }
                    None => break,
                },
                '\n' => break,
                c => s.push(c),
            }
        }
        Err(ParseError::new(
            "This text has no closing quote",
            start..start + 1,
        ))
    }
}

fn is_letter_digits(w: &str) -> bool {
    let b = w.as_bytes();
    b.len() > 1 && b[0].is_ascii_alphabetic() && b[1..].iter().all(u8::is_ascii_digit)
}

/// Split an identifier against known names (v1 `splitIdent`, extended so that
/// digit runs after a known prefix become numbers).
fn split_word(
    word: &str,
    start: usize,
    known: &BTreeSet<String>,
    prefixes: &BTreeSet<String>,
) -> Vec<(TokenKind, Range<usize>)> {
    if known.contains(word) || is_letter_digits(word) || word.contains('_') {
        return vec![(TokenKind::Ident(word.into()), start..start + word.len())];
    }
    let b = word.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let rest = &word[i..];
        if b[i].is_ascii_digit() {
            let n = rest.bytes().take_while(u8::is_ascii_digit).count();
            let text = &rest[..n];
            let kind = text
                .parse::<i64>()
                .map(TokenKind::Int)
                .unwrap_or_else(|_| TokenKind::Real(text.parse().unwrap_or(f64::INFINITY)));
            out.push((kind, start + i..start + i + n));
            i += n;
            continue;
        }
        let best = prefixes
            .iter()
            .filter(|k| k.len() > 1 && rest.starts_with(k.as_str()))
            .max_by_key(|k| k.len())
            .map(|k| k.len());
        let n =
            best.unwrap_or_else(|| 1 + rest[1..].bytes().take_while(u8::is_ascii_digit).count());
        out.push((TokenKind::Ident(rest[..n].into()), start + i..start + i + n));
        i += n;
    }
    out
}
