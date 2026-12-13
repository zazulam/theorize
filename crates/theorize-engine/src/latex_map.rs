//! A paper's statement map from its LaTeX source (product design §14.4).
//!
//! Finds the main file, inlines `\input`, `\include` and local packages, then reads
//! - theorem-like environments: those `\newtheorem` (or `\declaretheorem`) declares,
//!   with shared counters (`\newtheorem{lemma}[theorem]{Lemma}`) and numbering within
//!   a section (`\newtheorem{theorem}{Theorem}[section]`), and the usual names
//!   (`theorem`, `lemma`, `definition`, …) when a class or package declares them out
//!   of sight;
//! - numbered equations (`equation`, `align`, `gather`, `multline`, `eqnarray`, …,
//!   with `\nonumber`, `\tag`, `subequations` and `\numberwithin`);
//! - chapters, sections and subsections, and `\appendix`.
//!
//! Numbers are computed as LaTeX would for the common cases. Macros that hide an
//! environment (`\newcommand\be{\begin{equation}}`) and custom `\the…` counters aren't
//! followed: the reader corrects those numbers. Statement text is the source,
//! verbatim (comments included).

use std::collections::{BTreeMap, HashMap, HashSet};
use theorize_schema::papers::{Statement, StatementOrigin};

/// The longest chain of `\input`s followed.
const MAX_DEPTH: usize = 16;
/// The most text a paper's source may expand to.
const MAX_TEXT: usize = 16 * 1024 * 1024;

/// The main file among a source's files (relative path → text): the one with
/// `\documentclass` and `\begin{document}`, preferring `main.tex`, then the largest.
pub fn find_main(files: &BTreeMap<String, String>) -> Option<String> {
    let tex: Vec<(&String, &String)> = files.iter().filter(|(p, _)| p.ends_with(".tex")).collect();
    let score = |p: &str, t: &str| {
        let code = strip_comments(t);
        (
            code.contains("\\documentclass"),
            code.contains("\\begin{document}"),
            matches!(p, "main.tex" | "paper.tex" | "ms.tex"),
            t.len(),
        )
    };
    tex.iter()
        .max_by_key(|(p, t)| score(p, t))
        .filter(|(p, t)| tex.len() == 1 || score(p, t).0 || score(p, t).1)
        .map(|(p, _)| (*p).clone())
}

/// The main file's text with `\input{…}`, `\include{…}`, `\subfile{…}` and
/// `\usepackage{…}` of a package in the source inlined.
pub fn expand(main: &str, files: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let mut seen = HashSet::new();
    expand_into(main, files, 0, &mut seen, &mut out);
    out
}

fn lookup<'a>(
    name: &str,
    ext: &str,
    files: &'a BTreeMap<String, String>,
) -> Option<(String, &'a String)> {
    let name = name.trim().trim_start_matches("./");
    let with = if name.ends_with(ext) {
        name.to_owned()
    } else {
        format!("{name}{ext}")
    };
    for cand in [with.as_str(), name] {
        if let Some(t) = files.get(cand) {
            return Some((cand.to_owned(), t));
        }
    }
    None
}

fn expand_into(
    path: &str,
    files: &BTreeMap<String, String>,
    depth: usize,
    seen: &mut HashSet<String>,
    out: &mut String,
) {
    let Some(text) = files.get(path) else { return };
    if depth > MAX_DEPTH || !seen.insert(path.to_owned()) {
        return;
    }
    let b = text.as_bytes();
    let mut i = 0;
    let mut copied = 0;
    while i < b.len() {
        match b[i] {
            b'%' => i = line_end(text, i),
            b'\\' => {
                let (name, after) = command(text, i);
                let file_cmd = matches!(
                    name,
                    "input" | "include" | "subfile" | "usepackage" | "RequirePackage"
                );
                if !file_cmd {
                    i = after;
                    continue;
                }
                let mut j = skip_ws(text, after);
                if text[j..].starts_with('[') {
                    j = read_opt(text, j).map_or(j, |(_, e)| skip_ws(text, e));
                }
                let (args, end) = match read_group(text, j) {
                    Some((g, e)) => (g.to_owned(), e),
                    // `\input file` without braces.
                    None if name == "input" => {
                        let e = text[j..]
                            .find(|c: char| c.is_whitespace() || c == '}' || c == '%')
                            .map_or(text.len(), |k| j + k);
                        (text[j..e].to_owned(), e)
                    }
                    None => {
                        i = after;
                        continue;
                    }
                };
                let ext = if matches!(name, "usepackage" | "RequirePackage") {
                    ".sty"
                } else {
                    ".tex"
                };
                let mut inlined = String::new();
                for a in args.split(',') {
                    if let Some((p, _)) = lookup(a, ext, files) {
                        let mut sub = String::new();
                        expand_into(&p, files, depth + 1, seen, &mut sub);
                        inlined.push_str(&sub);
                        inlined.push('\n');
                    }
                }
                if inlined.is_empty() {
                    i = end;
                    continue;
                }
                out.push_str(&text[copied..i]);
                out.push_str(&inlined);
                copied = end;
                i = end;
                if out.len() > MAX_TEXT {
                    return;
                }
            }
            _ => i += 1,
        }
    }
    out.push_str(&text[copied..]);
    seen.remove(path);
}

