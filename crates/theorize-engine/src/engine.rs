//! The engine: documents, the cell graph, params, objects, runs, checks and queries
//! for one workspace (technical design §6.2–6.3).
//!
//! The engine is synchronous; transports (`server`) wrap it in a mutex and fan its
//! events out to clients. Native cells (`th`) are evaluated by [`crate::native`];
//! Python cells wait for the host (P2) and are reported as skipped.

use crate::docs::{self, Indexed};
use crate::error::{Error, Result};
use crate::history;
use crate::native::{self, Env, Value};
use crate::records::Records;
use crate::workspace::{EngineLock, Workspace};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::Arc;
use std::time::Instant;
use theorize_schema::document::{
    Block, CellBlock, CellLang, Diagnostic, Document, RunPolicy, Severity, TextEdit,
};
use theorize_schema::protocol::{Autorun, ClientMsg, DocRef, DocSummary, EngineMsg};
use theorize_schema::records::{
    Actor, CellExecution, CellOutput, Check, ErrorInfo, ExecStatus, Provenance, Run, RunStatus, Via,
};
use theorize_schema::session::{
    CacheStatus, Dep, EngineHome, ObjectHome, ObjectProvenance, ObjectRecord, ObjectStatus, Param,
    ParamOwner, ParamValue, Query, QueryResult, ResultStatus, Timing,
};
use theorize_schema::{CellId, CheckId, DocId, ObjectId, PROTOCOL_VERSION, ParamId, RunId};
use tokio::sync::broadcast;

mod agents;
mod imports;
pub mod ink;
pub mod jupyter;
pub mod lean;
pub mod lessons;
pub mod libraries;
pub mod papers;
mod python;
pub mod quiz;
pub mod sources;
pub mod tutor;
pub use agents::Need;

/// Handles client messages the engine itself doesn't (the agent panel's `agent.*`),
/// called by transports before they take the engine lock.
pub trait Extension: Send + Sync {
    /// `Some(reply)` if this extension handles `msg`.
    fn handle(&self, msg: &ClientMsg) -> Option<Result<Outgoing>>;
}

/// A message for clients plus its binary frames (query buffers).
#[derive(Debug, Clone)]
pub struct Outgoing {
    pub msg: EngineMsg,
    pub frames: Vec<Arc<Vec<u8>>>,
}

impl From<EngineMsg> for Outgoing {
    fn from(msg: EngineMsg) -> Self {
        Outgoing {
            msg,
            frames: vec![],
        }
    }
}

/// Per-object state: the record clients see and the native value.
struct ObjectEntry {
    record: ObjectRecord,
    value: Value,
    /// Set for objects defined by Python cells.
    host: Option<python::HostBinding>,
}

impl ObjectEntry {
    /// The value native code may use (`None` for Python objects with no native form).
    fn native(&self) -> Option<Value> {
        match &self.host {
            Some(h) if h.opaque => None,
            _ => Some(self.value.clone()),
        }
    }
}

/// Per-param state.
struct ParamEntry {
    param: Param,
}

/// What the engine knows about one open document.
struct DocState {
    text: String,
    ix: Indexed,
    /// Per cell: names defined and read (static analysis), and analysis diagnostics.
    analysis: HashMap<CellId, CellAnalysis>,
    /// Name → defining cell (first definition wins; later ones are diagnostics).
    definer: BTreeMap<String, CellId>,
    graph_diags: Vec<Diagnostic>,
    /// Stable object IDs per (cell, name).
    oids: HashMap<(CellId, String), ObjectId>,
    pids: HashMap<(CellId, String), ParamId>,
    /// Stable check IDs per (cell, ordinal within the cell).
    check_ids: HashMap<(CellId, usize), CheckId>,
    objects: BTreeMap<String, ObjectEntry>,
    params: BTreeMap<String, ParamEntry>,
    checks: BTreeMap<CheckId, Check>,
    /// Source hash each cell last ran with.
    last_run_hash: HashMap<CellId, String>,
    /// How each cell's last execution ended.
    last_status: HashMap<CellId, ExecStatus>,
    /// Python cells: params read by top-level code in their last run.
    py_reads: HashMap<CellId, BTreeSet<String>>,
    /// Python cells that have run in the current host process.
    host_ran: BTreeSet<CellId>,
    /// Native cells with imports: every scratchpad (path without `.md`) they read from.
    import_deps: HashMap<CellId, BTreeSet<String>>,
    dirty: bool,
}

#[derive(Debug, Clone, Default)]
struct CellAnalysis {
    defines: Vec<String>,
    reads: BTreeSet<String>,
    diags: Vec<Diagnostic>,
    /// Paper statements its claims cite (spans within the cell source).
    anchors: Vec<theorize_expr::Anchor>,
}

impl DocState {
    fn new(text: String, ix: Indexed) -> DocState {
        DocState {
            text,
            ix,
            analysis: HashMap::new(),
            definer: BTreeMap::new(),
            graph_diags: vec![],
            oids: HashMap::new(),
            pids: HashMap::new(),
            check_ids: HashMap::new(),
            objects: BTreeMap::new(),
            params: BTreeMap::new(),
            checks: BTreeMap::new(),
            last_run_hash: HashMap::new(),
            last_status: HashMap::new(),
            py_reads: HashMap::new(),
            host_ran: BTreeSet::new(),
            import_deps: HashMap::new(),
            dirty: false,
        }
    }

    fn cells(&self) -> impl Iterator<Item = &CellBlock> {
        self.ix.doc.blocks.iter().filter_map(|b| match b {
            Block::Cell(c) => Some(c),
            _ => None,
        })
    }

    fn cell(&self, id: &CellId) -> Option<&CellBlock> {
        self.cells().find(|c| &c.id == id)
    }
}

/// Cache key: (oid, version, kind, canonical args, region, resolution).
type CacheKey = (ObjectId, u64, String, String);
/// Payload, binary frames and their array descriptors.
type CachedAnswer = (
    serde_json::Value,
    Vec<Arc<Vec<u8>>>,
    Vec<theorize_schema::session::ArrayRef>,
);

pub struct Engine {
    ws: Workspace,
    _lock: Option<EngineLock>,
    records: Records,
    docs: HashMap<DocId, DocState>,
    paths: HashMap<String, DocId>,
    events: broadcast::Sender<Outgoing>,
    cache: HashMap<CacheKey, CachedAnswer>,
    cache_order: VecDeque<CacheKey>,
    actor: Actor,
    via: Via,
    sessions: HashMap<theorize_schema::AgentSessionId, theorize_schema::agents::AgentSession>,
    /// One Python host per document, started on demand.
    hosts: HashMap<DocId, crate::hosts::SharedHost>,
    interrupter: crate::hosts::Interrupter,
    /// Whether Python code that hasn't run yet may run (agents without `run` permission:
    /// only re-runs of code that already ran, unchanged).
    python_new_code: bool,
    /// Your library's scratchpads as last seen (modified time, size), to notice edits
    /// made outside this engine; `None` until the first look.
    personal_seen: Option<BTreeMap<String, (Option<std::time::SystemTime>, u64)>>,
    /// Each paper's statement ids, to resolve anchors.
    paper_index: papers::PaperIndex,
    /// Where add-ons live (`addons/` in the app data).
    addons_dir: std::path::PathBuf,
}

const CACHE_ENTRIES: usize = 256;

fn now() -> String {
    jiff::Timestamp::now().to_string()
}

impl Engine {
    /// Open a workspace, taking its lock.
    pub fn open(ws: Workspace) -> Result<Engine> {
        let lock = ws.lock()?;
        let records = Records::open(&ws.state_dir().join("theorize.db"))?;
        Ok(Self::with_parts(ws, Some(lock), records))
    }

    /// An engine with in-memory records and no lock (tests, `theorize run --no-record`).
    pub fn ephemeral(ws: Workspace) -> Result<Engine> {
        Ok(Self::with_parts(ws, None, Records::in_memory()?))
    }

    fn with_parts(ws: Workspace, lock: Option<EngineLock>, records: Records) -> Engine {
        let (events, _) = broadcast::channel(1024);
        let paper_index = papers::load_index(&ws.root);
        Engine {
            ws,
            _lock: lock,
            records,
            docs: HashMap::new(),
            paths: HashMap::new(),
            events,
            cache: HashMap::new(),
            cache_order: VecDeque::new(),
            actor: Actor::User,
            via: Via::Cli,
            sessions: HashMap::new(),
            hosts: HashMap::new(),
            interrupter: Default::default(),
            python_new_code: true,
            personal_seen: None,
            paper_index,
            addons_dir: crate::addons::default_dir(),
        }
    }

    pub fn workspace(&self) -> &Workspace {
        &self.ws
    }

    pub fn records(&self) -> &Records {
        &self.records
    }

