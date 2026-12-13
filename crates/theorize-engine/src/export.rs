//! Static HTML export of a scratchpad (P7; product design F9): one self-contained file
//! with the prose, typeset maths (KaTeX, bundled), optionally the code with its recorded
//! outputs and claims, and the views and figures as images.
//!
//! Live views are exported as pictures: the app sends what each view shows on screen; a
//! headless export draws them with the native renderer where it can, and leaves a note
//! where it can't (views of Python-only objects).

use crate::Engine;
use crate::error::{Error, Result};
use base64::Engine as _;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use theorize_schema::document::{Block, MathSyntax};
use theorize_schema::records::{CellOutput, CheckStatus};
use theorize_schema::{DocId, FigureId, SnapshotId};

#[derive(Debug, Clone, Default)]
pub struct ExportOptions {
    /// Include code cells (outputs and claims are always included).
    pub code: bool,
    /// PNG images for view blocks, by view ID (what the app shows), overriding the renderer.
    pub views: BTreeMap<String, Vec<u8>>,
}

const KATEX_JS: &str = include_str!("../assets/katex/katex.min.js");
const KATEX_CSS: &str = include_str!("../assets/katex/katex.min.css");

macro_rules! fonts {
    ($($n:literal),* $(,)?) => {
        &[$(($n, include_bytes!(concat!("../assets/katex/fonts/", $n, ".woff2")) as &[u8])),*]
    };
}
const FONTS: &[(&str, &[u8])] = fonts!(
    "KaTeX_AMS-Regular",
    "KaTeX_Caligraphic-Bold",
    "KaTeX_Caligraphic-Regular",
    "KaTeX_Fraktur-Bold",
    "KaTeX_Fraktur-Regular",
    "KaTeX_Main-Bold",
    "KaTeX_Main-BoldItalic",
    "KaTeX_Main-Italic",
    "KaTeX_Main-Regular",
    "KaTeX_Math-BoldItalic",
    "KaTeX_Math-Italic",
    "KaTeX_SansSerif-Bold",
    "KaTeX_SansSerif-Italic",
    "KaTeX_SansSerif-Regular",
    "KaTeX_Script-Regular",
    "KaTeX_Size1-Regular",
    "KaTeX_Size2-Regular",
    "KaTeX_Size3-Regular",
    "KaTeX_Size4-Regular",
    "KaTeX_Typewriter-Regular",
);

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn katex_css() -> String {
    let mut css = KATEX_CSS.to_owned();
    for (name, bytes) in FONTS {
        css = css.replace(
            &format!("url(fonts/{name}.woff2)"),
            &format!("url(data:font/woff2;base64,{})", b64(bytes)),
        );
    }
    css
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}

/// The LaTeX for a maths span (the app's rule, `web/src/editor/math.ts`): `!` raw LaTeX,
/// `~` forces shorthand, a backslash means LaTeX, otherwise Theorize shorthand.
pub fn math_latex(src: &str, syntax: MathSyntax) -> String {
    let s = src.trim();
    if let Some(r) = s.strip_prefix('!') {
        return r.trim().to_owned();
    }
    let (s, force) = match s.strip_prefix('~') {
        Some(r) => (r.trim(), true),
        None => (s, false),
    };
    if !force && (s.contains('\\') || syntax == MathSyntax::Latex) {
        return s.to_owned();
    }
    theorize_expr::shorthand_to_latex(s).unwrap_or_else(|_| s.to_owned())
}

/// Markdown prose to HTML, with its maths spans as KaTeX placeholders.
fn prose_html(text: &str, spans: &[(usize, usize, String, bool)]) -> String {
    prose_html_with(text, spans, &[])
}

