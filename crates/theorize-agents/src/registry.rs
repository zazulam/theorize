//! Agents the panel can start: built-in ACP agents found on this machine, plus `[[acp]]`
//! entries in `theorize.toml`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use theorize_schema::agents::{AcpAgent, AgentInfo};
use theorize_schema::workspace::WorkspaceFile;

/// How to start one agent.
#[derive(Debug, Clone)]
pub struct AgentSpec {
    pub id: String,
    pub name: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub available: bool,
    pub note: Option<String>,
}

impl AgentSpec {
    pub fn info(&self) -> AgentInfo {
        AgentInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            command: std::iter::once(self.program.display().to_string())
                .chain(self.args.iter().cloned())
                .collect::<Vec<_>>()
                .join(" "),
            available: self.available,
            note: self.note.clone(),
        }
    }
}

/// The user's login-shell PATH (apps started from Finder get a minimal one).
pub fn user_path() -> &'static str {
    static P: OnceLock<String> = OnceLock::new();
    P.get_or_init(|| {
        let base = std::env::var("PATH").unwrap_or_default();
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
        let from_shell = std::process::Command::new(shell)
            .args(["-lc", "printf '__THEORIZE_PATH__%s' \"$PATH\""])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()
            .and_then(|o| {
                let s = String::from_utf8_lossy(&o.stdout).to_string();
                s.rsplit_once("__THEORIZE_PATH__")
                    .map(|(_, p)| p.trim().to_owned())
            })
            .unwrap_or_default();
        let mut parts: Vec<String> = Vec::new();
        for p in from_shell
            .split(':')
            .chain(base.split(':'))
            .chain(["/opt/homebrew/bin", "/usr/local/bin"])
        {
            if !p.is_empty() && !parts.iter().any(|x| x == p) {
                parts.push(p.to_owned());
            }
        }
        parts.join(":")
    })
}

pub fn which(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        let p = PathBuf::from(name);
        return p.is_file().then_some(p);
    }
    user_path()
        .split(':')
        .map(|d| Path::new(d).join(name))
        .find(|c| c.is_file())
}

/// Every agent the panel offers for this workspace, built-ins first.
pub fn agents(config: &WorkspaceFile) -> Vec<AgentSpec> {
    let npx = which("npx");
    let mut out = Vec::new();
    let builtin = |id: &str, name: &str, needs: Option<&str>, pkg: &str, note: &str| {
        let has_tool = needs.is_none_or(|n| which(n).is_some());
        AgentSpec {
            id: id.into(),
            name: name.into(),
            program: npx.clone().unwrap_or_else(|| PathBuf::from("npx")),
            args: vec!["-y".into(), pkg.into()],
            env: vec![],
            available: npx.is_some() && has_tool,
            note: Some(if npx.is_none() {
                "needs Node.js (npx)".into()
            } else if !has_tool {
                format!("needs `{}` installed and signed in", needs.unwrap_or(""))
            } else {
                note.into()
            }),
        }
    };
    out.push(builtin(
        "claude",
        "Claude Code",
        Some("claude"),
        "@agentclientprotocol/claude-agent-acp",
        "uses your Claude Code sign-in",
    ));
    out.push(builtin(
        "codex",
        "Codex",
        Some("codex"),
        "@zed-industries/codex-acp",
        "uses your Codex sign-in",
    ));
    let gemini = which("gemini");
    out.push(AgentSpec {
        id: "gemini".into(),
        name: "Gemini CLI".into(),
        program: gemini.clone().unwrap_or_else(|| PathBuf::from("gemini")),
        args: vec!["--experimental-acp".into()],
        env: vec![],
        available: gemini.is_some(),
        note: Some(if gemini.is_some() {
            "uses your Gemini sign-in".into()
        } else {
            "needs `gemini` installed".into()
        }),
    });
    for a in &config.acp {
        out.push(custom(a));
    }
    out
}

fn custom(a: &AcpAgent) -> AgentSpec {
    let program = which(&a.command).unwrap_or_else(|| PathBuf::from(&a.command));
    let available = program.is_file();
    AgentSpec {
        id: format!("custom:{}", a.name),
        name: a.name.clone(),
        program,
        args: a.args.clone(),
        env: a.env.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        available,
        note: Some(if available {
            "from theorize.toml".into()
        } else {
            format!("`{}` not found", a.command)
        }),
    }
}
