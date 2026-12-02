//! `theorize`: the command-line front end to the engine.
//!
//! - `theorize init [DIR]`: make a workspace.
//! - `theorize run DOC`: run a scratchpad headlessly and print its objects and claims.
//! - `theorize check [DOC…]`: run scratchpads and exit non-zero if any claim fails.
//! - `theorize serve`: hold the workspace and serve clients on `.theorize/engine.sock`.

mod agents;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_schema::protocol::DocRef;
use theorize_schema::records::{CellOutput, CheckStatus, ExecStatus, RunStatus};

#[derive(Parser)]
#[command(
    name = "theorize",
    version,
    about = "Theorize: an integrated maths environment"
)]
struct Cli {
    /// Workspace folder (default: the nearest folder with theorize.toml, upward from here).
    #[arg(long, short = 'w', global = true)]
    workspace: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a workspace (theorize.toml and .theorize/).
    Init {
        #[arg(default_value = ".")]
        dir: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    /// Run a scratchpad headlessly and print its objects, params and claims.
    Run {
        doc: PathBuf,
        /// Print the engine's events as JSON lines instead of a summary.
        #[arg(long)]
        json: bool,
    },
    /// Run scratchpads (all of them if none given) and fail if any claim fails.
    Check { docs: Vec<PathBuf> },
    /// Serve the engine on the workspace socket.
    Serve {
        /// Also serve WebSocket on this loopback address (for the web UI in a browser,
        /// during development), e.g. 127.0.0.1:7357.
        #[arg(long)]
        http: Option<std::net::SocketAddr>,
    },
    /// Serve the workspace to an AI agent over MCP (stdio); `mcp install` registers it.
    Mcp(agents::McpArgs),
    /// Review what agents proposed.
    Proposals {
        #[command(subcommand)]
        action: Option<agents::ProposalAction>,
    },
    /// What agents did, newest last.
    Activity {
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// The Python environment that runs Python cells (`status` by default).
    Env {
        #[command(subcommand)]
        action: Option<EnvAction>,
    },
}

#[derive(clap::Subcommand)]
enum EnvAction {
    /// Which interpreter Python cells use, and what it has installed.
    Status,
    /// Create the managed environment for the workspace's `[python] packs` now.
    Install,
}

fn env_command(ws: Workspace, action: Option<EnvAction>) -> Result<ExitCode> {
    use theorize_engine::pyenv;
    let cfg = &ws.config.python;
    let env = match action.unwrap_or(EnvAction::Status) {
        EnvAction::Install => pyenv::ensure(&ws, &mut |m| eprintln!("{m}"))?,
        EnvAction::Status => match pyenv::find(&ws) {
            Some(e) => e,
            None => {
                let (reqs, dir) = pyenv::managed_spec(&cfg.version, &cfg.packs);
                println!("Python: not set up yet (it is created on the first Python run)");
                println!("  packs      {}", cfg.packs.join(", "));
                println!("  installs   {}", reqs.join(" "));
                println!("  into       {}", dir.display());
                println!(
                    "Run `theorize env install` to create it now, or set `[python] executable` in theorize.toml."
                );
                return Ok(ExitCode::SUCCESS);
            }
        },
    };
    println!("Python: {} (from {})", env.python.display(), env.source);
    if !env.requirements.is_empty() {
        println!("  packs      {}", cfg.packs.join(", "));
    }
    let pkg = pyenv::host_package(&ws.ensure_state_dir()?)?;
    let doc = theorize_schema::DocId::new();
    match theorize_engine::hosts::HostProc::spawn(&env, &pkg, &ws.root, &doc) {
        Ok(mut h) => {
            println!("  version    {}", h.info.version);
            for b in &h.info.backends {
                let v = b.version.as_deref().unwrap_or("");
                if b.available {
                    println!("  ✓ {:<8} {v}", b.name);
                } else {
                    println!("  · {:<8} not installed", b.name);
                }
            }
            h.shutdown();
            Ok(ExitCode::SUCCESS)
        }
        Err(e) => {
            println!("  ✗ the host does not start: {e}");
            Ok(ExitCode::from(1))
        }
    }
}

fn workspace_for(w: Option<&Path>) -> Result<Workspace> {
    Ok(match w {
        Some(w) => Workspace::open(w)?,
        None => Workspace::discover(&std::env::current_dir()?)?,
    })
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("THEORIZE_LOG")
                .unwrap_or_else(|_| "warn".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    match real_main() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn real_main() -> Result<ExitCode> {
    let cli = Cli::parse();
    match cli.command {
        Command::Env { action } => env_command(workspace_for(cli.workspace.as_deref())?, action),
        Command::Init { dir, name } => {
            let ws = Workspace::init(&dir, name.as_deref())?;
            println!(
                "Created workspace “{}” in {}",
                ws.meta().name,
                ws.root.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Run { doc, json } => {
            let (ws, rel) = locate(cli.workspace.as_deref(), &doc)?;
            let mut engine = Engine::open(ws)?;
            let events = json.then(|| engine.subscribe());
            let id = engine.open_document(&DocRef::Path { path: rel })?;
            let run = engine.run_document(&id)?;
            if let Some(mut rx) = events {
                while let Ok(ev) = rx.try_recv() {
                    println!("{}", serde_json::to_string(&ev.msg)?);
                }
                return Ok(exit_for(&engine, &id, run.status));
            }
            print_summary(&engine, &id, &run.id)?;
            Ok(exit_for(&engine, &id, run.status))
        }
        Command::Check { docs } => {
            let ws = match &cli.workspace {
                Some(w) => Workspace::open(w)?,
                None => Workspace::discover(&std::env::current_dir()?)?,
            };
            let paths = if docs.is_empty() {
                ws.document_paths()?
            } else {
                docs.iter()
                    .map(|d| relative_to(&ws, d))
                    .collect::<Result<_>>()?
            };
            let mut engine = Engine::open(ws)?;
            let mut failed = 0;
            let mut total = 0;
            for p in paths {
                let id = engine.open_document(&DocRef::Path { path: p.clone() })?;
                let run = engine.run_document(&id)?;
                let checks = engine.checks(&id);
                if checks.is_empty() && run.status == RunStatus::Ok {
                    continue;
                }
                println!("{p}");
                if run.status == RunStatus::Error {
                    println!("  ✗ run failed");
                    failed += 1;
                }
                for c in checks {
                    total += 1;
                    let ok = c.status == CheckStatus::Pass;
                    if !ok {
                        failed += 1;
                    }
                    println!(
                        "  {} {}{}",
                        if ok { "✓" } else { "✗" },
                        c.label,
                        c.message.map(|m| format!(" — {m}")).unwrap_or_default()
                    );
                }
            }
            println!("\n{} claims, {} failing", total, failed);
            Ok(if failed == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Command::Mcp(args) => {
            if let Some(url) = &args.proxy {
                let token = std::env::var("THEORIZE_MCP_TOKEN")
                    .map_err(|_| anyhow::anyhow!("--proxy needs THEORIZE_MCP_TOKEN"))?;
                theorize_agents::proxy::proxy_stdio(url, &token)?;
                return Ok(ExitCode::SUCCESS);
            }
            agents::mcp(workspace_for(cli.workspace.as_deref())?, args)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Proposals { action } => {
            agents::proposals(
                workspace_for(cli.workspace.as_deref())?,
                action.unwrap_or(agents::ProposalAction::List { all: false }),
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Activity { limit } => {
            agents::activity(workspace_for(cli.workspace.as_deref())?, limit)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Serve { http } => {
            let ws = match &cli.workspace {
                Some(w) => Workspace::open(w)?,
                None => Workspace::discover(&std::env::current_dir()?)?,
            };
            let state = ws.state_dir();
            let engine = Engine::open(ws)?;
            eprintln!(
                "Serving on {}",
                theorize_engine::server::socket_path(&state).display()
            );
            if let Some(a) = http {
                eprintln!(
                    "and on ws://{a} (token in {})",
                    state.join("engine.token").display()
                );
            }
            let rt = tokio::runtime::Runtime::new()?;
            let engine = std::sync::Arc::new(std::sync::Mutex::new(engine));
            rt.block_on(async {
                // The agent panel's hub, so clients can start ACP agents on this engine.
                let hub = theorize_agents::AgentHub::start(engine.clone()).await?;
                let ext = hub.extension();
                tokio::select! {
                    r = theorize_engine::server::serve_all(engine, http, Some(ext)) => r.map_err(anyhow::Error::from),
                    _ = tokio::signal::ctrl_c() => Ok(()),
                }
            })?;
            let _ = std::fs::remove_file(theorize_engine::server::socket_path(&state));
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// Find the workspace for a document path and the document's workspace-relative path.
fn locate(ws: Option<&Path>, doc: &Path) -> Result<(Workspace, String)> {
    let abs = doc
        .canonicalize()
        .with_context(|| format!("no such file {}", doc.display()))?;
    let ws = match ws {
        Some(w) => Workspace::open(w)?,
        None => Workspace::discover(&abs)?,
    };
    let rel = relative_to(&ws, &abs)?;
    Ok((ws, rel))
}

fn relative_to(ws: &Workspace, doc: &Path) -> Result<String> {
    let abs = doc
        .canonicalize()
        .with_context(|| format!("no such file {}", doc.display()))?;
    match ws.relative(&abs) {
        Some(r) => Ok(r),
        None => bail!(
            "{} is not inside the workspace {}",
            doc.display(),
            ws.root.display()
        ),
    }
}

fn exit_for(engine: &Engine, id: &theorize_schema::DocId, status: RunStatus) -> ExitCode {
    let failing = engine
        .checks(id)
        .iter()
        .any(|c| c.status != CheckStatus::Pass);
    if status == RunStatus::Ok && !failing {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn print_summary(
    engine: &Engine,
    id: &theorize_schema::DocId,
    run: &theorize_schema::RunId,
) -> Result<()> {
    let doc = engine.document(id).context("document vanished")?;
    println!("{} ({})", doc.title, doc.path);
    for d in engine.diagnostics(id) {
        println!("  ! {}", d.message);
    }
    for e in engine.records().executions(run)? {
        let mark = match e.status {
            ExecStatus::Ok => "✓",
            ExecStatus::Error => "✗",
            ExecStatus::Skipped => "–",
            _ => "·",
        };
        println!("\n{mark} cell {} ({:.1} ms)", e.cell, e.duration_ms);
        for o in &e.outputs {
            match o {
                CellOutput::Text { text, .. } => println!("    {text}"),
                CellOutput::Value { repr, .. } => println!("    = {repr}"),
                CellOutput::Error { error } => {
                    println!("    {}: {}", error.name, error.message);
                    if let Some(h) = &error.hint {
                        println!("    hint: {h}");
                    }
                }
                CellOutput::Check { .. } | CellOutput::Rich { .. } => {}
            }
        }
    }
    let params = engine.params(id);
    if !params.is_empty() {
        println!("\nParams");
        for p in params {
            println!("  {:<10} = {}", p.name, serde_json::to_string(&p.value)?);
        }
    }
    let objects = engine.objects(id);
    if !objects.is_empty() {
        println!("\nObjects");
        for o in objects {
            println!(
                "  {:<10} {:<16} {}",
                o.names.join(", "),
                o.ty.name,
                o.summary
            );
            for f in o.facts.iter().take(6) {
                println!("  {:<10}   {} = {}", "", f.label, fmt_value(&f.value));
            }
        }
    }
    let checks = engine.checks(id);
    if !checks.is_empty() {
        println!("\nClaims");
        for c in checks {
            let mark = match c.status {
                CheckStatus::Pass => "✓",
                CheckStatus::Fail => "✗",
                CheckStatus::Error => "!",
                CheckStatus::Stale => "~",
            };
            let detail = match (&c.lhs, &c.rhs) {
                (Some(l), Some(r)) => format!("  ({l} vs {r})"),
                _ => String::new(),
            };
            println!(
                "  {mark} {}{detail}{}",
                c.label,
                c.message.map(|m| format!(" — {m}")).unwrap_or_default()
            );
        }
    }
    Ok(())
}

fn fmt_value(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
