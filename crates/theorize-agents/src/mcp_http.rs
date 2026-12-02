//! MCP over local HTTP (the "streamable HTTP" transport, JSON responses only), so an
//! agent the app starts can use Theorize's tools on the app's own engine.
//!
//! - `POST /mcp/<agent-session>` with a JSON-RPC message (or batch); replies with JSON.
//!   Notifications get `202 Accepted`.
//! - The first `initialize` creates an MCP connection, returned in `Mcp-Session-Id`;
//!   later requests carry that header. `DELETE` ends it. `GET` (server-sent events) is
//!   not offered: `405`.
//! - Every request needs `Authorization: Bearer <token>`; the server binds 127.0.0.1.

use serde_json::Value as Json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use theorize_engine::Engine;
use theorize_mcp::{Asker, McpServer};
use theorize_schema::AgentSessionId;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

/// Where agents reach the tools.
#[derive(Clone, Debug)]
pub struct McpEndpoint {
    /// `http://127.0.0.1:<port>`
    pub base: String,
    pub token: String,
}

impl McpEndpoint {
    pub fn url_for(&self, session: &AgentSessionId) -> String {
        format!("{}/mcp/{}", self.base, session)
    }
}

struct State {
    engine: Arc<Mutex<Engine>>,
    token: String,
    asker: Asker,
    /// MCP connection id → server.
    conns: Mutex<HashMap<String, Arc<Mutex<McpServer>>>>,
}

/// Serve MCP on an ephemeral loopback port.
pub async fn serve(engine: Arc<Mutex<Engine>>, asker: Asker) -> std::io::Result<McpEndpoint> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let token = format!("{}{}", ulid::Ulid::generate(), ulid::Ulid::generate()).to_lowercase();
    let state = Arc::new(State {
        engine,
        token: token.clone(),
        asker,
        conns: Mutex::new(HashMap::new()),
    });
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let state = state.clone();
            tokio::spawn(async move {
                if let Err(e) = connection(stream, state).await {
                    tracing::debug!("mcp http connection: {e}");
                }
            });
        }
    });
    Ok(McpEndpoint {
        base: format!("http://{addr}"),
        token,
    })
}

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn read_request<R: tokio::io::AsyncBufRead + Unpin>(
    r: &mut R,
) -> std::io::Result<Option<Request>> {
    let mut line = String::new();
    if r.read_line(&mut line).await? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let path = parts.next().unwrap_or("").to_owned();
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).await? == 0 {
            return Ok(None);
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    let len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if len > 32 << 20 {
        return Err(std::io::Error::other("request too large"));
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).await?;
    Ok(Some(Request {
        method,
        path,
        headers,
        body,
    }))
}

async fn connection(stream: tokio::net::TcpStream, state: Arc<State>) -> std::io::Result<()> {
    let (rd, mut wr) = stream.into_split();
    let mut rd = BufReader::new(rd);
    while let Some(req) = read_request(&mut rd).await? {
        let (status, extra, body) = handle(&state, req).await;
        let reason = match status {
            200 => "OK",
            202 => "Accepted",
            400 => "Bad Request",
            401 => "Unauthorized",
            404 => "Not Found",
            405 => "Method Not Allowed",
            _ => "Error",
        };
        let mut head = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\n",
            body.len()
        );
        for (k, v) in extra {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        if status == 405 {
            head.push_str("Allow: POST, DELETE\r\n");
        }
        head.push_str("\r\n");
        wr.write_all(head.as_bytes()).await?;
        wr.write_all(&body).await?;
        wr.flush().await?;
    }
    Ok(())
}

async fn handle(state: &Arc<State>, req: Request) -> (u16, Vec<(&'static str, String)>, Vec<u8>) {
    let auth_ok = req
        .headers
        .get("authorization")
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|t| t == state.token);
    if !auth_ok {
        return (
            401,
            vec![],
            br#"{"error":"missing or wrong token"}"#.to_vec(),
        );
    }
    let Some(sid) = req
        .path
        .strip_prefix("/mcp/")
        .and_then(|s| AgentSessionId::parse(s.split('?').next().unwrap_or(s)).ok())
    else {
        return (
            404,
            vec![],
            br#"{"error":"use /mcp/<agent session>"}"#.to_vec(),
        );
    };
    let conn_id = req.headers.get("mcp-session-id").cloned();
    match req.method.as_str() {
        "DELETE" => {
            if let Some(c) = conn_id {
                state.conns.lock().expect("conns").remove(&c);
            }
            (200, vec![], b"{}".to_vec())
        }
        "POST" => {
            let msg: Json = match serde_json::from_slice(&req.body) {
                Ok(m) => m,
                Err(e) => {
                    return (
                        400,
                        vec![],
                        serde_json::to_vec(&serde_json::json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}})).unwrap_or_default(),
                    );
                }
            };
            let is_init = msg.get("method").and_then(Json::as_str) == Some("initialize");
            let (id, server) = {
                let mut conns = state.conns.lock().expect("conns");
                match conn_id
                    .as_ref()
                    .and_then(|c| conns.get(c).cloned().map(|s| (c.clone(), s)))
                {
                    Some(x) if !is_init => x,
                    _ => {
                        if !is_init && conn_id.is_some() {
                            return (
                                404,
                                vec![],
                                br#"{"error":"unknown Mcp-Session-Id; initialize again"}"#.to_vec(),
                            );
                        }
                        let id = ulid::Ulid::generate().to_string();
                        let s = Arc::new(Mutex::new(McpServer::for_session(
                            state.engine.clone(),
                            sid.clone(),
                            Some(state.asker.clone()),
                        )));
                        conns.insert(id.clone(), s.clone());
                        (id, s)
                    }
                }
            };
            // Tool calls take the engine lock (and may wait for the user): off the runtime.
            let replies = tokio::task::spawn_blocking(move || {
                let mut s = server.lock().expect("mcp server");
                match msg {
                    Json::Array(batch) => {
                        let r: Vec<Json> = batch.into_iter().filter_map(|m| s.handle(m)).collect();
                        if r.is_empty() {
                            None
                        } else {
                            Some(Json::Array(r))
                        }
                    }
                    m => s.handle(m),
                }
            })
            .await
            .ok()
            .flatten();
            let hdr = vec![("Mcp-Session-Id", id)];
            match replies {
                Some(r) => (200, hdr, serde_json::to_vec(&r).unwrap_or_default()),
                None => (202, hdr, vec![]),
            }
        }
        _ => (405, vec![], vec![]),
    }
}
