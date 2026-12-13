//! Client protocol: app / CLI ↔ engine (data model §8.1).
//!
//! Every message is an [`Envelope`]: `{ "type": …, "id": …, "re"?: …, …body }`.
//! Replies carry `re` = the request's `id`. Binary arrays referenced by
//! [`ArrayRef`](crate::session::ArrayRef) travel as extra frames
//! (`[u32 header_len][JSON header][u32 n][u64 len, bytes]*`).

use crate::agents::{Activity, AgentSession, Proposal};
use crate::document::{Diagnostic, Document, TextEdit};
use crate::records::{CellExecution, CellOutput, Check, ExecStatus, Run};
use crate::session::{ObjectRecord, Param, ParamValue, Query, QueryResult, Relation};
use crate::{AgentSessionId, CellId, DocId, ObjectId, ParamId, ProposalId, QueryId, WorkspaceId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Envelope<M> {
    /// Client-chosen for requests, engine-chosen for events.
    pub id: String,
    /// The request this replies to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub re: Option<String>,
    #[serde(flatten)]
    pub msg: M,
}

/// Messages a client sends to the engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "type")]
pub enum ClientMsg {
    #[serde(rename = "hello")]
    Hello {
        protocol: u32,
        client: String,
        /// Contents of `.theorize/engine.token`; required on attached connections.
        #[serde(default)]
        token: Option<String>,
    },
    #[serde(rename = "doc.list")]
    DocList {},
    #[serde(rename = "doc.open")]
    DocOpen { doc: DocRef },
    #[serde(rename = "doc.edit")]
    DocEdit {
        doc: DocId,
        edits: Vec<TextEdit>,
        #[serde(rename = "baseHash")]
        base_hash: String,
        /// Which changed cells re-run at once (reactive mode): all (the default), only
        /// native cells (the app: Python runs on ⇧↵), or none.
        #[serde(default)]
        autorun: Autorun,
    },
    /// Create a scratchpad (workspace-relative path) and open it.
    #[serde(rename = "doc.create")]
    DocCreate {
        path: String,
        #[serde(default)]
        text: Option<String>,
    },
    /// Recent runs of a document, newest first.
    #[serde(rename = "runs.list")]
    RunsList {
        doc: DocId,
        #[serde(default = "default_limit")]
        limit: u32,
    },
    /// One run with its cell executions.
    #[serde(rename = "run.get")]
    RunGet { run: crate::RunId },
    /// What a run left behind: its text, params, objects and claims (`run.manifest`).
    #[serde(rename = "run.manifest")]
    RunManifest { run: crate::RunId },
    /// What changed from run `a` to run `b` (`runs.compare`).
    #[serde(rename = "runs.compare")]
    RunsCompare { a: crate::RunId, b: crate::RunId },
    /// Name or star a run (`run.update`).
    #[serde(rename = "run.label")]
    RunLabel {
        run: crate::RunId,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        pinned: bool,
    },
    /// Put a run's document text back, as one undoable edit.
    #[serde(rename = "run.restore")]
    RunRestore { doc: DocId, run: crate::RunId },
    /// Freeze a view as a figure below it (or at byte `at`); `png` is base64, or empty to
    /// draw it with the native renderer (`figure.frozen`).
    #[serde(rename = "figure.freeze")]
    FigureFreeze {
        doc: DocId,
        #[serde(default)]
        view: Option<String>,
        object: String,
        kind: String,
        #[serde(default)]
        state: serde_json::Value,
        #[serde(default)]
        png: Option<String>,
        #[serde(default)]
        caption: String,
        #[serde(default)]
        at: Option<usize>,
    },
    /// The workspace's courses (`courses/*/course.toml`) and progress (`lessons`).
    #[serde(rename = "lessons.list")]
    LessonsList {},
    /// The workspace's course sources (`course_sources`).
    #[serde(rename = "course_sources.list")]
    CourseSourcesList {},
    /// Fetch a course source (`github:owner/repo[/dir][@ref]`, a github.com URL, or a
    /// folder) and say what it holds, installing nothing (`course_sources.preview`).
    #[serde(rename = "course_sources.preview")]
    CourseSourcePreview { source: String },
    /// Add a course source and install its courses (`course_sources.installed`).
    #[serde(rename = "course_sources.add")]
    CourseSourceAdd { source: String },
    /// Fetch course sources again (all, or one by key) and install new lessons.
    #[serde(rename = "course_sources.update")]
    CourseSourcesUpdate {
        #[serde(default)]
        key: Option<String>,
    },
    /// Stop using a course source; its courses stay unless `delete_courses`.
    #[serde(rename = "course_sources.remove")]
    CourseSourceRemove {
        key: String,
        #[serde(default)]
        delete_courses: bool,
    },
    /// The original text of a lesson from a course source (`lesson.original`).
    #[serde(rename = "lesson.original")]
    LessonOriginal { path: String },
    /// Installed libraries and your own (`libraries`).
    #[serde(rename = "libraries.list")]
    LibrariesList {},
    /// Add a library (`github:owner/repo[/dir][@ref]`, a github.com URL, or a folder),
    /// imported as `name/…` (default: the repository's or folder's name) (`libraries`).
    #[serde(rename = "libraries.add")]
    LibraryAdd {
        source: String,
        #[serde(default)]
        name: Option<String>,
    },
    /// Fetch libraries again (all, or one by name) (`libraries`). `locked`: download the
    /// commits `libraries.lock` records, only for libraries missing on this computer.
    #[serde(rename = "libraries.update")]
    LibrariesUpdate {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        locked: bool,
    },
    /// Stop using a library (`libraries`).
    #[serde(rename = "libraries.remove")]
    LibraryRemove { name: String },
    /// Let a library run its Python definitions on this computer, or stop it
    /// (`libraries`).
    #[serde(rename = "libraries.allow_python")]
    LibraryAllowPython { name: String, allow: bool },
    /// Copy a scratchpad into your library, as `my/<file name>` (`libraries`).
    #[serde(rename = "libraries.add_personal")]
    LibraryAddPersonal {
        doc: DocId,
        #[serde(default)]
        overwrite: bool,
    },
    /// The workspace's papers with their statement maps and statuses (`papers`).
    #[serde(rename = "papers.list")]
    PapersList {},
    /// Add a paper (`papers`): a local PDF's path, an arXiv identifier (`2101.00001`,
    /// `arXiv:2101.00001v2`, an arxiv.org link) or a link to a PDF. Downloads happen only
    /// here, when asked.
    #[serde(rename = "papers.add")]
    PaperAdd { source: String },
    /// Remove a paper and its folder (`papers`).
    #[serde(rename = "papers.remove")]
    PaperRemove { slug: String },
    /// A paper's PDF, as one binary frame (`paper.pdf`).
    #[serde(rename = "papers.pdf")]
    PaperPdf { slug: String },
    /// Add or change a statement (`papers`); `replaces` names the statement it edits
    /// when its id changes.
    #[serde(rename = "papers.statement")]
    PaperStatement {
        slug: String,
        statement: crate::papers::Statement,
        #[serde(default)]
        replaces: Option<String>,
    },
    /// Remove a statement from a paper's map (`papers`).
    #[serde(rename = "papers.statement_remove")]
    PaperStatementRemove { slug: String, statement: String },
    /// Mark a statement read, or not (`papers`).
    #[serde(rename = "papers.read")]
    PaperRead {
        slug: String,
        statement: String,
        read: bool,
    },
    /// The add-ons and their state (`addons`).
    #[serde(rename = "addons.list")]
    AddonsList {},
    /// Add an add-on's first part (`addons`). For Lean that is L0, which downloads
    /// nothing.
    #[serde(rename = "addons.add")]
    AddonAdd { addon: String },
    /// Remove an add-on: delete its folder in the app data, and nothing else (`addons`).
    #[serde(rename = "addons.remove")]
    AddonRemove { addon: String },
    /// Link a paper to its Lean companion, a GitHub repository or a folder, and fetch it
    /// (`lean.companion`). Needs the Lean add-on.
    #[serde(rename = "lean.companion_add")]
    LeanCompanionAdd { paper: String, source: String },
    /// Fetch a companion again (`lean.companion`): `locked`, at the commit in `lean.lock`
    /// (after a clone); otherwise the newest commit of its ref.
    #[serde(rename = "lean.companion_update")]
    LeanCompanionUpdate {
        paper: String,
        #[serde(default)]
        locked: bool,
    },
    /// Unlink a paper's companion (`papers`). Statements keep their links.
    #[serde(rename = "lean.companion_remove")]
    LeanCompanionRemove { paper: String },
    /// The declarations in a paper's companion (`lean.declarations`).
    #[serde(rename = "lean.declarations")]
    LeanDeclarations { paper: String },
    /// Link a statement to a declaration of its paper's companion, or unlink it with
    /// `name: null` (`papers`).
    #[serde(rename = "lean.link")]
    LeanLink {
        paper: String,
        statement: String,
        #[serde(default)]
        name: Option<String>,
    },
    /// A declaration's source, read-only (`lean.source`).
    #[serde(rename = "lean.source")]
    LeanSourceGet { paper: String, name: String },
    /// An ink block's strokes (`ink`).
    #[serde(rename = "ink.get")]
    InkGet { ink_id: crate::InkId },
    /// A document's handwriting not yet reviewed as text (`ink.pending`).
    #[serde(rename = "ink.pending")]
    InkPending { doc: DocId },
    /// Mark an ink block's handwriting reviewed as it is (`ok`): a transcription was
    /// accepted elsewhere, or none is needed (a sketch).
    #[serde(rename = "ink.reviewed")]
    InkReviewed { ink_id: crate::InkId },
    /// An ink block's handwriting as a PNG cropped to the strokes (`ink.image`).
    #[serde(rename = "ink.image")]
    InkImage { ink_id: crate::InkId },
    /// Replace an ink block's strokes, saved to `ink/<id>.json` (`ok`).
    #[serde(rename = "ink.save")]
    InkSave {
        ink_id: crate::InkId,
        ink: crate::document::Ink,
    },
    /// Run a quiz and record the attempt (`quiz.result`).
    #[serde(rename = "quiz.submit")]
    QuizSubmit { doc: DocId },
    /// A quiz's recorded attempts, oldest first (`quiz.attempts`).
    #[serde(rename = "quiz.attempts")]
    QuizAttempts { doc: DocId },
    /// A built-in agent skill's instructions (`skill`), e.g. `quiz` for a lesson.
    #[serde(rename = "skill.get")]
    SkillGet {
        name: String,
        #[serde(default)]
        lesson: Option<String>,
    },
    /// Export the document as one HTML file (default `export/<name>.html`); `views` are
    /// base64 PNGs of the live views by view ID (`doc.exported`).
    #[serde(rename = "doc.export")]
    DocExport {
        doc: DocId,
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        code: bool,
        #[serde(default)]
        views: std::collections::BTreeMap<String, String>,
    },
    /// A stored snapshot's record: doc, object, name, viewKind, state, image, params, run
    /// (`snapshot`).
    #[serde(rename = "snapshot.get")]
    SnapshotGet { snapshot: crate::SnapshotId },
    /// A stored blob (a snapshot's or figure's image), base64 (`blob`).
    #[serde(rename = "blob.get")]
    BlobGet { blob: String },
    /// Every recorded result of one claim, oldest first.
    #[serde(rename = "check.history")]
    CheckHistory { check: crate::CheckId },
    /// The document's Python host, if running.
    #[serde(rename = "host.info")]
    HostInfo { doc: DocId },
    /// Agents the app can start in its panel (ACP).
    #[serde(rename = "agent.list")]
    AgentList {},
    /// Start an agent in the panel: a new ACP session with Theorize's tools.
    #[serde(rename = "agent.start")]
    AgentStart { agent: String },
    /// Send a prompt (ACP content blocks: text, resource links, embedded resources).
    #[serde(rename = "agent.prompt")]
    AgentPrompt {
        session: AgentSessionId,
        prompt: Vec<serde_json::Value>,
    },
    /// Stop the agent's current turn.
    #[serde(rename = "agent.cancel")]
    AgentCancel { session: AgentSessionId },
    /// End the session (the agent process exits).
    #[serde(rename = "agent.stop")]
    AgentStop { session: AgentSessionId },
    /// The session's transcript so far (for a reloaded UI).
    #[serde(rename = "agent.transcript")]
    AgentTranscript { session: AgentSessionId },
    /// Answer a permission request with one of its option ids.
    #[serde(rename = "agent.permission.reply")]
    AgentPermissionReply { request: String, option: String },
    #[serde(rename = "doc.save")]
    DocSave { doc: DocId },
    #[serde(rename = "doc.run")]
    DocRun { doc: DocId },
    #[serde(rename = "cell.run")]
    CellRun { doc: DocId, cell: CellId },
    #[serde(rename = "param.set")]
    ParamSet { pid: ParamId, value: ParamValue },
    #[serde(rename = "query")]
    Query { query: Query },
    #[serde(rename = "query.cancel")]
    QueryCancel { query: QueryId },
    #[serde(rename = "objects.subscribe")]
    ObjectsSubscribe { doc: DocId },
    #[serde(rename = "proposal.list")]
    ProposalList {
        #[serde(default)]
        doc: Option<DocId>,
        #[serde(default)]
        all: bool,
    },
    /// Accept or reject a proposal; `hunks` limits the decision to those hunk indices.
    #[serde(rename = "proposal.decide")]
    ProposalDecide {
        proposal: ProposalId,
        decision: Decision,
        #[serde(default)]
        hunks: Option<Vec<usize>>,
    },
    /// Interrupt the running cell of a document's host (KeyboardInterrupt in Python).
    #[serde(rename = "host.interrupt")]
    HostInterrupt { doc: DocId },
    /// Stop a document's host; the next Python run starts a fresh one.
    #[serde(rename = "host.restart")]
    HostRestart { doc: DocId },
    #[serde(rename = "activity.list")]
    ActivityList {
        #[serde(default)]
        session: Option<AgentSessionId>,
        #[serde(default = "default_limit")]
        limit: u32,
    },
}

fn default_limit() -> u32 {
    100
}

/// Which cells an edit re-runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum Autorun {
    #[default]
    All,
    Native,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Accept,
    Reject,
}