    /// Who subsequent changes are attributed to.
    pub fn set_actor(&mut self, actor: Actor, via: Via) {
        self.actor = actor;
        self.via = via;
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Outgoing> {
        self.events.subscribe()
    }

    /// A handle for emitting events without holding the engine (e.g. from an agent hub).
    pub fn event_sender(&self) -> broadcast::Sender<Outgoing> {
        self.events.clone()
    }

    fn emit(&self, msg: impl Into<Outgoing>) {
        let _ = self.events.send(msg.into());
    }

    fn provenance(&self) -> Provenance {
        Provenance {
            actor: self.actor.clone(),
            at: now(),
            via: self.via,
        }
    }

    pub fn welcome(&self) -> EngineMsg {
        EngineMsg::Welcome {
            protocol: PROTOCOL_VERSION,
            workspace: self.ws.id().clone(),
            name: self.ws.meta().name.clone(),
            engine: format!("theorize-engine {}", env!("CARGO_PKG_VERSION")),
        }
    }

    /// Handle one client message; the reply goes back to the sender, events to everyone.
    pub fn handle(&mut self, msg: ClientMsg) -> Result<Outgoing> {
        Ok(match msg {
            ClientMsg::Hello { protocol, .. } => {
                if protocol != PROTOCOL_VERSION {
                    return Err(Error::Protocol(format!(
                        "protocol mismatch: client speaks {protocol}, engine speaks {PROTOCOL_VERSION}"
                    )));
                }
                self.welcome().into()
            }
            ClientMsg::DocList {} => EngineMsg::DocList {
                docs: self.list_documents()?,
            }
            .into(),
            ClientMsg::QuizSubmit { doc } => EngineMsg::QuizResult {
                attempt: self.submit_quiz(&doc)?,
            }
            .into(),
            ClientMsg::QuizAttempts { doc } => EngineMsg::QuizAttemptList {
                attempts: self.records.quiz_attempts(&doc)?,
            }
            .into(),
            ClientMsg::SkillGet { name, lesson } => EngineMsg::Skill {
                text: quiz::skill(&name, lesson.as_deref())
                    .ok_or_else(|| Error::Protocol(format!("no skill `{name}`")))?,
                name,
            }
            .into(),
            ClientMsg::LessonsList {} => EngineMsg::Lessons {
                courses: self.lessons()?,
            }
            .into(),
            ClientMsg::LibrariesList {} => EngineMsg::Libraries {
                libraries: self.libraries()?,
            }
            .into(),
            ClientMsg::LibraryAdd { source, name } => EngineMsg::Libraries {
                libraries: self.add_library(&source, name.as_deref())?,
            }
            .into(),
            ClientMsg::LibrariesUpdate { name, locked } => EngineMsg::Libraries {
                libraries: self.update_libraries(name.as_deref(), locked)?,
            }
            .into(),
            ClientMsg::LibraryRemove { name } => EngineMsg::Libraries {
                libraries: self.remove_library(&name)?,
            }
            .into(),
            ClientMsg::LibraryAllowPython { name, allow } => EngineMsg::Libraries {
                libraries: self.allow_library_python(&name, allow)?,
            }
            .into(),
            ClientMsg::LibraryAddPersonal { doc, overwrite } => EngineMsg::Libraries {
                libraries: self.add_to_personal_library(&doc, overwrite)?,
            }
            .into(),
            ClientMsg::PapersList {} => self.papers_msg(None)?,
            ClientMsg::PaperAdd { source } => {
                let slug = self.add_paper(&source)?;
                self.papers_msg(Some(slug))?
            }
            ClientMsg::PaperRemove { slug } => {
                self.remove_paper(&slug)?;
                self.papers_msg(None)?
            }
            ClientMsg::PaperPdf { slug } => Outgoing {
                frames: vec![Arc::new(self.paper_pdf(&slug)?)],
                msg: EngineMsg::PaperPdf { slug },
            },
            ClientMsg::PaperStatement {
                slug,
                statement,
                replaces,
            } => {
                self.put_statement(&slug, statement, replaces.as_deref())?;
                self.papers_msg(None)?
            }
            ClientMsg::PaperStatementRemove { slug, statement } => {
                self.remove_statement(&slug, &statement)?;
                self.papers_msg(None)?
            }
            ClientMsg::PaperRead {
                slug,
                statement,
                read,
            } => {
                self.set_statement_read(&slug, &statement, read)?;
                self.papers_msg(None)?
            }
            ClientMsg::AddonsList {} => EngineMsg::Addons {
                addons: self.addons(),
                freed: None,
            }
            .into(),
            ClientMsg::AddonAdd { addon } => {
                self.add_addon(&addon)?;
                EngineMsg::Addons {
                    addons: self.addons(),
                    freed: None,
                }
                .into()
            }
            ClientMsg::AddonRemove { addon } => {
                let freed = self.remove_addon(&addon)?;
                EngineMsg::Addons {
                    addons: self.addons(),
                    freed: Some(freed),
                }
                .into()
            }
            ClientMsg::LeanCompanionAdd { paper, source } => {
                let linked = self.add_lean_companion(&paper, &source)?;
                EngineMsg::LeanCompanion {
                    papers: self.papers()?,
                    linked,
                }
                .into()
            }
            ClientMsg::LeanCompanionUpdate { paper, locked } => {
                let linked = self.update_lean_companion(&paper, locked)?;
                EngineMsg::LeanCompanion {
                    papers: self.papers()?,
                    linked,
                }
                .into()
            }
            ClientMsg::LeanCompanionRemove { paper } => {
                self.remove_lean_companion(&paper)?;
                self.papers_msg(None)?
            }
            ClientMsg::LeanDeclarations { paper } => EngineMsg::LeanDeclarations {
                declarations: self.lean_declarations(&paper)?,
                paper,
            }
            .into(),
            ClientMsg::LeanLink {
                paper,
                statement,
                name,
            } => {
                self.link_lean(&paper, &statement, name.as_deref())?;
                self.papers_msg(None)?
            }
            ClientMsg::LeanSourceGet { paper, name } => EngineMsg::LeanSource {
                source: self.lean_source(&paper, &name)?,
            }
            .into(),
            ClientMsg::CourseSourcesList {} => EngineMsg::CourseSources {
                sources: self.course_source_info()?,
            }
            .into(),
            ClientMsg::CourseSourcePreview { source } => EngineMsg::CourseSourcePreviewed {
                preview: self.preview_course_source(&source)?,
            }
            .into(),
            ClientMsg::CourseSourceAdd { source } => EngineMsg::CourseSourcesInstalled {
                reports: vec![self.add_course_source(&source)?],
            }
            .into(),
            ClientMsg::CourseSourcesUpdate { key } => EngineMsg::CourseSourcesInstalled {
                reports: self.update_course_sources(key.as_deref())?,
            }
            .into(),
            ClientMsg::CourseSourceRemove {
                key,
                delete_courses,
            } => {
                self.remove_course_source(&key, delete_courses)?;
                EngineMsg::CourseSources {
                    sources: self.course_source_info()?,
                }
                .into()
            }
            ClientMsg::LessonOriginal { path } => EngineMsg::LessonOriginalText {
                text: self.lesson_original(&path),
            }
            .into(),
            ClientMsg::InkGet { ink_id } => EngineMsg::Ink {
                ink: self.ink(&ink_id)?,
                ink_id,
            }
            .into(),
            ClientMsg::InkPending { doc } => EngineMsg::InkPendingList {
                pending: self.pending_ink(&doc)?,
                doc,
            }
            .into(),
            ClientMsg::InkReviewed { ink_id } => {
                self.mark_ink_reviewed(&ink_id)?;
                EngineMsg::Ok {}.into()
            }
            ClientMsg::InkImage { ink_id } => {
                use base64::Engine as _;
                let png = ink::png(&self.ink(&ink_id)?)
                    .map(|b| base64::engine::general_purpose::STANDARD.encode(b));
                EngineMsg::InkPng { ink_id, png }.into()
            }
            ClientMsg::InkSave { ink_id, ink } => {
                self.save_ink(&ink_id, &ink)?;
                EngineMsg::Ok {}.into()
            }
            ClientMsg::DocOpen { doc } => {
                let id = self.open_document(&doc)?;
                // Pick up changes made elsewhere (a synced folder, another app) if this
                // session has no unsaved edits to the document.
                self.refresh_from_disk(&id)?;
                let st = &self.docs[&id];
                EngineMsg::DocOpened {
                    doc: st.ix.doc.clone(),
                    diagnostics: self.diagnostics(&id),
                    text: st.text.clone(),
                }
                .into()
            }
            ClientMsg::DocEdit {
                doc,
                edits,
                base_hash,
                autorun,
            } => {
                self.edit_document_with(&doc, &edits, &base_hash, autorun)?;
                EngineMsg::Ok {}.into()
            }
            ClientMsg::DocCreate { path, text } => {
                let id = self.create_document(&path, text.as_deref())?;
                let st = &self.docs[&id];
                EngineMsg::DocOpened {
                    doc: st.ix.doc.clone(),
                    diagnostics: self.diagnostics(&id),
                    text: st.text.clone(),
                }
                .into()
            }
            ClientMsg::RunsList { doc, limit } => EngineMsg::RunsListMsg {
                runs: self.records.runs(&doc, limit as usize)?,
                doc,
            }
            .into(),
            ClientMsg::RunGet { run } => {
                let r = self
                    .records
                    .run(&run)?
                    .ok_or_else(|| Error::Query(format!("no run {run}")))?;
                EngineMsg::RunDetail {
                    executions: self.records.executions(&run)?,
                    run: r,
                }
                .into()
            }
            ClientMsg::RunManifest { run } => {
                let r = self
                    .records
                    .run(&run)?
                    .ok_or_else(|| Error::Query(format!("no run {run}")))?;
                EngineMsg::RunManifestMsg {
                    manifest: self.records.manifest(&run)?,
                    executions: self.records.executions(&run)?,
                    snapshots: self.records.snapshots_of_run(&run)?,
                    run: r,
                }
                .into()
            }
            ClientMsg::SnapshotGet { snapshot: id } => {
                let mut snap = self
                    .records
                    .snapshot(id.as_str())?
                    .ok_or_else(|| Error::Query(format!("no snapshot {id}")))?;
                snap["id"] = serde_json::json!(id);
                EngineMsg::SnapshotMsg { snapshot: snap }.into()
            }
            ClientMsg::BlobGet { blob: id } => {
                use base64::Engine as _;
                let bytes = crate::blobs::get(&self.ws.ensure_state_dir()?.join("blobs"), &id)?;
                let mime = if bytes.starts_with(b"\x89PNG") {
                    "image/png"
                } else {
                    "application/octet-stream"
                };
                EngineMsg::BlobMsg {
                    data: base64::engine::general_purpose::STANDARD.encode(&bytes),
                    mime: mime.into(),
                    blob: id,
                }
                .into()
            }
            ClientMsg::RunsCompare { a, b } => EngineMsg::RunsCompareMsg {
                diff: self.compare_runs(&a, &b)?,
            }
            .into(),
            ClientMsg::RunLabel { run, label, pinned } => EngineMsg::RunUpdate {
                run: self.label_run(&run, label, pinned)?,
            }
            .into(),
            ClientMsg::RunRestore { doc, run } => {
                self.restore_run(&doc, &run)?;
                EngineMsg::Ok {}.into()
            }
            ClientMsg::FigureFreeze {
                doc,
                view,
                object,
                kind,
                state,
                png,
                caption,
                at,
            } => {
                use base64::Engine as _;
                let png = match png.filter(|p| !p.is_empty()) {
                    Some(p) => Some(
                        base64::engine::general_purpose::STANDARD
                            .decode(p.trim_start_matches("data:image/png;base64,"))
                            .map_err(|e| Error::Query(format!("figure image: {e}")))?,
                    ),
                    None => None,
                };
                let (figure, snapshot) = self.freeze_figure(
                    &doc,
                    view.as_deref(),
                    &object,
                    &kind,
                    state,
                    png,
                    &caption,
                    at,
                )?;
                EngineMsg::FigureFrozen { figure, snapshot }.into()
            }
            ClientMsg::DocExport {
                doc,
                path,
                code,
                views,
            } => {
                use base64::Engine as _;
                let mut opts = crate::export::ExportOptions {
                    code,
                    ..Default::default()
                };
                for (k, v) in views {
                    if let Ok(b) = base64::engine::general_purpose::STANDARD
                        .decode(v.trim_start_matches("data:image/png;base64,"))
                    {
                        opts.views.insert(k, b);
                    }
                }
                let path = self.export_to(&doc, path.as_deref(), &opts)?;
                let bytes = self
                    .workspace()
                    .resolve(&path)
                    .ok()
                    .and_then(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len())
                    .unwrap_or(0);
                EngineMsg::DocExported { path, bytes }.into()
            }
            ClientMsg::CheckHistory { check } => EngineMsg::CheckHistoryMsg {
                history: self.records.check_history(&check)?,
            }
            .into(),
            ClientMsg::HostInfo { doc } => EngineMsg::HostInfoMsg {
                host: self.host_info(&doc),
                doc,
            }
            .into(),
            ClientMsg::DocSave { doc } => {
                self.save_document(&doc)?;
                EngineMsg::Ok {}.into()
            }
            ClientMsg::DocRun { doc } => EngineMsg::RunEnded {
                run: self.run_document(&doc)?,
            }
            .into(),
            ClientMsg::CellRun { doc, cell } => EngineMsg::RunEnded {
                run: self.run_cells(&doc, &[cell], true)?,
            }
            .into(),
            ClientMsg::ParamSet { pid, value } => {
                self.set_param(&pid, value)?;
                EngineMsg::Ok {}.into()
            }
            ClientMsg::Query { query } => self.query(&query)?,
            ClientMsg::QueryCancel { .. } => EngineMsg::Ok {}.into(),
            ClientMsg::ObjectsSubscribe { doc } => self.objects_snapshot(&doc)?.into(),
            ClientMsg::ProposalList { doc, all } => EngineMsg::ProposalListMsg {
                proposals: self.records.proposals(doc.as_ref(), all)?,
            }
            .into(),
            ClientMsg::ProposalDecide {
                proposal,
                decision,
                hunks,
            } => {
                let by = self.actor.clone();
                EngineMsg::ProposalUpdate {
                    proposal: self.decide_proposal(&proposal, decision, hunks.as_deref(), by)?,
                }
                .into()
            }
            ClientMsg::HostInterrupt { doc } => {
                self.interrupter.interrupt(&doc);
                EngineMsg::Ok {}.into()
            }
            ClientMsg::HostRestart { doc } => {
                self.stop_host(&doc);
                EngineMsg::Ok {}.into()
            }
            ClientMsg::AgentList {}
            | ClientMsg::AgentStart { .. }
            | ClientMsg::AgentPrompt { .. }
            | ClientMsg::AgentCancel { .. }
            | ClientMsg::AgentStop { .. }
            | ClientMsg::AgentTranscript { .. }
            | ClientMsg::AgentPermissionReply { .. } => {
                return Err(Error::Protocol(
                    "the agent panel needs the app or `theorize serve` (no agent hub here)".into(),
                ));
            }
            ClientMsg::ActivityList { session, limit } => EngineMsg::ActivityListMsg {
                activity: self.records.activity(session.as_ref(), limit)?,
            }
            .into(),
        })
    }

    // ── documents ────────────────────────────────────────────────────────────

    pub fn list_documents(&mut self) -> Result<Vec<DocSummary>> {
        let mut out = Vec::new();
        for path in self.ws.document_paths()? {
            let id = self.open_document(&DocRef::Path { path: path.clone() })?;
            let d = &self.docs[&id].ix.doc;
            out.push(DocSummary {
                id: d.id.clone(),
                path,
                title: d.title.clone(),
            });
        }
        Ok(out)
    }

    /// Open (index) a document if needed and return its ID. Missing IDs are written
    /// into the file at once, so they are stable from the first open.
    pub fn open_document(&mut self, r: &DocRef) -> Result<DocId> {
        let path = match r {
            DocRef::Id(id) => {
                if self.docs.contains_key(id) {
                    return Ok(id.clone());
                }
                // Not open yet: look through the workspace.
                self.list_documents()?;
                return if self.docs.contains_key(id) {
                    Ok(id.clone())
                } else {
                    Err(Error::NoDocument(id.to_string()))
                };
            }
            DocRef::Path { path } => path.clone(),
        };
        if let Some(id) = self.paths.get(&path) {
            return Ok(id.clone());
        }
        let abs = self.ws.resolve(&path)?;
        let mut text =
            std::fs::read_to_string(&abs).map_err(|e| Error::NoDocument(format!("{path}: {e}")))?;
        let mut ix = docs::index(&path, &text);
        if !ix.id_edits.is_empty() {
            text = docs::apply_edits(&text, &ix.id_edits).map_err(Error::BadEdit)?;
            std::fs::write(&abs, &text)?;
            ix = docs::index(&path, &text);
        }
        let id = ix.doc.id.clone();
        let mut st = DocState::new(text, ix);
        analyse(&mut st);
        for c in self.records.checks(&id)? {
            st.checks.insert(c.id.clone(), c);
        }
        self.paths.insert(path, id.clone());
        self.docs.insert(id.clone(), st);
        Ok(id)
    }

    /// A cell's names: defined and read (static analysis).
    pub fn cell_names(&self, doc: &DocId, cell: &CellId) -> Option<(Vec<String>, Vec<String>)> {
        let a = self.docs.get(doc)?.analysis.get(cell)?;
        Some((a.defines.to_vec(), a.reads.iter().cloned().collect()))
    }

    /// How a cell's last execution ended, if it has run since the document was opened.
    pub fn cell_status(&self, doc: &DocId, cell: &CellId) -> Option<ExecStatus> {
        self.docs.get(doc)?.last_status.get(cell).copied()
    }

    /// Mark a cell's current claims stale (it didn't run this time).
    fn stale_checks(&mut self, doc: &DocId, cell: &CellId) -> Result<()> {
        let Some(st) = self.docs.get_mut(doc) else {
            return Ok(());
        };
        let mut changed = Vec::new();
        for c in st.checks.values_mut() {
            if &c.cell == cell && c.status != theorize_schema::records::CheckStatus::Stale {
                c.status = theorize_schema::records::CheckStatus::Stale;
                changed.push(c.clone());
            }
        }
        for c in changed {
            self.records.put_check(&c)?;
            self.emit(EngineMsg::CheckUpdate { check: c });
        }
        Ok(())
    }

    pub fn document(&self, id: &DocId) -> Option<&Document> {
        self.docs.get(id).map(|d| &d.ix.doc)
    }

    pub fn document_text(&self, id: &DocId) -> Option<&str> {
        self.docs.get(id).map(|d| d.text.as_str())
    }

    pub fn diagnostics(&self, id: &DocId) -> Vec<Diagnostic> {
        let Some(st) = self.docs.get(id) else {
            return vec![];
        };
        let mut out = st.ix.diagnostics.clone();
        for c in st.cells() {
            if let Some(a) = st.analysis.get(&c.id) {
                out.extend(a.diags.iter().cloned());
            }
        }
        out.extend(st.graph_diags.iter().cloned());
        out.extend(self.anchor_diagnostics(st));
        out
    }

    /// Apply text edits made against `base_hash`; in reactive mode, re-run changed cells.
    pub fn edit_document(&mut self, id: &DocId, edits: &[TextEdit], base_hash: &str) -> Result<()> {
        self.edit_document_with(id, edits, base_hash, Autorun::All)
    }

    /// Create a scratchpad file (it must not exist) and open it.
    pub fn create_document(&mut self, path: &str, text: Option<&str>) -> Result<DocId> {
        if !path.ends_with(".md") {
            return Err(Error::Workspace(
                "scratchpads are Markdown files (`.md`)".into(),
            ));
        }
        let abs = self.ws.resolve(path)?;
        if abs.exists() {
            return Err(Error::Workspace(format!("{path} already exists")));
        }
        if let Some(dir) = abs.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let title = std::path::Path::new(path)
            .file_stem()
            .map(|s| s.to_string_lossy().replace(['-', '_'], " "))
            .unwrap_or_default();
        let body = text
            .map(str::to_owned)
            .unwrap_or_else(|| format!("# {title}\n\n"));
        std::fs::write(&abs, body)?;
        self.open_document(&DocRef::Path {
            path: path.to_owned(),
        })
    }

    /// [`Engine::edit_document`], choosing which changed cells re-run.
    pub fn edit_document_with(
        &mut self,
        id: &DocId,
        edits: &[TextEdit],
        base_hash: &str,
        autorun: Autorun,
    ) -> Result<()> {
        let st = self
            .docs
            .get_mut(id)
            .ok_or_else(|| Error::NoDocument(id.to_string()))?;
        if st.ix.doc.hash != base_hash {
            return Err(Error::StaleEdit {
                expected: base_hash.into(),
                found: st.ix.doc.hash.clone(),
            });
        }
        let text = docs::apply_edits(&st.text, edits).map_err(Error::BadEdit)?;
        let mut ix = docs::index_as(&st.ix.doc.path, &text, Some(id));
        // The client's edits first; then, as a second change, the IDs the engine wrote
        // into new cells (`{#c_…}`), so clients can apply both in order.
        let mut changes = vec![(ix.doc.hash.clone(), edits.to_vec())];
        let text = if ix.id_edits.is_empty() {
            text
        } else {
            let id_edits = std::mem::take(&mut ix.id_edits);
            let t = docs::apply_edits(&text, &id_edits).map_err(Error::BadEdit)?;
            ix = docs::index_as(&st.ix.doc.path, &t, Some(id));
            changes.push((ix.doc.hash.clone(), id_edits));
            t
        };
        st.text = text;
        st.ix = ix;
        st.dirty = true;
        analyse(st);
        for (hash, edits) in changes {
            self.emit(EngineMsg::DocChanged {
                doc: id.clone(),
                hash,
                edits: Some(edits),
            });
        }
        self.emit(EngineMsg::Diagnostics {
            doc: id.clone(),
            diagnostics: self.diagnostics(id),
        });
        if self.ws.config.execution.mode == theorize_schema::workspace::ExecutionMode::Reactive
            && autorun != Autorun::None
        {
            let st = &self.docs[id];
            let changed: Vec<CellId> = st
                .cells()
                .filter(|c| {
                    c.options.run == RunPolicy::Auto
                        && (autorun == Autorun::All || c.lang == CellLang::Th)
                        && st.last_run_hash.get(&c.id)
                            != Some(&docs::sha256_hex(c.source.as_bytes()))
                })
                .map(|c| c.id.clone())
                .collect();
            if !changed.is_empty() {
                self.run_cells(id, &changed, true)?;
            }
            self.rerun_importers(id)?;
        }
        Ok(())
    }

    pub fn save_document(&mut self, id: &DocId) -> Result<()> {
        let st = self
            .docs
            .get_mut(id)
            .ok_or_else(|| Error::NoDocument(id.to_string()))?;
        let abs = self.ws.resolve(&st.ix.doc.path)?;
        std::fs::write(abs, &st.text)?;
        st.dirty = false;
        Ok(())
    }

    // ── running ──────────────────────────────────────────────────────────────

    /// Run every runnable cell of a document in dependency order.
    pub fn run_document(&mut self, id: &DocId) -> Result<Run> {
        let st = self
            .docs
            .get(id)
            .ok_or_else(|| Error::NoDocument(id.to_string()))?;
        let all: Vec<CellId> = st
            .cells()
            .filter(|c| c.options.run != RunPolicy::Never)
            .map(|c| c.id.clone())
            .collect();
        self.run_cells(id, &all, false)
    }

    /// Run `cells` (and, if `with_descendants`, every cell that depends on them).
    pub fn run_cells(
        &mut self,
        id: &DocId,
        cells: &[CellId],
        with_descendants: bool,
    ) -> Result<Run> {
        if !self.docs.contains_key(id) {
            return Err(Error::NoDocument(id.to_string()));
        }
        self.check_host(id);
        let st = &self.docs[id];
        for c in cells {
            if st.cell(c).is_none() {
                return Err(Error::NoCell(c.to_string()));
            }
        }
        let mut order = plan(st, cells, with_descendants);
        // A fresh host has an empty namespace: run the Python cells upstream first.
        let upstream = python::unrun_python_ancestors(st, &order);
        if !upstream.is_empty() {
            let mut roots = cells.to_vec();
            roots.extend(upstream);
            order = plan(st, &roots, with_descendants);
        }
        let mut run = Run {
            id: RunId::new(),
            doc: id.clone(),
            started: now(),
            ended: None,
            status: RunStatus::Running,
            doc_hash: st.ix.doc.hash.clone(),
            provenance: self.provenance(),
            pinned: false,
            label: None,
            passed: None,
            failed: None,
        };
        self.records.put_run(&run)?;
        self.emit(EngineMsg::RunStarted { run: run.clone() });

        // Names a failed or skipped cell should have defined but didn't, this run.
        let mut missing: BTreeSet<String> = BTreeSet::new();
        // Names only an unanswered exercise cell defines: their readers wait, not fail.
        let mut waiting: BTreeSet<String> = BTreeSet::new();
        let mut any_error = false;
        for (seq, cell_id) in order.iter().enumerate() {
            let st = &self.docs[id];
            let cell = st.cell(cell_id).expect("planned cells exist").clone();
            let reads_missing = |set: &BTreeSet<String>| {
                st.analysis
                    .get(cell_id)
                    .is_some_and(|a| a.reads.iter().any(|n| set.contains(n)))
            };
            let upstream_failed = reads_missing(&missing);
            let upstream_waiting = reads_missing(&waiting);
            let unanswered = cell.answer_for.is_some() && cell.source.contains("???");
            self.emit(EngineMsg::CellStatus {
                doc: id.clone(),
                cell: cell_id.clone(),
                status: ExecStatus::Running,
            });
            let t0 = Instant::now();
            let (status, outputs, defines) = if unanswered {
                (
                    ExecStatus::Skipped,
                    vec![text_out("waiting for your answer: replace ??? and run")],
                    vec![],
                )
            } else if upstream_failed && upstream_waiting && cell.check_for.is_some() {
                (
                    ExecStatus::Skipped,
                    vec![text_out("waiting for your answer")],
                    vec![],
                )
            } else if upstream_failed {
                (
                    ExecStatus::Skipped,
                    vec![text_out("skipped: a cell it depends on failed")],
                    vec![],
                )
            } else {
                match cell.lang {
                    CellLang::Th => self.exec_native(id, &cell, &run.id)?,
                    CellLang::Python => self.exec_python(id, &cell, &run.id)?,
                    CellLang::Other(_) => (ExecStatus::Skipped, vec![], vec![]),
                }
            };
            if status == ExecStatus::Error {
                any_error = true;
            }
            if status == ExecStatus::Skipped {
                // Claims a skipped cell made on an earlier run no longer hold: an answer
                // that now fails must not keep its old ✓.
                self.stale_checks(id, cell_id)?;
            }
            if unanswered {
                // `???` rarely parses, so take the names from the assignments' left sides too.
                let mut names = assigned_names(&cell.source);
                if let Some(a) = self.docs[id].analysis.get(cell_id) {
                    names.extend(a.defines.iter().cloned());
                }
                missing.extend(names.iter().cloned());
                waiting.extend(names);
            }
            if status == ExecStatus::Error
                || (status == ExecStatus::Skipped
                    && (upstream_failed || unanswered || cell.lang == CellLang::Python))
            {
                let st = &self.docs[id];
                for n in st
                    .analysis
                    .get(cell_id)
                    .map(|a| a.defines.clone())
                    .unwrap_or_default()
                {
                    let made = st
                        .objects
                        .get(&n)
                        .is_some_and(|o| o.record.provenance.run.as_ref() == Some(&run.id))
                        || (status == ExecStatus::Error
                            && st
                                .params
                                .get(&n)
                                .is_some_and(|p| &p.param.owner.cell == cell_id));
                    if !made {
                        missing.insert(n);
                    }
                }
            }
            let exec = CellExecution {
                run: run.id.clone(),
                cell: cell_id.clone(),
                seq: seq as u32 + 1,
                status,
                source_hash: docs::sha256_hex(cell.source.as_bytes()),
                duration_ms: t0.elapsed().as_secs_f64() * 1e3,
                outputs,
                defines,
            };
            self.records.put_execution(&exec)?;
            if let Some(st) = self.docs.get_mut(id) {
                st.last_run_hash
                    .insert(cell_id.clone(), exec.source_hash.clone());
                st.last_status.insert(cell_id.clone(), exec.status);
            }
            self.emit(EngineMsg::CellDone {
                doc: id.clone(),
                execution: exec,
            });
        }
        run.status = if any_error {
            RunStatus::Error
        } else {
            RunStatus::Ok
        };
        run.ended = Some(now());
        // What the run left behind, for reopening and comparing it later.
        let m = history::manifest(
            &self.docs[id].text,
            &self.params(id),
            &self.objects(id),
            &self.checks(id),
        );
        let (passed, failed) = history::tally(&m);
        run.passed = Some(passed);
        run.failed = Some(failed);
        self.records.put_manifest(&run.id, &m)?;
        self.records.put_run(&run)?;
        self.emit(EngineMsg::RunEnded { run: run.clone() });
        Ok(run)
    }

    // ── run history (P7) ─────────────────────────────────────────────────────

    /// The document's newest run, if any.
    pub fn last_run(&self, doc: &DocId) -> Option<Run> {
        self.records.runs(doc, 1).ok()?.into_iter().next()
    }

    /// What a run left behind: its document text, params, objects and claims.
    pub fn run_manifest(&self, run: &RunId) -> Result<Option<serde_json::Value>> {
        self.records.manifest(run)
    }

    /// What changed from run `a` to run `b`.
    pub fn compare_runs(&self, a: &RunId, b: &RunId) -> Result<serde_json::Value> {
        let get = |r: &RunId| -> Result<(Run, serde_json::Value)> {
            let run = self
                .records
                .run(r)?
                .ok_or_else(|| Error::Query(format!("no run {r}")))?;
            let m = self.records.manifest(r)?.ok_or_else(|| {
                Error::Query(format!(
                    "run {r} has no record of its state (it predates run history)"
                ))
            })?;
            Ok((run, m))
        };
        let (ra, ma) = get(a)?;
        let (rb, mb) = get(b)?;
        let path = self
            .docs
            .get(&rb.doc)
            .map(|st| st.ix.doc.path.clone())
            .unwrap_or_else(|| "doc.md".into());
        let mut d = history::compare(
            &path,
            &ma,
            &mb,
            self.records.snapshots_of_run(a)?,
            self.records.snapshots_of_run(b)?,
        );
        d["a"] = serde_json::to_value(&ra).unwrap_or_default();
        d["b"] = serde_json::to_value(&rb).unwrap_or_default();
        Ok(d)
    }

    /// Name or star a run.
    pub fn label_run(&mut self, run: &RunId, label: Option<String>, pinned: bool) -> Result<Run> {
        let mut r = self
            .records
            .run(run)?
            .ok_or_else(|| Error::Query(format!("no run {run}")))?;
        r.label = label.filter(|l| !l.trim().is_empty());
        r.pinned = pinned;
        self.records.put_run(&r)?;
        self.emit(EngineMsg::RunUpdate { run: r.clone() });
        Ok(r)
    }

    /// Put a run's document text back (one edit, so it undoes as one; nothing re-runs).
    pub fn restore_run(&mut self, doc: &DocId, run: &RunId) -> Result<()> {
        let m = self
            .records
            .manifest(run)?
            .ok_or_else(|| Error::Query(format!("run {run} has no recorded text")))?;
        let text = m["text"].as_str().unwrap_or_default().to_owned();
        let st = self
            .docs
            .get(doc)
            .ok_or_else(|| Error::NoDocument(doc.to_string()))?;
        if st.text == text {
            return Ok(());
        }
        let edit = TextEdit {
            range: theorize_schema::document::TextRange {
                start: 0,
                end: st.text.len(),
            },
            text,
        };
        let base = st.ix.doc.hash.clone();
        self.edit_document_with(doc, &[edit], &base, Autorun::None)
    }

    /// Evaluate one native cell: register its objects, params and checks.
    fn exec_native(
        &mut self,
        doc: &DocId,
        cell: &CellBlock,
        run: &RunId,
    ) -> Result<(ExecStatus, Vec<CellOutput>, Vec<ObjectId>)> {
        let prov = self.provenance();
        let mut setup = Vec::new();
        let (imports, deps, mut bound) = {
            self.check_host(doc);
            let resolve = |me: &Self| {
                let st = &me.docs[doc];
                // This cell's sliders that were moved: they override the library's values.
                let moved: BTreeMap<String, ParamValue> = st
                    .params
                    .iter()
                    .filter(|(_, p)| {
                        p.param.owner.cell == cell.id && p.param.value != p.param.default
                    })
                    .map(|(n, p)| (n.clone(), p.param.value.clone()))
                    .collect();
                let mut cx = imports::ImportCtx::new(
                    imports::import_path(&st.ix.doc.path),
                    &moved,
                    me.hosts.get(doc).cloned(),
                );
                let m =
                    me.resolve_imports(&libraries::Root::Workspace, &cell.source, None, &mut cx);
                (m, cx.deps, cx.bound)
            };
            let mut r = resolve(self);
            // Importing Python definitions: start this scratchpad's Python and resolve again.
            if imports::needs_python(&r.0) {
                match self.ensure_host(doc, &mut setup) {
                    Ok(_) => r = resolve(self),
                    Err(e) => {
                        for v in r.0.values_mut() {
                            if v.as_ref().is_err_and(|e| e.contains(imports::NEEDS_PYTHON)) {
                                *v = Err(format!(
                                    "This import needs Python, which couldn't start: {e}"
                                ));
                            }
                        }
                    }
                }
            }
            let (mut m, deps, bound) = r;
            let st = &self.docs[doc];
            // An imported slider can't take a name another cell already defines.
            for ((path, _), r) in m.iter_mut() {
                let Ok(imp) = r else { continue };
                let taken = imp.params.iter().map(|p| &p.name).find(|n| {
                    st.definer.get(*n).is_some_and(|c| c != &cell.id)
                        || st
                            .params
                            .get(*n)
                            .is_some_and(|p| p.param.owner.cell != cell.id)
                });
                if let Some(n) = taken {
                    *r = Err(format!(
                        "`{path}` brings the slider `{n}`, but another cell here already defines `{n}`; rename one of them"
                    ));
                }
            }
            (m, deps, bound)
        };
        let host_id = self
            .hosts
            .get(doc)
            .map(|h| crate::hosts::lock(h).info.id.clone());
        let st = self.docs.get_mut(doc).expect("doc open");
        if deps.is_empty() {
            st.import_deps.remove(&cell.id);
        } else {
            st.import_deps.insert(cell.id.clone(), deps);
        }
        if bound.is_empty() {
            st.host_ran.remove(&cell.id);
        } else {
            // Its Python objects live in this host: a new host runs the cell again.
            st.host_ran.insert(cell.id.clone());
        }
        let eval = native::run_cell(
            &cell.source,
            &DocEnv {
                st,
                imports: &imports,
            },
        );
        let mut outputs = setup;
        outputs.extend(eval.outputs);
        let mut defined = Vec::new();

        // Params first: objects may depend on them.
        for decl in eval.params {
            upsert_param(st, &self.events, doc, &cell.id, decl);
        }
        let names: BTreeSet<&str> = eval.objects.iter().map(|o| o.name.as_str()).collect();
        remove_stale(st, &self.events, &cell.id, &names);
        for obj in eval.objects {
            // Imported from Python: the importer's own host object.
            let py = bound.remove(&obj.name).zip(host_id.clone());
            let (info, home, backend, host) = match py {
                Some((b, hid)) => {
                    let mut info = b.info;
                    if let Some(i) = obj.info.summary.rfind(" (from ") {
                        info.summary = format!("{}{}", info.summary, &obj.info.summary[i..]);
                    }
                    (info, ObjectHome::Host(hid), b.backend, Some(b.binding))
                }
                None => (
                    obj.info,
                    ObjectHome::Engine(EngineHome::Engine),
                    "native".to_owned(),
                    None,
                ),
            };
            defined.push(upsert_object(
                st,
                &self.events,
                NewObject {
                    doc,
                    cell: &cell.id,
                    run,
                    name: obj.name,
                    line: obj.line,
                    value: obj.value,
                    info,
                    home,
                    backend: &backend,
                    host,
                },
            ));
        }
        register_checks(
            st,
            &self.events,
            &self.records,
            &prov,
            doc,
            &cell.id,
            run,
            eval.checks,
            &mut outputs,
        )?;
        let status = match eval.error {
            Some(err) => {
                outputs.push(CellOutput::Error {
                    error: ErrorInfo {
                        cell: Some(cell.id.clone()),
                        ..err
                    },
                });
                ExecStatus::Error
            }
            None => ExecStatus::Ok,
        };
        Ok((status, outputs, defined))
    }

    // ── params ───────────────────────────────────────────────────────────────

    /// Move a param.
    ///
    /// - Native cells that read it re-run (and the native cell declaring it: its
    ///   functions capture the value).
    /// - Python cells re-run only if their top-level code read it last time. Python
    ///   objects that read it lazily (a traced field, a function evaluated by a view) just
    ///   get a new version: views re-query, nothing re-runs.
    /// - Cells that read a bumped object re-run, as dependents.
    pub fn set_param(&mut self, pid: &ParamId, value: ParamValue) -> Result<()> {
        let (doc, name) = self
            .docs
            .iter()
            .find_map(|(d, st)| {
                st.params
                    .iter()
                    .find(|(_, p)| &p.param.id == pid)
                    .map(|(n, _)| (d.clone(), n.clone()))
            })
            .ok_or_else(|| Error::NoParam(pid.to_string()))?;
        let st = self.docs.get_mut(&doc).expect("found above");
        let entry = st.params.get_mut(&name).expect("found above");
        if !native::param_in_domain(&value, &entry.param.domain) {
            return Err(Error::Query(format!(
                "value {value:?} is outside the domain of `{name}`"
            )));
        }
        entry.param.value = value;
        let param = entry.param.clone();
        let owner_lang = st.cell(&param.owner.cell).map(|c| c.lang.clone());
        let static_read = |c: &CellBlock| {
            st.analysis
                .get(&c.id)
                .is_some_and(|a| a.reads.contains(&name))
        };
        let mut readers: BTreeSet<CellId> = st
            .cells()
            .filter(|c| match c.lang {
                CellLang::Th => {
                    (c.id == param.owner.cell && owner_lang == Some(CellLang::Th)) || static_read(c)
                }
                CellLang::Python => {
                    st.py_reads.get(&c.id).is_some_and(|r| r.contains(&name))
                        // a native param arrives in Python as a plain number
                        || (owner_lang == Some(CellLang::Th) && static_read(c))
                }
                _ => false,
            })
            .map(|c| c.id.clone())
            .collect();
        self.emit(EngineMsg::ParamUpsert {
            param: param.clone(),
        });
        self.push_param_values(&doc);
        let bumped = self.bump_host_objects(&doc, &name, &readers);
        if !bumped.is_empty() {
            let st = &self.docs[&doc];
            for c in st.cells() {
                let reads_bumped = st
                    .analysis
                    .get(&c.id)
                    .is_some_and(|a| a.reads.iter().any(|r| bumped.contains(r)));
                let defines_bumped = st
                    .analysis
                    .get(&c.id)
                    .is_some_and(|a| a.defines.iter().any(|d| bumped.contains(d)));
                if reads_bumped && !defines_bumped {
                    readers.insert(c.id.clone());
                }
            }
        }
        if !readers.is_empty() {
            let readers: Vec<CellId> = readers.into_iter().collect();
            self.run_cells(&doc, &readers, true)?;
        }
        Ok(())
    }

    pub fn params(&self, doc: &DocId) -> Vec<Param> {
        self.docs
            .get(doc)
            .map(|st| st.params.values().map(|p| p.param.clone()).collect())
            .unwrap_or_default()
    }

    pub fn param_by_name(&self, doc: &DocId, name: &str) -> Option<Param> {
        self.docs
            .get(doc)?
            .params
            .get(name)
            .map(|p| p.param.clone())
    }

    // ── objects and queries ──────────────────────────────────────────────────

    pub fn objects(&self, doc: &DocId) -> Vec<ObjectRecord> {
        self.docs
            .get(doc)
            .map(|st| st.objects.values().map(|e| e.record.clone()).collect())
            .unwrap_or_default()
    }

    /// The native value of a named object, with its record.
    pub fn value(&self, doc: &DocId, name: &str) -> Option<(Value, ObjectRecord)> {
        let e = self.docs.get(doc)?.objects.get(name)?;
        Some((e.value.clone(), e.record.clone()))
    }

    /// Find an object by ID in any open document: (document, name).
    pub fn locate_object(&self, oid: &ObjectId) -> Option<(DocId, String)> {
        self.docs.iter().find_map(|(d, st)| {
            st.objects
                .iter()
                .find(|(_, e)| &e.record.id == oid)
                .map(|(n, _)| (d.clone(), n.clone()))
        })
    }

    /// Run `f` with the document's names (params and objects) as a native environment.
    pub fn with_env<T>(&self, doc: &DocId, f: impl FnOnce(&dyn Env) -> T) -> Option<T> {
        let st = self.docs.get(doc)?;
        Some(f(&DocEnvRef { st }))
    }

    /// Open documents' IDs and paths.
    pub fn open_documents(&self) -> Vec<(DocId, String)> {
        let mut v: Vec<_> = self
            .docs
            .iter()
            .map(|(id, st)| (id.clone(), st.ix.doc.path.clone()))
            .collect();
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v
    }

    pub fn object_by_name(&self, doc: &DocId, name: &str) -> Option<ObjectRecord> {
        self.docs
            .get(doc)?
            .objects
            .get(name)
            .map(|e| e.record.clone())
    }

    /// Claims of a document in document order (cell order, then order within the cell).
    pub fn checks(&self, doc: &DocId) -> Vec<Check> {
        let Some(st) = self.docs.get(doc) else {
            return vec![];
        };
        let cell_pos: HashMap<&CellId, usize> =
            st.cells().enumerate().map(|(i, c)| (&c.id, i)).collect();
        let ordinal: HashMap<&CheckId, usize> =
            st.check_ids.iter().map(|((_, k), id)| (id, *k)).collect();
        let mut out: Vec<Check> = st
            .checks
            .values()
            .filter(|c| cell_pos.contains_key(&c.cell))
            .cloned()
            .collect();
        out.sort_by_key(|c| {
            (
                cell_pos[&c.cell],
                ordinal.get(&c.id).copied().unwrap_or(usize::MAX),
            )
        });
        out
    }

    fn objects_snapshot(&self, doc: &DocId) -> Result<EngineMsg> {
        if !self.docs.contains_key(doc) {
            return Err(Error::NoDocument(doc.to_string()));
        }
        Ok(EngineMsg::ObjectsSnapshot {
            doc: doc.clone(),
            objects: self.objects(doc),
            relations: vec![],
            params: self.params(doc),
            checks: self.checks(doc),
        })
    }

    /// Answer a query: from the cache, or natively.
    pub fn query(&mut self, q: &Query) -> Result<Outgoing> {
        let t0 = Instant::now();
        let (doc, name) = self
            .locate_object(&q.oid)
            .ok_or_else(|| Error::NoObject(q.oid.to_string()))?;
        let st = &self.docs[&doc];
        let entry = &st.objects[&name];
        let version = entry.record.version;
        if q.at_version != 0 && q.at_version != version {
            return Ok(EngineMsg::Result(QueryResult {
                query: q.id.clone(),
                oid: q.oid.clone(),
                version,
                status: ResultStatus::Cancelled,
                payload: serde_json::json!({ "reason": "version", "current": version }),
                buffers: vec![],
                warnings: vec![],
                timing: Timing::default(),
                cache: CacheStatus::Miss,
            })
            .into());
        }
        let key: CacheKey = (
            q.oid.clone(),
            version,
            q.kind.clone(),
            serde_json::to_string(&(&q.args, &q.region, &q.resolution)).unwrap_or_default(),
        );
        if let Some((payload, frames, refs)) = self.cache.get(&key) {
            let bytes = frames.iter().map(|f| f.len() as u64).sum();
            return Ok(Outgoing {
                msg: EngineMsg::Result(QueryResult {
                    query: q.id.clone(),
                    oid: q.oid.clone(),
                    version,
                    status: ResultStatus::Final,
                    payload: payload.clone(),
                    buffers: refs.clone(),
                    warnings: vec![],
                    timing: Timing {
                        queued_ms: 0.0,
                        compute_ms: 0.0,
                        transfer_bytes: bytes,
                    },
                    cache: CacheStatus::Hit,
                }),
                frames: frames.clone(),
            });
        }
        let is_host = entry.host.is_some();
        let materializable = entry.host.as_ref().is_some_and(|h| h.materialize.is_some());
        let kind = q.kind.clone();
        let host_only =
            kind.starts_with("data.") || kind.starts_with("model.") || kind.starts_with("run.");
        let prefer_host = entry
            .host
            .as_ref()
            .is_some_and(|h| h.prefer_host.contains(&kind));
        let host_first = if prefer_host {
            self.host_query(&doc, &name, &q.kind, &q.args).ok()
        } else {
            None
        };
        let ans = if let Some(a) = host_first {
            a
        } else if kind == "rep.character" && is_host && q.args.get("table").is_none() {
            // The host names its group; the engine computes the table; the host decomposes.
            let g = self.host_query(&doc, &name, "rep.group", &q.args)?;
            let mut args = q.args.clone();
            if let Some(gens) = g.payload["generators"].as_array() {
                let gens: Vec<String> = gens
                    .iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect();
                let table = native::character_table_of_permutations(&gens).map_err(Error::Query)?;
                if let Some(o) = args.as_object_mut() {
                    o.insert("table".into(), table);
                } else {
                    args = serde_json::json!({ "table": table });
                }
            }
            self.host_query(&doc, &name, "rep.character", &args)?
        } else if kind == "spectrum.hessian" && is_host {
            self.hessian_density(&doc, &name, &q.args)?
        } else if kind == "spectrum.layer" && is_host {
            // One layer's weights (from the host), analysed natively like a data matrix.
            let w = self.fetch_matrix_with(&doc, &name, "model.weights", &q.args)?;
            let st = &self.docs[&doc];
            native::query(
                &w,
                "spectrum.density",
                &q.args,
                None,
                None,
                &DocEnvRef { st },
            )
            .map_err(Error::Query)?
        } else if materializable && !host_only {
            // Big arrays and datasets: fetch the matrix, then answer natively.
            match self.materialized(&doc, &name)? {
                Some(v) => {
                    let st = &self.docs[&doc];
                    native::query(
                        &v,
                        &q.kind,
                        &q.args,
                        q.region.as_ref(),
                        q.resolution.as_deref(),
                        &DocEnvRef { st },
                    )
                    .map_err(Error::Query)?
                }
                None => self.host_query(&doc, &name, &q.kind, &q.args)?,
            }
        } else {
            let st = &self.docs[&doc];
            let entry = &st.objects[&name];
            let native_ans = entry.native().map(|v| {
                native::query(
                    &v,
                    &q.kind,
                    &q.args,
                    q.region.as_ref(),
                    q.resolution.as_deref(),
                    &DocEnvRef { st },
                )
            });
            match native_ans {
                Some(Ok(a)) => a,
                // Questions only Python can answer (model probes, Sage) go to the host.
                Some(Err(_)) | None if is_host => self.host_query(&doc, &name, &q.kind, &q.args)?,
                Some(Err(e)) => return Err(Error::Query(e)),
                None => return Err(Error::Query(format!("`{name}` has no value"))),
            }
        };
        if is_host {
            self.note_host_reads(&doc, &name);
        }
        let frames: Vec<Arc<Vec<u8>>> = ans.frames.into_iter().map(Arc::new).collect();
        let bytes = frames.iter().map(|f| f.len() as u64).sum();
        self.cache.insert(
            key.clone(),
            (ans.payload.clone(), frames.clone(), ans.buffers.clone()),
        );
        self.cache_order.push_back(key);
        while self.cache_order.len() > CACHE_ENTRIES {
            if let Some(old) = self.cache_order.pop_front() {
                self.cache.remove(&old);
            }
        }
        Ok(Outgoing {
            msg: EngineMsg::Result(QueryResult {
                query: q.id.clone(),
                oid: q.oid.clone(),
                version,
                status: ResultStatus::Final,
                payload: ans.payload,
                buffers: ans.buffers,
                warnings: ans.warnings,
                timing: Timing {
                    queued_ms: 0.0,
                    compute_ms: t0.elapsed().as_secs_f64() * 1e3,
                    transfer_bytes: bytes,
                },
                cache: CacheStatus::Miss,
            }),
            frames,
        })
    }
}

/// What `upsert_object` needs to register an object.
struct NewObject<'a> {
    doc: &'a DocId,
    cell: &'a CellId,
    run: &'a RunId,
    name: String,
    line: u32,
    value: Value,
    info: native::ObjectInfo,
    home: ObjectHome,
    backend: &'a str,
    host: Option<python::HostBinding>,
}

