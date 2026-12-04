//! Python environments for hosts (technical design §10).
//!
//! The engine itself needs no Python. When a document first runs a Python cell, the
//! engine finds an interpreter, in this order:
//! 1. `THEORIZE_PYTHON` (an interpreter path), for development and tests;
//! 2. `[python] executable` in `theorize.toml` (an existing environment, e.g. conda);
//! 3. a **managed environment**: created with `uv` from the workspace's packs, stored in
//!    the app data folder and keyed by a hash of what it contains, so workspaces with the
//!    same packs share one install.
//!
//! The host package (`theorize`) is not installed into the environment: its sources are
//! embedded in the engine, written to `.theorize/host/`, and put on `PYTHONPATH`, so any environment with NumPy works
//! and the host always matches the engine.

use crate::error::{Error, Result};
use crate::workspace::Workspace;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The host package's sources, embedded at build time.
pub const HOST_FILES: &[(&str, &str)] = &[
    (
        "theorize/__init__.py",
        include_str!("../../../python/theorize/__init__.py"),
    ),
    (
        "theorize/_wire.py",
        include_str!("../../../python/theorize/_wire.py"),
    ),
    (
        "theorize/_params.py",
        include_str!("../../../python/theorize/_params.py"),
    ),
    (
        "theorize/_trace.py",
        include_str!("../../../python/theorize/_trace.py"),
    ),
    (
        "theorize/_host_api.py",
        include_str!("../../../python/theorize/_host_api.py"),
    ),
    (
        "theorize/objects.py",
        include_str!("../../../python/theorize/objects.py"),
    ),
    (
        "theorize/numeric.py",
        include_str!("../../../python/theorize/numeric.py"),
    ),
    (
        "theorize/algebra.py",
        include_str!("../../../python/theorize/algebra.py"),
    ),
    (
        "theorize/jupyter.py",
        include_str!("../../../python/theorize/jupyter.py"),
    ),
    (
        "theorize/boost.py",
        include_str!("../../../python/theorize/boost.py"),
    ),
    (
        "theorize/ml.py",
        include_str!("../../../python/theorize/ml.py"),
    ),
    (
        "theorize/host.py",
        include_str!("../../../python/theorize/host.py"),
    ),
];

/// PyPI requirements for each pack.
pub fn pack_requirements(pack: &str) -> Vec<String> {
    let v: &[&str] = match pack {
        "core" => &["numpy", "sympy", "python-flint"],
        "torch" => &["torch"],
        "jax" => &["jax"],
        "sage" => SAGE_PACK,
        "umap" => &["umap-learn"],
        "jupyter" => &["ipykernel"],
        // Gradient boosting and tree ensembles (th.Ensemble; the course of that name).
        "boost" => &["scikit-learn", "xgboost", "lightgbm"],
        // Anything else is a PyPI requirement as written (`"scipy>=1.13"`).
        other => return vec![other.to_owned()],
    };
    v.iter().map(|s| s.to_string()).collect()
}

/// The `sage` pack: passagemath's modular distributions (the P2 spike's verdict: wheels
/// for macOS arm64 that sit beside torch). Not `passagemath-standard`: its symbolics
/// piece crashes Singular's Gröbner bases when loaded together.
pub const SAGE_PACK: &[&str] = &[
    "passagemath-gap",
    "passagemath-pari",
    "passagemath-flint",
    "passagemath-singular",
    "passagemath-repl",
];

/// A resolved interpreter for a workspace.
#[derive(Debug, Clone)]
pub struct PythonEnv {
    pub python: PathBuf,
    /// Where it came from: "THEORIZE_PYTHON", "theorize.toml", or "managed".
    pub source: &'static str,
    /// For managed environments, the requirements it was built from.
    pub requirements: Vec<String>,
    /// For managed environments, its folder.
    pub dir: Option<PathBuf>,
}

/// The user's home folder (`HOME`, or `USERPROFILE` on Windows).
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// The app data folder (`THEORIZE_DATA_DIR` overrides): Application Support on macOS,
/// `%LOCALAPPDATA%` on Windows, the XDG data folder elsewhere.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("THEORIZE_DATA_DIR") {
        return PathBuf::from(d);
    }
    let home = home_dir().unwrap_or_else(std::env::temp_dir);
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Local"))
            .join("theorize")
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support/theorize")
    } else if let Some(x) = std::env::var_os("XDG_DATA_HOME") {
        PathBuf::from(x).join("theorize")
    } else {
        home.join(".local/share/theorize")
    }
}

/// Requirements and folder of the managed environment for these settings.
pub fn managed_spec(version: &str, packs: &[String]) -> (Vec<String>, PathBuf) {
    let mut reqs: Vec<String> = packs.iter().flat_map(|p| pack_requirements(p)).collect();
    // The host itself needs NumPy whatever the packs say.
    if !reqs.iter().any(|r| r == "numpy") {
        reqs.push("numpy".into());
    }
    reqs.sort();
    reqs.dedup();
    let mut h = Sha256::new();
    h.update(format!("python={version}\n"));
    for r in &reqs {
        h.update(r);
        h.update("\n");
    }
    let key = hex::encode(h.finalize());
    (reqs, data_dir().join("envs").join(&key[..16]))
}

