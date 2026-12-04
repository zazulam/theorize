//! Document indexing (technical design §6.1 `docs`; data model §3.2–3.3).
//!
//! A scratchpad is Markdown with front matter, fenced cells carrying `{#c_… key=value}`
//! attributes, and `::: view {…}` / `::: figure {…}` blocks. The indexer is a line
//! scanner: it records byte ranges and never re-serialises the text, so the file stays
//! exactly as written. Edits are text patches.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use theorize_schema::document::{
    Binding, Block, CellBlock, CellLang, CellOptions, Diagnostic, Document, ExerciseBlock,
    ExerciseNote, FigureBlock, HidePolicy, MathSpan, MathSyntax, ProseBlock, RunPolicy, Severity,
    TextEdit, TextRange, ViewBlock,
};
use theorize_schema::{CellId, DOCUMENT_FORMAT, DocId, FigureId, ViewId};

/// Result of indexing a document's text.
#[derive(Debug, Clone)]
pub struct Indexed {
    pub doc: Document,
    pub diagnostics: Vec<Diagnostic>,
    /// Edits that would add missing IDs (front matter `id`, cell and view IDs).
    /// Applied by the engine when it is allowed to write the file.
    pub id_edits: Vec<TextEdit>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Front matter as stored in the file.
#[derive(Debug, Default, serde::Deserialize)]
struct FrontMatter {
    id: Option<String>,
    theorize: Option<u32>,
    #[serde(default)]
    params: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    quiz: Option<String>,
}

/// Index `text` as the document at workspace-relative `path`.
pub fn index(path: &str, text: &str) -> Indexed {
    index_as(path, text, None)
}

/// Index `text` as an open document whose ID is `known`: if the front matter's ID is
/// missing or broken (say, text was typed above it), the document keeps `known` rather
/// than getting a new ID that the engine and clients don't know about.
pub fn index_as(path: &str, text: &str, known: Option<&DocId>) -> Indexed {
    let mut diags = Vec::new();
    let mut id_edits = Vec::new();

    // Front matter.
    let (fm, body_start) = match split_front_matter(text) {
        Some((yaml, end)) => match serde_yaml_ng::from_str::<FrontMatter>(yaml) {
            Ok(fm) => (fm, end),
            Err(e) => {
                diags.push(diag(
                    Severity::Error,
                    format!("front matter: {e}"),
                    Some(TextRange { start: 0, end }),
                ));
                (FrontMatter::default(), end)
            }
        },
        None => (FrontMatter::default(), 0),
    };

    let doc_id = match fm.id.as_deref().map(DocId::parse) {
        Some(Ok(id)) => id,
        Some(Err(e)) => {
            diags.push(diag(
                Severity::Error,
                e.to_string(),
                Some(TextRange {
                    start: 0,
                    end: body_start,
                }),
            ));
            known.cloned().unwrap_or_else(DocId::new)
        }
        None => {
            let id = known.cloned().unwrap_or_else(DocId::new);
            id_edits.push(if body_start == 0 {
                TextEdit {
                    range: TextRange { start: 0, end: 0 },
                    text: format!("---\nid: {id}\ntheorize: {DOCUMENT_FORMAT}\n---\n"),
                }
            } else {
                // Insert after the opening `---\n`.
                TextEdit {
                    range: TextRange { start: 4, end: 4 },
                    text: format!("id: {id}\n"),
                }
            });
            id
        }
    };

    let mut blocks = Vec::new();
    let mut exercises: Vec<String> = Vec::new();
    let mut prose_start: Option<usize> = None;
    let lines = Lines::new(text, body_start);
    let mut it = lines.peekable();
    let mut title: Option<String> = None;

    let flush_prose = |start: Option<usize>, end: usize, blocks: &mut Vec<Block>| {
        if let Some(s) = start
            && end > s
        {
            let range = TextRange { start: s, end };
            blocks.push(Block::Prose(ProseBlock {
                range,
                math: math_spans(text, range),
            }));
        }
    };

    while let Some(line) = it.next() {
        let trimmed = line.text.trim_end();
        if title.is_none()
            && let Some(h) = trimmed.strip_prefix("# ")
        {
            title = Some(h.trim().to_owned());
        }

        if let Some(open) = parse_fence_open(trimmed) {
            let runnable = matches!(open.lang.as_str(), "th" | "python" | "py");
            if runnable {
                flush_prose(prose_start.take(), line.start, &mut blocks);
            } else {
                // Plain code is part of the prose around it.
                prose_start.get_or_insert(line.start);
            }
            let src_start = line.end_with_newline;
            let mut src_end = text.len();
            let mut block_end = text.len();
            let mut closed = false;
            for l in it.by_ref() {
                if is_fence_close(l.text.trim_end(), open.ch, open.len) {
                    src_end = l.start;
                    block_end = l.end_with_newline;
                    closed = true;
                    break;
                }
            }
            if !closed {
                diags.push(diag(
                    Severity::Error,
                    "code block is not closed".into(),
                    Some(TextRange {
                        start: line.start,
                        end: text.len(),
                    }),
                ));
            }
            let range = TextRange {
                start: line.start,
                end: block_end,
            };
            let lang = match open.lang.as_str() {
                "th" => CellLang::Th,
                "python" | "py" => CellLang::Python,
                other => CellLang::Other(other.to_owned()),
            };
            if !runnable {
                continue;
            }
            let attrs = parse_attrs(open.attrs.as_deref().unwrap_or(""));
            let id = match attrs.id.as_deref() {
                Some(s) => match CellId::parse(s) {
                    Ok(id) => Some(id),
                    Err(e) => {
                        diags.push(diag(Severity::Error, e.to_string(), Some(range)));
                        None
                    }
                },
                None => None,
            };
            let id = id.unwrap_or_else(|| {
                let id = CellId::new();
                id_edits.push(attr_id_edit(&line, trimmed, &open, id.as_str()));
                id
            });
            let mut options = CellOptions::default();
            match attrs.get("run") {
                Some("manual") => options.run = RunPolicy::Manual,
                Some("never") => options.run = RunPolicy::Never,
                _ => {}
            }
            match attrs.get("hide") {
                Some("code") => options.hide = HidePolicy::Code,
                Some("output") => options.hide = HidePolicy::Output,
                _ => {}
            }
            options.timeout_s = attrs.get("timeout").and_then(|t| t.parse().ok());
            blocks.push(Block::Cell(CellBlock {
                id,
                lang,
                name: attrs.get("name").map(str::to_owned),
                source: text[src_start.min(src_end)..src_end].to_owned(),
                options,
                range,
                source_range: TextRange {
                    start: src_start.min(src_end),
                    end: src_end,
                },
                by: attrs.get("by").map(str::to_owned),
                answer_for: attrs.get("answer").map(str::to_owned),
                check_for: attrs.get("check").map(str::to_owned),
                defines: vec![],
                reads: vec![],
            }));
            continue;
        }

        if let Some((kind, attr_src)) = parse_directive_open(trimmed) {
            flush_prose(prose_start.take(), line.start, &mut blocks);
            let body_start = line.end_with_newline;
            let mut body_end = text.len();
            let mut block_end = text.len();
            let mut closed = false;
            for l in it.by_ref() {
                if l.text.trim_end() == ":::" {
                    body_end = l.start;
                    block_end = l.end_with_newline;
                    closed = true;
                    break;
                }
            }
            let range = TextRange {
                start: line.start,
                end: block_end,
            };
            if !closed {
                diags.push(diag(
                    Severity::Error,
                    format!("`::: {kind}` block is not closed"),
                    Some(range),
                ));
            }
            let attrs = parse_attrs(attr_src);
            let body = &text[body_start.min(body_end)..body_end];
            match kind {
                "view" => {
                    let id = match attrs.id.as_deref().map(ViewId::parse) {
                        Some(Ok(id)) => id,
                        Some(Err(e)) => {
                            diags.push(diag(Severity::Error, e.to_string(), Some(range)));
                            ViewId::new()
                        }
                        None => {
                            let id = ViewId::new();
                            id_edits.push(directive_id_edit(&line, id.as_str()));
                            id
                        }
                    };
                    let mut bindings = Vec::new();
                    for (k, v) in &attrs.pairs {
                        if k == "of" {
                            bindings.push(Binding {
                                role: "main".into(),
                                name: v.clone(),
                                oid: None,
                            });
                        } else if let Some(role) = k.strip_prefix("of.") {
                            bindings.push(Binding {
                                role: role.into(),
                                name: v.clone(),
                                oid: None,
                            });
                        }
                    }
                    let state = if body.trim().is_empty() {
                        serde_json::json!({})
                    } else {
                        match serde_yaml_ng::from_str::<serde_json::Value>(body) {
                            Ok(v) => v,
                            Err(e) => {
                                diags.push(diag(
                                    Severity::Warning,
                                    format!("view state: {e}"),
                                    Some(range),
                                ));
                                serde_json::json!({})
                            }
                        }
                    };
                    blocks.push(Block::View(ViewBlock {
                        id,
                        bindings,
                        view_kind: attrs.get("kind").unwrap_or("auto").to_owned(),
                        height: attrs.get("height").and_then(|h| h.parse().ok()),
                        state,
                        range,
                    }));
                }
                "exercise" => {
                    let id = match &attrs.id {
                        Some(id) => id.clone(),
                        None => {
                            diags.push(diag(
                                Severity::Warning,
                                "an exercise needs a name: `::: exercise {#name}`".into(),
                                Some(range),
                            ));
                            format!("exercise-{}", exercises.len() + 1)
                        }
                    };
                    if exercises.contains(&id) {
                        diags.push(diag(
                            Severity::Error,
                            format!("two exercises are named `{id}`"),
                            Some(range),
                        ));
                    }
                    exercises.push(id.clone());
                    blocks.push(Block::Exercise(ExerciseBlock {
                        id,
                        title: attrs.get("title").map(str::to_owned),
                        body: body.trim().to_owned(),
                        range,
                    }));
                }
                "hint" | "solution" => {
                    let note = ExerciseNote {
                        exercise: attrs
                            .get("for")
                            .map(str::to_owned)
                            .or_else(|| exercises.last().cloned()),
                        body: body.trim().to_owned(),
                        range,
                    };
                    blocks.push(if kind == "hint" {
                        Block::Hint(note)
                    } else {
                        Block::Solution(note)
                    });
                }
                "ink" => {
                    let id = match attrs.id.as_deref().map(theorize_schema::InkId::parse) {
                        Some(Ok(id)) => id,
                        _ => {
                            diags.push(diag(
                                Severity::Warning,
                                "an ink block needs an id: `::: ink {#ink_…}`".into(),
                                Some(range),
                            ));
                            theorize_schema::InkId::new()
                        }
                    };
                    let height = attrs
                        .get("height")
                        .and_then(|h| h.parse::<u32>().ok())
                        .unwrap_or(360)
                        .clamp(60, 4000);
                    blocks.push(Block::Ink(theorize_schema::document::InkBlock {
                        id,
                        height,
                        caption: body.trim().to_owned(),
                        range,
                    }));
                }
                _ => {
                    let id = attrs
                        .id
                        .as_deref()
                        .and_then(|s| FigureId::parse(s).ok())
                        .unwrap_or_default();
                    blocks.push(Block::Figure(FigureBlock {
                        id,
                        from: attrs.get("from").and_then(|s| ViewId::parse(s).ok()),
                        snapshot: attrs
                            .get("snap")
                            .and_then(|s| theorize_schema::SnapshotId::parse(s).ok()),
                        caption: body.trim().to_owned(),
                        range,
                    }));
                }
            }
            continue;
        }

        prose_start.get_or_insert(line.start);
    }
    flush_prose(prose_start.take(), text.len(), &mut blocks);

    let title = title.unwrap_or_else(|| {
        path.rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".md")
            .to_owned()
    });

