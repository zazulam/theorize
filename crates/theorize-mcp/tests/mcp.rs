//! The P1 exit flow, driven as an MCP client would: connect, define a native vector
//! field, snapshot its phase plane with facts, propose a claim (previewed), accept it,
//! and see the claim checked.

use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_mcp::McpServer;
use theorize_schema::protocol::Decision;
use theorize_schema::records::Actor;

struct Client {
    server: McpServer,
    next: u64,
}

impl Client {
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let reply = self
            .server
            .handle(
                json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params }),
            )
            .expect("a reply");
        assert_eq!(reply["id"], self.next);
        assert!(reply.get("error").is_none(), "{method}: {reply}");
        reply["result"].clone()
    }

    fn tool(&mut self, name: &str, args: Value) -> Value {
        let r = self.request("tools/call", json!({ "name": name, "arguments": args }));
        assert_eq!(r["isError"], false, "{name}: {}", r["content"]);
        r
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
}

fn setup() -> (tempfile::TempDir, Arc<Mutex<Engine>>, Client) {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("mcp-test")).unwrap();
    std::fs::create_dir_all(tmp.path().join("scratch")).unwrap();
    std::fs::write(
        tmp.path().join("scratch/hopf.md"),
        "# Hopf\n\nThe normal form of a Hopf bifurcation.\n",
    )
    .unwrap();
    let engine = Arc::new(Mutex::new(Engine::open(ws).unwrap()));
    let server = McpServer::new(engine.clone(), None);
    let mut c = Client { server, next: 0 };
    let init = c.request("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test-agent", "version": "1" } }));
    assert_eq!(init["protocolVersion"], "2025-06-18");
    assert!(init["instructions"].as_str().unwrap().contains("```th"));
    assert!(
        c.server
            .handle(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .is_none()
    );
    (tmp, engine, c)
}

fn accept_latest(engine: &Arc<Mutex<Engine>>) {
    let mut e = engine.lock().unwrap();
    let p = e.records().proposals(None, false).unwrap().remove(0);
    e.decide_proposal(&p.id, Decision::Accept, None, Actor::User)
        .unwrap();
}

#[test]
fn exit_flow() {
    let (tmp, engine, mut c) = setup();

    let tools = c.request("tools/list", json!({}));
    let names: Vec<&str> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for t in [
        "read_document",
        "propose_edit",
        "add_cell",
        "add_check",
        "snapshot_view",
        "set_param",
        "sweep",
        "query",
    ] {
        assert!(names.contains(&t), "missing tool {t}");
    }

    let info = c.tool("workspace_info", json!({}));
    assert_eq!(
        info["structuredContent"]["documents"][0]["path"],
        "scratch/hopf.md"
    );

    // Define a native vector field (a proposal, previewed, then accepted by the user).
    let r = c.tool("add_cell", json!({
        "doc": "scratch/hopf.md",
        "source": "mu = param(0.3, -1, 1)\nF(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))",
        "prose": "The field, with $mu$ as a slider.",
        "summary": "define the Hopf normal form",
    }));
    assert_eq!(r["structuredContent"]["status"], "open");
    assert!(Client::text(&r).contains("waiting for the user's review"));
    accept_latest(&engine);
    let on_disk = std::fs::read_to_string(tmp.path().join("scratch/hopf.md")).unwrap();
    assert!(on_disk.contains("F(x, y) = (mu*x"));

    // Snapshot the phase plane: an image plus facts.
    let snap = c.tool("snapshot_view", json!({ "doc": "scratch/hopf.md", "object": "F", "state": { "trajectories": [[0.1, 0.0]] } }));
    let content = snap["content"].as_array().unwrap();
    assert_eq!(content[0]["type"], "image");
    assert_eq!(content[0]["mimeType"], "image/png");
    let facts = Client::text(&snap);
    assert!(facts.to_lowercase().contains("unstable spiral"), "{facts}");
    assert!(
        facts.contains("0.54") || facts.contains("0.55"),
        "limit cycle radius ≈ √0.3 in: {facts}"
    );

    // Propose a claim: the preview checks it before anyone accepts.
    let r = c.tool("add_check", json!({ "doc": "scratch/hopf.md", "expression": "tr(jacobian(F, (0, 0))) ~= 2*mu", "label": "trace is 2μ" }));
    assert_eq!(
        r["structuredContent"]["preview"]["checks"][0]["status"],
        "pass",
        "{}",
        Client::text(&r)
    );
    accept_latest(&engine);

    // The claim is checked in the real document, and stays true when mu moves.
    let checks = c.tool("list_checks", json!({ "doc": "scratch/hopf.md" }));
    assert_eq!(checks["structuredContent"]["claims"][0]["status"], "pass");
    let sweep = c.tool(
        "sweep",
        json!({ "doc": "scratch/hopf.md", "name": "mu", "values": [-0.5, 0.0, 0.5] }),
    );
    let rows = sweep["structuredContent"]["rows"].as_array().unwrap();
    assert!(rows.iter().all(|r| r["claims"][0]["status"] == "pass"));

    // Everything the agent did is in the activity log.
    let e = engine.lock().unwrap();
    let tools_used: Vec<String> = e
        .records()
        .activity(None, 100)
        .unwrap()
        .iter()
        .map(|a| a.tool.clone())
        .collect();
    for t in ["connect", "add_cell", "snapshot_view", "sweep"] {
        assert!(
            tools_used
                .iter()
                .any(|u| u == t || (t == "add_cell" && u == "propose_edit")),
            "{t} not logged: {tools_used:?}"
        );
    }
}

#[test]
fn errors_are_tool_results_not_protocol_errors() {
    let (_tmp, _engine, mut c) = setup();
    let r = c.request(
        "tools/call",
        json!({ "name": "read_document", "arguments": { "doc": "nope.md" } }),
    );
    assert_eq!(r["isError"], true);
    let r = c.request("tools/call", json!({ "name": "propose_edit", "arguments": { "doc": "scratch/hopf.md", "summary": "x", "edits": [{ "find": "not there", "replace": "y" }] } }));
    assert_eq!(r["isError"], true);
    assert!(Client::text(&r).contains("does not occur"));
    let bad = c.server.handle(json!({ "jsonrpc": "2.0", "id": 99, "method": "tools/call", "params": { "name": "no_such_tool" } })).unwrap();
    assert_eq!(bad["error"]["code"], -32602);
    let unknown = c
        .server
        .handle(json!({ "jsonrpc": "2.0", "id": 100, "method": "nope" }))
        .unwrap();
    assert_eq!(unknown["error"]["code"], -32601);
}

#[test]
fn resources_list_and_read() {
    let (_tmp, _engine, mut c) = setup();
    let r = c.request("resources/list", json!({}));
    assert_eq!(r["resources"][0]["uri"], "theorize://doc/scratch/hopf.md");
    let r = c.request(
        "resources/read",
        json!({ "uri": "theorize://doc/scratch/hopf.md" }),
    );
    assert!(
        r["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("# Hopf")
    );
}
