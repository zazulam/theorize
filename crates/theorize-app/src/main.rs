// No console window behind the app on Windows (release builds).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! The Theorize desktop app: one window per workspace, the engine in-process
//! (technical design §6.4), the web UI in the WebView.
//!
//! Bridge:
//! - `engine_request(msg)`: one client message (`{type, id, …}`); the reply comes back as
//!   raw bytes in the engine's binary framing, events it caused go out first;
//! - `engine_subscribe(channel)`: every engine event, as raw frames;
//! - `engine_interrupt(doc)`: interrupts a running cell without the engine lock.
//!
//! The engine also serves the workspace socket, so `theorize mcp`, `theorize proposals`
//! and agents in a terminal attach to the same engine.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod launcher;

use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::ipc::{Channel, InvokeResponseBody, Response};
use tauri::{Manager, State};
use theorize_engine::server::encode_frame;
use theorize_engine::workspace::Workspace;
use theorize_engine::{Engine, Outgoing};
use theorize_schema::protocol::{ClientMsg, EngineMsg, Envelope};

/// The open workspace of this window.
#[derive(Default)]
pub struct Session {
    inner: Mutex<Option<Open>>,
}

struct Open {
    engine: Arc<Mutex<Engine>>,
    /// The agent panel's hub (`agent.*` messages), once started.
    agents: Option<Arc<theorize_agents::AgentHub>>,
    interrupter: theorize_engine::hosts::Interrupter,
    root: std::path::PathBuf,
    name: String,
}

#[derive(Serialize)]
pub struct Opened {
    name: String,
    root: String,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Open a workspace folder in this window.
#[tauri::command]
async fn engine_open(
    session: State<'_, Session>,
    app: tauri::AppHandle,
    path: String,
) -> Result<Opened, String> {
    let p = std::path::PathBuf::from(path);
    let opened = tauri::async_runtime::spawn_blocking(move || open_workspace(&p))
        .await
        .map_err(err)??;
    Ok(install(&session, &app, opened).await)
}

/// Open a workspace and its engine (blocking: takes the lock, opens records).
fn open_workspace(path: &std::path::Path) -> Result<Open, String> {
    let ws = Workspace::open(path).map_err(err)?;
    let root = ws.root.clone();
    let name = ws.meta().name.clone();
    let engine = Engine::open(ws).map_err(|e| match e {
        theorize_engine::Error::Locked(pid) => format!(
            "another Theorize engine (pid {pid}) already has this workspace open, e.g. `theorize mcp` or `theorize serve`. Close it and try again."
        ),
        e => e.to_string(),
    })?;
    let interrupter = engine.interrupter();
    Ok(Open {
        engine: Arc::new(Mutex::new(engine)),
        agents: None,
        interrupter,
        root,
        name,
    })
}

/// Make `o` this window's workspace; start the agent hub; serve the workspace socket
/// for the CLI and agents.
async fn install(session: &Session, app: &tauri::AppHandle, mut o: Open) -> Opened {
    let hub = match theorize_agents::AgentHub::start(o.engine.clone()).await {
        Ok(h) => Some(h),
        Err(e) => {
            tracing::warn!("agent panel unavailable: {e}");
            None
        }
    };
    let ext = hub.as_ref().map(|h| h.extension());
    o.agents = hub;
    let shared = o.engine.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = theorize_engine::server::serve_all(shared, None, ext).await {
            tracing::warn!("workspace socket: {e}");
        }
    });
    launcher::remember(app, &o.root, &o.name);
    let opened = Opened {
        name: o.name.clone(),
        root: o.root.display().to_string(),
    };
    if let Ok(mut slot) = session.inner.lock() {
        if let Some(old) = slot.take().and_then(|x| x.agents) {
            old.stop_all();
        }
        *slot = Some(o);
    }
    opened
}

type Current = (
    Arc<Mutex<Engine>>,
    theorize_engine::hosts::Interrupter,
    Option<Arc<dyn theorize_engine::Extension>>,
);

fn current(session: &Session) -> Result<Current, String> {
    let slot = session.inner.lock().map_err(err)?;
    let o = slot.as_ref().ok_or("no workspace is open")?;
    Ok((
        o.engine.clone(),
        o.interrupter.clone(),
        o.agents.as_ref().map(|h| h.extension()),
    ))
}

/// The open workspace, if any (for reloads of the web UI).
#[tauri::command]
fn engine_current(session: State<'_, Session>) -> Option<Opened> {
    let slot = session.inner.lock().ok()?;
    slot.as_ref().map(|o| Opened {
        name: o.name.clone(),
        root: o.root.display().to_string(),
    })
}