    Indexed {
        doc: Document {
            id: doc_id,
            path: path.to_owned(),
            title,
            format: fm.theorize.unwrap_or(DOCUMENT_FORMAT),
            blocks,
            params: fm.params,
            tags: fm.tags,
            quiz: fm.quiz,
            hash: sha256_hex(text.as_bytes()),
        },
        diagnostics: diags,
        id_edits,
    }
}

/// Apply non-overlapping edits (any order) to `text`.
pub fn apply_edits(text: &str, edits: &[TextEdit]) -> Result<String, String> {
    let mut sorted: Vec<&TextEdit> = edits.iter().collect();
    sorted.sort_by_key(|e| (e.range.start, e.range.end));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for e in sorted {
        let TextRange { start, end } = e.range;
        if start < at
            || end < start
            || end > text.len()
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
        {
            return Err(format!(
                "edit {start}..{end} is out of range or overlaps another"
            ));
        }
        out.push_str(&text[at..start]);
        out.push_str(&e.text);
        at = end;
    }
    out.push_str(&text[at..]);
    Ok(out)
}

fn diag(severity: Severity, message: String, range: Option<TextRange>) -> Diagnostic {
    Diagnostic {
        severity,
        message,
        range,
        cell: None,
    }
}

fn split_front_matter(text: &str) -> Option<(&str, usize)> {
    let rest = text.strip_prefix("---\n")?;
    if let Some(stripped) = rest.strip_prefix("---\n") {
        let _ = stripped;
        return Some(("", 8));
    }
    let close = rest
        .find("\n---\n")
        .map(|i| (i, 5))
        .or_else(|| rest.strip_suffix("\n---").map(|r| (r.len(), 4)))?;
    let yaml = &rest[..close.0];
    Some((yaml, 4 + close.0 + close.1))
}

