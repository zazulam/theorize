//! Lean declarations read as text (product design §14.6, L0): no toolchain, nothing run.
//!
//! [`scan`] lists a `.lean` file's `theorem`, `lemma`, `def`, `abbrev`, `structure`,
//! `class`, `inductive` and named `instance` declarations, with their full names from
//! `namespace … end` (sections and `mutual` blocks are tracked so their `end`s match),
//! the line they start on, and the lines their docstring, attributes and body span.
//!
//! - Comments are skipped, nested `/- … -/` included; strings are skipped so `"--"` isn't
//!   a comment.
//! - Attributes (`@[simp]`) and modifiers (`private`, `protected`, `noncomputable`,
//!   `partial`, `unsafe`, `nonrec`, `scoped`, `local`) come before the keyword.
//! - `theorem Foo.bar` inside `namespace A` is `A.Foo.bar`; `_root_.bar` is `bar`.
//! - Anonymous instances (`instance : Foo Bar`) are left out: Lean names them itself.
//!
//! A declaration names the paper statements it formalizes with a line comment before it,
//! `-- paper: lemma-2.1` (several separated by commas), or a line of its docstring that
//! starts with `paper:`. Ids are as anchors write them (`lemma-2.1`) or as the paper
//! heads them (`Lemma 2.1`).

use theorize_schema::addons::LeanDecl;

const KINDS: &[&str] = &[
    "theorem",
    "lemma",
    "def",
    "abbrev",
    "structure",
    "class",
    "inductive",
    "instance",
];
const MODIFIERS: &[&str] = &[
    "private",
    "protected",
    "noncomputable",
    "partial",
    "unsafe",
    "nonrec",
    "scoped",
    "local",
    "public",
];

/// One line split into its code (comments and strings blanked) and what its comments say.
#[derive(Default)]
struct Line {
    code: String,
    /// `paper:` tags from a line comment or a docstring line.
    tags: Vec<String>,
    /// The line is (or is inside) a docstring or another comment, and has no code.
    in_doc: bool,
    /// It starts at the first column, outside a comment.
    col0: bool,
    /// It starts inside a block comment that began above.
    cont: bool,
}

fn tags_of(comment: &str) -> Vec<String> {
    let c = comment.trim();
    let Some(rest) = c
        .get(..6)
        .filter(|p| p.eq_ignore_ascii_case("paper:"))
        .map(|_| &c[6..])
    else {
        return vec![];
    };
    rest.split([',', ';'])
        .map(|t| {
            t.trim()
                .trim_start_matches('@')
                .trim_end_matches('.')
                .trim()
        })
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Split the text into lines of code, tracking nested block comments across lines.
fn lines(text: &str) -> Vec<Line> {
    let mut out = Vec::new();
    // Depth of nested block comments; whether the outermost one is a docstring.
    let mut depth = 0usize;
    let mut doc = false;
    for raw in text.lines() {
        let mut line = Line {
            col0: depth == 0 && !raw.starts_with([' ', '\t']),
            cont: depth > 0,
            ..Line::default()
        };
        let chars: Vec<char> = raw.chars().collect();
        let mut i = 0;
        let mut comment_text = String::new();
        let mut had_comment = depth > 0;
        while i < chars.len() {
            let c = chars[i];
            let next = chars.get(i + 1).copied();
            if depth > 0 {
                if c == '/' && next == Some('-') {
                    depth += 1;
                    i += 2;
                } else if c == '-' && next == Some('/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        if doc {
                            line.tags.extend(tags_of(&comment_text));
                        }
                        comment_text.clear();
                        doc = false;
                        line.code.push(' ');
                    }
                } else {
                    comment_text.push(c);
                    i += 1;
                }
                continue;
            }
            match (c, next) {
                ('/', Some('-')) => {
                    depth = 1;
                    had_comment = true;
                    doc = chars.get(i + 2) == Some(&'-');
                    i += if doc { 3 } else { 2 };
                    // `/-!` module docs are comments too.
                    if chars.get(i) == Some(&'!') {
                        i += 1;
                    }
                }
                ('-', Some('-')) => {
                    let rest: String = chars[i + 2..].iter().collect();
                    line.tags.extend(tags_of(&rest));
                    had_comment = true;
                    break;
                }
                ('"', _) => {
                    // A string: blank it to its closing quote (on this line).
                    line.code.push('"');
                    i += 1;
                    while i < chars.len() && chars[i] != '"' {
                        if chars[i] == '\\' {
                            i += 1;
                        }
                        i += 1;
                    }
                    line.code.push('"');
                    i += 1;
                }
                ('\'', _) if i + 2 < chars.len() && chars[i + 2] == '\'' => {
                    // A character literal like '"'.
                    line.code.push_str("' '");
                    i += 3;
                }
                _ => {
                    line.code.push(c);
                    i += 1;
                }
            }
        }
        // A docstring line inside a comment that runs on: its tags count line by line.
        if depth > 0 && doc {
            line.tags.extend(tags_of(&comment_text));
        }
        line.in_doc = had_comment && line.code.trim().is_empty();
        out.push(line);
    }
    out
}