/// One client message; the reply in binary framing.
#[tauri::command]
async fn engine_request(
    session: State<'_, Session>,
    msg: serde_json::Value,
) -> Result<Response, String> {
    let (engine, interrupter, ext) = current(&session)?;
    let env: Envelope<ClientMsg> =
        serde_json::from_value(msg).map_err(|e| format!("bad message: {e}"))?;
    let id = env.id.clone();
    tracing::debug!(id = %id, "request {}", serde_json::to_value(&env.msg).ok().and_then(|v| v.get("type").and_then(|t| t.as_str()).map(str::to_owned)).unwrap_or_default());
    if let ClientMsg::HostInterrupt { doc } = &env.msg {
        interrupter.interrupt(doc);
        return Ok(Response::new(encode_frame(
            "r".into(),
            Some(id),
            &EngineMsg::Ok {}.into(),
        )));
    }
    let out: Outgoing = tauri::async_runtime::spawn_blocking(move || {
        let reply = match ext.as_ref().and_then(|x| x.handle(&env.msg)) {
            Some(r) => r,
            None => engine
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .handle(env.msg),
        };
        reply.unwrap_or_else(|e| {
            EngineMsg::Error {
                message: e.to_string(),
                code: e.code().into(),
            }
            .into()
        })
    })
    .await
    .map_err(err)?;
    Ok(Response::new(encode_frame("r".into(), Some(id), &out)))
}

/// Forward every engine event to the web UI.
#[tauri::command]
fn engine_subscribe(
    session: State<'_, Session>,
    channel: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    let (engine, _, _) = current(&session)?;
    let mut rx = engine.lock().map_err(err)?.subscribe();
    tauri::async_runtime::spawn(async move {
        let mut seq: u64 = 0;
        loop {
            match rx.recv().await {
                Ok(out) => {
                    seq += 1;
                    let bytes = encode_frame(format!("e{seq}"), None, &out);
                    if channel.send(InvokeResponseBody::Raw(bytes)).is_err() {
                        break; // the page went away
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });
    Ok(())
}

/// Interrupt a document's running cell (works while the engine is busy).
#[tauri::command]
fn engine_interrupt(session: State<'_, Session>, doc: String) -> Result<(), String> {
    let (_, interrupter, _) = current(&session)?;
    let doc = theorize_schema::DocId::parse(&doc).map_err(err)?;
    interrupter.interrupt(&doc);
    Ok(())
}

/// Close the workspace (back to the launcher).
#[tauri::command]
fn engine_close(session: State<'_, Session>) -> Result<(), String> {
    let mut slot = session.inner.lock().map_err(err)?;
    if let Some(h) = slot.take().and_then(|o| o.agents) {
        h.stop_all();
    }
    Ok(())
}

/// Show a file of the open workspace in Finder / Explorer / the file manager. `path` is
/// workspace-relative (as `doc.exported` gives it); anything outside the workspace is refused.
#[tauri::command]
fn reveal_path(session: State<'_, Session>, path: String) -> Result<(), String> {
    let root = {
        let slot = session.inner.lock().map_err(err)?;
        slot.as_ref().ok_or("no workspace is open")?.root.clone()
    };
    let root = root.canonicalize().map_err(err)?;
    let abs = root
        .join(&path)
        .canonicalize()
        .map_err(|e| format!("{path}: {e}"))?;
    if !abs.starts_with(&root) {
        return Err(format!("{path} is outside the workspace"));
    }
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg("-R").arg(&abs);
        c
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        c.arg(format!("/select,{}", abs.display()));
        c
    } else {
        // No portable "select this file"; open its folder.
        let mut c = std::process::Command::new("xdg-open");
        c.arg(abs.parent().unwrap_or(&root));
        c
    };
    cmd.spawn().map(|_| ()).map_err(err)
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("THEORIZE_LOG")
                .unwrap_or_else(|_| "warn".into()),
        )
        .init();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Session::default())
        .setup(|app| {
            // `theorize-app <folder>` opens that workspace at once.
            if let Some(path) = std::env::args().nth(1).filter(|a| !a.starts_with('-')) {
                match open_workspace(std::path::Path::new(&path)) {
                    Ok(o) => {
                        let session = app.state::<Session>();
                        tauri::async_runtime::block_on(install(&session, app.handle(), o));
                    }
                    Err(e) => tracing::error!("can't open {path}: {e}"),
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            engine_open,
            engine_current,
            engine_request,
            engine_subscribe,
            engine_interrupt,
            engine_close,
            reveal_path,
            launcher::recent_workspaces,
            launcher::create_workspace,
            launcher::create_example,
            launcher::create_lessons,
            launcher::lesson_original,
            launcher::python_status,
            launcher::python_install,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Theorize");
}