/// One line of the text: byte offsets, text without the newline.
struct Line<'a> {
    start: usize,
    end_with_newline: usize,
    text: &'a str,
}

struct Lines<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str, at: usize) -> Self {
        Self { text, at }
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;
    fn next(&mut self) -> Option<Line<'a>> {
        if self.at >= self.text.len() {
            return None;
        }
        let start = self.at;
        let (end, next) = match self.text[start..].find('\n') {
            Some(i) => (start + i, start + i + 1),
            None => (self.text.len(), self.text.len()),
        };
        self.at = next;
        Some(Line {
            start,
            end_with_newline: next,
            text: &self.text[start..end],
        })
    }
}

struct FenceOpen {
    ch: char,
    len: usize,
    lang: String,
    attrs: Option<String>,
    /// Byte offset (within the line) where the info string ends, for inserting `{#id}`.
    info_end: usize,
}

fn parse_fence_open(line: &str) -> Option<FenceOpen> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let l = &line[indent..];
    let ch = l.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let len = l.chars().take_while(|c| *c == ch).count();
    if len < 3 {
        return None;
    }
    let info = l[len..].trim();
    if ch == '`' && info.contains('`') {
        return None;
    }
    let (lang, attrs) = match info.find('{') {
        Some(i) if info.ends_with('}') => (
            info[..i].trim().to_owned(),
            Some(info[i + 1..info.len() - 1].to_owned()),
        ),
        _ => (
            info.split_whitespace().next().unwrap_or("").to_owned(),
            None,
        ),
    };
    Some(FenceOpen {
        ch,
        len,
        lang,
        attrs,
        info_end: line.len(),
    })
}

