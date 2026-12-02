//! The socket server: token auth, request/reply, events and binary result frames.

use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use theorize_engine::Engine;
use theorize_engine::server::{decode_binary, serve, socket_path, token_path};
use theorize_engine::workspace::Workspace;
use tokio::net::UnixStream;
use tokio_tungstenite::tungstenite::Message;

async fn next_json(
    ws: &mut tokio_tungstenite::WebSocketStream<UnixStream>,
    want: impl Fn(&serde_json::Value) -> bool,
) -> (serde_json::Value, Vec<Vec<u8>>) {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(10), ws.next())
            .await
            .expect("timely reply")
            .unwrap()
            .unwrap();
        let (v, frames) = match m {
            Message::Text(t) => (serde_json::from_str(&t).unwrap(), vec![]),
            Message::Binary(b) => decode_binary(&b).unwrap(),
            _ => continue,
        };
        if want(&v) {
            return (v, frames);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn serve_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("t")).unwrap();
    std::fs::write(
        tmp.path().join("a.md"),
        "# A\n\n```th\nmu = param(0.3, -1, 1)\nF(x, y) = (mu*x - y, x + mu*y)\ncheck 1 + 1 == 2\n```\n",
    )
    .unwrap();
    let state = ws.state_dir();
    let engine = Engine::open(ws).unwrap();
    tokio::spawn(serve(engine));
    let sock = socket_path(&state);
    for _ in 0..100 {
        if sock.exists() && token_path(&state).exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let token = std::fs::read_to_string(token_path(&state)).unwrap();

    // Without the token: refused.
    let stream = UnixStream::connect(&sock).await.unwrap();
    let (mut bad, _) = tokio_tungstenite::client_async("ws://localhost/", stream)
        .await
        .unwrap();
    bad.send(Message::Text(r#"{"id":"1","type":"doc.list"}"#.into()))
        .await
        .unwrap();
    let (v, _) = next_json(&mut bad, |_| true).await;
    assert_eq!(v["code"], "auth");

    let stream = UnixStream::connect(&sock).await.unwrap();
    let (mut c, _) = tokio_tungstenite::client_async("ws://localhost/", stream)
        .await
        .unwrap();
    let send = |id: &str, body: serde_json::Value| {
        let mut b = body;
        b["id"] = id.into();
        Message::Text(b.to_string().into())
    };
    c.send(send(
        "1",
        serde_json::json!({"type": "hello", "protocol": 1, "client": "test", "token": token}),
    ))
    .await
    .unwrap();
    let (v, _) = next_json(&mut c, |v| v["re"] == "1").await;
    assert_eq!(v["type"], "welcome");

    c.send(send(
        "2",
        serde_json::json!({"type": "doc.open", "doc": {"path": "a.md"}}),
    ))
    .await
    .unwrap();
    let (v, _) = next_json(&mut c, |v| v["re"] == "2").await;
    assert_eq!(v["type"], "doc.opened");
    let doc = v["doc"]["id"].as_str().unwrap().to_owned();

    c.send(send(
        "3",
        serde_json::json!({"type": "doc.run", "doc": doc}),
    ))
    .await
    .unwrap();
    // Events arrive, then the reply.
    let (up, _) = next_json(&mut c, |v| v["type"] == "object.upsert").await;
    assert_eq!(up["object"]["names"][0], "F");
    let (chk, _) = next_json(&mut c, |v| v["type"] == "check.update").await;
    assert_eq!(chk["check"]["status"], "pass");
    let (v, _) = next_json(&mut c, |v| v["re"] == "3").await;
    assert_eq!(v["run"]["status"], "ok");

    let oid = up["object"]["id"].as_str().unwrap();
    c.send(send(
        "4",
        serde_json::json!({"type": "query", "query": {"id": "q_1", "oid": oid, "atVersion": 0, "kind": "sample.grid2d", "resolution": [8, 8], "region": {"lo": [-1, -1], "hi": [1, 1]}}}),
    ))
    .await
    .unwrap();
    let (v, frames) = next_json(&mut c, |v| v["type"] == "result").await;
    assert_eq!(v["status"], "final");
    assert_eq!(frames[0].len(), 8 * 8 * 2 * 8);
}
