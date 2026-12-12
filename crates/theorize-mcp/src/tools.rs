//! The MCP tools (technical design §8.2): definitions and handlers.

use crate::edits;
use base64::Engine as _;
use serde_json::{Value as Json, json};
use theorize_engine::{Engine, Need};
use theorize_schema::agents::{ActivityAction, ActivityTarget, ProposalStatus};
use theorize_schema::document::{Block, CellLang, TextEdit, TextRange};
use theorize_schema::protocol::DocRef;
use theorize_schema::records::{CellOutput, CheckStatus, ExecStatus};
use theorize_schema::session::{ArrayDType, ParamValue, Query, Region};
use theorize_schema::{AgentSessionId, DocId, ObjectId, ProposalId, QueryId};

pub enum ToolError {
    Unknown,
    Failed(String),
}

impl<E: std::fmt::Display> From<E> for ToolError {
    fn from(e: E) -> Self {
        ToolError::Failed(e.to_string())
    }
}

type R<T> = Result<T, ToolError>;

fn fail<T>(m: impl Into<String>) -> R<T> {
    Err(ToolError::Failed(m.into()))
}

/// A tool result: content blocks plus optional structured content.
pub struct ToolOut {
    text: String,
    images: Vec<(Vec<u8>, &'static str)>,
    structured: Option<Json>,
}

impl ToolOut {
    fn text(text: impl Into<String>) -> ToolOut {
        ToolOut {
            text: text.into(),
            images: vec![],
            structured: None,
        }
    }
    fn with(mut self, data: Json) -> ToolOut {
        self.structured = Some(data);
        self
    }
    pub fn into_json(self) -> Json {
        let mut content = Vec::new();
        for (bytes, mime) in self.images {
            content.push(json!({ "type": "image", "data": base64::engine::general_purpose::STANDARD.encode(bytes), "mimeType": mime }));
        }
        let mut text = self.text;
        if let Some(s) = &self.structured {
            // Clients without structured-content support still see the data.
            text.push_str("\n\n```json\n");
            text.push_str(&serde_json::to_string_pretty(s).unwrap_or_default());
            text.push_str("\n```");
        }
        content.push(json!({ "type": "text", "text": text }));
        let mut out = json!({ "content": content, "isError": false });
        if let Some(s) = self.structured {
            out["structuredContent"] = s;
        }
        out
    }
}

// ── catalogue ────────────────────────────────────────────────────────────────

fn tool(
    name: &str,
    title: &str,
    description: &str,
    props: Json,
    required: &[&str],
    read_only: bool,
) -> Json {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": { "type": "object", "properties": props, "required": required, "additionalProperties": false },
        "annotations": { "readOnlyHint": read_only, "destructiveHint": false, "idempotentHint": read_only, "openWorldHint": false },
    })
}

fn doc_prop() -> Json {
    json!({ "type": "string", "description": "Scratchpad path relative to the workspace (e.g. `scratch/hopf.md`) or its ID (`doc_…`)" })
}

fn object_prop() -> Json {
    json!({ "type": "string", "description": "Object name in the scratchpad (e.g. `F`) or its ID (`o_…`)" })
}

fn region_prop() -> Json {
    json!({ "type": "object", "description": "Domain region, default [-3, 3]²", "properties": {
        "lo": { "type": "array", "items": { "type": "number" } }, "hi": { "type": "array", "items": { "type": "number" } } } })
}

fn edits_prop() -> Json {
    json!({ "type": "array", "description": "Text edits, anchored on exact text. Each is {find, replace, occurrence?}, {insert_after, text}, {insert_before, text}, {append} or {start, end, text} (byte offsets).", "items": { "type": "object" } })
}