/// The text without `%` comments (for detection, not for statement text).
fn strip_comments(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for line in t.lines() {
        let b = line.as_bytes();
        let mut cut = b.len();
        let mut k = 0;
        while k < b.len() {
            if b[k] == b'\\' {
                k += 2;
                continue;
            }
            if b[k] == b'%' {
                cut = k;
                break;
            }
            k += 1;
        }
        out.push_str(&line[..cut]);
        out.push('\n');
    }
    out
}

fn line_end(t: &str, i: usize) -> usize {
    t[i..].find('\n').map_or(t.len(), |k| i + k + 1)
}

fn skip_ws(t: &str, mut i: usize) -> usize {
    let b = t.as_bytes();
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// The command starting at `i` (a `\`): its name (letters, or one other character,
/// with a trailing `*` kept) and where it ends.
fn command(t: &str, i: usize) -> (&str, usize) {
    let b = t.as_bytes();
    let mut j = i + 1;
    if j >= b.len() {
        return ("", j);
    }
    if b[j].is_ascii_alphabetic() || b[j] == b'@' {
        while j < b.len() && (b[j].is_ascii_alphabetic() || b[j] == b'@') {
            j += 1;
        }
        if j < b.len() && b[j] == b'*' {
            j += 1;
        }
    } else {
        // One character (`\\`, `\%`, `\{`), which may be multi-byte.
        j += t[j..].chars().next().map_or(1, char::len_utf8);
    }
    (&t[i + 1..j], j)
}

/// `{…}` at `i` (after spaces): its content and the index after `}`.
fn read_group(t: &str, i: usize) -> Option<(&str, usize)> {
    read_delimited(t, skip_ws(t, i), b'{', b'}')
}

/// `[…]` at `i`: its content and the index after `]`.
fn read_opt(t: &str, i: usize) -> Option<(&str, usize)> {
    read_delimited(t, i, b'[', b']')
}

fn read_delimited(t: &str, i: usize, open: u8, close: u8) -> Option<(&str, usize)> {
    let b = t.as_bytes();
    if b.get(i) != Some(&open) {
        return None;
    }
    let mut depth = 0usize;
    let mut braces = 0usize;
    let mut k = i;
    while k < b.len() {
        match b[k] {
            b'\\' => {
                k += 2;
                continue;
            }
            b'%' => {
                k = line_end(t, k);
                continue;
            }
            c if open != b'{' && c == b'{' => braces += 1,
            c if open != b'{' && c == b'}' => braces = braces.saturating_sub(1),
            c if c == open && braces == 0 => depth += 1,
            c if c == close && braces == 0 => {
                depth -= 1;
                if depth == 0 {
                    return Some((&t[i + 1..k], k + 1));
                }
            }
            _ => {}
        }
        k += 1;
    }
    None
}

/// Where `\end{env}` closing the environment whose body starts at `from` begins, and
/// where it ends; nested environments of the same name are skipped.
fn find_end(t: &str, from: usize, env: &str) -> Option<(usize, usize)> {
    let b = t.as_bytes();
    let mut depth = 0usize;
    let mut k = from;
    while k < b.len() {
        match b[k] {
            b'%' => {
                k = line_end(t, k);
                continue;
            }
            b'\\' => {
                let (name, after) = command(t, k);
                if (name == "begin" || name == "end")
                    && let Some((e, end)) = read_group(t, after)
                    && e.trim() == env
                {
                    if name == "begin" {
                        depth += 1;
                    } else if depth == 0 {
                        return Some((k, end));
                    } else {
                        depth -= 1;
                    }
                    k = end;
                    continue;
                }
                k = after;
                continue;
            }
            _ => {}
        }
        k += 1;
    }
    None
}

/// The first `\label{…}` in `body` outside nested environments.
fn label_in(body: &str) -> Option<String> {
    let b = body.as_bytes();
    let mut depth = 0usize;
    let mut k = 0;
    while k < b.len() {
        match b[k] {
            b'%' => {
                k = line_end(body, k);
                continue;
            }
            b'\\' => {
                let (name, after) = command(body, k);
                match name {
                    "begin" => depth += 1,
                    "end" => depth = depth.saturating_sub(1),
                    "label" if depth == 0 => {
                        return read_group(body, after).map(|(l, _)| l.trim().to_owned());
                    }
                    _ => {}
                }
                k = after;
                continue;
            }
            _ => {}
        }
        k += 1;
    }
    None
}

/// Commands in `body` outside braces: whether it has any of `names`.
fn has_command(body: &str, names: &[&str]) -> bool {
    let b = body.as_bytes();
    let mut k = 0;
    while k < b.len() {
        match b[k] {
            b'%' => {
                k = line_end(body, k);
                continue;
            }
            b'\\' => {
                let (name, after) = command(body, k);
                if names.contains(&name) {
                    return true;
                }
                k = after;
                continue;
            }
            _ => {}
        }
        k += 1;
    }
    false
}

/// `\tag{X}` (or `\tag*{X}`) in a row.
fn tag_in(row: &str) -> Option<String> {
    let b = row.as_bytes();
    let mut k = 0;
    while k < b.len() {
        match b[k] {
            b'%' => {
                k = line_end(row, k);
                continue;
            }
            b'\\' => {
                let (name, after) = command(row, k);
                if name == "tag" || name == "tag*" {
                    return read_group(row, after).map(|(x, _)| x.trim().to_owned());
                }
                k = after;
                continue;
            }
            _ => {}
        }
        k += 1;
    }
    None
}

/// The rows of an alignment body: split at `\\` outside braces and nested environments.
fn rows(body: &str) -> Vec<&str> {
    let b = body.as_bytes();
    let mut out = Vec::new();
    let (mut braces, mut envs) = (0usize, 0usize);
    let mut start = 0;
    let mut k = 0;
    while k < b.len() {
        match b[k] {
            b'%' => {
                k = line_end(body, k);
                continue;
            }
            b'{' => braces += 1,
            b'}' => braces = braces.saturating_sub(1),
            b'\\' => {
                let (name, mut after) = command(body, k);
                match name {
                    "begin" => envs += 1,
                    "end" => envs = envs.saturating_sub(1),
                    "\\" if braces == 0 && envs == 0 => {
                        out.push(&body[start..k]);
                        // `\\*` and `\\[2pt]`
                        if body[after..].starts_with('*') {
                            after += 1;
                        }
                        let a = skip_ws(body, after);
                        if body[a..].starts_with('[') {
                            after = read_opt(body, a).map_or(after, |(_, e)| e);
                        }
                        start = after;
                    }
                    _ => {}
                }
                k = after;
                continue;
            }
            _ => {}
        }
        k += 1;
    }
    out.push(&body[start..]);
    out
}

/// A theorem-like environment.
#[derive(Debug, Clone)]
struct TheoremEnv {
    name: String,
    /// The counter it steps (its own, or a shared one); `None` when unnumbered.
    counter: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct Counter {
    value: u32,
    within: Option<String>,
    alph: bool,
}

/// Names a class or package often declares where we can't see it.
const DEFAULT_THEOREMS: &[(&str, &str)] = &[
    ("theorem", "Theorem"),
    ("thm", "Theorem"),
    ("lemma", "Lemma"),
    ("lem", "Lemma"),
    ("proposition", "Proposition"),
    ("prop", "Proposition"),
    ("corollary", "Corollary"),
    ("cor", "Corollary"),
    ("definition", "Definition"),
    ("defn", "Definition"),
    ("dfn", "Definition"),
    ("remark", "Remark"),
    ("rem", "Remark"),
    ("example", "Example"),
    ("conjecture", "Conjecture"),
    ("conj", "Conjecture"),
    ("claim", "Claim"),
    ("fact", "Fact"),
    ("observation", "Observation"),
    ("assumption", "Assumption"),
    ("hypothesis", "Hypothesis"),
    ("notation", "Notation"),
    ("exercise", "Exercise"),
    ("problem", "Problem"),
    ("question", "Question"),
];

/// Environments whose rows are numbered one by one.
const ALIGNS: &[&str] = &[
    "align", "gather", "eqnarray", "flalign", "alignat", "xalignat",
];
/// Environments numbered once.
const SINGLE: &[&str] = &["equation", "multline"];

/// The short kind used in ids for a statement's name: `Definition` → `def`,
/// `Lemma` → `lemma`, `Main Theorem` → `main-theorem`.
pub fn kind_of(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    match lower.as_str() {
        "definition" => return "def".into(),
        "equation" => return "eq".into(),
        _ => {}
    }
    let mut out = String::new();
    for c in lower.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_owned();
    if out.is_empty() {
        "statement".into()
    } else {
        out
    }
}

/// An anchor id: `<kind>-<number>` lowercased (`lemma-2.1`), with characters anchors
/// can't hold dropped.
pub fn statement_id(kind: &str, number: &str) -> String {
    let n: String = number
        .to_lowercase()
        .chars()
        .map(|c| if c.is_whitespace() { '-' } else { c })
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    let n = n.trim_matches(|c| c == '.' || c == '-');
    format!("{kind}-{n}")
}

struct Scan {
    counters: HashMap<String, Counter>,
    envs: HashMap<String, TheoremEnv>,
    out: Vec<Statement>,
    ids: HashSet<String>,
    unnumbered: HashMap<String, u32>,
    /// Inside `subequations`: the parent number and the rows so far.
    sub: Option<(String, u32)>,
    has_chapters: bool,
    /// The last theorem-like statement (an index into `out`): a proof belongs to it.
    last_theorem: Option<usize>,
    /// Proofs, by the id of the statement they prove.
    proofs: BTreeMap<String, String>,
}

impl Scan {
    fn new(has_chapters: bool) -> Scan {
        let mut counters = HashMap::new();
        let sect = |w: Option<&str>| Counter {
            within: w.map(str::to_owned),
            ..Default::default()
        };
        counters.insert("chapter".into(), sect(None));
        counters.insert("section".into(), sect(has_chapters.then_some("chapter")));
        counters.insert("subsection".into(), sect(Some("section")));
        counters.insert("subsubsection".into(), sect(Some("subsection")));
        counters.insert("equation".into(), sect(has_chapters.then_some("chapter")));
        Scan {
            counters,
            envs: HashMap::new(),
            out: Vec::new(),
            ids: HashSet::new(),
            unnumbered: HashMap::new(),
            sub: None,
            has_chapters,
            last_theorem: None,
            proofs: BTreeMap::new(),
        }
    }

    /// `\the<counter>`.
    fn the(&self, name: &str) -> String {
        let mut parts = Vec::new();
        let mut cur = Some(name.to_owned());
        let mut guard = 0;
        while let Some(n) = cur {
            guard += 1;
            let Some(c) = self.counters.get(&n) else {
                break;
            };
            parts.push(if c.alph {
                alph(c.value)
            } else {
                c.value.to_string()
            });
            cur = c.within.clone();
            if guard > 8 {
                break;
            }
        }
        parts.reverse();
        parts.join(".")
    }

    fn step(&mut self, name: &str) {
        if let Some(c) = self.counters.get_mut(name) {
            c.value += 1;
        } else {
            self.counters.insert(
                name.into(),
                Counter {
                    value: 1,
                    ..Default::default()
                },
            );
        }
        self.reset_within(name, 0);
    }

    fn reset_within(&mut self, name: &str, depth: usize) {
        if depth > 8 {
            return;
        }
        let kids: Vec<String> = self
            .counters
            .iter()
            .filter(|(_, c)| c.within.as_deref() == Some(name))
            .map(|(k, _)| k.clone())
            .collect();
        for k in kids {
            if let Some(c) = self.counters.get_mut(&k) {
                c.value = 0;
            }
            self.reset_within(&k, depth + 1);
        }
    }

    fn push(&mut self, mut s: Statement) {
        if s.number.is_empty() {
            let n = self.unnumbered.entry(s.kind.clone()).or_default();
            *n += 1;
            s.id = format!("{}-u{n}", s.kind);
        } else {
            s.id = statement_id(&s.kind, &s.number);
        }
        if !self.ids.insert(s.id.clone()) {
            let base = s.id.clone();
            let mut k = 2;
            while !self.ids.insert(format!("{base}-{k}")) {
                k += 1;
            }
            s.id = format!("{base}-{k}");
        }
        s.origin = StatementOrigin::Latex;
        self.out.push(s);
    }

    /// A declaration: `\newtheorem{env}[shared]{Name}[within]` (or `*` unnumbered).
    fn newtheorem(&mut self, t: &str, after: usize, starred: bool) -> usize {
        let Some((env, e1)) = read_group(t, after) else {
            return after;
        };
        let env = env.trim().to_owned();
        let mut i = skip_ws(t, e1);
        let mut shared = None;
        if let Some((s, e)) = read_opt(t, i) {
            shared = Some(s.trim().to_owned());
            i = e;
        }
        let Some((name, e2)) = read_group(t, i) else {
            return e1;
        };
        let name = name.trim().to_owned();
        let mut end = e2;
        let mut within = None;
        let j = skip_ws(t, e2);
        if shared.is_none()
            && let Some((w, e)) = read_opt(t, j)
        {
            within = Some(w.trim().to_owned());
            end = e;
        }
        let counter = if starred {
            None
        } else if let Some(s) = shared {
            // Share the counter of the environment named (or a counter of that name).
            Some(
                self.envs
                    .get(&s)
                    .and_then(|e| e.counter.clone())
                    .unwrap_or(s),
            )
        } else {
            let c = format!("thm:{env}");
            self.counters.insert(
                c.clone(),
                Counter {
                    within,
                    ..Default::default()
                },
            );
            Some(c)
        };
        self.envs.insert(env, TheoremEnv { name, counter });
        end
    }

    /// `\declaretheorem[name=…, sibling=…, numberwithin=…, numbered=no]{env}` (thmtools).
    fn declaretheorem(&mut self, t: &str, after: usize) -> usize {
        let mut i = skip_ws(t, after);
        let mut opts = String::new();
        if let Some((o, e)) = read_opt(t, i) {
            opts = o.to_owned();
            i = e;
        }
        let Some((envs, end)) = read_group(t, i) else {
            return after;
        };
        let mut i = end;
        if opts.is_empty()
            && let Some((o, e)) = read_opt(t, skip_ws(t, end))
        {
            opts = o.to_owned();
            i = e;
        }
        let opt = |k: &str| {
            opts.split(',').find_map(|kv| {
                let (a, b) = kv.split_once('=')?;
                (a.trim() == k).then(|| b.trim().trim_matches(['{', '}']).to_owned())
            })
        };
        for env in envs.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            let name = opt("name").unwrap_or_else(|| capitalise(env));
            let counter = if opt("numbered").as_deref() == Some("no") {
                None
            } else if let Some(s) = opt("sibling").or_else(|| opt("sharenumber")) {
                Some(
                    self.envs
                        .get(&s)
                        .and_then(|e| e.counter.clone())
                        .unwrap_or(s),
                )
            } else {
                let c = format!("thm:{env}");
                self.counters.insert(
                    c.clone(),
                    Counter {
                        within: opt("numberwithin").or_else(|| opt("parent")),
                        ..Default::default()
                    },
                );
                Some(c)
            };
            self.envs
                .insert(env.to_owned(), TheoremEnv { name, counter });
        }
        i
    }

    /// A theorem-like environment `env` used but not declared where we can see it.
    fn default_env(&mut self, env: &str) -> Option<TheoremEnv> {
        let (base, starred) = match env.strip_suffix('*') {
            Some(b) => (b, true),
            None => (env, false),
        };
        if let Some(e) = self.envs.get(base)
            && starred
        {
            return Some(TheoremEnv {
                name: e.name.clone(),
                counter: None,
            });
        }
        let name = DEFAULT_THEOREMS.iter().find(|(e, _)| *e == base)?.1;
        let te = TheoremEnv {
            name: name.into(),
            counter: (!starred).then(|| format!("thm:{base}")),
        };
        if !starred {
            self.envs.insert(base.into(), te.clone());
        }
        Some(te)
    }

    fn theorem(&mut self, t: &str, env: &str, te: &TheoremEnv, body_from: usize) -> usize {
        let mut i = body_from;
        let mut title = None;
        let j = skip_ws(t, i);
        if let Some((o, e)) = read_opt(t, j) {
            title = Some(o.trim().to_owned());
            i = e;
        }
        let Some((end_at, _)) = find_end(t, i, env) else {
            return i;
        };
        let body = &t[i..end_at];
        let number = match &te.counter {
            Some(c) => {
                self.step(c);
                self.the(c)
            }
            None => String::new(),
        };
        self.push(Statement {
            kind: kind_of(&te.name),
            name: te.name.clone(),
            number,
            title,
            label: label_in(body),
            text: body.trim().to_owned(),
            ..Default::default()
        });
        self.last_theorem = Some(self.out.len() - 1);
        // Keep reading inside: equations in a theorem are numbered too.
        i
    }

    fn equations(&mut self, t: &str, env: &str, body_from: usize) -> usize {
        let base = env.trim_end_matches('*');
        let starred = env.ends_with('*');
        let mut from = body_from;
        if base == "alignat" || base == "xalignat" {
            from = read_group(t, from).map_or(from, |(_, e)| e);
        }
        let Some((end_at, end)) = find_end(t, from, env) else {
            return from;
        };
        let body = &t[from..end_at];
        let parts = if ALIGNS.contains(&base) {
            rows(body)
        } else {
            vec![body]
        };
        let last = parts.len().saturating_sub(1);
        for (k, row) in parts.into_iter().enumerate() {
            if row.trim().is_empty() && k == last && k > 0 {
                continue;
            }
            let tag = tag_in(row);
            let numbered = tag.is_some() || (!starred && !has_command(row, &["nonumber", "notag"]));
            if !numbered {
                continue;
            }
            let number = match tag {
                Some(tag) => tag,
                None => self.next_equation(),
            };
            self.push(Statement {
                kind: "eq".into(),
                name: "Equation".into(),
                number,
                label: label_in(row),
                text: row.trim().to_owned(),
                ..Default::default()
            });
        }
        end
    }

    fn next_equation(&mut self) -> String {
        if let Some((parent, n)) = &mut self.sub {
            *n += 1;
            return format!("{parent}{}", alph(*n).to_lowercase());
        }
        self.step("equation");
        self.the("equation")
    }

    fn section(
        &mut self,
        t: &str,
        level: &str,
        starred: bool,
        after: usize,
        cmd_at: usize,
    ) -> usize {
        let mut i = skip_ws(t, after);
        if let Some((_, e)) = read_opt(t, i) {
            i = e;
        }
        let Some((title, end)) = read_group(t, i) else {
            return after;
        };
        if starred {
            return end;
        }
        self.step(level);
        let number = self.the(level);
        let (kind, name) = if level == "chapter" {
            ("chapter", "Chapter")
        } else {
            ("section", "Section")
        };
        self.push(Statement {
            kind: kind.into(),
            name: name.into(),
            number,
            title: Some(title.trim().to_owned()),
            label: t[end..]
                .trim_start()
                .starts_with("\\label")
                .then(|| label_in(&t[end..line_end(t, skip_ws(t, end))]))
                .flatten(),
            text: t[cmd_at..end].to_owned(),
            ..Default::default()
        });
        end
    }

    /// A `proof` environment whose body starts at `body_from`: kept for the statement
    /// it proves.
    fn proof(&mut self, t: &str, env: &str, body_from: usize) {
        let mut i = body_from;
        let mut target = self.last_theorem;
        if let Some((o, e)) = read_opt(t, skip_ws(t, i)) {
            i = e;
            let named = refs_in(o).into_iter().find_map(|l| {
                self.out
                    .iter()
                    .position(|s| s.label.as_deref() == Some(l.as_str()))
            });
            if named.is_some() {
                target = named;
            }
        }
        let Some(k) = target else { return };
        let Some((end_at, _)) = find_end(t, i, env) else {
            return;
        };
        let p = self.proofs.entry(self.out[k].id.clone()).or_default();
        if !p.is_empty() {
            p.push('\n');
        }
        p.push_str(t[i..end_at].trim());
    }

    fn appendix(&mut self) {
        let top = if self.has_chapters {
            "chapter"
        } else {
            "section"
        };
        if let Some(c) = self.counters.get_mut(top) {
            c.value = 0;
            c.alph = true;
        }
    }
}

/// Commands that refer to labels: `\ref{a}`, `\cref{a,b}`, `\crefrange{a}{b}`, …
const REFS: &[&str] = &[
    "ref",
    "ref*",
    "eqref",
    "cref",
    "Cref",
    "cref*",
    "Cref*",
    "cpageref",
    "Cpageref",
    "crefrange",
    "Crefrange",
    "labelcref",
    "autoref",
    "Autoref",
    "autoref*",
    "nameref",
    "vref",
    "Vref",
    "vrefrange",
    "pageref",
    "thmref",
    "prettyref",
    "subref",
];

/// The labels `text` refers to (`\ref`, `\cref`, `\eqref`, `\autoref`, …, and
/// `\hyperref[label]{…}`), in order, without repeats.
pub fn refs_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |labels: &str| {
        for l in labels.split(',').map(str::trim).filter(|l| !l.is_empty()) {
            if !out.iter().any(|o| o == l) {
                out.push(l.to_owned());
            }
        }
    };
    let b = text.as_bytes();
    let mut k = 0;
    while k < b.len() {
        match b[k] {
            b'%' => {
                k = line_end(text, k);
                continue;
            }
            b'\\' => {
                let (name, after) = command(text, k);
                if REFS.contains(&name) {
                    let mut j = after;
                    if let Some((l, e)) = read_group(text, j) {
                        add(l);
                        j = e;
                        if name.ends_with("range")
                            && let Some((l2, e2)) = read_group(text, j)
                        {
                            add(l2);
                            j = e2;
                        }
                    }
                    k = j;
                    continue;
                }
                if name == "hyperref"
                    && let Some((l, e)) = read_opt(text, skip_ws(text, after))
                {
                    add(l);
                    k = e;
                    continue;
                }
                k = after;
                continue;
            }
            _ => {}
        }
        k += 1;
    }
    out
}

