//! The engine: documents, the cell graph, params, objects, runs, checks and queries
//! for one workspace (technical design §6.2–6.3).
//!
//! The engine is synchronous; transports (`server`) wrap it in a mutex and fan its
//! events out to clients. Native cells (`th`) are evaluated by [`crate::native`];
//! Python cells wait for the host (P2) and are reported as skipped.

use crate::docs::{self, Indexed};
use crate::error::{Error, Result};
use crate::native::{self, Env, NativeObject, Value};
use crate::records::Records;
use crate::workspace::{EngineLock, Workspace};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::Arc;
use std::time::Instant;
use theorize_schema::document::{
    Block, CellBlock, CellLang, Diagnostic, Document, RunPolicy, Severity, TextEdit,
};
use theorize_schema::protocol::{ClientMsg, DocRef, DocSummary, EngineMsg};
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
pub use agents::Need;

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
    dirty: bool,
}

#[derive(Debug, Clone, Default)]
struct CellAnalysis {
    defines: Vec<String>,
    reads: BTreeSet<String>,
    diags: Vec<Diagnostic>,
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
            ClientMsg::DocOpen { doc } => {
                let id = self.open_document(&doc)?;
                let st = &self.docs[&id];
                EngineMsg::DocOpened {
                    doc: st.ix.doc.clone(),
                    diagnostics: self.diagnostics(&id),
                }
                .into()
            }
            ClientMsg::DocEdit {
                doc,
                edits,
                base_hash,
            } => {
                self.edit_document(&doc, &edits, &base_hash)?;
                EngineMsg::Ok {}.into()
            }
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
        out
    }

    /// Apply text edits made against `base_hash`; in reactive mode, re-run changed cells.
    pub fn edit_document(&mut self, id: &DocId, edits: &[TextEdit], base_hash: &str) -> Result<()> {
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
        let mut ix = docs::index(&st.ix.doc.path, &text);
        let text = if ix.id_edits.is_empty() {
            text
        } else {
            let t = docs::apply_edits(&text, &ix.id_edits).map_err(Error::BadEdit)?;
            ix = docs::index(&st.ix.doc.path, &t);
            t
        };
        st.text = text;
        st.ix = ix;
        st.dirty = true;
        analyse(st);
        let hash = st.ix.doc.hash.clone();
        self.emit(EngineMsg::DocChanged {
            doc: id.clone(),
            hash,
            edits: Some(edits.to_vec()),
        });
        self.emit(EngineMsg::Diagnostics {
            doc: id.clone(),
            diagnostics: self.diagnostics(id),
        });
        if self.ws.config.execution.mode == theorize_schema::workspace::ExecutionMode::Reactive {
            let st = &self.docs[id];
            let changed: Vec<CellId> = st
                .cells()
                .filter(|c| {
                    c.options.run == RunPolicy::Auto
                        && st.last_run_hash.get(&c.id)
                            != Some(&docs::sha256_hex(c.source.as_bytes()))
                })
                .map(|c| c.id.clone())
                .collect();
            if !changed.is_empty() {
                self.run_cells(id, &changed, true)?;
            }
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
        let st = self
            .docs
            .get(id)
            .ok_or_else(|| Error::NoDocument(id.to_string()))?;
        for c in cells {
            if st.cell(c).is_none() {
                return Err(Error::NoCell(c.to_string()));
            }
        }
        let order = plan(st, cells, with_descendants);
        let mut run = Run {
            id: RunId::new(),
            doc: id.clone(),
            started: now(),
            ended: None,
            status: RunStatus::Running,
            doc_hash: st.ix.doc.hash.clone(),
            provenance: self.provenance(),
            pinned: false,
        };
        self.records.put_run(&run)?;
        self.emit(EngineMsg::RunStarted { run: run.clone() });

        // Names a failed or skipped cell should have defined but didn't, this run.
        let mut missing: BTreeSet<String> = BTreeSet::new();
        let mut any_error = false;
        for (seq, cell_id) in order.iter().enumerate() {
            let st = &self.docs[id];
            let cell = st.cell(cell_id).expect("planned cells exist").clone();
            let upstream_failed = st
                .analysis
                .get(cell_id)
                .is_some_and(|a| a.reads.iter().any(|n| missing.contains(n)));
            self.emit(EngineMsg::CellStatus {
                doc: id.clone(),
                cell: cell_id.clone(),
                status: ExecStatus::Running,
            });
            let t0 = Instant::now();
            let (status, outputs, defines) = if upstream_failed {
                (
                    ExecStatus::Skipped,
                    vec![text_out("skipped: a cell it depends on failed")],
                    vec![],
                )
            } else {
                match cell.lang {
                    CellLang::Th => self.exec_native(id, &cell, &run.id)?,
                    CellLang::Python => (
                        ExecStatus::Skipped,
                        vec![text_out(
                            "Python cells need the Python host (coming in P2); skipped",
                        )],
                        vec![],
                    ),
                    CellLang::Other(_) => (ExecStatus::Skipped, vec![], vec![]),
                }
            };
            if status == ExecStatus::Error {
                any_error = true;
            }
            if status == ExecStatus::Error || (status == ExecStatus::Skipped && upstream_failed) {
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
        self.records.put_run(&run)?;
        self.emit(EngineMsg::RunEnded { run: run.clone() });
        Ok(run)
    }

    /// Evaluate one native cell: register its objects, params and checks.
    fn exec_native(
        &mut self,
        doc: &DocId,
        cell: &CellBlock,
        run: &RunId,
    ) -> Result<(ExecStatus, Vec<CellOutput>, Vec<ObjectId>)> {
        let prov = self.provenance();
        let st = self.docs.get_mut(doc).expect("doc open");
        let env = DocEnv { st };
        let eval = native::run_cell(&cell.source, &env);

        let mut outputs = eval.outputs;
        let mut defined = Vec::new();

        // Params first: objects may depend on them.
        let doc_params = st.ix.doc.params.clone();
        for decl in eval.params {
            let pid = st
                .pids
                .entry((cell.id.clone(), decl.name.clone()))
                .or_default()
                .clone();
            let value = match st.params.get(&decl.name) {
                // Keep the value the user moved it to, if it is still in range.
                Some(p)
                    if p.param.owner.cell == cell.id
                        && native::param_in_domain(&p.param.value, &decl.domain) =>
                {
                    p.param.value.clone()
                }
                _ => doc_params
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
                    cell: cell.id.clone(),
                },
            };
            st.params.insert(
                decl.name,
                ParamEntry {
                    param: param.clone(),
                },
            );
            let _ = self.events.send(EngineMsg::ParamUpsert { param }.into());
        }

        // Remove objects this cell defined before but no longer does.
        let names: BTreeSet<&str> = eval.objects.iter().map(|o| o.name.as_str()).collect();
        let stale: Vec<String> = st
            .objects
            .iter()
            .filter(|(n, e)| e.record.provenance.cell == cell.id && !names.contains(n.as_str()))
            .map(|(n, _)| n.clone())
            .collect();
        for n in stale {
            if let Some(e) = st.objects.remove(&n) {
                let _ = self
                    .events
                    .send(EngineMsg::ObjectRemove { oid: e.record.id }.into());
            }
        }

        for obj in eval.objects {
            let NativeObject {
                name,
                line,
                value,
                info,
            } = obj;
            let oid = st
                .oids
                .entry((cell.id.clone(), name.clone()))
                .or_default()
                .clone();
            let version = st.objects.get(&name).map_or(1, |e| e.record.version + 1);
            let mut deps: Vec<Dep> = Vec::new();
            for r in &info.reads {
                if let Some(p) = st.params.get(r) {
                    deps.push(Dep::Param(p.param.id.clone()));
                } else if let Some(o) = st.objects.get(r) {
                    deps.push(Dep::Object(o.record.id.clone()));
                }
            }
            deps.sort();
            deps.dedup();
            let record = ObjectRecord {
                id: oid.clone(),
                names: vec![name.clone()],
                home: ObjectHome::Engine(EngineHome::Engine),
                ty: info.ty,
                version,
                summary: info.summary,
                latex: info.latex,
                backend: "native".into(),
                provenance: ObjectProvenance {
                    doc: doc.clone(),
                    cell: cell.id.clone(),
                    line,
                    run: Some(run.clone()),
                },
                deps,
                status: ObjectStatus::Ok,
                error: None,
                facts: info.facts,
                views: info.views,
                queries: info.queries,
            };
            let _ = self.events.send(
                EngineMsg::ObjectUpsert {
                    object: record.clone(),
                }
                .into(),
            );
            st.objects.insert(name, ObjectEntry { record, value });
            defined.push(oid);
        }

        // Reuse IDs: the same claim text in the same cell keeps its ID (and history),
        // otherwise the same position does; claims that disappeared are dropped.
        let previous: Vec<(CheckId, String)> = st
            .checks
            .values()
            .filter(|c| c.cell == cell.id)
            .map(|c| (c.id.clone(), c.expr.clone()))
            .collect();
        let mut used: BTreeSet<CheckId> = BTreeSet::new();
        let mut ids = Vec::with_capacity(eval.checks.len());
        for (ordinal, chk) in eval.checks.iter().enumerate() {
            let by_text = previous
                .iter()
                .find(|(id, e)| *e == chk.expr && !used.contains(id))
                .map(|(id, _)| id.clone());
            let by_pos = st
                .check_ids
                .get(&(cell.id.clone(), ordinal))
                .filter(|id| {
                    !used.contains(*id)
                        && !previous
                            .iter()
                            .any(|(p, e)| p == *id && eval.checks.iter().any(|c| c.expr == *e))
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
        st.check_ids.retain(|(c, _), _| c != &cell.id);
        for (ordinal, (chk, cid)) in eval.checks.into_iter().zip(ids).enumerate() {
            st.check_ids.insert((cell.id.clone(), ordinal), cid.clone());
            let check = Check {
                id: cid.clone(),
                doc: doc.clone(),
                cell: cell.id.clone(),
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
            };
            self.records.put_check(&check)?;
            st.checks.insert(cid.clone(), check.clone());
            outputs.push(CellOutput::Check { check: cid });
            let _ = self.events.send(EngineMsg::CheckUpdate { check }.into());
        }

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

    /// Move a param: re-run the cells that read it (and their dependents).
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
        let readers: Vec<CellId> = st
            .cells()
            .filter(|c| {
                // Readers, and the declaring cell itself (its functions capture the value).
                c.id == param.owner.cell
                    || st
                        .analysis
                        .get(&c.id)
                        .is_some_and(|a| a.reads.contains(&name))
            })
            .map(|c| c.id.clone())
            .collect();
        self.emit(EngineMsg::ParamUpsert { param });
        if !readers.is_empty() {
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
        })
    }

    /// Answer a query: from the cache, or natively.
    pub fn query(&mut self, q: &Query) -> Result<Outgoing> {
        let t0 = Instant::now();
        let (st, entry) = self
            .docs
            .values()
            .find_map(|st| {
                st.objects
                    .values()
                    .find(|e| e.record.id == q.oid)
                    .map(|e| (st, e))
            })
            .ok_or_else(|| Error::NoObject(q.oid.to_string()))?;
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
        let env = DocEnvRef { st };
        let ans = native::query(
            &entry.value,
            &q.kind,
            &q.args,
            q.region.as_ref(),
            q.resolution.as_deref(),
            &env,
        )
        .map_err(Error::Query)?;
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

fn text_out(s: &str) -> CellOutput {
    CellOutput::Text {
        stream: theorize_schema::records::Stream::Stderr,
        text: s.into(),
    }
}

/// Name lookup for native evaluation: params by value, objects by native value.
struct DocEnv<'a> {
    st: &'a DocState,
}

impl Env for DocEnv<'_> {
    fn param(&self, name: &str) -> Option<ParamValue> {
        self.st.params.get(name).map(|p| p.param.value.clone())
    }
    fn object(&self, name: &str) -> Option<Value> {
        self.st.objects.get(name).map(|e| e.value.clone())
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
        self.st.objects.get(name).map(|e| e.value.clone())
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
                }
            }
            _ => CellAnalysis::default(),
        };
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
        for c in cells
            .iter()
            .filter(|c| !placed.contains(&c.id) && c.lang == CellLang::Th)
        {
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