pub fn catalogue() -> Vec<Json> {
    vec![
        tool(
            "workspace_info",
            "Workspace",
            "Workspace name, scratchpads, this session's permissions and what the engine can do.",
            json!({}),
            &[],
            true,
        ),
        tool(
            "list_documents",
            "List scratchpads",
            "Scratchpads in the workspace with their titles.",
            json!({}),
            &[],
            true,
        ),
        tool(
            "read_document",
            "Read scratchpad",
            "A scratchpad's text, plus an index of its cells (lines, language, names defined and read), views, objects and claims.",
            json!({ "doc": doc_prop() }),
            &["doc"],
            true,
        ),
        tool(
            "read_ink",
            "Read handwriting",
            "An ink block's handwriting (`::: ink {#ink_…}`) as an image, cropped to the strokes. To transcribe it, add the result with add_cell `after` the ink block; the handwriting stays.",
            json!({ "doc": doc_prop(), "ink": { "type": "string", "description": "Ink block ID (ink_…)" } }),
            &["doc", "ink"],
            true,
        ),
        tool(
            "create_document",
            "New scratchpad",
            "Create a scratchpad. The file is created with its title; any body text becomes a proposal (or is applied directly if allowed).",
            json!({
            "path": { "type": "string", "description": "New path ending in .md, e.g. `scratch/idea.md`" },
            "title": { "type": "string" },
            "text": { "type": "string", "description": "Body (Markdown with ```th cells)" },
            "summary": { "type": "string", "description": "One line describing the content, for review" } }),
            &["path", "title"],
            false,
        ),
        tool(
            "propose_edit",
            "Propose edit",
            "Propose text edits to a scratchpad. Returns the proposal and a preview: the claims and errors the document would have with the edit applied. The user accepts or rejects it unless direct edits are allowed.",
            json!({
            "doc": doc_prop(), "edits": edits_prop(),
            "summary": { "type": "string", "description": "One line describing the change" },
            "rationale": { "type": "string", "description": "Why, for the reviewer" } }),
            &["doc", "edits", "summary"],
            false,
        ),
        tool(
            "add_cell",
            "Add cell",
            "Propose a new native (```th) cell, after a given cell or at the end.",
            json!({
            "doc": doc_prop(), "source": { "type": "string", "description": "Cell source, one statement per line" },
            "after": { "type": "string", "description": "Cell ID (c_…) or ink block ID (ink_…) to insert after (default: end of document)" },
            "prose": { "type": "string", "description": "Optional Markdown to put before the cell" },
            "summary": { "type": "string" }, "rationale": { "type": "string" } }),
            &["doc", "source", "summary"],
            false,
        ),
        tool(
            "add_check",
            "Add claim",
            "Propose a claim (`check …`) in an existing cell or a new one. The reply previews whether it holds.",
            json!({
            "doc": doc_prop(), "expression": { "type": "string", "description": "e.g. `det(A) == -2` or `tr(J) ~= 2*mu, tol=1e-6`" },
            "label": { "type": "string" }, "cell": { "type": "string", "description": "Cell ID to append to (default: a new cell at the end)" },
            "rationale": { "type": "string" } }),
            &["doc", "expression"],
            false,
        ),
        tool(
            "run_document",
            "Run scratchpad",
            "Run every cell in dependency order. Returns each cell's status and output, the objects defined and the claims.",
            json!({ "doc": doc_prop() }),
            &["doc"],
            false,
        ),
        tool(
            "run_cell",
            "Run cell",
            "Run one cell and the cells that depend on it.",
            json!({ "doc": doc_prop(), "cell": { "type": "string", "description": "Cell ID (c_…)" } }),
            &["doc", "cell"],
            false,
        ),
        tool(
            "list_objects",
            "List objects",
            "Objects a scratchpad defines, with type and one-line summary.",
            json!({ "doc": doc_prop() }),
            &["doc"],
            true,
        ),
        tool(
            "inspect_object",
            "Inspect object",
            "An object's type, facts, dependencies, the queries and views it supports, and a text description of what its default view shows.",
            json!({ "doc": doc_prop(), "object": object_prop() }),
            &["object"],
            true,
        ),
        tool(
            "query",
            "Query object",
            "Ask an object for data or an analysis (kinds listed by inspect_object). Arrays are summarised unless `full` is set.",
            json!({
            "doc": doc_prop(), "object": object_prop(), "kind": { "type": "string" }, "args": { "type": "object" },
            "region": region_prop(), "resolution": { "type": "array", "items": { "type": "integer" } },
            "full": { "type": "boolean", "description": "Include array values (up to 100k numbers)" } }),
            &["object", "kind"],
            true,
        ),
        tool(
            "snapshot_view",
            "Snapshot view",
            "Render an object's view (or a view block in the scratchpad) to an image, with a precise text description of what it shows: fixed points, cycles, eigenvalues, group structure…",
            json!({
            "doc": doc_prop(), "object": object_prop(), "view": { "type": "string", "description": "View block ID (v_…) instead of an object" },
            "kind": { "type": "string", "description": "View kind (phase, plot, contour, domain-colouring, cobweb, curve, linear-map, matrix, cayley, table, lattice); default: the object's" },
            "state": { "type": "object", "description": "View state: camera {cx, cy, span}, trajectories [[x, y]…], …" },
            "width": { "type": "integer" }, "height": { "type": "integer" } }),
            &[],
            true,
        ),
        tool(
            "set_param",
            "Set param",
            "Move a param; dependent cells re-run. Returns the claims afterwards.",
            json!({
            "doc": doc_prop(), "name": { "type": "string" }, "value": { "description": "A number (or [re, im], a list, a string, a boolean)" } }),
            &["doc", "name", "value"],
            false,
        ),
        tool(
            "sweep",
            "Sweep param",
            "Evaluate claims at each value of a param, then restore it. Returns a table of claim statuses per value.",
            json!({
            "doc": doc_prop(), "name": { "type": "string" }, "values": { "type": "array", "items": { "type": "number" } },
            "claims": { "type": "array", "items": { "type": "string" }, "description": "Claim labels to report (default: all)" } }),
            &["doc", "name", "values"],
            false,
        ),
        tool(
            "list_checks",
            "List claims",
            "Claims in a scratchpad with status, both sides and messages.",
            json!({ "doc": doc_prop() }),
            &["doc"],
            true,
        ),
        tool(
            "list_runs",
            "List runs",
            "Recent runs of a scratchpad.",
            json!({ "doc": doc_prop(), "limit": { "type": "integer" } }),
            &["doc"],
            true,
        ),
        tool(
            "quiz_history",
            "Quiz history",
            "Earlier quizzes on a lesson and every attempt: each question's prompt, the learner's answer and whether it was right. Read it before writing the next quiz.",
            json!({ "lesson": { "type": "string", "description": "the lesson's path, e.g. courses/linear-algebra/01-vectors.md" } }),
            &["lesson"],
            true,
        ),
        tool(
            "write_quiz",
            "Write a quiz",
            "Write a quiz on a lesson (lesson format: `::: exercise {#q1}`, an answer cell `answer=q1` holding `???`, a hidden check cell `check=q1 hide=code`, a `::: solution` whose first code block is the answer). The engine runs it as written and with the solutions filled in before writing; if anything fails it returns the problems and writes nothing. `replace` rewrites a quiz the learner hasn't submitted yet. Returns the quiz's path.",
            json!({
                "lesson": { "type": "string" },
                "text": { "type": "string", "description": "the quiz in Markdown (front matter is added)" },
                "replace": { "type": "string", "description": "path of an unsubmitted quiz to rewrite" }
            }),
            &["lesson", "text"],
            false,
        ),
        tool(
            "list_lessons",
            "List lessons",
            "The workspace's courses and lessons with the learner's progress on each exercise (todo, done, wrong).",
            json!({}),
            &[],
            true,
        ),
        tool(
            "compare_runs",
            "Compare runs",
            "What changed between two runs of a scratchpad: code per cell, params, claims (✗ → ✓), objects' facts, snapshots. `a` and `b` are run IDs, run numbers as the app shows them (1 is the first run), or `latest`.",
            json!({ "doc": doc_prop(), "a": { "type": ["string", "integer"] }, "b": { "type": ["string", "integer"] } }),
            &["doc", "a", "b"],
            true,
        ),
        tool(
            "export_document",
            "Export as HTML",
            "Export a scratchpad as one self-contained HTML file (prose, typeset maths, outputs and claims, views and figures as images) into the workspace (default export/<name>.html). Views of Python-only objects are noted, not drawn.",
            json!({ "doc": doc_prop(), "code": { "type": "boolean", "description": "include the code cells" }, "path": { "type": "string" } }),
            &["doc"],
            false,
        ),
        tool(
            "list_proposals",
            "List proposals",
            "Proposals and their status (open only unless `all`).",
            json!({ "doc": doc_prop(), "all": { "type": "boolean" } }),
            &[],
            true,
        ),
    ]
}

// ── dispatch ─────────────────────────────────────────────────────────────────

/// Tools that may run Python the agent hasn't run before (when the doc has Python cells).
pub fn may_run_python(name: &str) -> bool {
    matches!(name, "run_document" | "run_cell")
}

/// Whether `doc` (an argument value) names a document with Python cells.
pub fn doc_has_python(e: &mut Engine, a: &Json) -> Option<String> {
    let doc = doc_arg(e, a).ok()?;
    let d = e.document(&doc)?;
    let n = d
        .blocks
        .iter()
        .filter(|b| matches!(b, Block::Cell(c) if c.lang == theorize_schema::document::CellLang::Python))
        .count();
    (n > 0).then(|| {
        format!(
            "{n} Python cell{} in {}",
            if n == 1 { "" } else { "s" },
            d.path
        )
    })
}

