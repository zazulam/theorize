//! Guided lessons through the agent's tools: unfinished exercises' checks and solutions
//! are hidden, their claims show without values, answer cells can't be edited; finished
//! exercises show in full; `tutor = "open"` turns it off.

use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_mcp::McpServer;

const LESSON: &str = "# Sums\n\nAdd vectors component by component.\n\n::: exercise {#sum title=\"Add\"}\nCompute (2, 5) + (-1, 3) and store it as `s`.\n:::\n\n```th {answer=sum}\ns = ???\n```\n\n```th {check=sum hide=code}\ncheck s == (1, 8) \"s = a + b\"\n```\n\n::: solution\nAdd the components: (1, 8).\n\n```th\ns = (1, 8)\n```\n:::\n";

struct Client {
    server: McpServer,
    next: u64,
}

impl Client {
    fn call(&mut self, name: &str, args: Value) -> (bool, String) {
        self.next += 1;
        let r = self
            .server
            .handle(json!({ "jsonrpc": "2.0", "id": self.next, "method": "tools/call", "params": { "name": name, "arguments": args } }))
            .expect("a reply");
        let res = &r["result"];
        let text = res["content"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| c["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        (res["isError"] == false, text)
    }
}

fn setup(tutor: Option<&str>) -> (tempfile::TempDir, Arc<Mutex<Engine>>, Client) {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("learn")).unwrap();
    let course = tmp.path().join("courses/vec");
    std::fs::create_dir_all(&course).unwrap();
    let extra = tutor
        .map(|t| format!("tutor = \"{t}\"\n"))
        .unwrap_or_default();
    std::fs::write(
        course.join("course.toml"),
        format!("title = \"Vectors\"\nlessons = [\"01.md\"]\n{extra}"),
    )
    .unwrap();
    std::fs::write(course.join("01.md"), LESSON).unwrap();
    let engine = Arc::new(Mutex::new(Engine::open(ws).unwrap()));
    let mut c = Client {
        server: McpServer::new(engine.clone(), None),
        next: 0,
    };
    c.next += 1;
    c.server.handle(json!({ "jsonrpc": "2.0", "id": c.next, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } } }));
    (tmp, engine, c)
}

const DOC: &str = "courses/vec/01.md";

#[test]
fn unfinished_exercises_are_hidden_and_answers_are_the_learners() {
    let (tmp, _e, mut c) = setup(None);
    c.call("run_document", json!({ "doc": DOC }));
    let (ok, text) = c.call("read_document", json!({ "doc": DOC }));
    assert!(ok, "{text}");
    assert!(text.contains("guided lesson"), "{text}");
    assert!(!text.contains("(1, 8)"), "the answer leaked: {text}");
    assert!(
        text.contains("s = ???"),
        "the learner's answer cell is visible"
    );
    assert!(text.contains("Solution button"), "{text}");

    // The learner answers wrong: the claim shows by label and status, with no values.
    let lesson = tmp.path().join(DOC);
    std::fs::write(&lesson, LESSON.replace("s = ???", "s = (1, 2)")).unwrap();
    c.call("run_document", json!({ "doc": DOC }));
    let (_, checks) = c.call("list_checks", json!({ "doc": DOC }));
    assert!(
        checks.contains("s = a + b") && checks.contains("an exercise check"),
        "{checks}"
    );
    assert!(
        !checks.contains("(1, 8)") && !checks.contains("vs"),
        "values leaked: {checks}"
    );

    // The agent can't write the answer.
    let (ok, why) = c.call(
        "propose_edit",
        json!({ "doc": DOC, "summary": "fix", "edits": [{ "find": "s = (1, 2)", "replace": "s = (1, 8)" }] }),
    );
    assert!(!ok && why.contains("answer cell"), "{why}");
    // …but may still add to the explanation.
    let (ok, why) = c.call("add_cell", json!({ "doc": DOC, "source": "t = (3, 4)", "prose": "Another vector.", "summary": "another vector" }));
    assert!(ok, "{why}");

    // Done: the exercise shows in full, so the tutor can go through it.
    std::fs::write(&lesson, LESSON.replace("s = ???", "s = (1, 8)")).unwrap();
    c.call("run_document", json!({ "doc": DOC }));
    let (_, text) = c.call("read_document", json!({ "doc": DOC }));
    assert!(text.contains("check s == (1, 8)"), "{text}");
    assert!(text.contains("Add the components"), "{text}");
}

#[test]
fn open_courses_are_not_guided() {
    let (_tmp, _e, mut c) = setup(Some("open"));
    c.call("run_document", json!({ "doc": DOC }));
    let (_, text) = c.call("read_document", json!({ "doc": DOC }));
    assert!(text.contains("check s == (1, 8)"), "{text}");
    assert!(!text.contains("guided lesson"), "{text}");
}

#[test]
fn the_tutor_prompt_is_offered() {
    let (_tmp, _e, mut c) = setup(None);
    c.next += 1;
    let r = c.server.handle(json!({ "jsonrpc": "2.0", "id": c.next, "method": "prompts/get", "params": { "name": "tutor", "arguments": { "lesson": DOC } } })).unwrap();
    let text = r["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(
        text.contains("Never give the final answer") && text.contains(DOC),
        "{text}"
    );
}
