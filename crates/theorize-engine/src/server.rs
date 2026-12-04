//! Client protocol server: WebSocket over the workspace's local socket
//! (`.theorize/engine.sock`), with a token from `.theorize/engine.token`
//! (technical design §6.4).
//!
//! Text frames carry JSON envelopes. A result with arrays goes as one binary frame:
//! `[u32 header_len][JSON header][u32 n][u64 len, bytes]*` (little-endian).

use crate::engine::{Engine, Outgoing};
use crate::error::{Error, Result};
use futures_util::{SinkExt, StreamExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use theorize_schema::protocol::{ClientMsg, EngineMsg, Envelope};
use tokio_tungstenite::tungstenite::Message;

/// The workspace socket: `.theorize/engine.sock`, or, when that path is too long for a
/// Unix socket (104 bytes on macOS), a short path in /tmp derived from the workspace.
/// On Windows it's a file holding the engine's loopback address (see [`crate::local`]).
pub fn socket_path(state_dir: &Path) -> PathBuf {
    let p = state_dir.join("engine.sock");
    if cfg!(not(unix)) || p.as_os_str().len() < 100 {
        return p;
    }
    let digest = crate::docs::sha256_hex(state_dir.as_os_str().as_encoded_bytes());
    PathBuf::from(format!("/tmp/theorize-{}.sock", &digest[..16]))
}

/// The socket Jupyter kernels attach to as hosts (`.theorize/host.sock`, or a short path
/// in /tmp); its path is also written to `.theorize/host.socket`.
pub fn host_socket_path(state_dir: &Path) -> PathBuf {
    let p = state_dir.join("host.sock");
    if cfg!(not(unix)) || p.as_os_str().len() < 100 {
        return p;
    }
    let digest = crate::docs::sha256_hex(state_dir.as_os_str().as_encoded_bytes());
    PathBuf::from(format!("/tmp/theorize-{}-host.sock", &digest[..16]))
}

pub fn token_path(state_dir: &Path) -> PathBuf {
    state_dir.join("engine.token")
}

/// Encode an outgoing message in the binary framing (`[u32 hlen][JSON][u32 n][u64 len,
/// bytes]*`), whatever its frames; used by the in-process app bridge.
pub fn encode_frame(id: String, re: Option<String>, out: &Outgoing) -> Vec<u8> {
    let env = Envelope {
        id,
        re,
        msg: &out.msg,
    };
    let header = serde_json::to_vec(&env).expect("schema types serialise");
    let mut buf = Vec::with_capacity(
        header.len() + 8 + out.frames.iter().map(|f| f.len() + 8).sum::<usize>(),
    );
    buf.extend_from_slice(&(header.len() as u32).to_le_bytes());
    buf.extend_from_slice(&header);
    buf.extend_from_slice(&(out.frames.len() as u32).to_le_bytes());
    for f in &out.frames {
        buf.extend_from_slice(&(f.len() as u64).to_le_bytes());
        buf.extend_from_slice(f);
    }
    buf
}

/// Encode an outgoing message as a WebSocket frame.
pub fn encode(id: String, re: Option<String>, out: &Outgoing) -> Message {
    let env = Envelope {
        id,
        re,
        msg: &out.msg,
    };
    let header = serde_json::to_vec(&env).expect("schema types serialise");
    if out.frames.is_empty() {
        return Message::Text(String::from_utf8(header).expect("JSON is UTF-8").into());
    }
    let mut buf = Vec::with_capacity(
        header.len() + 8 + out.frames.iter().map(|f| f.len() + 8).sum::<usize>(),
    );
    buf.extend_from_slice(&(header.len() as u32).to_le_bytes());
    buf.extend_from_slice(&header);
    buf.extend_from_slice(&(out.frames.len() as u32).to_le_bytes());
    for f in &out.frames {
        buf.extend_from_slice(&(f.len() as u64).to_le_bytes());
        buf.extend_from_slice(f);
    }
    Message::Binary(buf.into())
}

/// Decode a binary frame into its JSON header and arrays.
pub fn decode_binary(buf: &[u8]) -> Option<(serde_json::Value, Vec<Vec<u8>>)> {
    let take = |at: &mut usize, n: usize| -> Option<&[u8]> {
        let s = buf.get(*at..*at + n)?;
        *at += n;
        Some(s)
    };
    let mut at = 0;
    let hl = u32::from_le_bytes(take(&mut at, 4)?.try_into().ok()?) as usize;
    let header = serde_json::from_slice(take(&mut at, hl)?).ok()?;
    let n = u32::from_le_bytes(take(&mut at, 4)?.try_into().ok()?) as usize;
    let mut frames = Vec::with_capacity(n);
    for _ in 0..n {
        let len = u64::from_le_bytes(take(&mut at, 8)?.try_into().ok()?) as usize;
        frames.push(take(&mut at, len)?.to_vec());
    }
    Some((header, frames))
}

fn random_token() -> String {
    // Two ULIDs' worth of randomness is plenty for a same-user local socket.
    format!("{}{}", ulid::Ulid::generate(), ulid::Ulid::generate()).to_lowercase()
}

/// Serve the engine on its socket until the process is stopped.
pub async fn serve(engine: Engine) -> Result<()> {
    serve_shared(Arc::new(Mutex::new(engine))).await
}

/// Serve an engine that is also used elsewhere in this process (e.g. by the MCP server).
pub async fn serve_shared(engine: Arc<Mutex<Engine>>) -> Result<()> {
    serve_all(engine, None, None).await
}

/// Serve on the workspace socket and, for development, also as WebSocket on a local TCP
/// address (`theorize serve --http 127.0.0.1:7357`), so the web UI runs in a browser.
/// Both need the token from `.theorize/engine.token`.
pub async fn serve_all(
    engine: Arc<Mutex<Engine>>,
    http: Option<std::net::SocketAddr>,
    ext: Option<Arc<dyn crate::Extension>>,
) -> Result<()> {
    if let Some(addr) = http
        && !addr.ip().is_loopback()
    {
        return Err(Error::Protocol(format!(
            "{addr} is not a loopback address; the engine only serves this machine"
        )));
    }
    let state = engine
        .lock()
        .expect("engine lock")
        .workspace()
        .ensure_state_dir()?;
    let sock = socket_path(&state);
    let token = random_token();
    write_private(&token_path(&state), &token)?;
    let listener = crate::local::bind(&sock)?;
    set_private(&sock)?;
    // Jupyter kernels attach as hosts on their own socket (the host framing).
    let host_sock = host_socket_path(&state);
    crate::engine::jupyter::serve_host_socket(engine.clone(), host_sock.clone(), token.clone())?;
    set_private(&host_sock)?;
    // Kernels find the socket here (its path may be shortened, like the engine's).
    write_private(
        &state.join("host.socket"),
        &crate::local::describe(&host_sock),
    )?;
    tracing::info!(socket = %sock.display(), "engine listening");
    watch_personal_library(engine.clone());
    if let Some(addr) = http {
        let tcp = tokio::net::TcpListener::bind(addr).await?;
        tracing::info!(%addr, "engine listening (WebSocket over TCP)");
        let engine = engine.clone();
        let token = token.clone();
        let ext = ext.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = tcp.accept().await {
                let engine = engine.clone();
                let token = token.clone();
                let ext = ext.clone();
                tokio::spawn(async move {
                    if let Err(e) = connection(stream, engine, token, ext).await {
                        tracing::debug!("connection ended: {e}");
                    }
                });
            }
        });
    }
    loop {
        let stream = listener.accept().await?;
        let engine = engine.clone();
        let token = token.clone();
        let ext = ext.clone();
        tokio::spawn(async move {
            if let Err(e) = connection(stream, engine, token, ext).await {
                tracing::debug!("connection ended: {e}");
            }
        });
    }
}