/// [`call`], optionally allowing new Python code for this one call (the user said
/// "allow once").
pub fn call_with(
    e: &mut Engine,
    sid: &AgentSessionId,
    name: &str,
    a: &Json,
    run_once: bool,
) -> R<ToolOut> {
    let need = match name {
        "workspace_info" | "list_documents" | "read_document" | "read_ink" | "list_objects"
        | "inspect_object" | "list_checks" | "list_runs" | "list_proposals" | "compare_runs"
        | "list_lessons" | "quiz_history" => Need::Read,
        "query" | "snapshot_view" | "run_document" | "run_cell" | "export_document"
        | "write_quiz" => Need::Query,
        "set_param" | "sweep" => Need::Params,
        "create_document" | "propose_edit" | "add_cell" | "add_check" => Need::Propose,
        _ => return Err(ToolError::Unknown),
    };
    e.allow(sid, need, name)?;
    let actor = e.session(sid).map(|s| s.actor()).expect("session exists");
    // Python that hasn't run yet needs the `run` permission (D32); native cells and
    // re-runs of unchanged Python code don't.
    let may_run = e
        .session(sid)
        .is_some_and(|s| s.permissions.run == theorize_schema::agents::RunPermission::Allowed);
    e.allow_new_python(may_run || run_once);
    e.set_actor(actor.clone(), theorize_schema::records::Via::Mcp);
    let out = match name {
        "workspace_info" => workspace_info(e, sid),
        "list_documents" => list_documents(e),
        "read_document" => read_document(e, a),
        "read_ink" => read_ink(e, a),
        "create_document" => create_document(e, sid, a),
        "propose_edit" => propose_edit(e, sid, a),
        "add_cell" => add_cell(e, sid, a),
        "add_check" => add_check(e, sid, a),
        "run_document" => run(e, a, None),
        "run_cell" => {
            let cell = theorize_schema::CellId::parse(str_arg(a, "cell")?)?;
            run(e, a, Some(cell))
        }
        "list_objects" => list_objects(e, a),
        "inspect_object" => inspect_object(e, a),
        "query" => query(e, a),
        "snapshot_view" => snapshot(e, a),
        "set_param" => set_param(e, a),
        "sweep" => sweep(e, a),
        "list_checks" => list_checks(e, a),
        "list_runs" => list_runs(e, a),
        "list_lessons" => list_lessons(e),
        "quiz_history" => quiz_history(e, a),
        "write_quiz" => write_quiz(e, a),
        "compare_runs" => compare_runs(e, a),
        "export_document" => export_document(e, a),
        "list_proposals" => list_proposals(e, a),
        _ => unreachable!(),
    };
    e.set_actor(
        theorize_schema::records::Actor::User,
        theorize_schema::records::Via::App,
    );
    e.allow_new_python(true);
    let action = match need {
        Need::Read => ActivityAction::Read,
        Need::Query if name.starts_with("run") => ActivityAction::Run,
        Need::Query if name == "snapshot_view" => ActivityAction::Snapshot,
        Need::Query => ActivityAction::Query,
        Need::Params => ActivityAction::ParamSet,
        _ => ActivityAction::Proposal,
    };
    // Proposals log themselves in the engine; everything else is logged here.
    if need != Need::Propose {
        let doc = a
            .get("doc")
            .and_then(Json::as_str)
            .and_then(|d| resolve_doc(e, d).ok());
        e.log_activity(
            &actor,
            action,
            name,
            ActivityTarget {
                doc,
                ..Default::default()
            },
            compact_args(a, out.is_ok()),
        );
    }
    out
}

fn compact_args(a: &Json, ok: bool) -> Json {
    let mut v = a.clone();
    if let Some(o) = v.as_object_mut() {
        o.remove("text");
        o.remove("edits");
        o.insert("ok".into(), ok.into());
    }
    v
}

fn str_arg<'a>(a: &'a Json, k: &str) -> R<&'a str> {
    a.get(k)
        .and_then(Json::as_str)
        .ok_or_else(|| ToolError::Failed(format!("missing `{k}`")))
}

fn resolve_doc(e: &mut Engine, d: &str) -> R<DocId> {
    let r = if d.starts_with("doc_") {
        DocRef::Id(DocId::parse(d)?)
    } else {
        DocRef::Path {
            path: d.trim_start_matches("./").to_owned(),
        }
    };
    let id = e.open_document(&r)?;
    e.refresh_from_disk(&id)?;
    Ok(id)
}

fn doc_arg(e: &mut Engine, a: &Json) -> R<DocId> {
    resolve_doc(e, str_arg(a, "doc")?)
}

/// (doc, name) for an `object` argument: a name (needs `doc`) or an `o_…` ID.
fn object_arg(e: &mut Engine, a: &Json) -> R<(DocId, String)> {
    let o = str_arg(a, "object")?;
    if o.starts_with("o_") {
        let oid = ObjectId::parse(o)?;
        return e
            .locate_object(&oid)
            .ok_or_else(|| ToolError::Failed(format!("no object {o}; run the scratchpad first")));
    }
    let doc = doc_arg(e, a)?;
    if e.object_by_name(&doc, o).is_none() {
        let st = e.objects(&doc);
        if st.is_empty() {
            e.run_document(&doc)?;
        }
    }
    if e.object_by_name(&doc, o).is_none() {
        let names: Vec<String> = e
            .objects(&doc)
            .iter()
            .flat_map(|r| r.names.clone())
            .collect();
        return fail(format!(
            "no object `{o}` in this scratchpad (objects: {})",
            if names.is_empty() {
                "none".into()
            } else {
                names.join(", ")
            }
        ));
    }
    Ok((doc, o.to_owned()))
}

fn line_of(text: &str, at: usize) -> usize {
    text[..at.min(text.len())]
        .bytes()
        .filter(|b| *b == b'\n')
        .count()
        + 1
}

// ── handlers ─────────────────────────────────────────────────────────────────

fn workspace_info(e: &mut Engine, sid: &AgentSessionId) -> R<ToolOut> {
    let docs = e.list_documents()?;
    let ws = e.workspace();
    let perms = e.session(sid).map(|s| s.permissions.clone());
    let data = json!({
        "name": ws.meta().name,
        "root": ws.root.display().to_string(),
        "documents": docs.iter().map(|d| json!({ "path": d.path, "title": d.title, "id": d.id })).collect::<Vec<_>>(),
        "permissions": perms,
        "hosts": { "native": "available", "python": "not yet available (coming in a later phase); python cells are skipped" },
        "engine": env!("CARGO_PKG_VERSION"),
    });
    let p = perms.unwrap_or_default();
    Ok(ToolOut::text(format!(
        "Workspace “{}” with {} scratchpad(s). Edits: {:?} (proposals need the user's review unless direct). Native ```th cells run; Python is not available yet.",
        ws.meta().name,
        docs.len(),
        p.edit
    ))
    .with(data))
}

fn list_documents(e: &mut Engine) -> R<ToolOut> {
    let docs = e.list_documents()?;
    let lines: Vec<String> = docs
        .iter()
        .map(|d| format!("- {} — {}", d.path, d.title))
        .collect();
    Ok(ToolOut::text(if lines.is_empty() {
        "No scratchpads yet (create one with create_document).".into()
    } else {
        lines.join("\n")
    })
    .with(json!({ "documents": docs })))
}

