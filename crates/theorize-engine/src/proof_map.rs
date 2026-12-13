//! The proof map of a paper (product design §14.4): which statements depend on which,
//! and how a statement map is updated when its LaTeX source is read again.
//!
//! - **Dependencies** are found in a statement's text and its proof: references to the
//!   labels of other statements (`\ref`, `\cref`, `\eqref`, `\autoref`, …) and mentions
//!   by name and number ("by Lemma 2.1", "Theorems 3 and 4", "(4)" for an equation the
//!   paper numbers 4). Sections are never dependencies. The reader's edits are kept
//!   apart (`depends_added`, `depends_removed`), so a later automatic fill keeps them.
//! - **Merging** a new reading of the source into a map keeps ids, read marks, pages
//!   and the reader's edits. A statement is matched by its `\label`, then by its text
//!   (unchanged statements keep their id even when renumbered), then by kind and
//!   number.

use std::collections::{BTreeMap, HashMap, HashSet};
use theorize_schema::papers::{Statement, StatementOrigin};

use crate::latex_map;

/// How a statement is headed: `Lemma 2.1`, `Equation (4)`, `Section 2`.
pub fn heading(s: &Statement) -> String {
    let num = if s.number.is_empty() {
        String::new()
    } else if s.kind == "eq" {
        format!("({})", s.number)
    } else {
        s.number.clone()
    };
    [s.name.as_str(), num.as_str()]
        .iter()
        .filter(|x| !x.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Kinds that are never dependencies (a statement doesn't rest on a section).
fn is_section(s: &Statement) -> bool {
    matches!(s.kind.as_str(), "section" | "chapter")
}

/// Kinds that assert nothing, so are never "relied on": definitions, notation and
/// sections.
pub fn asserts_nothing(s: &Statement) -> bool {
    is_section(s) || matches!(s.kind.as_str(), "def" | "notation")
}

/// A mention's word, as a statement name: `Lemmas` → `lemma`, `Thm.` → `theorem`.
fn name_of(word: &str) -> String {
    let w = word.to_lowercase();
    let w = w.trim_end_matches('.');
    let canon = match w {
        "thm" | "thms" => "theorem",
        "lem" | "lems" => "lemma",
        "prop" | "props" => "proposition",
        "cor" | "cors" => "corollary",
        "def" | "defs" | "defn" | "defns" | "dfn" => "definition",
        "eq" | "eqs" | "eqn" | "eqns" => "equation",
        "conj" => "conjecture",
        "corollaries" => "corollary",
        _ => w,
    };
    canon.to_owned()
}

/// Statement numbers written after a name at `i`: `2.1`, `(4)`, `2.1 and 2.3`,
/// `3, 4 and 5`, `2.1--2.3` (both ends).
fn numbers_at(t: &str, mut i: usize) -> Vec<String> {
    let b = t.as_bytes();
    let mut out = Vec::new();
    let skip = |i: &mut usize| {
        while *i < b.len() {
            if b[*i].is_ascii_whitespace() || b[*i] == b'~' {
                *i += 1;
            } else if t[*i..].starts_with("\\ ") || t[*i..].starts_with("\\,") {
                *i += 2;
            } else {
                break;
            }
        }
    };
    loop {
        skip(&mut i);
        let paren = b.get(i) == Some(&b'(');
        let start = if paren { i + 1 } else { i };
        let mut j = start;
        // An appendix number may start with a letter (`A.1`), any other with a digit.
        let first_ok = match b.get(j) {
            Some(c) if c.is_ascii_digit() => true,
            Some(c) if c.is_ascii_uppercase() => {
                b.get(j + 1) == Some(&b'.') && b.get(j + 2).is_some_and(|d| d.is_ascii_digit())
            }
            _ => false,
        };
        if !first_ok {
            break;
        }
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'.') {
            j += 1;
        }
        let n = t[start..j].trim_end_matches('.');
        if paren && b.get(j) != Some(&b')') {
            break;
        }
        out.push(n.to_owned());
        i = if paren { j + 1 } else { j };
        // A list or a range goes on.
        let mut k = i;
        skip(&mut k);
        let rest = &t[k..];
        let sep = [",", "and ", "or ", "&", "--", "–", "-", "\\&"]
            .iter()
            .find(|s| rest.starts_with(**s));
        match sep {
            Some(s) => {
                i = k + s.len();
                // `, and`
                let mut m = i;
                skip(&mut m);
                if t[m..].starts_with("and ") {
                    i = m + 4;
                }
            }
            None => break,
        }
    }
    out
}

/// The ids of the statements `text` mentions by name and number, or (equations) by a
/// bare `(4)`. `by_name` maps (lowercase name, number) to an id; `eqs` maps an
/// equation's number to its id.
fn mentions(
    text: &str,
    by_name: &HashMap<(String, String), String>,
    names: &HashSet<String>,
    eqs: &HashMap<String, String>,
) -> Vec<String> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_alphabetic()
            && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'\\'))
        {
            let mut j = i;
            while j < b.len() && b[j].is_ascii_alphabetic() {
                j += 1;
            }
            let mut word_end = j;
            if b.get(j) == Some(&b'.') {
                word_end = j + 1;
            }
            let name = name_of(&text[i..word_end]);
            let singular = name.strip_suffix('s').map(str::to_owned);
            let name = if names.contains(&name) {
                Some(name)
            } else {
                singular.filter(|s| names.contains(s))
            };
            if let Some(name) = name {
                for n in numbers_at(text, word_end) {
                    if let Some(id) = by_name.get(&(name.clone(), n.to_lowercase())) {
                        out.push(id.clone());
                    }
                }
            }
            i = j;
            continue;
        }
        if c == b'(' {
            let before_ok = i == 0 || {
                let p = b[i - 1];
                !(p.is_ascii_alphanumeric() || matches!(p, b'\\' | b'_' | b'^' | b')' | b'}'))
            };
            if before_ok
                && let Some(close) = text[i + 1..].find(')')
                && close <= 12
            {
                let n = &text[i + 1..i + 1 + close];
                if let Some(id) = eqs.get(&n.to_lowercase()) {
                    out.push(id.clone());
                }
            }
        }
        i += 1;
    }
    out
}