fn is_fence_close(line: &str, ch: char, len: usize) -> bool {
    let t = line.trim_start_matches(' ');
    line.len() - t.len() <= 3
        && t.chars().take_while(|c| *c == ch).count() >= len
        && t.trim_start_matches(ch).trim().is_empty()
}

fn parse_directive_open(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(":::")?.trim_start();
    let (kind, after) = rest
        .split_once(|c: char| c.is_whitespace() || c == '{')
        .map(|(k, _)| (k, &rest[k.len()..]))
        .unwrap_or((rest, ""));
    if !matches!(
        kind,
        "view" | "figure" | "exercise" | "hint" | "solution" | "ink"
    ) {
        return None;
    }
    let after = after.trim();
    let attrs = after
        .strip_prefix('{')
        .and_then(|a| a.strip_suffix('}'))
        .unwrap_or("");
    Some((kind, attrs))
}

#[derive(Debug, Default)]
struct Attrs {
    id: Option<String>,
    pairs: Vec<(String, String)>,
}

impl Attrs {
    fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// Parse `#c_01 name="setup" height=360 run=manual`.
fn parse_attrs(src: &str) -> Attrs {
    let mut out = Attrs::default();
    let mut chars = src.char_indices().peekable();
    while let Some(&(i, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c == '#' {
            chars.next();
            let start = i + 1;
            let mut end = src.len();
            while let Some(&(j, d)) = chars.peek() {
                if d.is_whitespace() {
                    end = j;
                    break;
                }
                chars.next();
            }
            out.id = Some(src[start..end].to_owned());
            continue;
        }
        // key
        let kstart = i;
        let mut kend = src.len();
        while let Some(&(j, d)) = chars.peek() {
            if d == '=' || d.is_whitespace() {
                kend = j;
                break;
            }
            chars.next();
        }
        let key = src[kstart..kend].to_owned();
        if chars.peek().map(|&(_, d)| d) != Some('=') {
            out.pairs.push((key, "true".into()));
            continue;
        }
        chars.next(); // '='
        let value = match chars.peek() {
            Some(&(j, '"')) => {
                chars.next();
                let vstart = j + 1;
                let mut vend = src.len();
                for (k, d) in chars.by_ref() {
                    if d == '"' {
                        vend = k;
                        break;
                    }
                }
                src[vstart..vend].to_owned()
            }
            Some(&(j, _)) => {
                let mut vend = src.len();
                while let Some(&(k, d)) = chars.peek() {
                    if d.is_whitespace() {
                        vend = k;
                        break;
                    }
                    chars.next();
                }
                src[j..vend].to_owned()
            }
            None => String::new(),
        };
        out.pairs.push((key, value));
    }
    out
}

fn attr_id_edit(line: &Line<'_>, trimmed: &str, open: &FenceOpen, id: &str) -> TextEdit {
    match &open.attrs {
        Some(_) => {
            // Insert `#id ` just after `{`.
            let brace = trimmed.find('{').unwrap_or(trimmed.len());
            let at = line.start + brace + 1;
            TextEdit {
                range: TextRange { start: at, end: at },
                text: format!("#{id} "),
            }
        }
        None => {
            let at = line.start + open.info_end;
            TextEdit {
                range: TextRange { start: at, end: at },
                text: format!(" {{#{id}}}"),
            }
        }
    }
}

fn directive_id_edit(line: &Line<'_>, id: &str) -> TextEdit {
    let t = line.text.trim_end();
    match t.find('{') {
        Some(b) => TextEdit {
            range: TextRange {
                start: line.start + b + 1,
                end: line.start + b + 1,
            },
            text: format!("#{id} "),
        },
        None => TextEdit {
            range: TextRange {
                start: line.start + t.len(),
                end: line.start + t.len(),
            },
            text: format!(" {{#{id}}}"),
        },
    }
}

/// `$…$` and `$$…$$` spans in a prose range. `\$` is a literal dollar; inline code is skipped.
fn math_spans(text: &str, range: TextRange) -> Vec<MathSpan> {
    let s = &text[range.start..range.end];
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'`' => {
                let ticks = b[i..].iter().take_while(|&&c| c == b'`').count();
                let fence = &s[i..i + ticks];
                i += ticks;
                if let Some(j) = s[i..].find(fence) {
                    i += j + ticks;
                }
            }
            b'$' => {
                let display = b.get(i + 1) == Some(&b'$');
                let open = if display { 2 } else { 1 };
                let body_start = i + open;
                let close = if display {
                    s[body_start..].find("$$")
                } else {
                    find_inline_close(&s[body_start..])
                };
                match close {
                    Some(j) if j > 0 => {
                        let mut src = &s[body_start..body_start + j];
                        let syntax = if let Some(r) = src.strip_prefix('!') {
                            src = r;
                            MathSyntax::Latex
                        } else if let Some(r) = src.strip_prefix('~') {
                            src = r;
                            MathSyntax::Shorthand
                        } else if src.contains('\\') {
                            MathSyntax::Latex
                        } else {
                            MathSyntax::Shorthand
                        };
                        let end = body_start + j + open;
                        out.push(MathSpan {
                            range: TextRange {
                                start: range.start + i,
                                end: range.start + end,
                            },
                            display,
                            syntax,
                            source: src.trim().to_owned(),
                        });
                        i = end;
                    }
                    _ => i += open,
                }
            }
            _ => i += 1,
        }
    }
    out
}

