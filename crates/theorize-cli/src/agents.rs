//! Agent commands: `theorize mcp`, `theorize mcp install`, `theorize proposals`,
//! `theorize activity`.

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand, ValueEnum};
use futures_util::{SinkExt, StreamExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_schema::agents::{
    EditPermission, Permissions, Proposal, ProposalStatus, RunPermission,
};
use theorize_schema::protocol::{ClientMsg, Decision, EngineMsg, Envelope};
use theorize_schema::records::Actor;
use tokio_tungstenite::tungstenite::Message;

#[derive(Args)]
pub struct McpArgs {
    #[command(subcommand)]
    pub action: Option<McpAction>,
    /// Edits by agents: never, propose (reviewed by you) or direct. Default: theorize.toml [agents].
    #[arg(long, value_enum)]
    pub edit: Option<EditArg>,
    /// Running host code (Python): never, ask or allowed. Default: theorize.toml [agents].
    #[arg(long, value_enum)]
    pub run: Option<RunArg>,
    /// Don't serve the workspace socket (the app and `theorize proposals` attach through it).
    #[arg(long)]
    pub no_socket: bool,
    /// Relay MCP over stdio to the app's MCP endpoint at this URL (token from
    /// THEORIZE_MCP_TOKEN); the app uses this for agents without HTTP MCP.
    #[arg(long, value_name = "URL")]
    pub proxy: Option<String>,
}

#[derive(Subcommand)]
pub enum McpAction {
    /// Register Theorize as an MCP server with an agent.
    Install {
        #[arg(long, value_enum, default_value = "claude-code")]
        client: InstallClient,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum InstallClient {
    /// `.mcp.json` in the workspace (Claude Code project scope).
    ClaudeCode,
    /// Claude Desktop's config file.
    ClaudeDesktop,
    /// Print the configuration only.
    Print,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum EditArg {
    Never,
    Propose,
    Direct,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum RunArg {
    Never,
    Ask,
    Allowed,
}

pub fn mcp(ws: Workspace, args: McpArgs) -> Result<()> {
    if let Some(McpAction::Install { client }) = args.action {
        return install(&ws, client);
    }
    let mut perms: Permissions = ws.config.agents.clone();
    if let Some(e) = args.edit {
        perms.edit = match e {
            EditArg::Never => EditPermission::Never,
            EditArg::Propose => EditPermission::Propose,
            EditArg::Direct => EditPermission::Direct,
        };
    }
    if let Some(r) = args.run {
        perms.run = match r {
            RunArg::Never => RunPermission::Never,
            RunArg::Ask => RunPermission::Ask,
            RunArg::Allowed => RunPermission::Allowed,
        };
    }
    let state = ws.state_dir();
    let engine = Engine::open(ws).context("opening the workspace (is another engine running? `theorize mcp` needs the workspace to itself for now)")?;
    let engine = Arc::new(Mutex::new(engine));
    let rt = tokio::runtime::Runtime::new()?;
    if !args.no_socket {
        let shared = engine.clone();
        rt.spawn(async move {
            if let Err(e) = theorize_engine::server::serve_shared(shared).await {
                eprintln!("theorize: socket server stopped: {e}");
            }
        });
    }
    let mut server = theorize_mcp::McpServer::new(engine, Some(perms));
    let res = server.run_stdio();
    server.close();
    let _ = std::fs::remove_file(theorize_engine::server::socket_path(&state));
    drop(rt);
    Ok(res?)
}

fn install(ws: &Workspace, client: InstallClient) -> Result<()> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let entry = serde_json::json!({
        "type": "stdio",
        "command": exe.display().to_string(),
        "args": ["mcp", "-w", ws.root.display().to_string()],
    });
    let (path, name) = match client {
        InstallClient::Print => {
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({ "mcpServers": { "theorize": entry } })
                )?
            );
            return Ok(());
        }
        InstallClient::ClaudeCode => (ws.root.join(".mcp.json"), "theorize".to_owned()),
        InstallClient::ClaudeDesktop => {
            let home = theorize_engine::pyenv::home_dir().context("no home folder")?;
            let dir = if cfg!(windows) {
                std::env::var_os("APPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| home.join("AppData/Roaming"))
            } else if cfg!(target_os = "macos") {
                home.join("Library/Application Support")
            } else {
                home.join(".config")
            };
            let p = dir.join("Claude/claude_desktop_config.json");
            (p, format!("theorize-{}", ws.meta().name))
        }
    };
    merge_server(&path, &name, entry)?;
    println!("Added MCP server “{name}” to {}", path.display());
    if matches!(client, InstallClient::ClaudeCode) {
        println!(
            "Start Claude Code in {} and approve the project server when asked.",
            ws.root.display()
        );
    } else {
        println!("Restart Claude Desktop to pick it up.");
    }
    Ok(())
}

/// Add or replace `mcpServers.<name>` in a JSON config file, keeping everything else.
fn merge_server(path: &Path, name: &str, entry: serde_json::Value) -> Result<()> {
    let mut cfg: serde_json::Value = match std::fs::read_to_string(path) {
        Ok(t) if !t.trim().is_empty() => serde_json::from_str(&t)
            .with_context(|| format!("{} is not valid JSON; not touching it", path.display()))?,
        _ => serde_json::json!({}),
    };
    if !cfg.is_object() {
        bail!("{} is not a JSON object; not touching it", path.display());
    }
    let servers = cfg
        .as_object_mut()
        .expect("object")
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}));
    let Some(servers) = servers.as_object_mut() else {
        bail!("`mcpServers` in {} is not an object", path.display())
    };
    servers.insert(name.to_owned(), entry);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&cfg)? + "\n")?;
    Ok(())
}