/// A document by ID or by workspace-relative path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(untagged)]
pub enum DocRef {
    Id(DocId),
    Path { path: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct DocSummary {
    pub id: DocId,
    pub path: String,
    pub title: String,
}

/// Messages the engine sends to a client: replies and events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "type")]
pub enum EngineMsg {
    #[serde(rename = "welcome")]
    Welcome {
        protocol: u32,
        workspace: WorkspaceId,
        name: String,
        engine: String,
    },
    #[serde(rename = "ok")]
    Ok {},
    #[serde(rename = "error")]
    Error { message: String, code: String },
    #[serde(rename = "doc.list")]
    DocList { docs: Vec<DocSummary> },
    #[serde(rename = "doc.opened")]
    DocOpened {
        doc: Document,
        diagnostics: Vec<Diagnostic>,
        /// The document's text, which the block index points into.
        #[serde(default)]
        text: String,
    },
    #[serde(rename = "doc.changed")]
    DocChanged {
        doc: DocId,
        hash: String,
        edits: Option<Vec<TextEdit>>,
    },
    #[serde(rename = "cell.status")]
    CellStatus {
        doc: DocId,
        cell: CellId,
        status: ExecStatus,
    },
    #[serde(rename = "cell.output")]
    CellOutputMsg {
        doc: DocId,
        cell: CellId,
        output: CellOutput,
    },
    #[serde(rename = "cell.done")]
    CellDone {
        doc: DocId,
        execution: CellExecution,
    },
    #[serde(rename = "objects.snapshot")]
    ObjectsSnapshot {
        doc: DocId,
        objects: Vec<ObjectRecord>,
        relations: Vec<Relation>,
        params: Vec<Param>,
        /// The document's claims, in document order.
        #[serde(default)]
        checks: Vec<Check>,
    },
    #[serde(rename = "object.upsert")]
    ObjectUpsert { object: ObjectRecord },
    #[serde(rename = "object.remove")]
    ObjectRemove { oid: ObjectId },
    #[serde(rename = "param.upsert")]
    ParamUpsert { param: Param },
    #[serde(rename = "result")]
    Result(QueryResult),
    #[serde(rename = "check.update")]
    CheckUpdate { check: Check },
    #[serde(rename = "run.started")]
    RunStarted { run: Run },
    #[serde(rename = "run.ended")]
    RunEnded { run: Run },
    #[serde(rename = "diagnostics")]
    Diagnostics {
        doc: DocId,
        diagnostics: Vec<Diagnostic>,
    },
    #[serde(rename = "agent.session")]
    AgentSessionMsg { session: AgentSession },
    #[serde(rename = "proposal.list")]
    ProposalListMsg { proposals: Vec<Proposal> },
    #[serde(rename = "proposal.new")]
    ProposalNew { proposal: Proposal },
    #[serde(rename = "proposal.update")]
    ProposalUpdate { proposal: Proposal },
    #[serde(rename = "activity")]
    ActivityMsg { activity: Activity },
    #[serde(rename = "activity.list")]
    ActivityListMsg { activity: Vec<Activity> },
    #[serde(rename = "host.state")]
    HostStateMsg { host: crate::session::HostInfo },
    #[serde(rename = "runs.list")]
    RunsListMsg { doc: DocId, runs: Vec<Run> },
    #[serde(rename = "run.detail")]
    RunDetail {
        run: Run,
        executions: Vec<CellExecution>,
    },
    #[serde(rename = "check.history")]
    CheckHistoryMsg { history: Vec<Check> },
    #[serde(rename = "run.manifest")]
    RunManifestMsg {
        run: Run,
        manifest: Option<serde_json::Value>,
        executions: Vec<CellExecution>,
        snapshots: Vec<serde_json::Value>,
    },
    #[serde(rename = "runs.compare")]
    RunsCompareMsg { diff: serde_json::Value },
    /// A run's label or star changed.
    #[serde(rename = "run.update")]
    RunUpdate { run: Run },
    #[serde(rename = "figure.frozen")]
    FigureFrozen {
        figure: crate::FigureId,
        snapshot: crate::SnapshotId,
    },
    #[serde(rename = "snapshot")]
    SnapshotMsg { snapshot: serde_json::Value },
    #[serde(rename = "blob")]
    BlobMsg {
        blob: String,
        mime: String,
        data: String,
    },
    #[serde(rename = "doc.exported")]
    DocExported { path: String, bytes: u64 },
    #[serde(rename = "lessons")]
    Lessons { courses: Vec<Course> },
    #[serde(rename = "course_sources")]
    CourseSources { sources: Vec<SourceInfo> },
    #[serde(rename = "course_sources.preview")]
    CourseSourcePreviewed { preview: SourcePreview },
    #[serde(rename = "course_sources.installed")]
    CourseSourcesInstalled { reports: Vec<InstallReport> },
    #[serde(rename = "lesson.original")]
    LessonOriginalText { text: Option<String> },
    #[serde(rename = "libraries")]
    Libraries { libraries: Libraries },
    /// `added`: the slug of a paper just added.
    #[serde(rename = "papers")]
    Papers {
        papers: Vec<crate::papers::PaperInfo>,
        #[serde(default)]
        added: Option<String>,
    },
    /// The PDF follows as one binary frame.
    #[serde(rename = "paper.pdf")]
    PaperPdf { slug: String },
    /// `freed`: the bytes a removal freed.
    #[serde(rename = "addons")]
    Addons {
        addons: Vec<crate::addons::AddonInfo>,
        #[serde(default)]
        freed: Option<u64>,
    },
    /// After adding or fetching a companion: the papers, and the statements its
    /// `paper:` tags linked.
    #[serde(rename = "lean.companion")]
    LeanCompanion {
        papers: Vec<crate::papers::PaperInfo>,
        linked: Vec<String>,
    },
    #[serde(rename = "lean.declarations")]
    LeanDeclarations {
        paper: String,
        declarations: Vec<crate::addons::LeanDecl>,
    },
    #[serde(rename = "lean.source")]
    LeanSource { source: crate::addons::LeanSource },
    #[serde(rename = "ink")]
    Ink {
        ink_id: crate::InkId,
        ink: crate::document::Ink,
    },
    #[serde(rename = "ink.pending")]
    InkPendingList {
        doc: DocId,
        pending: Vec<PendingInk>,
    },
    /// `png`: base64, or `None` if the block has no strokes.
    #[serde(rename = "ink.image")]
    InkPng {
        ink_id: crate::InkId,
        png: Option<String>,
    },
    #[serde(rename = "quiz.result")]
    QuizResult { attempt: QuizAttempt },
    #[serde(rename = "quiz.attempts")]
    QuizAttemptList { attempts: Vec<QuizAttempt> },
    #[serde(rename = "skill")]
    Skill { name: String, text: String },
    #[serde(rename = "agent.available")]
    AgentAvailable {
        agents: Vec<crate::agents::AgentInfo>,
    },
    /// One transcript entry: an ACP `SessionUpdate` (`sessionUpdate`: agent_message_chunk,
    /// tool_call, plan, …) or Theorize's own (`user_message`, `turn_start`, `turn_end`,
    /// `proposal`, `error`).
    #[serde(rename = "agent.update")]
    AgentUpdate {
        session: AgentSessionId,
        update: serde_json::Value,
    },
    #[serde(rename = "agent.permission")]
    AgentPermission {
        session: AgentSessionId,
        request: crate::agents::PermissionAsk,
    },
    /// A permission request was answered or withdrawn.
    #[serde(rename = "agent.permission.closed")]
    AgentPermissionClosed { request: String },
    #[serde(rename = "agent.ended")]
    AgentEnded {
        session: AgentSessionId,
        message: Option<String>,
    },
    #[serde(rename = "agent.transcript")]
    AgentTranscriptMsg {
        session: AgentSessionId,
        entries: Vec<serde_json::Value>,
    },
    #[serde(rename = "host.info")]
    HostInfoMsg {
        doc: DocId,
        host: Option<crate::session::HostInfo>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_shape() {
        let m = Envelope {
            id: "1".into(),
            re: None,
            msg: ClientMsg::DocList {},
        };
        let s = serde_json::to_string(&m).unwrap();
        assert_eq!(s, r#"{"id":"1","type":"doc.list"}"#);
        let back: Envelope<ClientMsg> = serde_json::from_str(&s).unwrap();
        assert_eq!(back, m);
        let open: Envelope<ClientMsg> = serde_json::from_str(
            r#"{"id":"2","type":"doc.open","doc":{"path":"scratch/hopf.md"}}"#,
        )
        .unwrap();
        assert!(matches!(
            open.msg,
            ClientMsg::DocOpen {
                doc: DocRef::Path { .. }
            }
        ));
    }

    /// Message bodies are flattened into the envelope, so no body may use its keys.
    #[test]
    fn no_message_field_collides_with_the_envelope() {
        for schema in [
            serde_json::to_value(schemars::schema_for!(ClientMsg)).unwrap(),
            serde_json::to_value(schemars::schema_for!(EngineMsg)).unwrap(),
        ] {
            for v in schema["oneOf"].as_array().into_iter().flatten() {
                let props = v["properties"].as_object().cloned().unwrap_or_default();
                for k in ["id", "re"] {
                    assert!(
                        !props.contains_key(k),
                        "{} has a field `{k}`",
                        v["properties"]["type"]
                    );
                }
            }
        }
    }
}

/// One course a course source offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct SourceCourse {
    /// Its folder name: it is installed as `courses/<name>/`.
    pub name: String,
    pub title: String,
    pub lessons: usize,
    /// Whether any lesson has Python cells (which run on this computer).
    pub python: bool,
    /// Python packs or PyPI requirements its lessons need (`packs` in `course.toml`),
    /// added to the workspace's `[python] packs` when it is installed.
    #[serde(default)]
    pub packs: Vec<String>,
    /// Add-ons it wants (`requires = ["lean"]` in `course.toml`).
    #[serde(default)]
    pub requires: Vec<String>,
}

/// What fetching a course source found, before anything is installed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct SourcePreview {
    pub key: String,
    pub source: String,
    /// The commit a GitHub source resolved to.
    pub commit: Option<String>,
    pub courses: Vec<SourceCourse>,
    /// Files left out (not course files, too big, or links).
    pub skipped: Vec<String>,
}

/// What installing or updating a course source changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct InstallReport {
    pub key: String,
    pub source: String,
    pub commit: Option<String>,
    pub courses: Vec<String>,
    /// Lessons added that weren't there before (workspace paths).
    pub added: Vec<String>,
    /// Lessons kept as they were because the learner has a copy.
    pub kept: usize,
    /// Python packs added to the workspace for these courses.
    #[serde(default)]
    pub packs_added: Vec<String>,
}

/// A course source in `theorize.toml`, with what `courses.lock` recorded for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct SourceInfo {
    pub key: String,
    pub source: String,
    pub commit: Option<String>,
    pub fetched: Option<String>,
    pub courses: Vec<String>,
}