fn read_document(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    // A guided lesson comes without the checks and solutions of unfinished exercises.
    let text = e.agent_text(&doc).unwrap_or_default();
    let guard = e.tutor_guard(&doc);
    let d = e.document(&doc).cloned().expect("open");
    let mut cells = Vec::new();
    let mut views = Vec::new();
    let mut inks = Vec::new();
    for b in &d.blocks {
        match b {
            Block::Cell(c) => {
                let a = theorize_engine::native::analyse_cell(&c.source);
                cells.push(json!({
                    "id": c.id, "lang": c.lang, "name": c.name,
                    "lines": [line_of(&text, c.range.start), line_of(&text, c.range.end.saturating_sub(1))],
                    "defines": if c.lang == CellLang::Th { json!(a.defines) } else { Json::Null },
                    "reads": if c.lang == CellLang::Th { json!(a.reads) } else { Json::Null },
                }));
            }
            Block::Ink(k) => inks.push(json!({ "id": k.id, "caption": k.caption, "line": line_of(&text, k.range.start) })),
            Block::View(v) => views.push(json!({ "id": v.id, "kind": v.view_kind, "of": v.bindings.iter().map(|b| &b.name).collect::<Vec<_>>(), "line": line_of(&text, v.range.start) })),
            _ => {}
        }
    }
    let objects: Vec<Json> = e
        .objects(&doc)
        .iter()
        .map(|o| json!({ "name": o.names.join(", "), "type": o.ty.name, "summary": o.summary }))
        .collect();
    let checks: Vec<Json> = e
        .checks(&doc)
        .iter()
        .map(|c| json!({ "label": c.label, "status": c.status }))
        .collect();
    let guided = guard.is_some();
    let diags: Vec<String> = e
        .diagnostics(&doc)
        .iter()
        .map(|d| d.message.clone())
        .collect();
    let open = e.records().proposals(Some(&doc), false)?.len();
    let note = if objects.is_empty() {
        "\n(Not run in this session yet: run_document evaluates it.)"
    } else {
        ""
    };
    let note = if guided {
        format!(
            "{note}\n(A guided lesson: checks and solutions of exercises the learner hasn't finished are hidden, and their answer cells are theirs to write. Tutor with questions; see the `tutor` prompt.)"
        )
    } else {
        note.to_owned()
    };
    Ok(ToolOut::text(format!("{} — {} (hash {}){}\n\n{}", d.path, d.title, &d.hash[..12], note, text)).with(json!({
        "id": d.id, "path": d.path, "title": d.title, "hash": d.hash,
        "cells": cells, "views": views, "ink": inks, "objects": objects, "claims": checks, "diagnostics": diags, "openProposals": open,
    })))
}

fn read_ink(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    let want = str_arg(a, "ink")?;
    let d = e.document(&doc).expect("open");
    let block = d
        .blocks
        .iter()
        .find_map(|b| match b {
            Block::Ink(k) if k.id.as_str() == want => Some(k.clone()),
            _ => None,
        })
        .ok_or_else(|| ToolError::Failed(format!("no ink block {want} in this scratchpad")))?;
    let text = e.document_text(&doc).unwrap_or_default();
    let line = line_of(text, block.range.start);
    let ink = e.ink(&block.id)?;
    let Some(png) = theorize_engine::engine::ink::png(&ink) else {
        return Ok(ToolOut::text(format!(
            "Ink block {want} (line {line}) has no handwriting yet."
        )));
    };
    let caption = if block.caption.is_empty() {
        String::new()
    } else {
        format!(", captioned \"{}\"", block.caption)
    };
    let block_text = text[block.range.start..block.range.end].trim_end();
    let mut out = ToolOut::text(format!(
        "Handwriting in {} at line {line}{caption}: {} strokes, shown cropped to the writing. The block's text, to anchor an edit after it (`insert_after`):\n{block_text}",
        d.path,
        ink.strokes.len()
    ))
    .with(json!({ "ink": block.id, "line": line, "strokes": ink.strokes.len(), "block": block_text }));
    out.images.push((png, "image/png"));
    Ok(out)
}

fn proposal_text(p: &theorize_schema::agents::Proposal) -> String {
    let mut s = match p.status {
        ProposalStatus::Accepted => format!("Applied ({}): {}", p.id, p.summary),
        ProposalStatus::Open => format!(
            "Proposal {} is waiting for the user's review: {}",
            p.id, p.summary
        ),
        other => format!("Proposal {} is {:?}: {}", p.id, other, p.summary),
    };
    let pv = &p.preview;
    if !pv.checks.is_empty() {
        s.push_str("\n\nClaims with this change:");
        for c in &pv.checks {
            let mark = match c.status {
                CheckStatus::Pass => "✓",
                CheckStatus::Fail => "✗",
                CheckStatus::Unmet => "–",
                _ => "!",
            };
            let sides = match (&c.lhs, &c.rhs) {
                (Some(l), Some(r)) => format!(" ({l} vs {r})"),
                _ => String::new(),
            };
            s.push_str(&format!(
                "\n  {mark} {}{sides}{}",
                c.label,
                c.message
                    .as_ref()
                    .map(|m| format!(" — {m}"))
                    .unwrap_or_default()
            ));
        }
    }
    for err in pv.errors.iter().chain(pv.diagnostics.iter()) {
        s.push_str(&format!("\n  ! {err}"));
    }
    s
}

fn propose(
    e: &mut Engine,
    sid: &AgentSessionId,
    doc: &DocId,
    edits: Vec<TextEdit>,
    summary: &str,
    rationale: Option<&str>,
) -> R<ToolOut> {
    if let Some(g) = e.tutor_guard(doc)
        && let Some(why) = edits.iter().find_map(|ed| g.refuses(&ed.range))
    {
        return fail(format!(
            "not in a guided lesson: {why}. Help the learner get there with questions and hints."
        ));
    }
    let p = e.propose_edit(sid, doc, edits, None, summary, rationale)?;
    let text = proposal_text(&p);
    Ok(ToolOut::text(text)
        .with(json!({ "proposal": p.id, "status": p.status, "preview": p.preview })))
}

fn create_document(e: &mut Engine, sid: &AgentSessionId, a: &Json) -> R<ToolOut> {
    let path = str_arg(a, "path")?.trim_start_matches("./");
    if !path.ends_with(".md") {
        return fail("the path must end in .md");
    }
    let abs = e.workspace().resolve(path)?;
    if abs.exists() {
        return fail(format!(
            "{path} already exists; use propose_edit to change it"
        ));
    }
    let title = str_arg(a, "title")?;
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&abs, format!("# {title}\n"))?;
    let doc = resolve_doc(e, path)?;
    let actor = e.session(sid).map(|s| s.actor()).expect("session");
    e.log_activity(
        &actor,
        ActivityAction::Edit,
        "create_document",
        ActivityTarget {
            doc: Some(doc.clone()),
            ..Default::default()
        },
        json!({ "path": path }),
    );
    match a
        .get("text")
        .and_then(Json::as_str)
        .filter(|t| !t.trim().is_empty())
    {
        None => Ok(ToolOut::text(format!("Created {path} ({doc})."))
            .with(json!({ "doc": doc, "path": path }))),
        Some(body) => {
            let n = e.document_text(&doc).unwrap_or_default().len();
            let summary = a
                .get("summary")
                .and_then(Json::as_str)
                .unwrap_or("initial content");
            let out = propose(
                e,
                sid,
                &doc,
                vec![TextEdit {
                    range: TextRange { start: n, end: n },
                    text: format!("\n{}\n", body.trim_end()),
                }],
                summary,
                None,
            )?;
            Ok(
                ToolOut::text(format!("Created {path} ({doc}).\n{}", out.text))
                    .with(json!({ "doc": doc, "path": path, "proposal": out.structured })),
            )
        }
    }
}

