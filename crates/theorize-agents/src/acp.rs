//! An ACP (Agent Client Protocol, v1) connection to an agent subprocess: newline-delimited
//! JSON-RPC 2.0 over its stdin/stdout, with requests in both directions.

use serde_json::{Value as Json, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Mutex, oneshot};

pub const PROTOCOL_VERSION: u64 = 1;

/// What the agent sends us that isn't a reply.
pub enum Incoming {
    /// A notification (e.g. `session/update`).
    Notification { method: String, params: Json },
    /// A request we must answer (e.g. `session/request_permission`, `fs/read_text_file`).
    Request {
        id: Json,
        method: String,
        params: Json,
    },
    /// The agent's stdout closed (it exited).
    Closed,
}

type Pending = Arc<std::sync::Mutex<HashMap<u64, oneshot::Sender<Result<Json, Json>>>>>;

pub struct Peer {
    stdin: Mutex<ChildStdin>,
    pending: Pending,
    next: AtomicU64,
    child: Mutex<Option<Child>>,
    /// The last lines the agent wrote to stderr (for error messages).
    pub stderr: Arc<std::sync::Mutex<Vec<String>>>,
}

impl Peer {
    /// Start `command args…` and connect; incoming messages go to `on_incoming`.
    pub fn spawn(
        mut cmd: Command,
        on_incoming: impl Fn(Incoming) + Send + Sync + 'static,
    ) -> std::io::Result<Arc<Peer>> {
        cmd.stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd.spawn()?;
        let stdin = child.stdin.take().expect("piped");
        let stdout = child.stdout.take().expect("piped");
        let stderr_pipe = child.stderr.take().expect("piped");
        let stderr = Arc::new(std::sync::Mutex::new(Vec::new()));
        let peer = Arc::new(Peer {
            stdin: Mutex::new(stdin),
            pending: Arc::new(std::sync::Mutex::new(HashMap::new())),
            next: AtomicU64::new(1),
            child: Mutex::new(Some(child)),
            stderr: stderr.clone(),
        });
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr_pipe).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                tracing::debug!(target: "theorize::agent", "{l}");
                let mut s = stderr.lock().expect("stderr");
                if s.len() >= 40 {
                    s.remove(0);
                }
                s.push(l);
            }
        });
        let pending = peer.pending.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(msg) = serde_json::from_str::<Json>(&line) else {
                    tracing::debug!(target: "theorize::agent", "not JSON: {line}");
                    continue;
                };
                let method = msg.get("method").and_then(Json::as_str).map(str::to_owned);
                let id = msg.get("id").cloned();
                match (method, id) {
                    (Some(method), Some(id)) => on_incoming(Incoming::Request {
                        id,
                        method,
                        params: msg.get("params").cloned().unwrap_or(Json::Null),
                    }),
                    (Some(method), None) => on_incoming(Incoming::Notification {
                        method,
                        params: msg.get("params").cloned().unwrap_or(Json::Null),
                    }),
                    (None, Some(id)) => {
                        let Some(n) = id.as_u64() else { continue };
                        let tx = pending.lock().expect("pending").remove(&n);
                        if let Some(tx) = tx {
                            let r = match msg.get("error") {
                                Some(e) => Err(e.clone()),
                                None => Ok(msg.get("result").cloned().unwrap_or(Json::Null)),
                            };
                            let _ = tx.send(r);
                        }
                    }
                    _ => {}
                }
            }
            // Fail whatever is still waiting.
            for (_, tx) in pending.lock().expect("pending").drain() {
                let _ = tx.send(Err(
                    json!({ "code": -32000, "message": "the agent exited" }),
                ));
            }
            on_incoming(Incoming::Closed);
        });
        Ok(peer)
    }

    async fn write(&self, msg: &Json) -> std::io::Result<()> {
        let mut line = serde_json::to_vec(msg).expect("JSON");
        line.push(b'\n');
        let mut w = self.stdin.lock().await;
        w.write_all(&line).await?;
        w.flush().await
    }

    /// Send a request and wait for its result (or the agent's error object).
    pub async fn request(&self, method: &str, params: Json) -> Result<Json, Json> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().expect("pending").insert(id, tx);
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if let Err(e) = self.write(&msg).await {
            self.pending.lock().expect("pending").remove(&id);
            return Err(
                json!({ "code": -32000, "message": format!("can't reach the agent: {e}") }),
            );
        }
        rx.await
            .unwrap_or_else(|_| Err(json!({ "code": -32000, "message": "the agent exited" })))
    }

    pub async fn notify(&self, method: &str, params: Json) {
        let _ = self
            .write(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
            .await;
    }

    /// Answer one of the agent's requests.
    pub async fn respond(&self, id: Json, result: Result<Json, (i64, String)>) {
        let msg = match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err((code, message)) => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
            }
        };
        let _ = self.write(&msg).await;
    }

    pub async fn kill(&self) {
        if let Some(mut c) = self.child.lock().await.take() {
            let _ = c.kill().await;
        }
    }

    pub fn stderr_tail(&self) -> String {
        let s = self.stderr.lock().expect("stderr");
        s[s.len().saturating_sub(8)..].join("\n")
    }
}

/// A readable message from a JSON-RPC error object.
pub fn error_text(e: &Json) -> String {
    let m = e.get("message").and_then(Json::as_str).unwrap_or("error");
    match e.get("data") {
        Some(d) if !d.is_null() => format!("{m}: {d}"),
        _ => m.to_owned(),
    }
}