// ── reviewing agent work ─────────────────────────────────────────────────────

#[derive(Subcommand)]
pub enum ProposalAction {
    /// List proposals (open ones unless --all).
    List {
        #[arg(long)]
        all: bool,
    },
    /// Show a proposal's hunks and preview.
    Show { id: String },
    /// Accept a proposal (or some hunks: --hunks 0,2).
    Accept {
        id: String,
        #[arg(long, value_delimiter = ',')]
        hunks: Option<Vec<usize>>,
    },
    /// Reject a proposal (or some hunks).
    Reject {
        id: String,
        #[arg(long, value_delimiter = ',')]
        hunks: Option<Vec<usize>>,
    },
}

/// Send messages to the running engine over its socket, or `None` if none is running.
fn attached(ws: &Workspace, msgs: Vec<ClientMsg>) -> Result<Option<Vec<EngineMsg>>> {
    let state = ws.state_dir();
    let sock = theorize_engine::server::socket_path(&state);
    let Ok(token) = std::fs::read_to_string(theorize_engine::server::token_path(&state)) else {
        return Ok(None);
    };
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async move {
        let Ok(stream) = theorize_engine::local::connect(&sock).await else {
            return Ok(None);
        };
        let (mut ws, _) = tokio_tungstenite::client_async("ws://localhost/", stream).await?;
        let mut all = vec![ClientMsg::Hello {
            protocol: theorize_schema::PROTOCOL_VERSION,
            client: "theorize-cli".into(),
            token: Some(token),
        }];
        all.extend(msgs);
        let mut replies = Vec::new();
        for (i, m) in all.into_iter().enumerate() {
            let id = format!("cli{i}");
            ws.send(Message::Text(
                serde_json::to_string(&Envelope {
                    id: id.clone(),
                    re: None,
                    msg: m,
                })?
                .into(),
            ))
            .await?;
            loop {
                let Some(msg) = ws.next().await else {
                    bail!("the engine closed the connection")
                };
                let Message::Text(t) = msg? else { continue };
                let env: Envelope<EngineMsg> = serde_json::from_str(&t)?;
                if env.re.as_deref() == Some(id.as_str()) {
                    if let EngineMsg::Error { message, .. } = &env.msg {
                        bail!("{message}");
                    }
                    if i > 0 {
                        replies.push(env.msg);
                    }
                    break;
                }
            }
        }
        Ok(Some(replies))
    })
}

/// Run one request against the running engine, or a local one if none is running.
fn request(ws: &Workspace, msg: ClientMsg) -> Result<EngineMsg> {
    if let Some(mut r) = attached(ws, vec![msg.clone()])? {
        return r.pop().context("no reply");
    }
    let mut engine = Engine::open(ws.clone())?;
    engine.set_actor(Actor::User, theorize_schema::records::Via::Cli);
    Ok(engine.handle(msg)?.msg)
}