fn propose_edit(e: &mut Engine, sid: &AgentSessionId, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    let text = e.document_text(&doc).unwrap_or_default().to_owned();
    let edits =
        edits::parse(&text, a.get("edits").unwrap_or(&Json::Null)).map_err(ToolError::Failed)?;
    propose(
        e,
        sid,
        &doc,
        edits,
        str_arg(a, "summary")?,
        a.get("rationale").and_then(Json::as_str),
    )
}

fn cell_end(e: &Engine, doc: &DocId, after: Option<&str>) -> R<usize> {
    let text = e.document_text(doc).unwrap_or_default();
    match after {
        None => Ok(text.len()),
        Some(id) => {
            let d = e.document(doc).expect("open");
            d.blocks
                .iter()
                .find_map(|b| match b {
                    Block::Cell(c) if c.id.as_str() == id => Some(c.range.end),
                    Block::Ink(k) if k.id.as_str() == id => Some(k.range.end),
                    _ => None,
                })
                .ok_or_else(|| {
                    ToolError::Failed(format!("no cell or ink block {id} in this scratchpad"))
                })
        }
    }
}

fn add_cell(e: &mut Engine, sid: &AgentSessionId, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    let at = cell_end(e, &doc, a.get("after").and_then(Json::as_str))?;
    let source = str_arg(a, "source")?.trim_matches('\n');
    if source.contains("```") {
        return fail("give the cell's source only, without ``` fences");
    }
    let text = e.document_text(&doc).unwrap_or_default();
    let lead = if at == 0 || text[..at].ends_with("\n\n") {
        ""
    } else if text[..at].ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let prose = a
        .get("prose")
        .and_then(Json::as_str)
        .map(|p| format!("{}\n\n", p.trim()))
        .unwrap_or_default();
    let insert = format!("{lead}{prose}```th\n{source}\n```\n");
    propose(
        e,
        sid,
        &doc,
        vec![TextEdit {
            range: TextRange { start: at, end: at },
            text: insert,
        }],
        str_arg(a, "summary")?,
        a.get("rationale").and_then(Json::as_str),
    )
}

fn add_check(e: &mut Engine, sid: &AgentSessionId, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    let expr = str_arg(a, "expression")?
        .trim()
        .trim_start_matches("check ")
        .trim();
    let label = a
        .get("label")
        .and_then(Json::as_str)
        .map(|l| format!(" {:?}", l))
        .unwrap_or_default();
    let line = format!("check {expr}{label}");
    let summary = format!(
        "claim: {}",
        a.get("label").and_then(Json::as_str).unwrap_or(expr)
    );
    let rationale = a.get("rationale").and_then(Json::as_str);
    match a.get("cell").and_then(Json::as_str) {
        Some(cell) => {
            let d = e.document(&doc).expect("open");
            let at = d
                .blocks
                .iter()
                .find_map(|b| match b {
                    Block::Cell(c) if c.id.as_str() == cell => Some(c.source_range.end),
                    _ => None,
                })
                .ok_or_else(|| ToolError::Failed(format!("no cell {cell}")))?;
            let text = e.document_text(&doc).unwrap_or_default();
            let nl = if text[..at].ends_with('\n') { "" } else { "\n" };
            propose(
                e,
                sid,
                &doc,
                vec![TextEdit {
                    range: TextRange { start: at, end: at },
                    text: format!("{nl}{line}\n"),
                }],
                &summary,
                rationale,
            )
        }
        None => {
            let at = cell_end(e, &doc, None)?;
            let text = e.document_text(&doc).unwrap_or_default();
            let lead = if text.ends_with("\n\n") {
                ""
            } else if text.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            propose(
                e,
                sid,
                &doc,
                vec![TextEdit {
                    range: TextRange { start: at, end: at },
                    text: format!("{lead}```th\n{line}\n```\n"),
                }],
                &summary,
                rationale,
            )
        }
    }
}

fn run(e: &mut Engine, a: &Json, cell: Option<theorize_schema::CellId>) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    let run = match cell {
        Some(c) => e.run_cells(&doc, &[c], true)?,
        None => e.run_document(&doc)?,
    };
    let execs = e.records().executions(&run.id)?;
    let mut s = format!("Run {} — {:?}\n", run.id, run.status);
    let mut cells = Vec::new();
    for x in &execs {
        let mark = match x.status {
            ExecStatus::Ok => "✓",
            ExecStatus::Error => "✗",
            ExecStatus::Skipped => "–",
            _ => "·",
        };
        s.push_str(&format!("{mark} {} ({:.1} ms)\n", x.cell, x.duration_ms));
        let mut outs = Vec::new();
        for o in &x.outputs {
            match o {
                CellOutput::Text { text, .. } => {
                    s.push_str(&format!("    {text}\n"));
                    outs.push(json!({ "text": text }));
                }
                CellOutput::Error { error } => {
                    s.push_str(&format!(
                        "    line {}: {}\n",
                        error.line.unwrap_or(0),
                        error.message
                    ));
                    if let Some(h) = &error.hint {
                        s.push_str(&format!("    hint: {h}\n"));
                    }
                    outs.push(
                        json!({ "error": error.message, "line": error.line, "hint": error.hint }),
                    );
                }
                _ => {}
            }
        }
        cells.push(json!({ "cell": x.cell, "status": x.status, "outputs": outs }));
    }
    let (objs, claims) = summary(e, &doc, &mut s);
    Ok(ToolOut::text(s).with(json!({ "run": run.id, "status": run.status, "cells": cells, "objects": objs, "claims": claims })))
}

/// Append objects and claims to `s`; return them as JSON.
fn summary(e: &Engine, doc: &DocId, s: &mut String) -> (Json, Json) {
    let objects = e.objects(doc);
    if !objects.is_empty() {
        s.push_str("\nObjects\n");
        for o in &objects {
            s.push_str(&format!("  {} — {}\n", o.names.join(", "), o.summary));
        }
    }
    let params = e.params(doc);
    if !params.is_empty() {
        s.push_str("\nParams\n");
        for p in &params {
            s.push_str(&format!(
                "  {} = {}\n",
                p.name,
                serde_json::to_string(&p.value).unwrap_or_default()
            ));
        }
    }
    let checks = claims_text(e, doc, s);
    (json!(objects.iter().map(|o| json!({ "name": o.names.join(", "), "id": o.id, "type": o.ty, "summary": o.summary })).collect::<Vec<_>>()), checks)
}