/// The dependencies found for each statement (by index): from its text and its proof
/// (`proofs`, by id), in the order they appear, without repeats or itself.
pub fn auto_dependencies(
    statements: &[Statement],
    proofs: &BTreeMap<String, String>,
) -> Vec<Vec<String>> {
    let targets = || statements.iter().filter(|s| !is_section(s));
    let by_label: HashMap<&str, &str> = targets()
        .filter_map(|s| Some((s.label.as_deref()?, s.id.as_str())))
        .collect();
    let mut by_name = HashMap::new();
    let mut names = HashSet::new();
    let mut eqs = HashMap::new();
    for s in targets().filter(|s| !s.number.is_empty()) {
        let name = s.name.to_lowercase();
        by_name
            .entry((name.clone(), s.number.to_lowercase()))
            .or_insert_with(|| s.id.clone());
        names.insert(name);
        if s.kind == "eq" {
            eqs.entry(s.number.to_lowercase())
                .or_insert_with(|| s.id.clone());
        }
    }
    statements
        .iter()
        .map(|s| {
            let mut text = s.text.clone();
            if let Some(p) = proofs.get(&s.id) {
                text.push('\n');
                text.push_str(p);
            }
            let mut out: Vec<String> = Vec::new();
            let found = latex_map::refs_in(&text)
                .into_iter()
                .filter_map(|l| by_label.get(l.as_str()).map(|id| (*id).to_owned()))
                .chain(mentions(&text, &by_name, &names, &eqs));
            for id in found {
                if id != s.id && !out.contains(&id) {
                    out.push(id);
                }
            }
            out
        })
        .collect()
}

/// Fill `depends_on` of the statements `which` picks: what is found automatically,
/// less what the reader removed, plus what the reader added.
pub fn fill(
    statements: &mut [Statement],
    proofs: &BTreeMap<String, String>,
    which: impl Fn(&Statement) -> bool,
) {
    let auto = auto_dependencies(statements, proofs);
    for (s, found) in statements.iter_mut().zip(auto) {
        if !which(s) {
            continue;
        }
        let mut deps: Vec<String> = found
            .into_iter()
            .filter(|d| !s.depends_removed.contains(d))
            .collect();
        for a in &s.depends_added {
            if !deps.contains(a) {
                deps.push(a.clone());
            }
        }
        s.depends_on = deps;
    }
    tidy(statements);
}