/// Scratchpads to import from beyond the workspace's own: installed libraries and yours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Libraries {
    pub installed: Vec<LibraryInfo>,
    /// Your library's folder, imported from as `my/…`.
    pub personal_path: String,
    pub personal: Vec<LibraryPad>,
}

/// A library listed in `theorize.toml`, with what `libraries.lock` recorded for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct LibraryInfo {
    /// How imports name it: `from <name>/hopf import F`.
    pub name: String,
    pub source: String,
    pub commit: Option<String>,
    pub fetched: Option<String>,
    /// False after a clone, until it is downloaded.
    pub downloaded: bool,
    pub scratchpads: Vec<LibraryPad>,
    /// Whether its Python definitions may run here (they run when imported).
    #[serde(default)]
    pub python: bool,
    /// Add-ons it wants (`requires = ["lean"]` in a `course.toml` at its top).
    #[serde(default)]
    pub requires: Vec<String>,
}

/// A scratchpad of a library: its import path and the names it defines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct LibraryPad {
    /// As written after `from`: `dynamics/hopf`, `my/tools`.
    pub path: String,
    pub names: Vec<String>,
}

/// A course: a folder of lessons with a `course.toml` (lessons).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Course {
    /// The course folder, relative to the workspace (`courses/linear-algebra`).
    pub path: String,
    pub title: String,
    pub summary: String,
    pub lessons: Vec<Lesson>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Lesson {
    pub path: String,
    pub title: String,
    /// Missing when the file isn't there.
    pub doc: Option<DocId>,
    pub exercises: Vec<ExerciseProgress>,
    /// Quizzes on this lesson (`quizzes/…`, front matter `quiz:`), oldest first.
    #[serde(default)]
    pub quizzes: Vec<QuizSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct QuizSummary {
    pub path: String,
    pub doc: DocId,
    pub title: String,
    pub questions: u32,
    pub attempts: u32,
    /// Best score so far (questions right), once attempted.
    pub best: Option<u32>,
}

/// One submission of a quiz.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct QuizAttempt {
    pub doc: DocId,
    /// The quiz's path and the lesson it tests.
    pub quiz: String,
    pub lesson: String,
    pub at: String,
    pub score: u32,
    pub total: u32,
    pub questions: Vec<QuizQuestion>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct QuizQuestion {
    pub id: String,
    pub title: Option<String>,
    /// The prompt (Markdown).
    pub prompt: String,
    pub status: ExerciseStatus,
    /// What the learner wrote in the answer cell.
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ExerciseProgress {
    pub id: String,
    pub title: Option<String>,
    pub status: ExerciseStatus,
}

/// `todo`: not answered (or not run since); `done`: every claim passes; `wrong`: a claim
/// fails or errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum ExerciseStatus {
    Todo,
    Done,
    Wrong,
}

/// Handwriting not yet reviewed as text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PendingInk {
    pub ink_id: crate::InkId,
    pub strokes: u32,
    /// It was reviewed before and has changed since.
    pub changed: bool,
}