/// [`prose_html`], with spans of `text` (`raw`: start, end, HTML) replaced by HTML
/// (anchors to a paper's statements). Raw spans overlapping maths are left alone.
fn prose_html_with(
    text: &str,
    spans: &[(usize, usize, String, bool)],
    raw: &[(usize, usize, String)],
) -> String {
    // Swap each span for a token Markdown leaves alone, render, then put them back.
    let mut cuts: Vec<(usize, usize, String)> = spans
        .iter()
        .enumerate()
        .map(|(i, (s, e, _, _))| (*s, *e, format!("MATHSPAN{i}Z")))
        .collect();
    for (i, (s, e, _)) in raw.iter().enumerate() {
        if !spans.iter().any(|(ms, me, _, _)| s < me && ms < e) {
            cuts.push((*s, *e, format!("RAWSPAN{i}Z")));
        }
    }
    cuts.sort_by_key(|c| c.0);
    let mut src = String::new();
    let mut last = 0;
    for (start, end, token) in &cuts {
        if *start < last {
            continue;
        }
        src.push_str(&text[last..*start]);
        src.push_str(token);
        last = *end;
    }
    src.push_str(&text[last..]);
    let parser = pulldown_cmark::Parser::new_ext(
        &src,
        pulldown_cmark::Options::ENABLE_TABLES | pulldown_cmark::Options::ENABLE_STRIKETHROUGH,
    );
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, parser);
    for (i, (_, _, tex, display)) in spans.iter().enumerate().rev() {
        let tag = if *display { "div" } else { "span" };
        html = html.replace(
            &format!("MATHSPAN{i}Z"),
            &format!(
                r#"<{tag} class="tex{}" data-tex="{}"></{tag}>"#,
                if *display { " display" } else { "" },
                escape(tex)
            ),
        );
    }
    for (i, (_, _, h)) in raw.iter().enumerate().rev() {
        html = html.replace(&format!("RAWSPAN{i}Z"), h);
    }
    html
}

/// An anchor to a paper's statement, as the export shows it: the statement's heading
/// ("Lemma 2.1"), linked to the paper when it has a link, or the anchor as written
/// when it names nothing.
fn anchor_html(names: &crate::engine::papers::AnchorNames, key: &str) -> String {
    match names.get(key) {
        Some(a) => {
            let title = escape(&format!("{}: {}", a.paper_title, a.heading));
            match &a.link {
                Some(link) => format!(
                    r#"<a class="anchor" href="{}" title="{title}">{}</a>"#,
                    escape(link),
                    escape(&a.heading)
                ),
                None => format!(
                    r#"<span class="anchor" title="{title}">{}</span>"#,
                    escape(&a.heading)
                ),
            }
        }
        None => format!(
            r#"<span class="anchor missing">@{}</span>"#,
            escape(key.trim_start_matches('@'))
        ),
    }
}