/// The interpreter inside a virtual environment (`bin/python`, or `Scripts\python.exe` on Windows).
pub fn venv_python(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        dir.join("Scripts/python.exe")
    } else {
        dir.join("bin/python")
    }
}

const READY: &str = ".theorize-ready";

/// Find the interpreter for `ws` without installing anything; `None` when the managed
/// environment doesn't exist yet.
pub fn find(ws: &Workspace) -> Option<PythonEnv> {
    if let Some(p) = std::env::var_os("THEORIZE_PYTHON") {
        return Some(PythonEnv {
            python: PathBuf::from(p),
            source: "THEORIZE_PYTHON",
            requirements: vec![],
            dir: None,
        });
    }
    let cfg = &ws.config.python;
    if let Some(exe) = &cfg.executable {
        let p = PathBuf::from(exe);
        let p = if p.is_absolute() { p } else { ws.root.join(p) };
        return Some(PythonEnv {
            python: p,
            source: "theorize.toml",
            requirements: vec![],
            dir: None,
        });
    }
    let (reqs, dir) = managed_spec(&cfg.version, &cfg.packs);
    if dir.join(READY).exists() {
        record_user(&dir, &ws.root);
    }
    dir.join(READY).exists().then(|| PythonEnv {
        python: venv_python(&dir),
        source: "managed",
        requirements: reqs,
        dir: Some(dir),
    })
}

/// Find the interpreter, creating the managed environment if needed. `progress` gets
/// one line per step (installs can take a while the first time).
pub fn ensure(ws: &Workspace, progress: &mut dyn FnMut(&str)) -> Result<PythonEnv> {
    if let Some(e) = find(ws) {
        return Ok(e);
    }
    let cfg = &ws.config.python;
    let (reqs, dir) = managed_spec(&cfg.version, &cfg.packs);
    let uv = find_uv().ok_or_else(|| {
        Error::Host(
            "Python cells need an environment, and `uv` was not found to create one. Install uv (https://docs.astral.sh/uv/), or set `[python] executable = \"/path/to/python\"` in theorize.toml".into(),
        )
    })?;
    std::fs::create_dir_all(&dir)?;
    progress(&format!(
        "setting up Python {} with {} (once; shared by workspaces with the same packs)…",
        cfg.version,
        reqs.join(", ")
    ));
    run(Command::new(&uv)
        .args([
            "venv",
            "--quiet",
            "--allow-existing",
            "--python",
            &cfg.version,
        ])
        .arg(&dir))?;
    let py = venv_python(&dir);
    run(Command::new(&uv)
        .args(["pip", "install", "--quiet", "--python"])
        .arg(&py)
        .args(&reqs))?;
    std::fs::write(dir.join(READY), reqs.join("\n"))?;
    record_user(&dir, &ws.root);
    progress("Python environment ready");
    Ok(PythonEnv {
        python: py,
        source: "managed",
        requirements: reqs,
        dir: Some(dir),
    })
}

fn run(cmd: &mut Command) -> Result<()> {
    let out = crate::hosts::no_window(cmd)
        .output()
        .map_err(|e| Error::Host(format!("could not run {cmd:?}: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(Error::Host(format!(
            "environment setup failed ({}): {}",
            out.status,
            err.lines()
                .rev()
                .take(12)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n")
        )));
    }
    Ok(())
}

/// `uv`: `THEORIZE_UV`, then `PATH`, then the usual install locations.
pub fn find_uv() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("THEORIZE_UV") {
        return Some(PathBuf::from(p));
    }
    let name = if cfg!(windows) { "uv.exe" } else { "uv" };
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            let c = d.join(name);
            if c.is_file() {
                return Some(c);
            }
        }
    }
    let home = home_dir()?;
    [".local/bin", ".cargo/bin"]
        .iter()
        .map(|d| home.join(d).join(name))
        .find(|c| c.is_file())
}

/// Write the embedded host package into the workspace's state folder (once per version
/// of the sources) and return the folder to put on `PYTHONPATH`.
pub fn host_package(state_dir: &Path) -> Result<PathBuf> {
    let mut h = Sha256::new();
    for (p, src) in HOST_FILES {
        h.update(p);
        h.update(src);
    }
    let key = hex::encode(h.finalize());
    let root = state_dir.join("host").join(&key[..16]);
    if !root.join(READY).exists() {
        std::fs::create_dir_all(root.join("theorize"))?;
        for (p, src) in HOST_FILES {
            std::fs::write(root.join(p), src)?;
        }
        std::fs::write(root.join(READY), "")?;
    }
    // A stable name for the newest copy, for Jupyter kernels registered with
    // `theorize env jupyter` (their PYTHONPATH points here).
    let current = state_dir.join("host").join("current");
    #[cfg(not(unix))]
    {
        // No symlinks without extra rights on Windows: keep a copy, rewritten when the
        // sources change.
        let stamp = current.join(READY);
        if std::fs::read_to_string(&stamp).ok().as_deref() != Some(&key[..16]) {
            std::fs::create_dir_all(current.join("theorize"))?;
            for (p, src) in HOST_FILES {
                std::fs::write(current.join(p), src)?;
            }
            std::fs::write(&stamp, &key[..16])?;
        }
    }
    #[cfg(unix)]
    {
        if std::fs::read_link(&current).ok().as_deref() != Some(root.as_path()) {
            let tmp = state_dir
                .join("host")
                .join(format!(".current-{}", std::process::id()));
            let _ = std::fs::remove_file(&tmp);
            if std::os::unix::fs::symlink(&root, &tmp).is_ok() {
                let _ = std::fs::rename(&tmp, &current);
            }
        }
    }
    Ok(root)
}