pub fn proposals(ws: Workspace, action: ProposalAction) -> Result<()> {
    let parse = |id: &str| theorize_schema::ProposalId::parse(id).map_err(anyhow::Error::from);
    match action {
        ProposalAction::List { all } => {
            let EngineMsg::ProposalListMsg { proposals } =
                request(&ws, ClientMsg::ProposalList { doc: None, all })?
            else {
                bail!("unexpected reply")
            };
            if proposals.is_empty() {
                println!("No {}proposals.", if all { "" } else { "open " });
            }
            for p in proposals {
                println!(
                    "{}  {:<18} {}  — {} ({} hunk(s), {})",
                    p.id,
                    format!("{:?}", p.status),
                    p.summary,
                    p.agent,
                    p.hunks.len(),
                    short_time(&p.created)
                );
            }
        }
        ProposalAction::Show { id } => {
            let EngineMsg::ProposalListMsg { proposals } = request(
                &ws,
                ClientMsg::ProposalList {
                    doc: None,
                    all: true,
                },
            )?
            else {
                bail!("unexpected reply")
            };
            let p = proposals
                .into_iter()
                .find(|p| p.id.as_str() == id)
                .with_context(|| format!("no proposal {id}"))?;
            show(&p);
        }
        ProposalAction::Accept { id, hunks } => decide(&ws, parse(&id)?, Decision::Accept, hunks)?,
        ProposalAction::Reject { id, hunks } => decide(&ws, parse(&id)?, Decision::Reject, hunks)?,
    }
    Ok(())
}

fn decide(
    ws: &Workspace,
    id: theorize_schema::ProposalId,
    decision: Decision,
    hunks: Option<Vec<usize>>,
) -> Result<()> {
    let EngineMsg::ProposalUpdate { proposal } = request(
        ws,
        ClientMsg::ProposalDecide {
            proposal: id,
            decision,
            hunks,
        },
    )?
    else {
        bail!("unexpected reply")
    };
    let what = match proposal.status {
        ProposalStatus::Accepted => "Accepted and applied",
        ProposalStatus::PartiallyAccepted => "Partly accepted",
        ProposalStatus::Rejected => "Rejected",
        ProposalStatus::Open => "Recorded; some hunks are still undecided",
        ProposalStatus::Stale => "Stale",
    };
    println!("{what}: {}", proposal.summary);
    Ok(())
}

fn show(p: &Proposal) {
    println!(
        "{} — {:?}\n{}\nby {} at {}",
        p.id,
        p.status,
        p.summary,
        p.agent,
        short_time(&p.created)
    );
    if let Some(r) = &p.rationale {
        println!("\n{r}");
    }
    for (i, h) in p.hunks.iter().enumerate() {
        println!(
            "\n── hunk {i}{}",
            match h.decided {
                Some(true) => " (accepted)",
                Some(false) => " (rejected)",
                None => "",
            }
        );
        for l in h.before.lines() {
            println!("\x1b[31m- {l}\x1b[0m");
        }
        for l in h.edit.text.lines() {
            println!("\x1b[32m+ {l}\x1b[0m");
        }
    }
    if !p.preview.checks.is_empty() {
        println!("\nClaims with this change:");
        for c in &p.preview.checks {
            println!(
                "  {} {}",
                if c.status == theorize_schema::records::CheckStatus::Pass {
                    "✓"
                } else {
                    "✗"
                },
                c.label
            );
        }
    }
    for e in &p.preview.errors {
        println!("  ! {e}");
    }
}

pub fn activity(ws: Workspace, limit: u32) -> Result<()> {
    let EngineMsg::ActivityListMsg { activity } = request(
        &ws,
        ClientMsg::ActivityList {
            session: None,
            limit,
        },
    )?
    else {
        bail!("unexpected reply")
    };
    for a in activity.iter().rev() {
        let who = match &a.actor {
            Actor::User => "you".to_owned(),
            Actor::Agent { name, .. } => name.clone(),
        };
        println!(
            "{}  {:<14} {:<18} {}",
            short_time(&a.at),
            who,
            a.tool,
            compact(&a.detail)
        );
    }
    Ok(())
}

fn short_time(t: &str) -> String {
    t.get(..19).unwrap_or(t).replace('T', " ")
}

fn compact(v: &serde_json::Value) -> String {
    let s = v.to_string();
    if s.len() > 90 {
        format!("{}…", &s[..s.floor_char_boundary(90)])
    } else {
        s
    }
}
