//! Agent sessions, permissions, proposals (preview, accept, per-hunk, stale) and activity.

use theorize_engine::workspace::Workspace;
use theorize_engine::{Engine, Error, Need};
use theorize_schema::DocId;
use theorize_schema::agents::{
    AgentClient, EditPermission, Permissions, ProposalStatus, RunPermission,
};
use theorize_schema::document::{TextEdit, TextRange};
use theorize_schema::protocol::{Decision, DocRef};
use theorize_schema::records::{Actor, CheckStatus};

const DOC: &str = "# T\n\n```th\nA = mat(1, 2; 3, 4)\n```\n\nNotes.\n";

fn setup() -> (tempfile::TempDir, Engine, DocId) {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("t")).unwrap();
    std::fs::write(tmp.path().join("t.md"), DOC).unwrap();
    let mut e = Engine::open(ws).unwrap();
    let id = e
        .open_document(&DocRef::Path {
            path: "t.md".into(),
        })
        .unwrap();
    e.run_document(&id).unwrap();
    (tmp, e, id)
}

fn insert_at_end(e: &Engine, doc: &DocId, text: &str) -> TextEdit {
    let n = e.document_text(doc).unwrap().len();
    TextEdit {
        range: TextRange { start: n, end: n },
        text: text.into(),
    }
}

#[test]
fn proposal_previews_then_applies_on_accept() {
    let (tmp, mut e, doc) = setup();
    let s = e
        .start_session("Claude Code", Some("2.0"), AgentClient::Mcp, None)
        .unwrap();
    assert_eq!(s.permissions, Permissions::default());

    let edit = insert_at_end(
        &e,
        &doc,
        "\n```th\ncheck det(A) == -2 \"det is -2\"\ncheck tr(A) == 6\n```\n",
    );
    let p = e
        .propose_edit(
            &s.id,
            &doc,
            vec![edit],
            None,
            "add claims about A",
            Some("checking the 2×2 example"),
        )
        .unwrap();
    assert_eq!(p.status, ProposalStatus::Open);
    // The preview evaluates the claims without applying anything.
    let statuses: Vec<_> = p
        .preview
        .checks
        .iter()
        .map(|c| (c.label.as_str(), c.status))
        .collect();
    assert_eq!(
        statuses,
        [
            ("det is -2", CheckStatus::Pass),
            ("tr(A) == 6", CheckStatus::Fail)
        ]
    );
    assert_eq!(
        e.document_text(&doc).unwrap(),
        std::fs::read_to_string(tmp.path().join("t.md")).unwrap()
    );
    assert!(e.checks(&doc).is_empty());

    let p = e
        .decide_proposal(&p.id, Decision::Accept, None, Actor::User)
        .unwrap();
    assert_eq!(p.status, ProposalStatus::Accepted);
    // Applied, saved and (reactive mode) run.
    let on_disk = std::fs::read_to_string(tmp.path().join("t.md")).unwrap();
    assert!(on_disk.contains("check det(A) == -2"));
    assert!(on_disk.contains("```th {#c_"), "new cell got an ID");
    let checks = e.checks(&doc);
    assert_eq!(checks.len(), 2);
    assert_eq!(checks[0].status, CheckStatus::Pass);
    assert!(
        e.decide_proposal(&p.id, Decision::Accept, None, Actor::User)
            .is_err(),
        "decided once"
    );

    let log = e.records().activity(Some(&s.id), 50).unwrap();
    let tools: Vec<_> = log.iter().rev().map(|a| a.tool.as_str()).collect();
    assert_eq!(tools, ["connect", "propose_edit"]);
    // The decision is the user's, logged for the proposal.
    let all = e.records().activity(None, 50).unwrap();
    assert_eq!(all[0].tool, "proposal.decide");
    assert_eq!(all[0].actor, Actor::User);
}