fn claims_text(e: &Engine, doc: &DocId, s: &mut String) -> Json {
    // In a guided lesson, an unfinished exercise's check claims show by label and status
    // only: their expressions and values are the answer.
    let hidden = e
        .tutor_guard(doc)
        .map(|g| g.hidden_cells)
        .unwrap_or_default();
    let checks = e.checks(doc);
    if !checks.is_empty() {
        s.push_str("\nClaims\n");
        for c in &checks {
            let mark = match c.status {
                CheckStatus::Pass => "✓",
                CheckStatus::Fail => "✗",
                CheckStatus::Error => "!",
                CheckStatus::Stale => "~",
                CheckStatus::Unmet => "–",
            };
            if hidden.contains(&c.cell) {
                s.push_str(&format!("  {mark} {} (an exercise check)\n", c.label));
                continue;
            }
            let sides = match (&c.lhs, &c.rhs) {
                (Some(l), Some(r)) => format!(" ({l} vs {r})"),
                _ => String::new(),
            };
            s.push_str(&format!(
                "  {mark} {}{sides}{}\n",
                c.label,
                c.message
                    .as_ref()
                    .map(|m| format!(" — {m}"))
                    .unwrap_or_default()
            ));
        }
    }
    json!(checks
        .iter()
        .map(|c| if hidden.contains(&c.cell) {
            json!({ "id": c.id, "label": c.label, "status": c.status, "exerciseCheck": true })
        } else {
            json!({ "id": c.id, "label": c.label, "expr": c.expr, "status": c.status, "lhs": c.lhs, "rhs": c.rhs, "err": c.err, "message": c.message })
        })
        .collect::<Vec<_>>())
}

fn list_objects(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    if e.objects(&doc).is_empty() {
        e.run_document(&doc)?;
    }
    let mut s = String::new();
    let (objs, _) = summary(e, &doc, &mut s);
    Ok(ToolOut::text(if s.is_empty() {
        "No objects.".into()
    } else {
        s
    })
    .with(json!({ "objects": objs })))
}

fn inspect_object(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let (doc, name) = object_arg(e, a)?;
    let (value, rec) = e.value(&doc, &name).expect("located");
    let req = theorize_render::ViewRequest {
        kind: "auto".into(),
        state: json!({}),
        width: 0,
        height: 0,
    };
    let described = e
        .with_env(&doc, |env| {
            theorize_render::describe(&value, &name, &req, env)
        })
        .and_then(|r| r.ok());
    let mut s = format!("{} — {}\n", name, rec.summary);
    if let Some(l) = &rec.latex {
        s.push_str(&format!("  = {l}\n"));
    }
    for f in &rec.facts {
        let v = match &f.value {
            Json::String(x) => x.clone(),
            other => other.to_string(),
        };
        let approx = if f.confidence == theorize_schema::session::Confidence::Numeric {
            " (numeric)"
        } else {
            ""
        };
        s.push_str(&format!("  {}: {v}{approx}\n", f.label));
    }
    if let Some((text, _)) = &described {
        s.push_str(&format!("\n{text}\n"));
    }
    s.push_str(&format!(
        "\nQueries: {}\nViews: {}",
        rec.queries.join(", "),
        theorize_render::supported_kinds(&value).join(", ")
    ));
    Ok(ToolOut::text(s).with(json!({ "object": rec, "description": described.map(|d| d.1) })))
}

fn region_arg(a: &Json) -> Option<Region> {
    let r = a.get("region")?;
    Some(Region {
        lo: serde_json::from_value(r.get("lo")?.clone()).ok()?,
        hi: serde_json::from_value(r.get("hi")?.clone()).ok()?,
    })
}

fn query(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let (doc, name) = object_arg(e, a)?;
    let rec = e.object_by_name(&doc, &name).expect("located");
    let q = Query {
        id: QueryId::new(),
        oid: rec.id.clone(),
        at_version: 0,
        kind: str_arg(a, "kind")?.to_owned(),
        args: a.get("args").cloned().unwrap_or(Json::Null),
        region: region_arg(a),
        resolution: a
            .get("resolution")
            .and_then(|r| serde_json::from_value(r.clone()).ok()),
        priority: Default::default(),
        progressive: false,
        coalesce_key: None,
    };
    let out = e.query(&q)?;
    let theorize_schema::protocol::EngineMsg::Result(r) = out.msg else {
        return fail("unexpected reply");
    };
    let full = a.get("full").and_then(Json::as_bool).unwrap_or(false);
    let mut arrays = Vec::new();
    for (i, b) in r.buffers.iter().enumerate() {
        let bytes = &out.frames[b.buffer as usize];
        let vals: Vec<f64> = match b.dtype {
            ArrayDType::F64 => bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|c| f64::from_le_bytes(*c))
                .collect(),
            _ => vec![],
        };
        let finite: Vec<f64> = vals.iter().copied().filter(|x| x.is_finite()).collect();
        let (min, max) = finite
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(*x), hi.max(*x))
            });
        let mean = finite.iter().sum::<f64>() / finite.len().max(1) as f64;
        let mut desc = json!({ "buffer": i, "dtype": b.dtype, "shape": b.shape, "min": min, "max": max, "mean": mean, "nonFinite": vals.len() - finite.len(), "head": vals.iter().take(8).collect::<Vec<_>>() });
        if full {
            if vals.len() > 100_000 {
                return fail(format!(
                    "array {i} has {} values; ask for a smaller resolution",
                    vals.len()
                ));
            }
            desc["values"] = json!(vals);
        }
        arrays.push(desc);
    }
    let mut payload = r.payload.clone();
    let text = serde_json::to_string(&payload).unwrap_or_default();
    let truncated = text.len() > 60_000;
    if truncated {
        payload = json!({ "truncated": true, "bytes": text.len(), "preview": &text[..text.floor_char_boundary(4000)] });
    }
    let summary = format!(
        "{} of {} (version {}, {:?}, {:.1} ms){}",
        q.kind,
        name,
        r.version,
        r.cache,
        r.timing.compute_ms,
        if truncated {
            " — payload too large, truncated; narrow the region or resolution"
        } else {
            ""
        }
    );
    Ok(ToolOut::text(summary)
        .with(json!({ "payload": payload, "arrays": arrays, "warnings": r.warnings })))
}

