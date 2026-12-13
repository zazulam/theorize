//! Records: runs, cell executions and checks in `.theorize/theorize.db`
//! (data model §6; SQLite in WAL mode, numbered migrations).

use crate::error::Result;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use theorize_schema::agents::{Activity, AgentSession, Proposal, ProposalStatus};
use theorize_schema::records::Actor;
use theorize_schema::records::{CellExecution, Check, Run};
use theorize_schema::{CheckId, DocId, ProposalId, RunId};

/// Migrations, applied in order; `PRAGMA user_version` holds how many have run.
const MIGRATIONS: &[&str] = &[
    // 1: runs, executions, checks. Bodies are JSON (the schema types); indexed columns
    // are copied out for queries.
    "CREATE TABLE runs (
        id TEXT PRIMARY KEY,
        doc TEXT NOT NULL,
        started TEXT NOT NULL,
        status TEXT NOT NULL,
        pinned INTEGER NOT NULL DEFAULT 0,
        body TEXT NOT NULL
    );
    CREATE INDEX runs_doc ON runs(doc, started);
    CREATE TABLE executions (
        run TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
        seq INTEGER NOT NULL,
        cell TEXT NOT NULL,
        status TEXT NOT NULL,
        body TEXT NOT NULL,
        PRIMARY KEY (run, seq)
    );
    CREATE INDEX executions_cell ON executions(cell);
    CREATE TABLE checks (
        id TEXT PRIMARY KEY,
        doc TEXT NOT NULL,
        cell TEXT NOT NULL,
        status TEXT NOT NULL,
        body TEXT NOT NULL
    );
    CREATE TABLE check_history (
        check_id TEXT NOT NULL,
        run TEXT,
        at TEXT NOT NULL,
        status TEXT NOT NULL,
        body TEXT NOT NULL
    );
    CREATE INDEX check_history_id ON check_history(check_id, at);",
    // 2: agents. Sessions, proposals, the activity log and snapshots.
    "CREATE TABLE agent_sessions (
        id TEXT PRIMARY KEY,
        started TEXT NOT NULL,
        body TEXT NOT NULL
    );
    CREATE TABLE proposals (
        id TEXT PRIMARY KEY,
        doc TEXT NOT NULL,
        session TEXT NOT NULL,
        status TEXT NOT NULL,
        created TEXT NOT NULL,
        body TEXT NOT NULL
    );
    CREATE INDEX proposals_doc ON proposals(doc, status);
    CREATE TABLE activity (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        at TEXT NOT NULL,
        session TEXT,
        action TEXT NOT NULL,
        body TEXT NOT NULL
    );
    CREATE INDEX activity_session ON activity(session, seq);
    CREATE TABLE snapshots (
        id TEXT PRIMARY KEY,
        taken TEXT NOT NULL,
        body TEXT NOT NULL
    );",
    // 3: run history (P7): the state each run left behind; snapshots by run.
    "CREATE TABLE run_manifests (
        run TEXT PRIMARY KEY,
        body TEXT NOT NULL
    );
    ALTER TABLE snapshots ADD COLUMN run TEXT;
    CREATE INDEX snapshots_run ON snapshots(run);",
    // 4: lessons: quiz attempts.
    "CREATE TABLE quiz_attempts (
        doc TEXT NOT NULL,
        lesson TEXT NOT NULL,
        at TEXT NOT NULL,
        body TEXT NOT NULL
    );
    CREATE INDEX quiz_attempts_doc ON quiz_attempts(doc);
    CREATE INDEX quiz_attempts_lesson ON quiz_attempts(lesson);",
];

pub struct Records {
    conn: Connection,
}

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("schema types serialise")
}

fn tag<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn from_json<T: serde::de::DeserializeOwned>(s: String) -> rusqlite::Result<T> {
    serde_json::from_str(&s).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}

impl Records {
    pub fn open(path: &Path) -> Result<Records> {
        let conn = Connection::open(path)?;
        Self::setup(conn)
    }

    pub fn in_memory() -> Result<Records> {
        Self::setup(Connection::open_in_memory()?)
    }