/// Drop dependencies on statements that aren't in the map, and on themselves.
pub fn tidy(statements: &mut [Statement]) {
    let ids: HashSet<String> = statements.iter().map(|s| s.id.clone()).collect();
    for s in statements.iter_mut() {
        let id = s.id.clone();
        let keep = |d: &String| *d != id && ids.contains(d);
        s.depends_on.retain(keep);
        s.depends_added.retain(keep);
        s.depends_removed.retain(|d| *d != id);
    }
}

/// The reader adds (or removes) `s`'s dependency on `on`.
pub fn set_dependency(s: &mut Statement, on: &str, add: bool) {
    let on = on.to_owned();
    if add {
        s.depends_removed.retain(|d| *d != on);
        if !s.depends_on.contains(&on) {
            s.depends_on.push(on.clone());
            s.depends_added.push(on);
        }
    } else {
        let had = s.depends_on.contains(&on);
        s.depends_on.retain(|d| *d != on);
        if s.depends_added.contains(&on) {
            s.depends_added.retain(|d| *d != on);
        } else if had && !s.depends_removed.contains(&on) {
            s.depends_removed.push(on);
        }
    }
}

/// A statement's id changed: follow it in every dependency list.
pub fn rename(statements: &mut [Statement], from: &str, to: &str) {
    for s in statements.iter_mut() {
        for list in [
            &mut s.depends_on,
            &mut s.depends_added,
            &mut s.depends_removed,
        ] {
            for d in list.iter_mut() {
                if d == from {
                    *d = to.to_owned();
                }
            }
        }
    }
}

/// The ids other statements depend on directly.
pub fn depended_on(statements: &[Statement]) -> HashSet<&str> {
    statements
        .iter()
        .flat_map(|s| {
            s.depends_on
                .iter()
                .filter(move |d| **d != s.id)
                .map(String::as_str)
        })
        .collect()
}