fn alph(n: u32) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut n = n;
    let mut s = Vec::new();
    while n > 0 {
        n -= 1;
        s.push((b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    s.iter().rev().collect()
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The statements of a paper's (expanded) LaTeX, in the order they appear.
pub fn extract(t: &str) -> Vec<Statement> {
    map(t).statements
}

/// A paper's statements and their proofs.
#[derive(Debug, Clone, Default)]
pub struct LatexMap {
    pub statements: Vec<Statement>,
    /// The text of each `proof` environment, by the id of the statement it proves: the
    /// one its optional argument refers to (`\begin{proof}[Proof of Theorem~\ref{t}]`),
    /// otherwise the theorem-like statement before it.
    pub proofs: BTreeMap<String, String>,
}

/// [`extract`], with proofs.
pub fn map(t: &str) -> LatexMap {
    let code = strip_comments(t);
    let class_has_chapters = ["{book}", "{report}", "{memoir}", "{scrbook}", "{scrreprt}"]
        .iter()
        .any(|c| {
            code.find("\\documentclass")
                .is_some_and(|k| code[k..].lines().next().unwrap_or("").contains(c))
        });
    let has_chapters = class_has_chapters || code.contains("\\chapter{");
    let mut s = Scan::new(has_chapters);
    let doc_start = code.contains("\\begin{document}");
    let mut in_doc = !doc_start;
    let b = t.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                i = line_end(t, i);
                continue;
            }
            b'\\' => {}
            _ => {
                i += 1;
                continue;
            }
        }
        let (name, after) = command(t, i);
        i = match name {
            "newtheorem" | "newtheorem*" => s.newtheorem(t, after, name.ends_with('*')),
            "spnewtheorem" | "spnewtheorem*" => s.newtheorem(t, after, name.ends_with('*')),
            "declaretheorem" => s.declaretheorem(t, after),
            "numberwithin" | "counterwithin" => {
                if let Some((c, e1)) = read_group(t, after)
                    && let Some((w, e2)) = read_group(t, e1)
                {
                    let c = c.trim();
                    let key =
                        if s.envs.contains_key(c) || s.counters.contains_key(&format!("thm:{c}")) {
                            s.envs
                                .get(c)
                                .and_then(|e| e.counter.clone())
                                .unwrap_or(format!("thm:{c}"))
                        } else {
                            c.to_owned()
                        };
                    s.counters.entry(key).or_default().within = Some(w.trim().to_owned());
                    e2
                } else {
                    after
                }
            }
            "appendix" if in_doc => {
                s.appendix();
                after
            }
            "chapter" | "chapter*" | "section" | "section*" | "subsection" | "subsection*"
            | "subsubsection" | "subsubsection*"
                if in_doc =>
            {
                let starred = name.ends_with('*');
                s.section(t, name.trim_end_matches('*'), starred, after, i)
            }
            "begin" => {
                let Some((env, e)) = read_group(t, after) else {
                    i = after;
                    continue;
                };
                let env = env.trim().to_owned();
                if env == "document" {
                    in_doc = true;
                    e
                } else if !in_doc {
                    e
                } else if env == "proof" || env == "proof*" {
                    s.proof(t, &env, e);
                    // Keep reading inside: a proof's equations are numbered too.
                    e
                } else if env == "subequations" {
                    s.step("equation");
                    let parent = s.the("equation");
                    s.sub = Some((parent, 0));
                    e
                } else if SINGLE.contains(&env.trim_end_matches('*'))
                    || ALIGNS.contains(&env.trim_end_matches('*'))
                {
                    s.equations(t, &env, e)
                } else if let Some(te) = s.envs.get(&env).cloned().or_else(|| s.default_env(&env)) {
                    s.theorem(t, &env, &te, e)
                } else {
                    e
                }
            }
            "end" => {
                let Some((env, e)) = read_group(t, after) else {
                    i = after;
                    continue;
                };
                match env.trim() {
                    "subequations" => s.sub = None,
                    "document" => break,
                    _ => {}
                }
                e
            }
            _ => after,
        };
    }
    LatexMap {
        statements: s.out,
        proofs: s.proofs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(tex: &str) -> Vec<String> {
        extract(tex).into_iter().map(|s| s.id).collect()
    }

    const PREAMBLE: &str = "\\documentclass{article}\n\\usepackage{amsthm}\n";

    #[test]
    fn shared_counters_and_numbering_within_sections() {
        let tex = format!(
            "{PREAMBLE}\\newtheorem{{theorem}}{{Theorem}}[section]\n\\newtheorem{{lemma}}[theorem]{{Lemma}}\n\\theoremstyle{{definition}}\n\\newtheorem{{definition}}[theorem]{{Definition}}\n\\newtheorem*{{remark}}{{Remark}}\n\\begin{{document}}\n\\section{{Setup}}\n\\begin{{definition}}\\label{{def:thing}}A thing is good.\\end{{definition}}\n\\begin{{lemma}}[Small]\nEvery thing is small.\n\\end{{lemma}}\n\\section{{Main}}\n\\begin{{theorem}}\\label{{thm:main}}\nAll is well.\n\\end{{theorem}}\n\\begin{{remark}}An aside.\\end{{remark}}\n\\begin{{lemma}}Another.\\end{{lemma}}\n\\end{{document}}\n"
        );
        let st = extract(&tex);
        let got: Vec<(&str, &str)> = st
            .iter()
            .map(|s| (s.id.as_str(), s.name.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("section-1", "Section"),
                ("def-1.1", "Definition"),
                ("lemma-1.2", "Lemma"),
                ("section-2", "Section"),
                ("theorem-2.1", "Theorem"),
                ("remark-u1", "Remark"),
                ("lemma-2.2", "Lemma"),
            ]
        );
        assert_eq!(st[1].label.as_deref(), Some("def:thing"));
        assert_eq!(st[1].text, "\\label{def:thing}A thing is good.");
        assert_eq!(st[2].title.as_deref(), Some("Small"));
        assert_eq!(st[2].text, "Every thing is small.");
        assert_eq!(st[4].label.as_deref(), Some("thm:main"));
        assert_eq!(st[0].title.as_deref(), Some("Setup"));
        assert_eq!(st[5].number, "");
    }

    #[test]
    fn separate_counters_and_undeclared_names() {
        // No declarations: the usual names get a counter each.
        let tex = "\\begin{document}\n\\begin{theorem}A\\end{theorem}\n\\begin{lemma}B\\end{lemma}\n\\begin{theorem}C\\end{theorem}\n\\begin{proof}Not a statement.\\end{proof}\n\\begin{itemize}\\item x\\end{itemize}\n\\end{document}";
        assert_eq!(ids(tex), ["theorem-1", "lemma-1", "theorem-2"]);
        // A custom environment name, declared with its own counter.
        let tex = "\\newtheorem{mainthm}{Main Theorem}\n\\newtheorem{conj}{Conjecture}\n\\begin{document}\\begin{mainthm}X\\end{mainthm}\\begin{conj}Y\\end{conj}\\begin{conj}Z\\end{conj}\\end{document}";
        assert_eq!(ids(tex), ["main-theorem-1", "conjecture-1", "conjecture-2"]);
    }

    #[test]
    fn equations_are_numbered_as_latex_does() {
        let tex = "\\begin{document}\n\\section{One}\n\\begin{equation}\\label{eq:first} a = b \\end{equation}\n\\[ c = d \\]\n\\begin{equation*} e = f \\end{equation*}\n\\begin{align}\nx &= 1 \\label{eq:x}\\\\\ny &= 2 \\nonumber \\\\\nz &= \\begin{cases} 1 \\\\ 2 \\end{cases}\n\\end{align}\n\\begin{equation} g = h \\tag{$\\star$} \\end{equation}\n\\begin{subequations}\\begin{align} p &= q \\\\ r &= s \\end{align}\\end{subequations}\n\\begin{multline} long \\\\ line \\end{multline}\n\\end{document}";
        let st = extract(tex);
        let got: Vec<(&str, &str)> = st
            .iter()
            .map(|s| (s.id.as_str(), s.number.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("section-1", "1"),
                ("eq-1", "1"),
                ("eq-2", "2"),
                ("eq-3", "3"),
                ("eq-star", "$\\star$"),
                ("eq-4a", "4a"),
                ("eq-4b", "4b"),
                ("eq-5", "5"),
            ]
        );
        assert_eq!(st[1].label.as_deref(), Some("eq:first"));
        assert_eq!(st[2].label.as_deref(), Some("eq:x"));
        assert_eq!(st[2].text, "x &= 1 \\label{eq:x}");
        assert!(st[3].text.contains("\\begin{cases}"), "{}", st[3].text);
    }

    #[test]
    fn numberwithin_appendix_and_subsections() {
        let tex = "\\documentclass{amsart}\n\\numberwithin{equation}{section}\n\\newtheorem{theorem}{Theorem}[subsection]\n\\begin{document}\n\\section{A}\\subsection{B}\n\\begin{theorem}T\\end{theorem}\n\\begin{equation}x\\end{equation}\n\\section*{Unnumbered}\n\\section{C}\\begin{equation}y\\end{equation}\n\\appendix\n\\section{Proofs}\\begin{equation}z\\end{equation}\n\\subsection{More}\\begin{theorem}U\\end{theorem}\n\\end{document}";
        assert_eq!(
            ids(tex),
            [
                "section-1",
                "section-1.1",
                "theorem-1.1.1",
                "eq-1.1",
                "section-2",
                "eq-2.1",
                "section-a",
                "eq-a.1",
                "section-a.1",
                "theorem-a.1.1",
            ]
        );
    }

    #[test]
    fn comments_inputs_and_local_packages() {
        let mut files = BTreeMap::new();
        files.insert(
            "main.tex".to_owned(),
            "\\documentclass{article}\n\\usepackage{defs}\n% \\begin{theorem}commented\\end{theorem}\n\\begin{document}\n\\input{sections/one}\n\\include{two.tex}\n\\end{document}\n".to_owned(),
        );
        files.insert(
            "defs.sty".to_owned(),
            "\\newtheorem{prop}{Proposition}[section]\n".to_owned(),
        );
        files.insert(
            "sections/one.tex".to_owned(),
            "\\section{S}\\begin{prop}% a note\nP holds. 50\\% of the time.\\end{prop}\n"
                .to_owned(),
        );
        files.insert(
            "two.tex".to_owned(),
            "\\begin{prop}Q\\end{prop}\n".to_owned(),
        );
        files.insert(
            "other.tex".to_owned(),
            "\\section{Not the main file}".to_owned(),
        );
        assert_eq!(find_main(&files).as_deref(), Some("main.tex"));
        let st = extract(&expand("main.tex", &files));
        let got: Vec<&str> = st.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(got, ["section-1", "proposition-1.1", "proposition-1.2"]);
        // The text is kept verbatim, comment and all.
        assert_eq!(st[1].text, "% a note\nP holds. 50\\% of the time.");
    }

    #[test]
    fn no_main_file_and_odd_input() {
        assert_eq!(find_main(&BTreeMap::new()), None);
        // Unbalanced or truncated source doesn't panic.
        for t in [
            "\\begin{document}\\begin{theorem}never closed",
            "\\begin{document}\\section{",
            "\\newtheorem{",
            "\\begin{document}\\begin{align} a \\\\",
            "\\",
            "\\begin{document}\\begin{lemma}[unclosed\\end{lemma}",
        ] {
            let _ = extract(t);
        }
        // Repeated numbers (a misread counter) still get distinct ids.
        let tex = "\\newtheorem{a}{Lemma}\\newtheorem{b}{Lemma}\\begin{document}\\begin{a}x\\end{a}\\begin{b}y\\end{b}\\end{document}";
        assert_eq!(ids(tex), ["lemma-1", "lemma-1-2"]);
    }

    #[test]
    fn proofs_belong_to_their_statements() {
        let tex = "\\begin{document}\n\\begin{lemma}\\label{lem:a}A\\end{lemma}\n\\begin{proof}By \\eqref{eq:x}.\\begin{equation}\\label{eq:x}x\\end{equation}\\end{proof}\n\\begin{theorem}\\label{thm:b}B\\end{theorem}\n\\begin{equation}y\\end{equation}\n\\begin{proof}Use \\cref{lem:a}.\\end{proof}\n\\section{Later}\n\\begin{proof}[Proof of Lemma~\\ref{lem:a}]Again.\\end{proof}\n\\end{document}";
        let m = map(tex);
        let ids: Vec<&str> = m.statements.iter().map(|s| s.id.as_str()).collect();
        // A proof's equations are still numbered.
        assert_eq!(ids, ["lemma-1", "eq-1", "theorem-1", "eq-2", "section-1"]);
        assert!(m.proofs["lemma-1"].starts_with("By \\eqref{eq:x}."));
        assert!(m.proofs["lemma-1"].ends_with("\nAgain."));
        assert_eq!(m.proofs["theorem-1"], "Use \\cref{lem:a}.");
        assert_eq!(
            refs_in("\\cref{a, b} \\Crefrange{c}{d} \\hyperref[e]{see} \\ref{a} % \\ref{z}"),
            ["a", "b", "c", "d", "e"]
        );
    }

    #[test]
    fn kinds_and_ids() {
        assert_eq!(kind_of("Definition"), "def");
        assert_eq!(kind_of("Main Theorem"), "main-theorem");
        assert_eq!(statement_id("lemma", "2.1"), "lemma-2.1");
        assert_eq!(statement_id("theorem", "A"), "theorem-a");
        assert_eq!(statement_id("eq", "4b"), "eq-4b");
    }
}