#[test]
fn per_hunk_accept_and_rebase() {
    let (tmp, mut e, doc) = setup();
    let s = e
        .start_session("agent", None, AgentClient::Mcp, None)
        .unwrap();
    let text = e.document_text(&doc).unwrap().to_owned();
    let a = text.find("mat(1, 2; 3, 4)").unwrap();
    let n = text.find("Notes.").unwrap();
    let p = e
        .propose_edit(
            &s.id,
            &doc,
            vec![
                TextEdit {
                    range: TextRange {
                        start: a,
                        end: a + 15,
                    },
                    text: "mat(2, 0; 0, 2)".into(),
                },
                TextEdit {
                    range: TextRange {
                        start: n,
                        end: n + 6,
                    },
                    text: "More notes.".into(),
                },
            ],
            None,
            "two changes",
            None,
        )
        .unwrap();
    // Someone edits the file elsewhere in the meantime.
    let path = tmp.path().join("t.md");
    let changed = std::fs::read_to_string(&path)
        .unwrap()
        .replace("# T", "# Title");
    std::fs::write(&path, changed).unwrap();

    let p = e
        .decide_proposal(&p.id, Decision::Accept, Some(&[1]), Actor::User)
        .unwrap();
    assert_eq!(p.status, ProposalStatus::Open, "one hunk still undecided");
    let p = e
        .decide_proposal(&p.id, Decision::Reject, Some(&[0]), Actor::User)
        .unwrap();
    assert_eq!(p.status, ProposalStatus::PartiallyAccepted);
    let now = std::fs::read_to_string(&path).unwrap();
    assert!(
        now.contains("# Title") && now.contains("More notes.") && now.contains("mat(1, 2; 3, 4)"),
        "{now}"
    );
}

#[test]
fn stale_when_the_edited_text_changed() {
    let (tmp, mut e, doc) = setup();
    let s = e
        .start_session("agent", None, AgentClient::Mcp, None)
        .unwrap();
    let text = e.document_text(&doc).unwrap().to_owned();
    let n = text.find("Notes.").unwrap();
    let p = e
        .propose_edit(
            &s.id,
            &doc,
            vec![TextEdit {
                range: TextRange {
                    start: n,
                    end: n + 6,
                },
                text: "X".into(),
            }],
            None,
            "x",
            None,
        )
        .unwrap();
    let path = tmp.path().join("t.md");
    std::fs::write(
        &path,
        std::fs::read_to_string(&path)
            .unwrap()
            .replace("Notes.", "Other."),
    )
    .unwrap();
    assert!(matches!(
        e.decide_proposal(&p.id, Decision::Accept, None, Actor::User),
        Err(Error::Proposal(_))
    ));
    assert_eq!(
        e.records().proposal(&p.id).unwrap().unwrap().status,
        ProposalStatus::Stale
    );
}

#[test]
fn permissions() {
    let (_tmp, mut e, doc) = setup();
    let never = Permissions {
        edit: EditPermission::Never,
        run: RunPermission::Never,
        ..Default::default()
    };
    let s = e
        .start_session("ro", None, AgentClient::Mcp, Some(never))
        .unwrap();
    let edit = insert_at_end(&e, &doc, "x");
    assert!(matches!(
        e.propose_edit(&s.id, &doc, vec![edit], None, "x", None),
        Err(Error::Denied(_))
    ));
    assert!(e.allow(&s.id, Need::Read, "read_document").is_ok());
    assert!(matches!(
        e.allow(&s.id, Need::Run, "run_cell"),
        Err(Error::Denied(_))
    ));
    let ask = e
        .start_session("ask", None, AgentClient::Mcp, None)
        .unwrap();
    assert!(
        e.allow(&ask.id, Need::Run, "run_cell").is_err(),
        "headless sessions can't be asked"
    );
    let denied = e.records().activity(Some(&s.id), 10).unwrap();
    assert!(denied.iter().any(|a| a.tool == "propose_edit"));

    // Direct edits apply at once.
    let direct = Permissions {
        edit: EditPermission::Direct,
        ..Default::default()
    };
    let d = e
        .start_session("direct", None, AgentClient::Mcp, Some(direct))
        .unwrap();
    let edit = insert_at_end(&e, &doc, "\n```th\ncheck 1 + 1 == 2\n```\n");
    let p = e
        .propose_edit(&d.id, &doc, vec![edit], None, "add", None)
        .unwrap();
    assert_eq!(p.status, ProposalStatus::Accepted);
    assert_eq!(e.checks(&doc)[0].status, CheckStatus::Pass);
}