/// Strip leading `@[…]` attributes; `None` if one doesn't close on this line.
fn strip_attrs(mut s: &str) -> Option<&str> {
    loop {
        s = s.trim_start();
        let Some(rest) = s.strip_prefix("@[") else {
            return Some(s);
        };
        let mut depth = 1;
        let mut end = None;
        for (k, c) in rest.char_indices() {
            match c {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(k);
                        break;
                    }
                }
                _ => {}
            }
        }
        s = &rest[end? + 1..];
    }
}

fn first_word(s: &str) -> (&str, &str) {
    let s = s.trim_start();
    let end = s
        .find(|c: char| c.is_whitespace() || matches!(c, '(' | '[' | '{' | ':' | '⦃'))
        .unwrap_or(s.len());
    (&s[..end], &s[end..])
}

/// Skip a balanced `( … )` group at the start (`(priority := low)`).
fn skip_group(s: &str) -> &str {
    let s = s.trim_start();
    if !s.starts_with('(') {
        return s;
    }
    let mut depth = 0;
    for (k, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return &s[k + 1..];
                }
            }
            _ => {}
        }
    }
    ""
}

fn clean_name(n: &str) -> String {
    n.replace(['«', '»'], "")
}

/// What a line of code starts.
enum Item {
    Decl {
        kind: String,
        name: Option<String>,
    },
    Namespace(Vec<String>),
    Section,
    End(usize),
    /// Only attributes and modifiers: the declaration's header continues below.
    Prefix,
    /// Another command at the start of a line (`open`, `variable`, `#eval`, …).
    Command,
    Other,
}

fn item(code: &str) -> Item {
    let Some(mut s) = strip_attrs(code) else {
        return Item::Prefix;
    };
    let mut prefixed = s.len() != code.trim_start().len();
    loop {
        let (w, rest) = first_word(s);
        if MODIFIERS.contains(&w) {
            s = strip_attrs(rest).unwrap_or("");
            prefixed = true;
            continue;
        }
        if KINDS.contains(&w) {
            let mut rest = rest;
            if w == "instance" {
                rest = skip_group(rest);
            }
            let (name, _) = first_word(rest);
            let named = !name.is_empty() && !name.starts_with(['[', '(', '{', ':', '⦃', '⟨']);
            let name = named.then(|| clean_name(name));
            return Item::Decl {
                kind: w.to_owned(),
                name,
            };
        }
        return match w {
            "namespace" => Item::Namespace(
                first_word(rest)
                    .0
                    .split('.')
                    .filter(|p| !p.is_empty())
                    .map(clean_name)
                    .collect(),
            ),
            "section" | "mutual" => Item::Section,
            "end" if !prefixed => {
                let n = first_word(rest).0;
                Item::End(if n.is_empty() {
                    1
                } else {
                    n.split('.').count()
                })
            }
            "" if prefixed => Item::Prefix,
            _ if prefixed => Item::Other,
            "open" | "variable" | "universe" | "set_option" | "import" | "attribute"
            | "example" | "axiom" | "opaque" | "notation" | "infix" | "infixl" | "infixr"
            | "prefix" | "postfix" | "macro" | "syntax" | "macro_rules" | "elab" => Item::Command,
            w if w.starts_with('#') => Item::Command,
            _ => Item::Other,
        };
    }
}