/// Register a param declared by a cell, keeping the value the user moved it to when it
/// is still in the domain (else the document's front matter, else the default).
fn upsert_param(
    st: &mut DocState,
    events: &broadcast::Sender<Outgoing>,
    doc: &DocId,
    cell: &CellId,
    decl: native::ParamDecl,
) -> Param {
    let pid = st
        .pids
        .entry((cell.clone(), decl.name.clone()))
        .or_default()
        .clone();
    let value = match st.params.get(&decl.name) {
        // A slider left at its default follows a new default (edited in the cell, or
        // in the library an imported slider comes from); a moved one keeps its value.
        Some(p)
            if &p.param.owner.cell == cell
                && native::param_in_domain(&p.param.value, &decl.domain)
                && (p.param.value != p.param.default || p.param.default == decl.default) =>
        {
            p.param.value.clone()
        }
        _ => st
            .ix
            .doc
            .params
            .get(&decl.name)
            .and_then(|v| serde_json::from_value::<ParamValue>(v.clone()).ok())
            .filter(|v| native::param_in_domain(v, &decl.domain))
            .unwrap_or_else(|| decl.default.clone()),
    };
    let param = Param {
        id: pid,
        name: decl.name.clone(),
        kind: decl.kind,
        domain: decl.domain,
        value,
        default: decl.default,
        owner: ParamOwner {
            doc: doc.clone(),
            cell: cell.clone(),
        },
        from: decl.from,
    };
    st.params.insert(
        decl.name,
        ParamEntry {
            param: param.clone(),
        },
    );
    let _ = events.send(
        EngineMsg::ParamUpsert {
            param: param.clone(),
        }
        .into(),
    );
    param
}

