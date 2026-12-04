//! P4 exit flow with a scripted ACP agent: the panel starts it, it uses Theorize's MCP
//! tools over HTTP, proposes an edit with two hunks, asks to run Python (answered in the
//! "panel"), asks to write a file; one hunk is accepted; the run is recorded with the
//! agent as its actor.

use serde_json::json;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use theorize_agents::AgentHub;
use theorize_engine::workspace::Workspace;
use theorize_engine::{Engine, Extension, Outgoing};
use theorize_schema::agents::AcpAgent;
use theorize_schema::protocol::{ClientMsg, Decision, DocRef, EngineMsg};
use theorize_schema::records::Actor;

const DOC: &str = "# Hopf\n\nThe normal form.\n\n```th\nmu = param(0.3, -1, 1)\nF(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))\n```\n";

fn test_python() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("THEORIZE_TEST_PYTHON") {
        return Some(PathBuf::from(p));
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/test-python");
    dir.join(".ready")
        .exists()
        .then(|| theorize_engine::pyenv::venv_python(&dir))
}

async fn ask(ext: &Arc<dyn Extension>, msg: ClientMsg) -> EngineMsg {
    let ext = ext.clone();
    tokio::task::spawn_blocking(move || ext.handle(&msg).expect("handled").expect("ok").msg)
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn agent_proposes_user_accepts_one_hunk_run_is_recorded() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ws = Workspace::init(tmp.path(), Some("panel")).unwrap();
    let mock = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/mock_acp_agent.py");
    ws.config.acp.push(AcpAgent {
        name: "Mock".into(),
        command: "python3".into(),
        args: vec![mock.display().to_string()],
        env: Default::default(),
    });
    // With a Python, the scratchpad gets a Python cell, so running it needs permission.
    let py = test_python();
    let mut doc = DOC.to_owned();
    if let Some(p) = &py {
        ws.config.python.executable = Some(p.display().to_string());
        doc.push_str("\n```python\nk = 2\nprint('python ran')\n```\n");
    }
    std::fs::create_dir_all(tmp.path().join("scratch")).unwrap();
    std::fs::write(tmp.path().join("scratch/hopf.md"), &doc).unwrap();
    let engine = Arc::new(Mutex::new(Engine::open(ws).unwrap()));
    let mut events = engine.lock().unwrap().subscribe();
    let hub = AgentHub::start(engine.clone()).await.unwrap();
    let ext = hub.extension();

    // The panel lists it, starts it.
    let EngineMsg::AgentAvailable { agents } = ask(&ext, ClientMsg::AgentList {}).await else {
        panic!()
    };
    let mock_info = agents.iter().find(|a| a.name == "Mock").expect("listed");
    assert!(mock_info.available, "{mock_info:?}");
    let EngineMsg::AgentSessionMsg { session } = ask(
        &ext,
        ClientMsg::AgentStart {
            agent: mock_info.id.clone(),
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(session.name, "Mock");
    let sid = session.id.clone();

    ask(
        &ext,
        ClientMsg::AgentPrompt {
            session: sid.clone(),
            prompt: vec![
                json!({ "type": "text", "text": "Check F, doc=scratch/hopf.md, and write notes" }),
            ],
        },
    )
    .await;

    // Play the user: answer questions until the turn ends.
    let mut asked = Vec::new();
    let mut kinds = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
    loop {
        let ev: Outgoing = tokio::time::timeout_at(deadline, events.recv())
            .await
            .expect("turn ended in time")
            .unwrap();
        match ev.msg {
            EngineMsg::AgentPermission { request, .. } => {
                asked.push(request.title.clone());
                let option = match request.kind.as_str() {
                    "run" => "allow_once",
                    _ => request
                        .options
                        .iter()
                        .find(|o| o.kind == "allow_once")
                        .map(|o| o.id.as_str())
                        .unwrap_or("ok"),
                };
                ask(
                    &ext,
                    ClientMsg::AgentPermissionReply {
                        request: request.id,
                        option: option.into(),
                    },
                )
                .await;
            }
            EngineMsg::AgentUpdate { update, .. } => {
                kinds.push(update["sessionUpdate"].as_str().unwrap_or("").to_owned());
                if update["sessionUpdate"] == "turn_end" {
                    assert_eq!(update["stopReason"], "end_turn", "{update}");
                    break;
                }
                assert_ne!(update["status"], "failed", "a tool call failed: {update}");
                if update["sessionUpdate"] == "error" {
                    panic!("agent error: {update}");
                }
            }
            _ => {}
        }
    }
    for k in [
        "user_message",
        "turn_start",
        "plan",
        "agent_message_chunk",
        "tool_call",
        "tool_call_update",
    ] {
        assert!(kinds.iter().any(|x| x == k), "no {k} in {kinds:?}");
    }
    assert!(
        asked.iter().any(|t| t.contains("Write notes.txt")),
        "{asked:?}"
    );
    if py.is_some() {
        assert!(
            asked
                .iter()
                .any(|t| t.contains("Mock wants to run 1 Python cell")),
            "{asked:?}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("notes.txt")).unwrap(),
        "notes from the agent\n"
    );

    // The proposal: two hunks; the user accepts only the claim.
    let doc_id = {
        let mut e = engine.lock().unwrap();
        let doc_id = e
            .open_document(&DocRef::Path {
                path: "scratch/hopf.md".into(),
            })
            .unwrap();
        let p = e
            .records()
            .proposals(Some(&doc_id), false)
            .unwrap()
            .remove(0);
        assert_eq!(p.session, sid);
        assert_eq!(p.hunks.len(), 2, "{:?}", p.hunks);
        let claim = p
            .hunks
            .iter()
            .position(|h| h.edit.text.contains("agent: trace"))
            .unwrap();
        e.decide_proposal(&p.id, Decision::Accept, Some(&[claim]), Actor::User)
            .unwrap();
        let text = e.document_text(&doc_id).unwrap().to_owned();
        assert!(text.contains("agent: trace is 2μ"), "{text}");
        assert!(!text.contains("Note from the agent"), "{text}");

        // The agent's run is in the records, with the agent as actor.
        let runs = e.records().runs(&doc_id, 10).unwrap();
        let by_agent = runs
        .iter()
        .find(|r| matches!(&r.provenance.actor, Actor::Agent { session, name, .. } if *session == sid && name == "Mock"))
        .expect("a run by the agent");
        if py.is_some() {
            let ex = e.records().executions(&by_agent.id).unwrap();
            let ran_python = ex.iter().any(|x| x.outputs.iter().any(|o| matches!(o, theorize_schema::records::CellOutput::Text { text, .. } if text.contains("python ran"))));
            assert!(
                ran_python,
                "the allowed run executed the Python cell: {ex:?}"
            );
        }
        // Everything it did is in its activity log.
        let tools: Vec<String> = e
            .records()
            .activity(Some(&sid), 100)
            .unwrap()
            .iter()
            .map(|a| a.tool.clone())
            .collect();
        for t in ["inspect_object", "propose_edit", "run_document"] {
            assert!(tools.iter().any(|x| x == t), "{t} not in {tools:?}");
        }
        doc_id
    };

    // The claim it proposed, once accepted, holds.
    let run = engine.lock().unwrap().run_document(&doc_id).unwrap();
    assert_eq!(run.status, theorize_schema::records::RunStatus::Ok);
    assert!(
        engine
            .lock()
            .unwrap()
            .checks(&doc_id)
            .iter()
            .any(|c| c.label.contains("agent: trace")
                && c.status == theorize_schema::records::CheckStatus::Pass)
    );

    ask(
        &ext,
        ClientMsg::AgentStop {
            session: sid.clone(),
        },
    )
    .await;
    let s = engine.lock().unwrap().session(&sid).cloned().unwrap();
    assert_eq!(s.state, theorize_schema::agents::SessionState::Disconnected);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stdio_proxy_reaches_the_http_endpoint() {
    let cli = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/theorize");
    if !cli.exists() {
        eprintln!("skipping: build theorize-cli first");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("proxy")).unwrap();
    let engine = Arc::new(Mutex::new(Engine::open(ws).unwrap()));
    let sid = engine
        .lock()
        .unwrap()
        .start_session(
            "Proxy agent",
            None,
            theorize_schema::agents::AgentClient::Acp,
            None,
        )
        .unwrap()
        .id;
    let hub = AgentHub::start(engine.clone()).await.unwrap();
    let url = hub.mcp().url_for(&sid);
    let token = hub.mcp().token.clone();
    let out = tokio::task::spawn_blocking(move || {
        use std::io::Write;
        let mut child = std::process::Command::new(cli)
            .args(["mcp", "--proxy", &url])
            .env("THEORIZE_MCP_TOKEN", token)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-06-18","capabilities":{{}},"clientInfo":{{"name":"x","version":"1"}}}}}}"#).unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#).unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list"}}"#).unwrap();
        drop(stdin);
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    })
    .await
    .unwrap();
    let lines: Vec<serde_json::Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "theorize");
    assert!(lines[1]["result"]["tools"].as_array().unwrap().len() >= 18);
    // The panel session keeps its name.
    assert_eq!(
        engine.lock().unwrap().session(&sid).unwrap().name,
        "Proxy agent"
    );
}