/// Register a Jupyter kernel that runs this workspace's Python with Theorize loaded
/// (`theorize env jupyter`); returns the kernel's folder.
pub fn install_kernel(ws: &Workspace, env: &PythonEnv) -> Result<PathBuf> {
    let pkg = host_package(&ws.state_dir())?;
    let _ = pkg;
    let data = std::env::var_os("JUPYTER_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = home_dir().unwrap_or_default();
            if cfg!(windows) {
                std::env::var_os("APPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| home.join("AppData/Roaming"))
                    .join("jupyter")
            } else if cfg!(target_os = "macos") {
                home.join("Library/Jupyter")
            } else {
                home.join(".local/share/jupyter")
            }
        });
    let name: String = ws
        .config
        .workspace
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let dir = data.join("kernels").join(format!("theorize-{name}"));
    std::fs::create_dir_all(&dir)?;
    let spec = serde_json::json!({
        "argv": [env.python, "-m", "ipykernel_launcher", "-f", "{connection_file}", "--ext=theorize"],
        "display_name": format!("Theorize ({})", ws.config.workspace.name),
        "language": "python",
        "env": {
            "PYTHONPATH": ws.state_dir().join("host").join("current"),
            "THEORIZE_WORKSPACE": ws.root,
        },
        "metadata": { "theorize": { "workspace": ws.root } },
    });
    std::fs::write(
        dir.join("kernel.json"),
        serde_json::to_string_pretty(&spec).expect("JSON"),
    )?;
    Ok(dir)
}

const USERS: &str = ".theorize-workspaces";

/// Note that the workspace at `root` uses the managed environment `dir` (for `prune`).
fn record_user(dir: &Path, root: &Path) {
    let file = dir.join(USERS);
    let line = root.display().to_string();
    let known = std::fs::read_to_string(&file).unwrap_or_default();
    if !known.lines().any(|l| l == line) {
        let _ = std::fs::write(&file, format!("{known}{line}\n"));
    }
}

/// A managed environment and who uses it.
#[derive(Debug, Clone)]
pub struct ManagedEnv {
    pub dir: PathBuf,
    pub requirements: Vec<String>,
    pub bytes: u64,
    /// Workspaces whose current settings select this environment.
    pub users: Vec<PathBuf>,
    /// Last time a workspace selected it (or it was created).
    pub last_used: Option<std::time::SystemTime>,
}

/// Every managed environment in the app data folder.
pub fn managed_envs() -> Vec<ManagedEnv> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(data_dir().join("envs")) else {
        return out;
    };
    for e in rd.flatten() {
        let dir = e.path();
        if !dir.is_dir() {
            continue;
        }
        let requirements = std::fs::read_to_string(dir.join(READY))
            .map(|t| t.lines().map(str::to_owned).collect())
            .unwrap_or_default();
        let users = std::fs::read_to_string(dir.join(USERS))
            .unwrap_or_default()
            .lines()
            .map(PathBuf::from)
            .filter(|root| {
                // Still a workspace, and its settings still pick this environment.
                Workspace::open(root).is_ok_and(|ws| {
                    ws.config.python.executable.is_none()
                        && managed_spec(&ws.config.python.version, &ws.config.python.packs).1 == dir
                })
            })
            .collect();
        let last_used = [USERS, READY]
            .iter()
            .filter_map(|f| {
                std::fs::metadata(dir.join(f))
                    .and_then(|m| m.modified())
                    .ok()
            })
            .max();
        out.push(ManagedEnv {
            bytes: dir_size(&dir),
            dir,
            requirements,
            users,
            last_used,
        });
    }
    out.sort_by_key(|e| std::cmp::Reverse(e.bytes));
    out
}

fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else {
        return 0;
    };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// Delete a managed environment (it's recreated if a workspace needs it again).
pub fn remove_env(env: &ManagedEnv) -> Result<()> {
    let root = data_dir().join("envs");
    if env.dir.parent() != Some(root.as_path()) {
        return Err(Error::Host(format!(
            "{} isn't a managed environment",
            env.dir.display()
        )));
    }
    std::fs::remove_dir_all(&env.dir)?;
    Ok(())
}