/// Remove objects `cell` defined before but no longer does.
fn remove_stale(
    st: &mut DocState,
    events: &broadcast::Sender<Outgoing>,
    cell: &CellId,
    keep: &BTreeSet<&str>,
) {
    let stale: Vec<String> = st
        .objects
        .iter()
        .filter(|(n, e)| &e.record.provenance.cell == cell && !keep.contains(n.as_str()))
        .map(|(n, _)| n.clone())
        .collect();
    for n in stale {
        if let Some(e) = st.objects.remove(&n) {
            let _ = events.send(EngineMsg::ObjectRemove { oid: e.record.id }.into());
        }
    }
}

/// Register (or update) an object; its ID is stable per (cell, name).
fn upsert_object(
    st: &mut DocState,
    events: &broadcast::Sender<Outgoing>,
    o: NewObject<'_>,
) -> ObjectId {
    let oid = st
        .oids
        .entry((o.cell.clone(), o.name.clone()))
        .or_default()
        .clone();
    let version = st.objects.get(&o.name).map_or(1, |e| e.record.version + 1);
    let mut deps: Vec<Dep> = Vec::new();
    let extra = o
        .host
        .as_ref()
        .map(|h| h.param_deps.clone())
        .unwrap_or_default();
    for r in o.info.reads.iter().chain(extra.iter()) {
        if let Some(p) = st.params.get(r) {
            deps.push(Dep::Param(p.param.id.clone()));
        } else if let Some(x) = st.objects.get(r) {
            deps.push(Dep::Object(x.record.id.clone()));
        }
    }
    deps.sort();
    deps.dedup();
    let record = ObjectRecord {
        id: oid.clone(),
        names: vec![o.name.clone()],
        home: o.home,
        ty: o.info.ty,
        version,
        summary: o.info.summary,
        latex: o.info.latex,
        backend: o.backend.into(),
        provenance: ObjectProvenance {
            doc: o.doc.clone(),
            cell: o.cell.clone(),
            line: o.line,
            run: Some(o.run.clone()),
        },
        deps,
        status: ObjectStatus::Ok,
        error: None,
        facts: o.info.facts,
        views: o.info.views,
        queries: o.info.queries,
    };
    let _ = events.send(
        EngineMsg::ObjectUpsert {
            object: record.clone(),
        }
        .into(),
    );
    st.objects.insert(
        o.name,
        ObjectEntry {
            record,
            value: o.value,
            host: o.host,
        },
    );
    oid
}

