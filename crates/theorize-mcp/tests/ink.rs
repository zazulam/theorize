//! Handwriting through the agent's tools: `read_document` lists ink blocks, `read_ink`
//! shows one as a PNG, and `add_cell` can put a transcription right after it.

use base64::Engine as _;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_mcp::McpServer;
use theorize_schema::InkId;
use theorize_schema::document::{Ink, InkStroke};
use theorize_schema::protocol::Decision;
use theorize_schema::records::Actor;

const INK: &str = "ink_01JZ0000000000000000000000";

fn call(s: &mut McpServer, n: u64, name: &str, args: Value) -> Value {
    s.handle(json!({ "jsonrpc": "2.0", "id": n, "method": "tools/call", "params": { "name": name, "arguments": args } }))
        .expect("a reply")["result"]
        .clone()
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
fn agents_read_handwriting_and_transcribe_after_it() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("ink")).unwrap();
    std::fs::write(
        tmp.path().join("notes.md"),
        format!("# Notes\n\n::: ink {{#{INK} height=300}}\nby hand\n:::\n\nAfter.\n"),
    )
    .unwrap();
    let engine = Arc::new(Mutex::new(Engine::open(ws).unwrap()));
    let mut s = McpServer::new(engine.clone(), None);
    s.handle(json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } } }));

    // Listed by read_document.
    let r = call(&mut s, 1, "read_document", json!({ "doc": "notes.md" }));
    assert_eq!(r["structuredContent"]["ink"][0]["id"], INK, "{r}");

    // No strokes yet: read_ink says so, without an image.
    let r = call(
        &mut s,
        2,
        "read_ink",
        json!({ "doc": "notes.md", "ink": INK }),
    );
    assert!(text(&r).contains("no handwriting yet"), "{r}");

    let id = InkId::parse(INK).unwrap();
    engine
        .lock()
        .unwrap()
        .save_ink(
            &id,
            &Ink {
                v: 1,
                strokes: vec![InkStroke {
                    color: "#1f2937".into(),
                    width: 2.6,
                    points: vec![[100.0, 100.0, 0.5], [200.0, 140.0, 0.6]],
                }],
                reviewed: None,
            },
        )
        .unwrap();
    let r = call(
        &mut s,
        3,
        "read_ink",
        json!({ "doc": "notes.md", "ink": INK }),
    );
    let img = r["content"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["type"] == "image")
        .unwrap_or_else(|| panic!("no image: {r}"));
    assert_eq!(img["mimeType"], "image/png");
    let png = base64::engine::general_purpose::STANDARD
        .decode(img["data"].as_str().unwrap())
        .unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    let t = text(&r);
    assert!(t.contains("1 strokes") && t.contains("by hand"), "{t}");
    assert!(t.contains(&format!("::: ink {{#{INK} height=300}}")), "{t}");

    // A wrong ID is an error, not a guess.
    let r = call(
        &mut s,
        4,
        "read_ink",
        json!({ "doc": "notes.md", "ink": "ink_01JZ0000000000000000000001" }),
    );
    assert_eq!(r["isError"], true, "{r}");

    // add_cell after the ink block lands between it and the next paragraph.
    let r = call(
        &mut s,
        5,
        "add_cell",
        json!({ "doc": "notes.md", "after": INK, "source": "A = mat(1, 2; 3, 4)", "prose": "$$A = \\begin{pmatrix}1&2\\\\3&4\\end{pmatrix}$$", "summary": "transcription" }),
    );
    assert_eq!(r["isError"], false, "{r}");
    let mut e = engine.lock().unwrap();
    let doc = e.list_documents().unwrap()[0].id.clone();
    let p = e.records().proposals(Some(&doc), false).unwrap().remove(0);
    e.decide_proposal(&p.id, Decision::Accept, None, Actor::User)
        .unwrap();
    let after = e.document_text(&doc).unwrap();
    let ink_end = after.find(":::\n\n").unwrap();
    let cell = after.find("A = mat(1, 2; 3, 4)").unwrap();
    let next = after.find("After.").unwrap();
    assert!(ink_end < cell && cell < next, "{after}");
    assert!(
        after.contains("by hand\n:::"),
        "the ink block is untouched: {after}"
    );
}