/// `$…$` and `$$…$$` spans in a short text (figure captions), as maths placeholders.
fn dollar_spans(t: &str) -> Vec<(usize, usize, String, bool)> {
    let mut out = Vec::new();
    let b = t.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'$' && (i == 0 || b[i - 1] != b'\\') {
            let display = b.get(i + 1) == Some(&b'$');
            let open = if display { 2 } else { 1 };
            let close = if display { "$$" } else { "$" };
            if let Some(j) = t[i + open..].find(close) {
                let inner = &t[i + open..i + open + j];
                if !inner.trim().is_empty() {
                    out.push((
                        i,
                        i + open + j + open,
                        math_latex(inner, MathSyntax::Shorthand),
                        display,
                    ));
                }
                i += open + j + open;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// A view kind's title, as the app shows it.
fn view_title(kind: &str) -> String {
    match kind {
        "phase" => "Phase plane".into(),
        "domain-colouring" | "complex" => "Domain colouring".into(),
        "plot" => "Plot".into(),
        "contour" => "Contours".into(),
        "cayley" => "Cayley graph".into(),
        "table" => "Multiplication table".into(),
        "lattice" => "Subgroup lattice".into(),
        "character-table" => "Character table".into(),
        "spectrum" => "Spectrum".into(),
        "matrix" => "Matrix".into(),
        "optimizer" => "Optimizer lab".into(),
        "hessian" => "Hessian spectrum".into(),
        "projection" => "Projection".into(),
        k => {
            let mut c = k.replace('-', " ");
            if let Some(f) = c.get_mut(..1) {
                f.make_ascii_uppercase();
            }
            c
        }
    }
}

fn image(png: &[u8], alt: &str) -> String {
    format!(
        r#"<img src="data:image/png;base64,{}" alt="{}">"#,
        b64(png),
        escape(alt)
    )
}

impl Engine {
    /// Freeze a view as a figure: store the picture as a snapshot of this run, and insert
    /// a figure block below the view (or at byte offset `at`, or at the end).
    #[allow(clippy::too_many_arguments)]
    pub fn freeze_figure(
        &mut self,
        doc: &DocId,
        view: Option<&str>,
        object: &str,
        kind: &str,
        state: serde_json::Value,
        png: Option<Vec<u8>>,
        caption: &str,
        at: Option<usize>,
    ) -> Result<(FigureId, SnapshotId)> {
        let png = match png {
            Some(p) if !p.is_empty() => p,
            _ => {
                // Headless (agents, the CLI): draw it with the native renderer.
                let (val, _) = self.value(doc, object).ok_or_else(|| {
                    Error::Query(format!("no object `{object}`; run the scratchpad"))
                })?;
                let req = theorize_render::ViewRequest {
                    kind: kind.to_owned(),
                    state: state.clone(),
                    width: 960,
                    height: 600,
                };
                self.with_env(doc, |env| theorize_render::render(&val, object, &req, env))
                    .ok_or_else(|| Error::NoDocument(doc.to_string()))?
                    .map_err(|e| {
                        Error::Query(format!("can't draw a {kind} view of `{object}` here: {e}"))
                    })?
                    .png
            }
        };
        let blob = crate::blobs::put(&self.workspace().ensure_state_dir()?.join("blobs"), &png)?;
        let snap = SnapshotId::new();
        let params: serde_json::Map<String, serde_json::Value> = self
            .params(doc)
            .iter()
            .map(|p| {
                (
                    p.name.clone(),
                    serde_json::to_value(&p.value).unwrap_or_default(),
                )
            })
            .collect();
        let oid = self.value(doc, object).map(|(_, r)| r.id);
        let run = self.last_run(doc).map(|r| r.id);
        self.records().put_snapshot(
            snap.as_str(),
            &jiff::Timestamp::now().to_string(),
            &serde_json::json!({
                "doc": doc, "object": oid, "name": object, "viewKind": kind, "state": state,
                "image": blob, "params": params, "run": run, "figure": true,
            }),
        )?;
        let fig = FigureId::new();
        let d = self
            .document(doc)
            .ok_or_else(|| Error::NoDocument(doc.to_string()))?;
        let text = self.document_text(doc).unwrap_or_default().to_owned();
        let after_view = view.and_then(|v| {
            d.blocks.iter().find_map(|b| match b {
                Block::View(vb) if vb.id.as_str() == v => Some(vb.range.end),
                _ => None,
            })
        });
        // At the end of a line, after the view or the cursor's line.
        let mut pos = after_view.or(at).unwrap_or(text.len()).min(text.len());
        while pos < text.len() && !text.is_char_boundary(pos) {
            pos += 1;
        }
        if let Some(nl) = text[pos..]
            .find('\n')
            .filter(|_| pos > 0 && !text[..pos].ends_with('\n'))
        {
            pos += nl + 1;
        }
        let mut ins = String::new();
        if pos > 0 && !text[..pos].ends_with('\n') {
            ins.push('\n');
        }
        if !text[..pos].ends_with("\n\n") && pos > 0 {
            ins.push('\n');
        }
        let caption = if caption.trim().is_empty() {
            format!("{kind} of ${object}$")
        } else {
            caption.to_owned()
        };
        ins.push_str(&figure_block(fig.as_str(), view, snap.as_str(), &caption));
        if pos < text.len() && !text[pos..].starts_with('\n') {
            ins.push('\n');
        }
        let base = d.hash.clone();
        self.edit_document_with(
            doc,
            &[theorize_schema::document::TextEdit {
                range: theorize_schema::document::TextRange {
                    start: pos,
                    end: pos,
                },
                text: ins,
            }],
            &base,
            theorize_schema::protocol::Autorun::None,
        )?;
        Ok((fig, snap))
    }

    /// The document as one self-contained HTML page.
    pub fn export_html(&self, doc: &DocId, opts: &ExportOptions) -> Result<String> {
        let d = self
            .document(doc)
            .ok_or_else(|| Error::NoDocument(doc.to_string()))?;
        let text = self.document_text(doc).unwrap_or_default();
        let blobs = self.workspace().ensure_state_dir()?.join("blobs");
        // The newest run's outputs, by cell.
        let mut outputs: BTreeMap<String, Vec<CellOutput>> = BTreeMap::new();
        if let Some(run) = self.last_run(doc) {
            for e in self.records().executions(&run.id)? {
                outputs.insert(e.cell.to_string(), e.outputs);
            }
            // A partial run: earlier runs fill in the cells it didn't touch.
            for r in self.records().runs(doc, 20)?.into_iter().skip(1) {
                for e in self.records().executions(&r.id)? {
                    outputs.entry(e.cell.to_string()).or_insert(e.outputs);
                }
            }
        }
        let checks: BTreeMap<String, _> = self
            .checks(doc)
            .into_iter()
            .map(|c| (c.id.to_string(), c))
            .collect();
        let title = text
            .lines()
            .find_map(|l| l.strip_prefix("# "))
            .unwrap_or(&d.path)
            .trim()
            .to_owned();
        let names = self.anchor_names();

        let mut body = String::new();
        for block in &d.blocks {
            match block {
                Block::Prose(p) => {
                    let base = p.range.start;
                    let spans: Vec<(usize, usize, String, bool)> = p
                        .math
                        .iter()
                        .map(|m| {
                            (
                                m.range.start - base,
                                m.range.end - base,
                                math_latex(&m.source, m.syntax),
                                m.display,
                            )
                        })
                        .collect();
                    let prose = &text[p.range.start..p.range.end];
                    let anchors: Vec<(usize, usize, String)> = if prose.contains("{@") {
                        theorize_expr::prose_anchors(prose)
                            .into_iter()
                            .map(|a| (a.span.start, a.span.end, anchor_html(&names, &a.key())))
                            .collect()
                    } else {
                        vec![]
                    };
                    body.push_str(&prose_html_with(prose, &spans, &anchors));
                }
                Block::Cell(c) => {
                    let outs = outputs.get(c.id.as_str()).cloned().unwrap_or_default();
                    let mut o = String::new();
                    for out in &outs {
                        match out {
                            CellOutput::Text { text, .. } => {
                                writeln!(o, r#"<pre class="out">{}</pre>"#, escape(text.trim_end())).ok();
                            }
                            CellOutput::Value { repr, latex, .. } => match latex {
                                Some(t) => writeln!(o, r#"<div class="value"><div class="tex display" data-tex="{}"></div></div>"#, escape(t)).ok(),
                                None => writeln!(o, r#"<pre class="value">{}</pre>"#, escape(repr)).ok(),
                            }
                            .unwrap_or_default(),
                            CellOutput::Check { check } => {
                                if let Some(c) = checks.get(check.as_str()) {
                                    let (cls, mark) = match c.status {
                                        CheckStatus::Pass => ("pass", "✓"),
                                        CheckStatus::Fail => ("fail", "✗"),
                                        CheckStatus::Error => ("fail", "!"),
                                        CheckStatus::Stale => ("stale", "○"),
                                        CheckStatus::Unmet => ("stale", "–"),
                                    };
                                    let detail = match (&c.lhs, &c.rhs) {
                                        (Some(l), Some(r)) => format!(" <span class=\"detail\">{} vs {}</span>", escape(l), escape(r)),
                                        _ => c.message.as_deref().map(|m| format!(" <span class=\"detail\">{}</span>", escape(m))).unwrap_or_default(),
                                    };
                                    let cites = if c.anchors.is_empty() {
                                        String::new()
                                    } else {
                                        format!(
                                            r#" <span class="anchors">{}</span>"#,
                                            c.anchors.iter().map(|k| anchor_html(&names, k)).collect::<Vec<_>>().join(" ")
                                        )
                                    };
                                    writeln!(o, r#"<div class="claim {cls}"><b>{mark}</b> {}{cites}{detail}</div>"#, escape(&c.label)).ok();
                                }
                            }
                            CellOutput::Error { error } => {
                                writeln!(o, r#"<pre class="error">{}: {}</pre>"#, escape(&error.name), escape(&error.message)).ok();
                            }
                            CellOutput::Rich { mime, data } if mime.starts_with("image/") => {
                                writeln!(o, r#"<img src="data:{mime};base64,{data}" alt="">"#).ok();
                            }
                            CellOutput::Rich { .. } => {}
                        }
                    }
                    if opts.code && c.options.hide != theorize_schema::document::HidePolicy::Code {
                        let lang = serde_json::to_value(&c.lang)
                            .ok()
                            .and_then(|v| v.as_str().map(str::to_owned))
                            .unwrap_or_default();
                        writeln!(body, r#"<div class="cell"><pre class="code" data-lang="{}"><code>{}</code></pre>{o}</div>"#, escape(&lang), escape(c.source.trim_end())).ok();
                    } else if !o.is_empty() {
                        writeln!(body, r#"<div class="cell">{o}</div>"#).ok();
                    }
                }
                Block::View(v) => {
                    let name = v
                        .bindings
                        .first()
                        .map(|b| b.name.clone())
                        .unwrap_or_default();
                    let caption = format!("{}: {}", view_title(&v.view_kind), name);
                    let png = match opts.views.get(v.id.as_str()) {
                        Some(p) => Some(p.clone()),
                        None => self.value(doc, &name).and_then(|(val, _)| {
                            let req = theorize_render::ViewRequest {
                                kind: v.view_kind.clone(),
                                state: v.state.clone(),
                                width: 960,
                                height: v.height.unwrap_or(540).clamp(240, 1200),
                            };
                            self.with_env(doc, |env| {
                                theorize_render::render(&val, &name, &req, env).ok()
                            })
                            .flatten()
                            .map(|r| r.png)
                        }),
                    };
                    match png {
                        Some(p) => writeln!(body, r#"<figure class="view">{}<figcaption>{}</figcaption></figure>"#, image(&p, &caption), escape(&caption)).ok(),
                        None => {
                            writeln!(body, r#"<figure class="view missing"><div>{} (not exported: export from the app to include it)</div></figure>"#, escape(&caption)).ok()
                        }
                    };
                }
                Block::Exercise(x) => {
                    let title = x
                        .title
                        .as_deref()
                        .map(|t| format!(": {}", escape(t)))
                        .unwrap_or_default();
                    writeln!(body, r#"<section class="exercise"><div class="ex-title">Exercise{title}</div>{}</section>"#, prose_html(&x.body, &dollar_spans(&x.body))).ok();
                }
                Block::Hint(n) | Block::Solution(n) => {
                    let what = if matches!(block, Block::Hint(_)) {
                        "Hint"
                    } else {
                        "Solution"
                    };
                    writeln!(
                        body,
                        r#"<details class="ex-note"><summary>{what}</summary>{}</details>"#,
                        prose_html(&n.body, &dollar_spans(&n.body))
                    )
                    .ok();
                }
                Block::Ink(k) => {
                    let ink = self.ink(&k.id).unwrap_or_default();
                    let caption = if k.caption.is_empty() {
                        String::new()
                    } else {
                        format!(
                            "<figcaption>{}</figcaption>",
                            prose_html(&k.caption, &dollar_spans(&k.caption))
                        )
                    };
                    writeln!(
                        body,
                        r#"<figure class="ink">{}{caption}</figure>"#,
                        crate::engine::ink::svg(&ink, k.height, None)
                    )
                    .ok();
                }
                Block::Figure(f) => {
                    let snap = f
                        .snapshot
                        .as_ref()
                        .and_then(|s| self.records().snapshot(s.as_str()).ok().flatten());
                    let png = snap
                        .as_ref()
                        .and_then(|s| s["image"].as_str())
                        .and_then(|b| crate::blobs::get(&blobs, b).ok());
                    let caption = prose_html(&f.caption, &dollar_spans(&f.caption));
                    match png {
                        Some(p) => writeln!(body, r#"<figure class="figure">{}<figcaption>{caption}</figcaption></figure>"#, image(&p, &f.caption)).ok(),
                        None => writeln!(body, r#"<figure class="figure missing"><div>figure image missing</div><figcaption>{caption}</figcaption></figure>"#).ok(),
                    };
                }
            }
        }
        let run_line = self
            .last_run(doc)
            .map(|r| {
                format!(
                    "run {} · {}{}",
                    r.started.get(..16).unwrap_or(&r.started).replace('T', " "),
                    match (r.passed, r.failed) {
                        (Some(p), Some(0)) if p > 0 => format!("{p} claims ✓"),
                        (Some(p), Some(f)) if p + f > 0 => format!("{p} ✓ {f} ✗"),
                        _ => "no claims".into(),
                    },
                    r.label.map(|l| format!(" · “{l}”")).unwrap_or_default()
                )
            })
            .unwrap_or_else(|| "not run".into());
        Ok(format!(
            r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="generator" content="Theorize">
<title>{title}</title>
<style>{katex}</style>
<style>{STYLE}</style>
</head>
<body>
<main>
{body}
</main>
<footer>Exported from Theorize · {path} · {run_line}</footer>
<script>{KATEX_JS}</script>
<script>
for (const el of document.querySelectorAll("[data-tex]")) {{
  try {{ katex.render(el.dataset.tex, el, {{ displayMode: el.classList.contains("display"), throwOnError: false }}); }}
  catch (e) {{ el.textContent = el.dataset.tex; }}
}}
</script>
</body>
</html>
"#,
            title = escape(&title),
            katex = katex_css(),
            path = escape(&d.path),
            run_line = escape(&run_line),
        ))
    }

    /// Export to a workspace file (default `export/<name>.html`); returns its path.
    pub fn export_to(
        &self,
        doc: &DocId,
        path: Option<&str>,
        opts: &ExportOptions,
    ) -> Result<String> {
        let html = self.export_html(doc, opts)?;
        let d = self
            .document(doc)
            .ok_or_else(|| Error::NoDocument(doc.to_string()))?;
        let rel = match path {
            Some(p) => p.to_owned(),
            None => {
                let stem = std::path::Path::new(&d.path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "document".into());
                format!("export/{stem}.html")
            }
        };
        let abs = self.workspace().resolve(&rel)?;
        if let Some(dir) = abs.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&abs, html)?;
        Ok(rel)
    }
}

/// Figure snapshots: `figure.freeze` stores the picture and adds a figure block.
pub fn figure_block(id: &str, from: Option<&str>, snap: &str, caption: &str) -> String {
    let from = from.map(|v| format!(r#" from="{v}""#)).unwrap_or_default();
    format!(
        "::: figure {{#{id}{from} snap=\"{snap}\"}}\n{}\n:::\n",
        caption.trim()
    )
}

const STYLE: &str = r#"
:root { --ink: #1d1f23; --muted: #6b6f78; --rule: #e4e1da; --paper: #fbfaf7; --coral: #d4543f; --sky: #2f74b5; --green: #2f8a4f; }
* { box-sizing: border-box; }
body { margin: 0; background: var(--paper); color: var(--ink);
  font: 18px/1.6 "STIX Two Text", "Iowan Old Style", "Palatino", Georgia, serif; }
main { max-width: 760px; margin: 0 auto; padding: 56px 24px 32px; }
h1 { font-size: 2.1em; line-height: 1.2; margin: 0 0 0.6em; font-weight: 600; }
h2 { font-size: 1.4em; margin: 1.8em 0 0.5em; font-weight: 600; }
h3 { font-size: 1.15em; margin: 1.5em 0 0.4em; }
a { color: var(--sky); }
code, pre { font: 14px/1.5 "SF Mono", "JetBrains Mono", Menlo, monospace; }
p code { background: #efece5; padding: 0.05em 0.3em; border-radius: 3px; }
.cell { margin: 1.2em 0; }
pre.code { background: #f1efe9; border: 1px solid var(--rule); border-radius: 6px; padding: 12px 14px; overflow-x: auto; margin: 0; }
pre.code::before { content: attr(data-lang); float: right; color: var(--muted); font-size: 11px; text-transform: uppercase; letter-spacing: 0.05em; }
pre.out, pre.value { margin: 6px 0 0; padding: 6px 14px; color: #3d4048; white-space: pre-wrap; border-left: 2px solid var(--rule); }
div.value { margin: 6px 0 0; padding-left: 14px; border-left: 2px solid var(--rule); }
pre.error { margin: 6px 0 0; padding: 6px 14px; color: var(--coral); border-left: 2px solid var(--coral); white-space: pre-wrap; }
.claim { margin: 6px 0 0; padding: 4px 14px; font-size: 16px; border-left: 2px solid var(--rule); }
.claim b { display: inline-block; width: 1.1em; }
.claim.pass b { color: var(--green); } .claim.fail b { color: var(--coral); } .claim.stale { color: var(--muted); }
.claim .detail { color: var(--muted); font-size: 14px; font-family: "SF Mono", Menlo, monospace; }
.anchor { font-size: 0.85em; padding: 0 6px; border: 1px solid var(--rule); border-radius: 9px; color: inherit; text-decoration: none; white-space: nowrap; }
a.anchor:hover { border-color: currentColor; }
.anchor.missing { color: var(--muted); border-style: dashed; }
.claim .anchors { margin-left: 4px; }
figure { margin: 1.6em 0; text-align: center; }
figure.ink svg { width: 100%; height: auto; background: #fbfaf6; border: 1px solid #ddd8cc; border-radius: 8px; }
figure img { max-width: 100%; border-radius: 6px; border: 1px solid var(--rule); background: #15171b; }
figcaption { color: var(--muted); font-size: 15px; margin-top: 6px; }
.exercise { margin: 22px 0 8px; padding: 10px 16px; border: 1px solid var(--rule); border-left: 3px solid var(--accent, #7aa2d4); border-radius: 6px; }
.exercise .ex-title { font-weight: 600; margin-bottom: 4px; }
.ex-note { margin: 6px 0; padding: 4px 16px; color: var(--muted); }
.ex-note summary { cursor: pointer; }
figcaption p { margin: 0; }
figure.missing > div { padding: 28px; border: 1px dashed var(--rule); border-radius: 6px; color: var(--muted); font-size: 15px; }
.tex.display { display: block; margin: 0.8em 0; overflow-x: auto; overflow-y: hidden; }
table { border-collapse: collapse; margin: 1em 0; } th, td { border-bottom: 1px solid var(--rule); padding: 4px 10px; }
footer { max-width: 760px; margin: 0 auto; padding: 16px 24px 48px; color: var(--muted); font-size: 13px; border-top: 1px solid var(--rule); }
"#;