/// Record a cell's claims. The same claim text in the same cell keeps its ID (and
/// history), otherwise the same position does; claims that disappeared are dropped.
#[allow(clippy::too_many_arguments)]
fn register_checks(
    st: &mut DocState,
    events: &broadcast::Sender<Outgoing>,
    records: &Records,
    prov: &Provenance,
    doc: &DocId,
    cell: &CellId,
    run: &RunId,
    checks: Vec<native::CheckEval>,
    outputs: &mut Vec<CellOutput>,
) -> Result<()> {
    let previous: Vec<(CheckId, String)> = st
        .checks
        .values()
        .filter(|c| &c.cell == cell)
        .map(|c| (c.id.clone(), c.expr.clone()))
        .collect();
    let mut used: BTreeSet<CheckId> = BTreeSet::new();
    let mut ids = Vec::with_capacity(checks.len());
    for (ordinal, chk) in checks.iter().enumerate() {
        let by_text = previous
            .iter()
            .find(|(id, e)| *e == chk.expr && !used.contains(id))
            .map(|(id, _)| id.clone());
        let by_pos = st
            .check_ids
            .get(&(cell.clone(), ordinal))
            .filter(|id| {
                !used.contains(*id)
                    && !previous
                        .iter()
                        .any(|(p, e)| p == *id && checks.iter().any(|c| c.expr == *e))
            })
            .cloned();
        let id = by_text.or(by_pos).unwrap_or_default();
        used.insert(id.clone());
        ids.push(id);
    }
    for (id, _) in &previous {
        if !used.contains(id) {
            st.checks.remove(id);
        }
    }
    st.check_ids.retain(|(c, _), _| c != cell);
    for (ordinal, (chk, cid)) in checks.into_iter().zip(ids).enumerate() {
        st.check_ids.insert((cell.clone(), ordinal), cid.clone());
        let check = Check {
            id: cid.clone(),
            doc: doc.clone(),
            cell: cell.clone(),
            label: chk.label,
            expr: chk.expr,
            status: chk.status,
            lhs: chk.lhs,
            rhs: chk.rhs,
            err: chk.err,
            tol: chk.tol,
            run: Some(run.clone()),
            message: chk.message,
            provenance: prov.clone(),
            anchors: chk.anchors,
            assume: chk.assume,
        };
        records.put_check(&check)?;
        st.checks.insert(cid.clone(), check.clone());
        outputs.push(CellOutput::Check { check: cid });
        let _ = events.send(EngineMsg::CheckUpdate { check }.into());
    }
    Ok(())
}