fn snapshot(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let (doc, name, mut kind, mut state) =
        if let Some(view) = a.get("view").and_then(Json::as_str) {
            let doc = doc_arg(e, a)?;
            let d = e.document(&doc).expect("open").clone();
            let v = d
                .blocks
                .iter()
                .find_map(|b| match b {
                    Block::View(v) if v.id.as_str() == view => Some(v.clone()),
                    _ => None,
                })
                .ok_or_else(|| ToolError::Failed(format!("no view {view} in this scratchpad")))?;
            let name =
                v.bindings.first().map(|b| b.name.clone()).ok_or_else(|| {
                    ToolError::Failed("the view is not bound to an object".into())
                })?;
            if e.object_by_name(&doc, &name).is_none() {
                e.run_document(&doc)?;
            }
            (doc, name, v.view_kind.clone(), v.state.clone())
        } else {
            let (doc, name) = object_arg(e, a)?;
            (doc, name, "auto".to_owned(), json!({}))
        };
    if let Some(k) = a.get("kind").and_then(Json::as_str) {
        kind = k.to_owned();
    }
    if let Some(s) = a.get("state").filter(|s| s.is_object()) {
        state = s.clone();
    }
    let (value, rec) = e
        .value(&doc, &name)
        .ok_or_else(|| ToolError::Failed(format!("no object `{name}`; run the scratchpad")))?;
    let req = theorize_render::ViewRequest {
        kind,
        state,
        width: a
            .get("width")
            .and_then(Json::as_u64)
            .unwrap_or(800)
            .clamp(64, 2400) as u32,
        height: a
            .get("height")
            .and_then(Json::as_u64)
            .unwrap_or(600)
            .clamp(64, 2400) as u32,
    };
    let rendered = e
        .with_env(&doc, |env| {
            theorize_render::render(&value, &name, &req, env)
        })
        .expect("doc open")?;
    // Keep the picture: content-addressed blob plus a snapshot record.
    let blobs = e.workspace().ensure_state_dir()?.join("blobs");
    let blob = theorize_engine::blobs::put(&blobs, &rendered.png)?;
    let snap = theorize_schema::SnapshotId::new();
    let params: Json = e
        .params(&doc)
        .iter()
        .map(|p| {
            (
                p.name.clone(),
                serde_json::to_value(&p.value).unwrap_or_default(),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into();
    let taken = jiff::Timestamp::now().to_string();
    e.records().put_snapshot(
        snap.as_str(),
        &taken,
        &json!({ "doc": doc, "object": rec.id, "name": name, "version": rec.version, "viewKind": rendered.kind, "state": req.state, "image": blob, "params": params, "facts": rendered.facts, "run": e.last_run(&doc).map(|r| r.id) }),
    )?;
    let mut out = ToolOut::text(format!("{}\n\n(snapshot {snap}, {} view, {}×{})", rendered.facts, rendered.kind, req.width, req.height))
        .with(json!({ "snapshot": snap, "kind": rendered.kind, "region": rendered.region, "facts": rendered.data, "params": params }));
    out.images.push((rendered.png, "image/png"));
    Ok(out)
}

fn param_value(v: &Json) -> R<ParamValue> {
    serde_json::from_value(v.clone()).map_err(|_| {
        ToolError::Failed(
            "`value` must be a number, [re, im], a list, a string or a boolean".into(),
        )
    })
}

fn set_param(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    let name = str_arg(a, "name")?;
    if e.param_by_name(&doc, name).is_none() {
        e.run_document(&doc)?;
    }
    let p = e
        .param_by_name(&doc, name)
        .ok_or_else(|| ToolError::Failed(format!("no param `{name}`")))?;
    e.set_param(&p.id, param_value(a.get("value").unwrap_or(&Json::Null))?)?;
    let mut s = format!("{name} = {}\n", a["value"]);
    let claims = claims_text(e, &doc, &mut s);
    Ok(ToolOut::text(s).with(json!({ "claims": claims })))
}

fn sweep(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    let name = str_arg(a, "name")?;
    if e.param_by_name(&doc, name).is_none() {
        e.run_document(&doc)?;
    }
    let p = e
        .param_by_name(&doc, name)
        .ok_or_else(|| ToolError::Failed(format!("no param `{name}`")))?;
    let values: Vec<f64> =
        serde_json::from_value(a.get("values").cloned().unwrap_or(Json::Null))
            .map_err(|_| ToolError::Failed("`values` must be a list of numbers".into()))?;
    if values.is_empty() || values.len() > 200 {
        return fail("give between 1 and 200 values");
    }
    let only: Option<Vec<String>> = a
        .get("claims")
        .and_then(|c| serde_json::from_value(c.clone()).ok());
    let original = p.value.clone();
    let mut rows = Vec::new();
    let mut table = String::new();
    let mut header_done = false;
    for v in &values {
        let res = e.set_param(&p.id, ParamValue::Number(*v));
        let checks: Vec<_> = e
            .checks(&doc)
            .into_iter()
            .filter(|c| only.as_ref().is_none_or(|o| o.contains(&c.label)))
            .collect();
        if !header_done {
            table.push_str(&format!(
                "{name:>10} | {}\n",
                checks
                    .iter()
                    .map(|c| c.label.clone())
                    .collect::<Vec<_>>()
                    .join(" | ")
            ));
            header_done = true;
        }
        let marks: Vec<&str> = checks
            .iter()
            .map(|c| match c.status {
                CheckStatus::Pass => "✓",
                CheckStatus::Fail => "✗",
                CheckStatus::Unmet => "–",
                _ => "!",
            })
            .collect();
        table.push_str(&format!(
            "{v:>10} | {}{}\n",
            marks.join(" | "),
            res.as_ref()
                .err()
                .map(|e| format!("  ({e})"))
                .unwrap_or_default()
        ));
        rows.push(json!({ "value": v, "error": res.err().map(|e| e.to_string()),
            "claims": checks.iter().map(|c| json!({ "label": c.label, "status": c.status, "lhs": c.lhs, "rhs": c.rhs })).collect::<Vec<_>>() }));
    }
    e.set_param(&p.id, original.clone())?;
    Ok(ToolOut::text(format!(
        "Sweep of {name} over {} values (restored to {}):\n{table}",
        values.len(),
        serde_json::to_string(&original).unwrap_or_default()
    ))
    .with(json!({ "param": name, "rows": rows })))
}

fn list_checks(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    let mut s = String::new();
    let claims = claims_text(e, &doc, &mut s);
    Ok(ToolOut::text(if s.is_empty() {
        "No claims yet (they appear after a run).".into()
    } else {
        s
    })
    .with(json!({ "claims": claims })))
}

fn quiz_history(e: &mut Engine, a: &Json) -> R<ToolOut> {
    use theorize_schema::protocol::ExerciseStatus;
    let lesson = str_arg(a, "lesson")?;
    let quizzes = e.quizzes_of(lesson);
    if quizzes.is_empty() {
        return Ok(ToolOut::text(format!("No quizzes on {lesson} yet.")));
    }
    let mut out = String::new();
    let attempts = e.records().lesson_quiz_attempts(lesson)?;
    for q in &quizzes {
        out.push_str(&format!(
            "{} — {} questions, {} attempt(s){}\n",
            q.path,
            q.questions,
            q.attempts,
            q.best
                .map(|b| format!(", best {b}/{}", q.questions))
                .unwrap_or_default()
        ));
        for at in attempts.iter().filter(|at| at.doc == q.doc) {
            out.push_str(&format!("  attempt {}: {}/{}\n", at.at, at.score, at.total));
            for x in &at.questions {
                let m = match x.status {
                    ExerciseStatus::Done => "✓",
                    ExerciseStatus::Wrong => "✗",
                    ExerciseStatus::Todo => "·",
                };
                out.push_str(&format!(
                    "    {m} {} {}: {}\n      answer: {}\n",
                    x.id,
                    x.title.as_deref().unwrap_or(""),
                    x.prompt.replace('\n', " "),
                    x.answer.replace('\n', " ⏎ ")
                ));
            }
        }
    }
    Ok(ToolOut::text(out))
}

fn write_quiz(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let lesson = str_arg(a, "lesson")?;
    let text = str_arg(a, "text")?;
    let replace = a.get("replace").and_then(Json::as_str);
    match e.write_quiz(lesson, text, replace)? {
        Ok(path) => Ok(ToolOut::text(format!(
            "Quiz written to {path}. The learner opens it from the Lessons panel and presses Submit when done."
        ))
        .with(json!({ "path": path }))),
        Err(problems) => Ok(ToolOut::text(format!(
            "Not written: fix these and call write_quiz again.\n- {}",
            problems.join("\n- ")
        ))),
    }
}

fn list_lessons(e: &mut Engine) -> R<ToolOut> {
    use theorize_schema::protocol::ExerciseStatus;
    let courses = e.lessons()?;
    if courses.is_empty() {
        return Ok(ToolOut::text("No courses in this workspace."));
    }
    let mut out = String::new();
    for c in courses {
        out.push_str(&format!("{} ({})\n", c.title, c.path));
        for l in c.lessons {
            let marks: Vec<String> = l
                .exercises
                .iter()
                .map(|x| {
                    let m = match x.status {
                        ExerciseStatus::Done => "✓",
                        ExerciseStatus::Wrong => "✗",
                        ExerciseStatus::Todo => "·",
                    };
                    format!("{m}{}", x.id)
                })
                .collect();
            out.push_str(&format!(
                "  {} — {}  {}\n",
                l.path,
                l.title,
                marks.join(" ")
            ));
        }
    }
    Ok(ToolOut::text(out))
}

fn list_runs(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    let limit = a.get("limit").and_then(Json::as_u64).unwrap_or(10).min(100) as usize;
    let runs = e.records().runs(&doc, limit)?;
    let s: Vec<String> = runs
        .iter()
        .map(|r| {
            format!(
                "{} {} {:?} by {}{}{}",
                r.id,
                r.started,
                r.status,
                actor_name(&r.provenance.actor),
                match (r.passed, r.failed) {
                    (Some(p), Some(f)) if p + f > 0 => format!(" · claims {p}✓ {f}✗"),
                    _ => String::new(),
                },
                r.label
                    .as_deref()
                    .map(|l| format!(" · “{l}”"))
                    .unwrap_or_default()
            )
        })
        .collect();
    Ok(ToolOut::text(if s.is_empty() {
        "No runs yet.".into()
    } else {
        s.join("\n")
    })
    .with(json!({ "runs": runs })))
}

fn compare_runs(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    let runs = e.records().runs(&doc, 200)?;
    let pick = |v: &Json| -> R<theorize_schema::RunId> {
        if let Some(i) = v
            .as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        {
            return runs
                .get((i as usize).saturating_sub(1))
                .map(|r| r.id.clone())
                .ok_or_else(|| ToolError::Failed(format!("only {} runs", runs.len())));
        }
        v.as_str()
            .and_then(|s| theorize_schema::RunId::parse(s).ok())
            .ok_or_else(|| ToolError::Failed("`a` and `b` are run IDs or 1, 2, …".into()))
    };
    let d = e.compare_runs(&pick(&a["a"])?, &pick(&a["b"])?)?;
    let mut s = String::new();
    for c in d["code"].as_array().into_iter().flatten() {
        s.push_str(&format!(
            "cell {} {}\n",
            c["cell"].as_str().unwrap_or(""),
            c["change"].as_str().unwrap_or("")
        ));
        for l in c["diff"].as_array().into_iter().flatten() {
            s.push_str(&format!(
                "  {}{}\n",
                l["op"].as_str().unwrap_or(""),
                l["text"].as_str().unwrap_or("")
            ));
        }
    }
    for p in d["params"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["changed"] == true)
    {
        s.push_str(&format!(
            "param {}: {} → {}\n",
            p["name"].as_str().unwrap_or(""),
            p["a"],
            p["b"]
        ));
    }
    for c in d["claims"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["changed"] == true)
    {
        s.push_str(&format!(
            "claim {}: {} → {}\n",
            c["label"].as_str().unwrap_or(""),
            c["a"]["status"].as_str().unwrap_or("–"),
            c["b"]["status"].as_str().unwrap_or("–")
        ));
    }
    for o in d["objects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| o["change"] != "same")
    {
        s.push_str(&format!(
            "object {} {}",
            o["name"].as_str().unwrap_or(""),
            o["change"].as_str().unwrap_or("")
        ));
        for f in o["facts"].as_array().into_iter().flatten() {
            s.push_str(&format!(
                "; {}: {} → {}",
                f["label"].as_str().unwrap_or(""),
                f["a"],
                f["b"]
            ));
        }
        s.push('\n');
    }
    if s.is_empty() {
        s = "No differences.".into();
    }
    Ok(ToolOut::text(s).with(d))
}

fn export_document(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let doc = doc_arg(e, a)?;
    let opts = theorize_engine::export::ExportOptions {
        code: a.get("code").and_then(Json::as_bool).unwrap_or(false),
        ..Default::default()
    };
    let path = e.export_to(&doc, a.get("path").and_then(Json::as_str), &opts)?;
    Ok(ToolOut::text(format!("Exported to {path}")).with(json!({ "path": path })))
}

fn actor_name(a: &theorize_schema::records::Actor) -> String {
    match a {
        theorize_schema::records::Actor::User => "you".into(),
        theorize_schema::records::Actor::Agent { name, .. } => name.clone(),
    }
}

fn list_proposals(e: &mut Engine, a: &Json) -> R<ToolOut> {
    let doc = match a.get("doc").and_then(Json::as_str) {
        Some(d) => Some(resolve_doc(e, d)?),
        None => None,
    };
    let all = a.get("all").and_then(Json::as_bool).unwrap_or(false);
    let ps = e.records().proposals(doc.as_ref(), all)?;
    let s: Vec<String> = ps
        .iter()
        .map(|p| {
            format!(
                "{} {:?} — {} ({} hunk(s), by {})",
                p.id,
                p.status,
                p.summary,
                p.hunks.len(),
                p.agent
            )
        })
        .collect();
    let _ = ProposalId::PREFIX;
    Ok(ToolOut::text(if s.is_empty() { "No proposals.".into() } else { s.join("\n") })
        .with(json!({ "proposals": ps.iter().map(|p| json!({ "id": p.id, "status": p.status, "summary": p.summary, "doc": p.doc, "created": p.created })).collect::<Vec<_>>() })))
}