/// Look at your library about once a second, so edits saved there (in another window
/// or editor) re-run the open scratchpads that import them. Skips a beat while the
/// engine is busy.
fn watch_personal_library(engine: Arc<Mutex<Engine>>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_millis(1200));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            let engine = engine.clone();
            let polled = tokio::task::spawn_blocking(move || {
                if let Ok(mut e) = engine.try_lock()
                    && let Err(err) = e.poll_library_changes()
                {
                    tracing::debug!("library poll: {err}");
                }
            })
            .await;
            if polled.is_err() {
                return;
            }
        }
    });
}

async fn connection<S>(
    stream: S,
    engine: Arc<Mutex<Engine>>,
    token: String,
    ext: Option<Arc<dyn crate::Extension>>,
) -> Result<()>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let ws = tokio_tungstenite::accept_async(stream)
        .await
        .map_err(|e| Error::Protocol(e.to_string()))?;
    let (mut tx, mut rx) = ws.split();
    let (mut events, interrupter) = {
        let e = engine.lock().expect("engine lock");
        (e.subscribe(), e.interrupter())
    };
    let mut authed = false;
    let mut seq: u64 = 0;
    let mut next_id = move || {
        seq += 1;
        format!("e{seq}")
    };
    loop {
        tokio::select! {
            msg = rx.next() => {
                let Some(msg) = msg else { break };
                let msg = msg.map_err(|e| Error::Protocol(e.to_string()))?;
                let text = match msg {
                    Message::Text(t) => t.to_string(),
                    Message::Close(_) => break,
                    Message::Ping(_) | Message::Pong(_) => continue,
                    _ => {
                        tx.send(encode(next_id(), None, &EngineMsg::Error { message: "expected a text frame".into(), code: "protocol".into() }.into())).await.ok();
                        continue;
                    }
                };
                let env: Envelope<ClientMsg> = match serde_json::from_str(&text) {
                    Ok(e) => e,
                    Err(e) => {
                        tx.send(encode(next_id(), None, &EngineMsg::Error { message: format!("bad message: {e}"), code: "protocol".into() }.into())).await.ok();
                        continue;
                    }
                };
                if !authed {
                    match &env.msg {
                        ClientMsg::Hello { token: Some(t), .. } if *t == token => authed = true,
                        _ => {
                            tx.send(encode(next_id(), Some(env.id), &EngineMsg::Error { message: "say hello with the token from .theorize/engine.token first".into(), code: "auth".into() }.into())).await.ok();
                            break;
                        }
                    }
                }
                // Interrupts can't wait for the engine: it is busy running the cell.
                if let ClientMsg::HostInterrupt { doc } = &env.msg {
                    interrupter.interrupt(doc);
                    tx.send(encode(next_id(), Some(env.id), &EngineMsg::Ok {}.into())).await.map_err(|e| Error::Protocol(e.to_string()))?;
                    continue;
                }
                let reply = {
                    let engine = engine.clone();
                    let ext = ext.clone();
                    let m = env.msg;
                    tokio::task::spawn_blocking(move || {
                        if let Some(r) = ext.as_ref().and_then(|x| x.handle(&m)) {
                            return r;
                        }
                        engine.lock().expect("engine lock").handle(m)
                    })
                    .await
                    .map_err(|e| Error::Protocol(e.to_string()))?
                };
                // Events caused by this request go out before its reply.
                loop {
                    match events.try_recv() {
                        Ok(ev) => tx.send(encode(next_id(), None, &ev)).await.map_err(|e| Error::Protocol(e.to_string()))?,
                        Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    }
                }
                let out = reply.unwrap_or_else(|e| EngineMsg::Error { message: e.to_string(), code: e.code().into() }.into());
                tx.send(encode(next_id(), Some(env.id), &out)).await.map_err(|e| Error::Protocol(e.to_string()))?;
            }
            ev = events.recv(), if authed => {
                match ev {
                    Ok(out) => { tx.send(encode(next_id(), None, &out)).await.map_err(|e| Error::Protocol(e.to_string()))?; }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        tx.send(encode(next_id(), None, &EngineMsg::Error { message: format!("{n} events dropped; resubscribe"), code: "lagged".into() }.into())).await.ok();
                    }
                    Err(_) => break,
                }
            }
        }
    }
    Ok(())
}

fn write_private(path: &Path, contents: &str) -> Result<()> {
    std::fs::write(path, contents)?;
    set_private(path)
}

#[cfg(unix)]
fn set_private(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_private(_: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_frame_round_trip() {
        let out = Outgoing {
            msg: EngineMsg::Ok {},
            frames: vec![Arc::new(vec![1, 2, 3]), Arc::new(vec![])],
        };
        let Message::Binary(b) = encode("e1".into(), Some("7".into()), &out) else {
            panic!()
        };
        let (h, frames) = decode_binary(&b).unwrap();
        assert_eq!(h["type"], "ok");
        assert_eq!(h["re"], "7");
        assert_eq!(frames, vec![vec![1, 2, 3], vec![]]);
    }
}