fn text_out(s: &str) -> CellOutput {
    CellOutput::Text {
        stream: theorize_schema::records::Stream::Stderr,
        text: s.into(),
    }
}

/// Name lookup for native evaluation: params by value, objects by native value.
struct DocEnv<'a> {
    st: &'a DocState,
    imports: &'a imports::ImportMap,
}

impl Env for DocEnv<'_> {
    fn param(&self, name: &str) -> Option<ParamValue> {
        self.st.params.get(name).map(|p| p.param.value.clone())
    }
    fn object(&self, name: &str) -> Option<Value> {
        self.st.objects.get(name).and_then(ObjectEntry::native)
    }
    fn import(
        &self,
        path: &str,
        names: &[String],
    ) -> std::result::Result<native::Imported, String> {
        imports::lookup(self.imports, path, names)
    }
}

struct DocEnvRef<'a> {
    st: &'a DocState,
}

impl Env for DocEnvRef<'_> {
    fn param(&self, name: &str) -> Option<ParamValue> {
        self.st.params.get(name).map(|p| p.param.value.clone())
    }
    fn object(&self, name: &str) -> Option<Value> {
        self.st.objects.get(name).and_then(ObjectEntry::native)
    }
}

/// Static analysis of every cell, and the name → defining cell map (one definition
/// per name per document; later definitions are diagnostics).
fn analyse(st: &mut DocState) {
    st.analysis.clear();
    st.definer.clear();
    st.graph_diags.clear();
    let cells: Vec<CellBlock> = st.cells().cloned().collect();
    for c in &cells {
        let a = match c.lang {
            // An exercise answer still holding `???`: not run, and not an error.
            _ if c.answer_for.is_some() && c.source.contains("???") => CellAnalysis {
                defines: assigned_names(&c.source).into_iter().collect(),
                reads: Default::default(),
                diags: vec![],
                anchors: vec![],
            },
            CellLang::Th => {
                let s = native::analyse_cell(&c.source);
                let diags = s
                    .diagnostics
                    .into_iter()
                    .map(|(msg, range)| Diagnostic {
                        severity: Severity::Error,
                        message: msg,
                        range: range.map(|r| theorize_schema::document::TextRange {
                            start: c.source_range.start + r.start,
                            end: c.source_range.start + r.end,
                        }),
                        cell: Some(c.id.clone()),
                    })
                    .collect();
                CellAnalysis {
                    defines: s.defines,
                    reads: s.reads,
                    diags,
                    anchors: s.anchors,
                }
            }
            CellLang::Python => {
                let s = theorize_pyast::analyse(&c.source);
                let diags = s
                    .diagnostics
                    .into_iter()
                    .map(|(msg, range)| Diagnostic {
                        severity: Severity::Error,
                        message: msg,
                        range: range.map(|r| theorize_schema::document::TextRange {
                            start: c.source_range.start + r.start,
                            end: c.source_range.start + r.end,
                        }),
                        cell: Some(c.id.clone()),
                    })
                    .collect();
                CellAnalysis {
                    defines: s.defines,
                    reads: s.reads,
                    diags,
                    anchors: vec![],
                }
            }
            _ => CellAnalysis::default(),
        };
        // `_names` are private to their cell: neither shared nor clashing.
        let mut a = a;
        // Sliders an import brought in last time: cells that read them come after it.
        for (n, p) in &st.params {
            if p.param.owner.cell == c.id && p.param.from.is_some() && !a.defines.contains(n) {
                a.defines.push(n.clone());
            }
        }
        a.defines.retain(|n| !n.starts_with('_'));
        a.reads.retain(|n| !n.starts_with('_'));
        for n in &a.defines {
            match st.definer.get(n) {
                Some(other) if other != &c.id => st.graph_diags.push(Diagnostic {
                    severity: Severity::Error,
                    message: format!("`{n}` is already defined in another cell; a name can be defined in only one cell"),
                    range: Some(c.range),
                    cell: Some(c.id.clone()),
                }),
                _ => {
                    st.definer.insert(n.clone(), c.id.clone());
                }
            }
        }
        st.analysis.insert(c.id.clone(), a);
    }
    // Cycle check over the cell graph.
    let order = plan(
        st,
        &cells.iter().map(|c| c.id.clone()).collect::<Vec<_>>(),
        false,
    );
    if order.len()
        < cells
            .iter()
            .filter(|c| matches!(c.lang, CellLang::Th | CellLang::Python))
            .count()
    {
        let placed: BTreeSet<&CellId> = order.iter().collect();
        for c in cells.iter().filter(|c| {
            !placed.contains(&c.id) && matches!(c.lang, CellLang::Th | CellLang::Python)
        }) {
            st.graph_diags.push(Diagnostic {
                severity: Severity::Error,
                message: "this cell is part of a dependency cycle".into(),
                range: Some(c.range),
                cell: Some(c.id.clone()),
            });
        }
    }
}