#[test]
fn the_handwriting_prompt_is_offered() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("ink")).unwrap();
    let engine = Arc::new(Mutex::new(Engine::open(ws).unwrap()));
    let mut s = McpServer::new(engine, None);
    let r = s
        .handle(json!({ "jsonrpc": "2.0", "id": 1, "method": "prompts/get", "params": { "name": "handwriting" } }))
        .unwrap();
    let t = r["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(t.contains("Transcribe what is written"), "{t}");
}

#[test]
fn handwriting_stays_pending_until_a_transcription_is_accepted() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("ink")).unwrap();
    // Written elsewhere (an iPad, synced): the block and its strokes, never reviewed.
    std::fs::write(
        tmp.path().join("notes.md"),
        format!("# Notes\n\n::: ink {{#{INK} height=300}}\n:::\n\nAfter.\n"),
    )
    .unwrap();
    let engine = Arc::new(Mutex::new(Engine::open(ws).unwrap()));
    let id = InkId::parse(INK).unwrap();
    let stroke = |x: f32| InkStroke {
        color: "#1f2937".into(),
        width: 2.6,
        points: vec![[x, 100.0, 0.5], [x + 50.0, 140.0, 0.5]],
    };
    let strokes = vec![stroke(100.0)];
    let save = |e: &Engine, strokes: Vec<InkStroke>| {
        e.save_ink(
            &id,
            &Ink {
                v: 1,
                strokes,
                reviewed: None,
            },
        )
        .unwrap()
    };
    let doc = {
        let mut e = engine.lock().unwrap();
        save(&e, strokes.clone());
        e.list_documents().unwrap()[0].id.clone()
    };
    let pending = |e: &mut Engine| e.pending_ink(&doc).unwrap();
    {
        let mut e = engine.lock().unwrap();
        let p = pending(&mut e);
        assert_eq!(p.len(), 1);
        assert!(!p[0].changed);
    }

    let mut s = McpServer::new(engine.clone(), None);
    s.handle(json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } } }));
    let propose = |s: &mut McpServer, n: u64| {
        let r = call(
            s,
            n,
            "add_cell",
            json!({ "doc": "notes.md", "after": INK, "source": format!("a{n} = 1"), "summary": "transcription" }),
        );
        assert_eq!(r["isError"], false, "{r}");
    };

    // A rejected transcription leaves it pending.
    propose(&mut s, 1);
    {
        let mut e = engine.lock().unwrap();
        let p = e.records().proposals(Some(&doc), false).unwrap().remove(0);
        e.decide_proposal(&p.id, Decision::Reject, None, Actor::User)
            .unwrap();
        assert_eq!(pending(&mut e).len(), 1, "rejected: still pending");
    }
    // An accepted one marks it reviewed, and saving the same strokes keeps the mark.
    propose(&mut s, 2);
    {
        let mut e = engine.lock().unwrap();
        let p = e.records().proposals(Some(&doc), false).unwrap().remove(0);
        e.decide_proposal(&p.id, Decision::Accept, None, Actor::User)
            .unwrap();
        assert!(pending(&mut e).is_empty(), "accepted: reviewed");
        save(&e, strokes.clone());
        assert!(pending(&mut e).is_empty(), "the mark survives a save");
        // More writing: pending again, as changed.
        save(&e, vec![stroke(100.0), stroke(300.0)]);
        let p = pending(&mut e);
        assert_eq!(p.len(), 1);
        assert!(p[0].changed);
        // "Not needed" (a sketch) clears it too.
        e.mark_ink_reviewed(&id).unwrap();
        assert!(pending(&mut e).is_empty());
    }
}