    fn setup(mut conn: Connection) -> Result<Records> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let done: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        for (i, m) in MIGRATIONS.iter().enumerate().skip(done as usize) {
            let tx = conn.transaction()?;
            tx.execute_batch(m)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
        }
        Ok(Records { conn })
    }

    pub fn put_run(&self, run: &Run) -> Result<()> {
        self.conn.execute(
            "INSERT INTO runs (id, doc, started, status, pinned, body) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET status = excluded.status, pinned = excluded.pinned, body = excluded.body",
            params![run.id.as_str(), run.doc.as_str(), run.started, tag(&run.status), run.pinned, json(run)],
        )?;
        Ok(())
    }

    pub fn put_execution(&self, e: &CellExecution) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO executions (run, seq, cell, status, body) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![e.run.as_str(), e.seq, e.cell.as_str(), tag(&e.status), json(e)],
        )?;
        Ok(())
    }

    /// Store the latest state of a check and append it to its history.
    pub fn put_check(&self, c: &Check) -> Result<()> {
        let body = json(c);
        let status = tag(&c.status);
        self.conn.execute(
            "INSERT OR REPLACE INTO checks (id, doc, cell, status, body) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![c.id.as_str(), c.doc.as_str(), c.cell.as_str(), status, body],
        )?;
        self.conn.execute(
            "INSERT INTO check_history (check_id, run, at, status, body) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![c.id.as_str(), c.run.as_ref().map(|r| r.as_str().to_owned()), c.provenance.at, status, body],
        )?;
        Ok(())
    }

    pub fn run(&self, id: &RunId) -> Result<Option<Run>> {
        Ok(self
            .conn
            .query_row("SELECT body FROM runs WHERE id = ?1", [id.as_str()], |r| {
                from_json(r.get(0)?)
            })
            .optional()?)
    }

    /// Runs of a document, newest first.
    pub fn runs(&self, doc: &DocId, limit: usize) -> Result<Vec<Run>> {
        let mut st = self.conn.prepare(
            "SELECT body FROM runs WHERE doc = ?1 ORDER BY started DESC, id DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![doc.as_str(), limit as i64], |r| {
            from_json(r.get(0)?)
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn executions(&self, run: &RunId) -> Result<Vec<CellExecution>> {
        let mut st = self
            .conn
            .prepare("SELECT body FROM executions WHERE run = ?1 ORDER BY seq")?;
        let rows = st.query_map([run.as_str()], |r| from_json(r.get(0)?))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn checks(&self, doc: &DocId) -> Result<Vec<Check>> {
        let mut st = self
            .conn
            .prepare("SELECT body FROM checks WHERE doc = ?1 ORDER BY id")?;
        let rows = st.query_map([doc.as_str()], |r| from_json(r.get(0)?))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn put_session(&self, s: &AgentSession) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO agent_sessions (id, started, body) VALUES (?1, ?2, ?3)",
            params![s.id.as_str(), s.started, json(s)],
        )?;
        Ok(())
    }

    pub fn put_proposal(&self, p: &Proposal) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO proposals (id, doc, session, status, created, body) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![p.id.as_str(), p.doc.as_str(), p.session.as_str(), tag(&p.status), p.created, json(p)],
        )?;
        Ok(())
    }

    pub fn proposal(&self, id: &ProposalId) -> Result<Option<Proposal>> {
        Ok(self
            .conn
            .query_row(
                "SELECT body FROM proposals WHERE id = ?1",
                [id.as_str()],
                |r| from_json(r.get(0)?),
            )
            .optional()?)
    }

    /// Proposals, newest first; only open ones unless `all`.
    pub fn proposals(&self, doc: Option<&DocId>, all: bool) -> Result<Vec<Proposal>> {
        let open = tag(&ProposalStatus::Open);
        let mut st = self.conn.prepare(
            "SELECT body FROM proposals WHERE (?1 IS NULL OR doc = ?1) AND (?2 OR status = ?3) ORDER BY created DESC, id DESC",
        )?;
        let rows = st.query_map(
            params![doc.map(|d| d.as_str().to_owned()), all, open],
            |r| from_json(r.get(0)?),
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn put_activity(&self, a: &Activity) -> Result<()> {
        let session = match &a.actor {
            Actor::Agent { session, .. } => Some(session.as_str().to_owned()),
            Actor::User => None,
        };
        self.conn.execute(
            "INSERT INTO activity (at, session, action, body) VALUES (?1, ?2, ?3, ?4)",
            params![a.at, session, tag(&a.action), json(a)],
        )?;
        Ok(())
    }

    /// Activity, newest first.
    pub fn activity(
        &self,
        session: Option<&theorize_schema::AgentSessionId>,
        limit: u32,
    ) -> Result<Vec<Activity>> {
        let mut st = self
            .conn
            .prepare("SELECT body FROM activity WHERE (?1 IS NULL OR session = ?1) ORDER BY seq DESC LIMIT ?2")?;
        let rows = st.query_map(
            params![session.map(|s| s.as_str().to_owned()), limit],
            |r| from_json(r.get(0)?),
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Store a snapshot; `body["run"]`, if set, ties it to the run it shows.
    pub fn put_snapshot(&self, id: &str, taken: &str, body: &serde_json::Value) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO snapshots (id, taken, body, run) VALUES (?1, ?2, ?3, ?4)",
            params![id, taken, body.to_string(), body["run"].as_str()],
        )?;
        Ok(())
    }

    pub fn snapshot(&self, id: &str) -> Result<Option<serde_json::Value>> {
        Ok(self
            .conn
            .query_row("SELECT body FROM snapshots WHERE id = ?1", [id], |r| {
                from_json(r.get(0)?)
            })
            .optional()?)
    }

    /// Snapshots taken of a run's objects, oldest first (each with its `id`).
    pub fn snapshots_of_run(&self, run: &RunId) -> Result<Vec<serde_json::Value>> {
        let mut st = self
            .conn
            .prepare("SELECT id, body FROM snapshots WHERE run = ?1 ORDER BY taken")?;
        let rows = st.query_map([run.as_str()], |r| {
            let id: String = r.get(0)?;
            let mut b: serde_json::Value = from_json(r.get(1)?)?;
            b["id"] = id.into();
            Ok(b)
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn put_manifest(&self, run: &RunId, body: &serde_json::Value) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO run_manifests (run, body) VALUES (?1, ?2)",
            params![run.as_str(), body.to_string()],
        )?;
        Ok(())
    }

    pub fn put_quiz_attempt(&self, a: &theorize_schema::protocol::QuizAttempt) -> Result<()> {
        self.conn.execute(
            "INSERT INTO quiz_attempts (doc, lesson, at, body) VALUES (?1, ?2, ?3, ?4)",
            params![a.doc.as_str(), a.lesson, a.at, json(a)],
        )?;
        Ok(())
    }

    /// Attempts at one quiz, oldest first.
    pub fn quiz_attempts(
        &self,
        doc: &DocId,
    ) -> Result<Vec<theorize_schema::protocol::QuizAttempt>> {
        let mut st = self
            .conn
            .prepare("SELECT body FROM quiz_attempts WHERE doc = ?1 ORDER BY rowid")?;
        let rows = st.query_map([doc.as_str()], |r| from_json(r.get(0)?))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Attempts at every quiz on a lesson, oldest first.
    pub fn lesson_quiz_attempts(
        &self,
        lesson: &str,
    ) -> Result<Vec<theorize_schema::protocol::QuizAttempt>> {
        let mut st = self
            .conn
            .prepare("SELECT body FROM quiz_attempts WHERE lesson = ?1 ORDER BY rowid")?;
        let rows = st.query_map([lesson], |r| from_json(r.get(0)?))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn manifest(&self, run: &RunId) -> Result<Option<serde_json::Value>> {
        Ok(self
            .conn
            .query_row(
                "SELECT body FROM run_manifests WHERE run = ?1",
                [run.as_str()],
                |r| from_json(r.get(0)?),
            )
            .optional()?)
    }

    pub fn check_history(&self, id: &CheckId) -> Result<Vec<Check>> {
        let mut st = self
            .conn
            .prepare("SELECT body FROM check_history WHERE check_id = ?1 ORDER BY rowid")?;
        let rows = st.query_map([id.as_str()], |r| from_json(r.get(0)?))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use theorize_schema::CellId;
    use theorize_schema::records::*;

    fn prov() -> Provenance {
        Provenance {
            actor: Actor::User,
            at: "2026-12-01T00:00:00Z".into(),
            via: Via::Cli,
        }
    }

    #[test]
    fn round_trip() {
        let r = Records::in_memory().unwrap();
        let doc = DocId::new();
        let mut run = Run {
            id: RunId::new(),
            doc: doc.clone(),
            started: "2026-12-01T00:00:00Z".into(),
            ended: None,
            status: RunStatus::Running,
            doc_hash: "h".into(),
            provenance: prov(),
            pinned: false,
            label: None,
            passed: None,
            failed: None,
        };
        r.put_run(&run).unwrap();
        run.status = RunStatus::Ok;
        r.put_run(&run).unwrap();
        assert_eq!(r.run(&run.id).unwrap().unwrap().status, RunStatus::Ok);
        let cell = CellId::new();
        r.put_execution(&CellExecution {
            run: run.id.clone(),
            cell: cell.clone(),
            seq: 1,
            status: ExecStatus::Ok,
            source_hash: "s".into(),
            duration_ms: 1.0,
            outputs: vec![],
            defines: vec![],
        })
        .unwrap();
        assert_eq!(r.executions(&run.id).unwrap().len(), 1);
        let mut chk = Check {
            id: CheckId::new(),
            doc: doc.clone(),
            cell,
            label: "det".into(),
            expr: "det(A) == -2".into(),
            status: CheckStatus::Pass,
            lhs: None,
            rhs: None,
            err: None,
            tol: None,
            run: Some(run.id.clone()),
            message: None,
            provenance: prov(),
            anchors: vec![],
            assume: false,
        };
        r.put_check(&chk).unwrap();
        chk.status = CheckStatus::Fail;
        r.put_check(&chk).unwrap();
        assert_eq!(r.checks(&doc).unwrap()[0].status, CheckStatus::Fail);
        assert_eq!(r.check_history(&chk.id).unwrap().len(), 2);
        assert_eq!(r.runs(&doc, 10).unwrap().len(), 1);
    }
}