/// Topological order of `roots` (plus descendants if asked), ties broken by document
/// order. Cells in cycles are left out.
fn plan(st: &DocState, roots: &[CellId], with_descendants: bool) -> Vec<CellId> {
    let cells: Vec<&CellBlock> = st
        .cells()
        .filter(|c| matches!(c.lang, CellLang::Th | CellLang::Python))
        .collect();
    let pos: HashMap<&CellId, usize> = cells.iter().enumerate().map(|(i, c)| (&c.id, i)).collect();
    // Edges: definer(name) → reader.
    let mut parents: HashMap<&CellId, BTreeSet<&CellId>> = HashMap::new();
    let mut children: HashMap<&CellId, BTreeSet<&CellId>> = HashMap::new();
    for c in &cells {
        if let Some(a) = st.analysis.get(&c.id) {
            for n in &a.reads {
                if let Some(d) = st.definer.get(n)
                    && d != &c.id
                    && pos.contains_key(d)
                {
                    parents.entry(&c.id).or_default().insert(d);
                    children.entry(d).or_default().insert(&c.id);
                }
            }
        }
    }
    let mut set: BTreeSet<&CellId> = roots.iter().filter(|r| pos.contains_key(r)).collect();
    if with_descendants {
        let mut stack: Vec<&CellId> = set.iter().copied().collect();
        while let Some(c) = stack.pop() {
            for k in children.get(c).into_iter().flatten() {
                if set.insert(k) {
                    stack.push(k);
                }
            }
        }
    }
    // Kahn's algorithm restricted to `set`, smallest document position first.
    let mut indeg: HashMap<&CellId, usize> = set
        .iter()
        .map(|c| {
            (
                *c,
                parents
                    .get(c)
                    .map_or(0, |p| p.iter().filter(|x| set.contains(*x)).count()),
            )
        })
        .collect();
    let mut ready: BTreeSet<(usize, &CellId)> = indeg
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(c, _)| (pos[c], *c))
        .collect();
    let mut out = Vec::new();
    while let Some((_, c)) = ready.pop_first() {
        out.push(c.clone());
        for k in children.get(c).into_iter().flatten() {
            if let Some(d) = indeg.get_mut(k) {
                *d -= 1;
                if *d == 0 {
                    ready.insert((pos[k], k));
                }
            }
        }
    }
    out
}

/// Names assigned at the start of a line (`x = …`, `f(x) = …`, `a, b = …`), for cells
/// that don't parse yet.
fn assigned_names(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in src.lines() {
        let t = line.trim_start();
        if t.starts_with('#') || t.starts_with("//") {
            continue;
        }
        // Python definitions: `def f(…):`, `class C:`.
        if let Some(rest) = t.strip_prefix("def ").or_else(|| t.strip_prefix("class ")) {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                out.push(name);
            }
            continue;
        }
        let Some(eq) = t.find('=') else { continue };
        if t[eq + 1..].starts_with('=')
            || (eq > 0 && matches!(t.as_bytes()[eq - 1], b'<' | b'>' | b'!' | b'~'))
        {
            continue;
        }
        let lhs = t[..eq].split('(').next().unwrap_or("");
        for part in lhs.split(',') {
            let p = part.trim().trim_matches(|c| c == '(' || c == ')');
            if !p.is_empty()
                && p.chars()
                    .next()
                    .is_some_and(|c| c.is_alphabetic() || c == '_')
                && p.chars().all(|c| c.is_alphanumeric() || c == '_')
            {
                out.push(p.to_owned());
            }
        }
    }
    out
}