fn find_inline_close(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'\n' if b.get(i + 1) == Some(&b'\n') => return None,
            b'$' => return Some(i),
            _ => i += 1,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOPF: &str = "---\nid: doc_01JDZ8M3\ntheorize: 1\nparams: { mu: 0.3 }\n---\n# Hopf bifurcation\n\nFor $mu < 0$ the origin is stable; at $$mu = 0$$ the eigenvalues $\\mu \\pm i$ cross.\n\n```th {#c_01JDZ9A2 name=\"setup\"}\nmu = param(-0.2, -1, 1)\nF(x, y) = (mu*x - y, x + mu*y)\n```\n\n::: view {#v_01JDZ9B7 of=\"F\" kind=\"phase\" height=360}\ntrajectories: [[0.1, 0]]\n:::\n\n```python\nprint(1)\n```\n\n```text\nnot a cell\n```\n";

    #[test]
    fn indexes_hopf() {
        let ix = index("scratch/hopf.md", HOPF);
        assert!(ix.diagnostics.is_empty(), "{:?}", ix.diagnostics);
        let d = &ix.doc;
        assert_eq!(d.id.as_str(), "doc_01JDZ8M3");
        assert_eq!(d.title, "Hopf bifurcation");
        assert_eq!(d.params["mu"], serde_json::json!(0.3));
        let kinds: Vec<&str> = d
            .blocks
            .iter()
            .map(|b| match b {
                Block::Prose(_) => "prose",
                Block::Cell(_) => "cell",
                Block::View(_) => "view",
                Block::Figure(_) => "figure",
                Block::Exercise(_) => "exercise",
                Block::Hint(_) => "hint",
                Block::Solution(_) => "solution",
                Block::Ink(_) => "ink",
            })
            .collect();
        assert_eq!(
            kinds,
            ["prose", "cell", "prose", "view", "prose", "cell", "prose"]
        );
        let Block::Prose(p) = &d.blocks[0] else {
            panic!()
        };
        assert_eq!(p.math.len(), 3);
        assert_eq!(p.math[0].source, "mu < 0");
        assert!(p.math[1].display);
        assert_eq!(p.math[2].syntax, MathSyntax::Latex);
        let Block::Cell(c) = &d.blocks[1] else {
            panic!()
        };
        assert_eq!(c.id.as_str(), "c_01JDZ9A2");
        assert_eq!(c.lang, CellLang::Th);
        assert_eq!(c.name.as_deref(), Some("setup"));
        assert_eq!(
            c.source,
            "mu = param(-0.2, -1, 1)\nF(x, y) = (mu*x - y, x + mu*y)\n"
        );
        assert_eq!(&HOPF[c.source_range.start..c.source_range.end], c.source);
        let Block::View(v) = &d.blocks[3] else {
            panic!()
        };
        assert_eq!(v.view_kind, "phase");
        assert_eq!(v.height, Some(360));
        assert_eq!(v.bindings[0].name, "F");
        assert_eq!(v.state["trajectories"][0][0], serde_json::json!(0.1));
        // The python cell had no ID: one edit proposed.
        assert_eq!(ix.id_edits.len(), 1);
    }

    #[test]
    fn id_edits_round_trip() {
        let src = "# T\n\n```th\nx = 1\n```\n\n```th {name=\"b\"}\ny = 2\n```\n\n::: view {of=\"x\"}\n:::\n";
        let ix = index("t.md", src);
        assert_eq!(ix.id_edits.len(), 4); // front matter, two cells, one view
        let fixed = apply_edits(src, &ix.id_edits).unwrap();
        let again = index("t.md", &fixed);
        assert!(again.id_edits.is_empty(), "{fixed}");
        assert_eq!(again.doc.id, ix.doc.id);
        let ids: Vec<String> = again
            .doc
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Cell(c) => Some(c.id.to_string()),
                Block::View(v) => Some(v.id.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(ids.len(), 3);
        let c = again
            .doc
            .blocks
            .iter()
            .filter_map(|b| {
                if let Block::Cell(c) = b {
                    Some(c)
                } else {
                    None
                }
            })
            .nth(1)
            .unwrap();
        assert_eq!(c.name.as_deref(), Some("b"));
        assert_eq!(c.source, "y = 2\n");
    }

    #[test]
    fn unclosed_and_escapes() {
        let ix = index(
            "t.md",
            "---\nid: doc_1\n---\nCost \\$5 and `$x$` code.\n```th {#c_1}\nx = 1\n",
        );
        assert_eq!(ix.diagnostics.len(), 1);
        let Block::Prose(p) = &ix.doc.blocks[0] else {
            panic!()
        };
        assert!(p.math.is_empty());
    }

    #[test]
    fn apply_edits_rejects_overlap() {
        let e = |s, t: &str| TextEdit {
            range: TextRange {
                start: s,
                end: s + 2,
            },
            text: t.into(),
        };
        assert!(apply_edits("abcdef", &[e(0, "x"), e(1, "y")]).is_err());
        assert_eq!(
            apply_edits("abcdef", &[e(4, "Z"), e(0, "X")]).unwrap(),
            "XcdZ"
        );
    }
}