/// The declarations of one `.lean` file (`file`: its path in the companion).
pub fn scan(file: &str, text: &str) -> Vec<LeanDecl> {
    let lines = lines(text);
    // Open scopes, each with the namespace components it adds (none for a section).
    let mut scopes: Vec<Vec<String>> = Vec::new();
    let mut out: Vec<LeanDecl> = Vec::new();
    // Where the lines that lead up to the next declaration (docstring, tags, attributes)
    // start, and the tags they carry.
    let mut lead: Option<usize> = None;
    let mut tags: Vec<String> = Vec::new();
    // Lines that end the previous declaration: a command or declaration at the start of
    // a line, or a lead.
    let mut bounds: Vec<usize> = Vec::new();
    for (n, l) in lines.iter().enumerate() {
        let code = l.code.trim_end();
        if code.trim().is_empty() {
            if !l.in_doc && l.tags.is_empty() {
                // A blank line: what leads up to a declaration starts after it.
                lead = None;
            } else if (l.col0 && !l.cont) || (l.cont && lead.is_some()) {
                // A comment at the start of a line, or the rest of one: indented
                // comments are inside a body.
                lead.get_or_insert(n);
                tags.extend(l.tags.iter().cloned());
            }
            continue;
        }
        let at_start = !code.starts_with([' ', '\t']);
        tags.extend(l.tags.iter().cloned());
        match item(code) {
            Item::Decl { kind, name } => {
                let start = lead.take().unwrap_or(n);
                bounds.push(start);
                let decl_tags = std::mem::take(&mut tags);
                let Some(name) = name else { continue };
                let full = match name.strip_prefix("_root_.") {
                    Some(n) => n.to_owned(),
                    None => {
                        let mut parts: Vec<&str> =
                            scopes.iter().flatten().map(String::as_str).collect();
                        parts.push(&name);
                        parts.join(".")
                    }
                };
                out.push(LeanDecl {
                    name: full,
                    kind,
                    file: file.to_owned(),
                    line: n as u32 + 1,
                    start: start as u32 + 1,
                    end: n as u32 + 1,
                    paper: decl_tags,
                });
            }
            Item::Prefix => {
                lead.get_or_insert(n);
            }
            other => {
                if let Some(k) = lead.take() {
                    bounds.push(k);
                }
                tags.clear();
                match other {
                    Item::Namespace(parts) => {
                        bounds.push(n);
                        scopes.push(parts);
                    }
                    Item::Section => {
                        bounds.push(n);
                        scopes.push(vec![]);
                    }
                    Item::End(k) => {
                        bounds.push(n);
                        // `end A.B` closes what added A and B; `end` one scope.
                        let mut closed = 0;
                        while let Some(s) = scopes.pop() {
                            closed += s.len().max(1);
                            if closed >= k {
                                break;
                            }
                        }
                    }
                    Item::Command if at_start => bounds.push(n),
                    _ => {}
                }
            }
        }
    }
    bounds.push(lines.len());
    bounds.sort_unstable();
    // Each declaration runs to the line before the next bound, less trailing blanks.
    for d in &mut out {
        let header = d.line as usize - 1;
        let next = bounds
            .iter()
            .copied()
            .find(|&b| b > header)
            .unwrap_or(lines.len());
        let mut end = next;
        while end > header + 1 && lines[end - 1].code.trim().is_empty() && !lines[end - 1].in_doc {
            end -= 1;
        }
        d.end = end as u32;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<String> {
        scan("A.lean", text).into_iter().map(|d| d.name).collect()
    }

    #[test]
    fn namespaces_sections_and_full_names() {
        let src = "\
import Mathlib.Tactic
open Nat

namespace Boxes

theorem small_fits : True := trivial

section Helpers
variable (n : Nat)
lemma helper : n = n := rfl
end Helpers

namespace Inner.Deep
def size : Nat := 3
end Inner.Deep

theorem Thing.bar : True := trivial
theorem _root_.top_level : True := trivial
end Boxes

def outside := 1
";
        assert_eq!(
            names(src),
            [
                "Boxes.small_fits",
                "Boxes.helper",
                "Boxes.Inner.Deep.size",
                "Boxes.Thing.bar",
                "top_level",
                "outside"
            ]
        );
    }

    #[test]
    fn comments_docstrings_attributes_and_modifiers() {
        let src = "\
/- A comment with a fake
   theorem fake : True := trivial
   /- nested -/ still inside
   def fake2 := 1 -/
/-! Module doc: def fake3 := 1 -/
namespace Boxes
-- theorem fake4 : True := trivial

/-- The main lemma.
paper: lemma-2.1 -/
@[simp] theorem holds : 1 = 1 := rfl

-- paper: Theorem 3, def-1.1
@[simp, norm_cast]
private noncomputable def chosen : Nat := 0

protected abbrev Short := Nat
structure Box where
  size : Nat
instance : Inhabited Box := ⟨⟨0⟩⟩
instance (priority := low) boxInh : Inhabited Box := ⟨⟨1⟩⟩
noncomputable instance namedInst : Inhabited Nat := ⟨0⟩
def str := \"-- not a comment /- either\"
theorem after_string : True := trivial
end Boxes
";
        let ds = scan("Boxes/Main.lean", src);
        let got: Vec<(&str, &str)> = ds
            .iter()
            .map(|d| (d.name.as_str(), d.kind.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("Boxes.holds", "theorem"),
                ("Boxes.chosen", "def"),
                ("Boxes.Short", "abbrev"),
                ("Boxes.Box", "structure"),
                ("Boxes.boxInh", "instance"),
                ("Boxes.namedInst", "instance"),
                ("Boxes.str", "def"),
                ("Boxes.after_string", "theorem"),
            ]
        );
        assert_eq!(ds[0].paper, ["lemma-2.1"]);
        assert_eq!(ds[0].line, 11);
        assert_eq!(ds[0].start, 9, "from its docstring");
        assert_eq!(ds[0].end, 11);
        assert_eq!(ds[1].paper, ["Theorem 3", "def-1.1"]);
        assert_eq!((ds[1].start, ds[1].line), (13, 15));
        assert_eq!(
            (ds[3].line, ds[3].end),
            (18, 19),
            "a structure with its field"
        );
        assert!(ds[2].paper.is_empty());
        assert_eq!(ds[0].file, "Boxes/Main.lean");
    }

    #[test]
    fn bodies_run_to_the_next_item_and_mutual_blocks_end() {
        let src = "\
def f : Nat → Nat
| 0 => 1
| n + 1 => f n

termination_by n => n

mutual
def even : Nat → Bool
  | 0 => true
  | n + 1 => odd n
def odd : Nat → Bool
  | 0 => false
  | n + 1 => even n
end

/-- doc -/
theorem t : True := by
  -- paper: not-a-tag-of-the-next
  trivial
theorem u : True := trivial
";
        let ds = scan("F.lean", src);
        let spans: Vec<(&str, u32, u32)> = ds
            .iter()
            .map(|d| (d.name.as_str(), d.line, d.end))
            .collect();
        assert_eq!(
            spans,
            [
                ("f", 1, 5),
                ("even", 8, 10),
                ("odd", 11, 13),
                ("t", 17, 19),
                ("u", 20, 20)
            ]
        );
        assert!(
            ds[4].paper.is_empty(),
            "a tag inside a proof belongs to no one"
        );
    }
}