/// A new reading of a paper's source merged into its map.
#[derive(Debug, Clone, Default)]
pub struct Merged {
    pub statements: Vec<Statement>,
    /// Ids of statements new to the map.
    pub added: Vec<String>,
    /// Statements of the old map no longer in the source.
    pub removed: Vec<Statement>,
    /// Ids of the reader's statements that took the source's text.
    pub merged: Vec<String>,
    /// The new reading's ids, as they are in the merged map (for its proofs).
    pub ids: HashMap<String, String>,
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `o` (in the map) and `n` (newly read) are the same statement, by the test of
/// merge pass `pass`: 0 its label, 1 its unchanged text, 2 its kind and number.
fn same(pass: usize, o: &Statement, n: &Statement) -> bool {
    match pass {
        0 => o.label.is_some() && o.label == n.label,
        1 => o.kind == n.kind && !n.text.trim().is_empty() && squash(&o.text) == squash(&n.text),
        _ => {
            o.kind == n.kind
                && !n.number.is_empty()
                && o.number.to_lowercase() == n.number.to_lowercase()
        }
    }
}

/// Merge `fresh` (a new reading of the source, with its own ids) into `old`.
///
/// A matched statement keeps its id, read mark, page and the reader's dependency
/// edits. Its content comes from the source, except a statement the reader edited
/// (`origin = reader`), which is kept as the reader left it, unless `take_source`
/// (adding source to a paper whose map the reader made by hand). An old statement
/// from the source that isn't matched is removed; one the reader added is kept, after
/// the statement it followed.
pub fn merge(old: &[Statement], fresh: Vec<Statement>, take_source: bool) -> Merged {
    let mut matched: Vec<Option<usize>> = vec![None; fresh.len()];
    let mut used = vec![false; old.len()];
    for pass in 0..3 {
        for (k, n) in fresh.iter().enumerate() {
            if matched[k].is_some() {
                continue;
            }
            if let Some(j) = (0..old.len()).find(|&j| !used[j] && same(pass, &old[j], n)) {
                used[j] = true;
                matched[k] = Some(j);
            }
        }
    }
    let mut out = Merged::default();
    let mut taken: HashSet<String> = matched
        .iter()
        .flatten()
        .map(|&j| old[j].id.clone())
        .collect();
    // Where each old statement went, for placing the reader's own after them.
    let mut placed: HashMap<usize, usize> = HashMap::new();
    for (k, n) in fresh.into_iter().enumerate() {
        let fresh_id = n.id.clone();
        let s = match matched[k] {
            Some(j) => {
                let o = &old[j];
                placed.insert(j, out.statements.len());
                let mut s = if o.origin == StatementOrigin::Reader && !take_source {
                    let mut s = o.clone();
                    if s.label.is_none() {
                        s.label = n.label;
                    }
                    s
                } else {
                    if o.origin == StatementOrigin::Reader {
                        out.merged.push(o.id.clone());
                    }
                    Statement {
                        id: o.id.clone(),
                        read: o.read,
                        page: n.page.or(o.page),
                        depends_on: o.depends_on.clone(),
                        depends_added: o.depends_added.clone(),
                        depends_removed: o.depends_removed.clone(),
                        ..n
                    }
                };
                s.id = o.id.clone();
                s
            }
            None => {
                let mut s = n;
                if taken.contains(&s.id) {
                    let base = s.id.clone();
                    s.id = (2..)
                        .map(|k| format!("{base}-{k}"))
                        .find(|c| !taken.contains(c))
                        .expect("an id is free");
                }
                out.added.push(s.id.clone());
                s
            }
        };
        taken.insert(s.id.clone());
        out.ids.insert(fresh_id, s.id.clone());
        out.statements.push(s);
    }
    // The reader's statements the source doesn't have, after the one they followed.
    let mut inserts: Vec<(usize, Statement)> = Vec::new();
    for (j, o) in old.iter().enumerate() {
        if used[j] {
            continue;
        }
        if o.origin == StatementOrigin::Latex {
            out.removed.push(o.clone());
            continue;
        }
        let at = (0..j)
            .rev()
            .find_map(|p| placed.get(&p).map(|&q| q + 1))
            .unwrap_or(0);
        inserts.push((at, o.clone()));
        placed.insert(j, at);
    }
    // Insert from the back so earlier positions stay right; keep their order.
    for (at, s) in inserts.into_iter().rev() {
        let at = at.min(out.statements.len());
        out.statements.insert(at, s);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(id: &str, name: &str, number: &str, text: &str) -> Statement {
        Statement {
            id: id.into(),
            kind: latex_map::kind_of(name),
            name: name.into(),
            number: number.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn mentions_by_name_number_and_equation() {
        let all = vec![
            st(
                "lemma-2.1",
                "Lemma",
                "2.1",
                "Lemma 2.1. Small things are small.",
            ),
            st("lemma-2.3", "Lemma", "2.3", "A box is a box."),
            st("eq-4", "Equation", "4", "x = y"),
            st("section-2", "Section", "2", "Setup"),
            st(
                "theorem-3",
                "Theorem",
                "3",
                "By Lemma 2.1 and (4), and Lemmas 2.1, 2.3 as in Section 2, f(4) holds; Lemma 2.10 too.",
            ),
            st(
                "cor-4",
                "Corollary",
                "4",
                "Theorem 3 implies Thm. 3 and Eq. (4).",
            ),
        ];
        let deps = auto_dependencies(&all, &BTreeMap::new());
        // Its own heading isn't a dependency.
        assert!(deps[0].is_empty());
        // `f(4)` isn't equation (4); Lemma 2.10 isn't Lemma 2.1; sections aren't.
        assert_eq!(deps[4], ["lemma-2.1", "eq-4", "lemma-2.3"]);
        assert_eq!(deps[5], ["theorem-3", "eq-4"]);
    }

    #[test]
    fn references_in_text_and_proof() {
        let mut a = st("lemma-1", "Lemma", "1", "");
        a.label = Some("lem:a".into());
        let mut b = st("eq-1", "Equation", "1", "");
        b.label = Some("eq:b".into());
        let mut c = st("theorem-2", "Theorem", "2", "As in \\eqref{eq:b}.");
        c.label = Some("thm:c".into());
        let all = vec![a, b, c];
        let mut proofs = BTreeMap::new();
        proofs.insert(
            "theorem-2".to_owned(),
            "Apply \\cref{lem:a,eq:b} and \\ref{thm:c} and \\ref{nowhere}.".to_owned(),
        );
        let deps = auto_dependencies(&all, &proofs);
        assert_eq!(deps[2], ["eq-1", "lemma-1"]);
    }

    #[test]
    fn reader_edits_survive_a_refill() {
        let mut all = vec![
            st("lemma-1", "Lemma", "1", ""),
            st("lemma-2", "Lemma", "2", ""),
            st("theorem-3", "Theorem", "3", "By Lemma 1 and Lemma 2."),
        ];
        fill(&mut all, &BTreeMap::new(), |_| true);
        assert_eq!(all[2].depends_on, ["lemma-1", "lemma-2"]);
        set_dependency(&mut all[2], "lemma-2", false);
        set_dependency(&mut all[0], "lemma-2", true);
        fill(&mut all, &BTreeMap::new(), |_| true);
        assert_eq!(all[2].depends_on, ["lemma-1"]);
        assert_eq!(all[2].depends_removed, ["lemma-2"]);
        assert_eq!(all[0].depends_on, ["lemma-2"]);
        // Adding back what was removed clears the removal.
        set_dependency(&mut all[2], "lemma-2", true);
        assert!(all[2].depends_removed.is_empty());
        fill(&mut all, &BTreeMap::new(), |_| true);
        assert_eq!(all[2].depends_on, ["lemma-1", "lemma-2"]);
        // Removing one the reader added forgets it.
        set_dependency(&mut all[0], "lemma-2", false);
        assert!(all[0].depends_added.is_empty() && all[0].depends_removed.is_empty());
        rename(&mut all, "lemma-1", "lemma-one");
        assert_eq!(all[2].depends_on, ["lemma-one", "lemma-2"]);
    }

    #[test]
    fn merging_keeps_ids_reads_and_the_readers_statements() {
        let mut a = st("lemma-1", "Lemma", "1", "Old text.");
        a.label = Some("lem:a".into());
        a.read = true;
        let b = st("lemma-2", "Lemma", "2", "Unchanged.");
        let gone = st("lemma-3", "Lemma", "3", "Gone.");
        let mut mine = st("remark-9", "Remark", "9", "My note.");
        mine.origin = StatementOrigin::Reader;
        let mut edited = st("theorem-4", "Theorem", "4", "As I corrected it.");
        edited.origin = StatementOrigin::Reader;
        edited.number = "4'".into();
        edited.label = Some("thm:d".into());
        let old = vec![a, b, mine, gone, edited];

        let mut na = st("lemma-2", "Lemma", "2", "New text.");
        na.label = Some("lem:a".into());
        let nn = st("lemma-1", "Lemma", "1", "Brand new.");
        let nb = st("lemma-3", "Lemma", "3", "Unchanged.");
        let mut nd = st("theorem-4", "Theorem", "4", "Source text.");
        nd.label = Some("thm:d".into());
        let m = merge(&old, vec![nn, na, nb, nd], false);
        let ids: Vec<&str> = m.statements.iter().map(|s| s.id.as_str()).collect();
        // The new lemma takes a free id; the renumbered ones keep theirs.
        assert_eq!(
            ids,
            ["lemma-1-2", "lemma-1", "lemma-2", "remark-9", "theorem-4"]
        );
        assert_eq!(m.added, ["lemma-1-2"]);
        assert_eq!(m.removed.len(), 1);
        assert_eq!(m.removed[0].id, "lemma-3");
        let a = &m.statements[1];
        assert!(a.read);
        assert_eq!((a.number.as_str(), a.text.as_str()), ("2", "New text."));
        assert_eq!(m.statements[2].number, "3");
        // The reader's correction stands.
        assert_eq!(m.statements[4].number, "4'");
        assert_eq!(m.ids["lemma-2"], "lemma-1");

        // Adding source to a hand-made map: matched by kind and number, text from it.
        let mut hand = st("lemma-1", "Lemma", "1", "Lemma 1. Selected in the PDF.");
        hand.origin = StatementOrigin::Reader;
        hand.read = true;
        hand.page = Some(2);
        let m = merge(
            &[hand],
            vec![st("lemma-1", "Lemma", "1", "\\label{x} From source.")],
            true,
        );
        assert_eq!(m.merged, ["lemma-1"]);
        let s = &m.statements[0];
        assert_eq!(
            (s.origin, s.read, s.page),
            (StatementOrigin::Latex, true, Some(2))
        );
        assert!(s.text.contains("From source"));
    }

    #[test]
    fn headings() {
        assert_eq!(heading(&st("eq-4", "Equation", "4", "")), "Equation (4)");
        assert_eq!(heading(&st("lemma-2.1", "Lemma", "2.1", "")), "Lemma 2.1");
        assert_eq!(heading(&st("remark-u1", "Remark", "", "")), "Remark");
    }
}
