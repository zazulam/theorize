//! P2 exit criterion through MCP: an agent runs the Hopf document with a Python lambda
//! field (with `run` permission), snapshots it, and drags μ without re-running the cell.
//! Without `run`, new Python code is skipped; re-runs of code that already ran are fine.
//!
//! Uses the Python from `THEORIZE_TEST_PYTHON` or the engine tests' `target/test-python`.

use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_mcp::McpServer;
use theorize_schema::agents::{Permissions, RunPermission};

fn test_python() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("THEORIZE_TEST_PYTHON") {
        return Some(PathBuf::from(p));
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/test-python");
    dir.join(".ready")
        .exists()
        .then(|| theorize_engine::pyenv::venv_python(&dir))
}

const HOPF: &str = r#"# Hopf

```python
mu = th.param("mu", 0.3, -1, 1)
F = th.VectorField(lambda x, y: (mu*x - y - x*(x**2 + y**2),
                                 x + mu*y - y*(x**2 + y**2)))
```

```python
cyc = th.limit_cycle(F, near=(0.5, 0))
th.check.approx(cyc.radius(), mu**0.5, tol=1e-3, label="radius")
```
"#;

fn server(engine: &Arc<Mutex<Engine>>, run: RunPermission) -> McpServer {
    let perms = Permissions {
        run,
        ..Default::default()
    };
    let mut s = McpServer::new(engine.clone(), Some(perms));
    s.handle(json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "py-agent", "version": "1" } } }))
        .unwrap();
    s
}

fn tool(s: &mut McpServer, name: &str, args: Value) -> Value {
    let r = s
        .handle(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } }))
        .unwrap();
    assert!(r.get("error").is_none(), "{r}");
    r["result"].clone()
}

fn text(r: &Value) -> String {
    r["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn agent_runs_python_hopf() {
    let Some(py) = test_python() else {
        eprintln!("skipping: no test Python (run the engine's python tests first)");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let mut ws = Workspace::init(tmp.path(), Some("mcp-py")).unwrap();
    ws.config.python.executable = Some(py.display().to_string());
    std::fs::write(tmp.path().join("hopf.md"), HOPF).unwrap();
    let engine = Arc::new(Mutex::new(Engine::open(ws).unwrap()));

    // Without `run`: the Python cells are skipped, with the reason.
    let mut cautious = server(&engine, RunPermission::Ask);
    let r = tool(&mut cautious, "run_document", json!({ "doc": "hopf.md" }));
    assert!(text(&r).contains("no `run` permission"), "{}", text(&r));
    let doc = first_doc(&engine);
    assert!(engine.lock().unwrap().host_info(&doc).is_none());

    // With `run`: the document runs, the claim passes.
    let mut agent = server(&engine, RunPermission::Allowed);
    let r = tool(&mut agent, "run_document", json!({ "doc": "hopf.md" }));
    assert_eq!(r["isError"], false, "{}", text(&r));
    let checks = tool(&mut agent, "list_checks", json!({ "doc": "hopf.md" }));
    assert_eq!(
        checks["structuredContent"]["claims"][0]["status"],
        "pass",
        "{}",
        text(&checks)
    );

    // A snapshot of the Python field: image plus native facts.
    let snap = tool(
        &mut agent,
        "snapshot_view",
        json!({ "doc": "hopf.md", "object": "F" }),
    );
    assert_eq!(snap["content"][0]["type"], "image");
    assert!(
        text(&snap).to_lowercase().contains("unstable spiral"),
        "{}",
        text(&snap)
    );

    // The cautious agent may still drag μ: that re-runs code the user's run already
    // executed, unchanged. F's cell does not re-run; the claim follows μ.
    let r = tool(
        &mut cautious,
        "sweep",
        json!({ "doc": "hopf.md", "name": "mu", "values": [0.2, 0.6] }),
    );
    let rows = r["structuredContent"]["rows"].as_array().unwrap();
    assert!(
        rows.iter().all(|r| r["claims"][0]["status"] == "pass"),
        "{}",
        text(&r)
    );
    let e = engine.lock().unwrap();
    let doc = e.open_documents()[0].0.clone();
    let f = e.object_by_name(&doc, "F").unwrap();
    assert!(f.version >= 3, "F should be bumped, not redefined: {f:?}");
}

fn first_doc(engine: &Arc<Mutex<Engine>>) -> theorize_schema::DocId {
    engine.lock().unwrap().open_documents()[0].0.clone()
}
