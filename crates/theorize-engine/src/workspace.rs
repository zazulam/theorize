//! Workspaces: `theorize.toml`, the `.theorize/` folder, and the one-engine lock
//! (technical design §2, §6.1 `workspace`).

use crate::error::{Error, Result};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use theorize_schema::WorkspaceId;
use theorize_schema::workspace::{WorkspaceFile, WorkspaceMeta};

pub const CONFIG_FILE: &str = "theorize.toml";
pub const STATE_DIR: &str = ".theorize";

/// Folders never scanned for documents.
const SKIP_DIRS: &[&str] = &[
    STATE_DIR,
    ".git",
    "target",
    "node_modules",
    ".venv",
    "__pycache__",
];

#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
    pub config: WorkspaceFile,
}

impl Workspace {
    /// Create `theorize.toml` and `.theorize/` in `root` (which may already hold files).
    pub fn init(root: &Path, name: Option<&str>) -> Result<Workspace> {
        fs::create_dir_all(root)?;
        let root = root.canonicalize()?;
        let config_path = root.join(CONFIG_FILE);
        if config_path.exists() {
            return Err(Error::Workspace(format!(
                "{} already exists",
                config_path.display()
            )));
        }
        let name = name
            .map(str::to_owned)
            .or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "workspace".into());
        let id = WorkspaceId::new();
        let text = format!(
            "[workspace]\nid = \"{id}\"\nname = {name:?}\n\n[numeric]\nbackend = \"torch\"\ndtype = \"float64\"\ndevice = \"auto\"\n\n[exact]\nbackend = \"light\"\n\n[execution]\nmode = \"reactive\"\n"
        );
        fs::write(&config_path, text)?;
        let ws = Workspace::open(&root)?;
        ws.ensure_state_dir()?;
        Ok(ws)
    }

    /// Open the workspace whose root is `root` (the folder holding `theorize.toml`).
    pub fn open(root: &Path) -> Result<Workspace> {
        let root = root.canonicalize()?;
        let text = fs::read_to_string(root.join(CONFIG_FILE)).map_err(|e| {
            Error::Workspace(format!("no {CONFIG_FILE} in {}: {e}", root.display()))
        })?;
        let config: WorkspaceFile =
            toml::from_str(&text).map_err(|e| Error::Workspace(format!("{CONFIG_FILE}: {e}")))?;
        Ok(Workspace { root, config })
    }

    /// Walk up from `start` to the nearest folder holding `theorize.toml`.
    pub fn discover(start: &Path) -> Result<Workspace> {
        let start = start.canonicalize()?;
        let mut dir = if start.is_file() {
            start.parent().map(Path::to_path_buf)
        } else {
            Some(start.clone())
        };
        while let Some(d) = dir {
            if d.join(CONFIG_FILE).is_file() {
                return Workspace::open(&d);
            }
            dir = d.parent().map(Path::to_path_buf);
        }
        Err(Error::Workspace(format!(
            "no {CONFIG_FILE} in {} or any parent folder (run `theorize init`)",
            start.display()
        )))
    }

    pub fn id(&self) -> &WorkspaceId {
        &self.config.workspace.id
    }

    pub fn meta(&self) -> &WorkspaceMeta {
        &self.config.workspace
    }

    pub fn state_dir(&self) -> PathBuf {
        self.root.join(STATE_DIR)
    }

    pub fn ensure_state_dir(&self) -> Result<PathBuf> {
        let d = self.state_dir();
        fs::create_dir_all(d.join("blobs"))?;
        let gi = d.join(".gitignore");
        if !gi.exists() {
            // Records stay out of git unless the user decides otherwise.
            fs::write(gi, "*\n")?;
        }
        Ok(d)
    }

    /// Absolute path for a workspace-relative `/`-separated path, refusing escapes.
    pub fn resolve(&self, rel: &str) -> Result<PathBuf> {
        let p = Path::new(rel);
        if p.is_absolute()
            || p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(Error::Workspace(format!(
                "path `{rel}` is outside the workspace"
            )));
        }
        Ok(self.root.join(p))
    }

    /// Workspace-relative path with `/` separators.
    pub fn relative(&self, abs: &Path) -> Option<String> {
        let rel = abs.strip_prefix(&self.root).ok()?;
        Some(
            rel.components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"),
        )
    }

    /// All scratchpads (`*.md`) in the workspace, sorted by path.
    pub fn document_paths(&self) -> Result<Vec<String>> {
        let mut out = Vec::new();
        walk(&self.root, &mut |p| {
            if p.extension().is_some_and(|e| e == "md")
                && let Some(rel) = self.relative(p)
                && rel != "README.md"
            {
                out.push(rel);
            }
        })?;
        out.sort();
        Ok(out)
    }

    /// Take the one-engine-per-workspace lock. Held until the returned guard drops.
    pub fn lock(&self) -> Result<EngineLock> {
        let dir = self.ensure_state_dir()?;
        let path = dir.join("engine.lock");
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(_) => {
                let holder = fs::read_to_string(&path).unwrap_or_default();
                return Err(Error::Locked(holder.trim().to_owned()));
            }
        }
        file.set_len(0)?;
        writeln!(file, "{}", std::process::id())?;
        Ok(EngineLock { _file: file, path })
    }
}

/// Holds the workspace lock; releases it on drop.
#[derive(Debug)]
pub struct EngineLock {
    _file: File,
    pub path: PathBuf,
}

impl Drop for EngineLock {
    fn drop(&mut self) {
        let _ = self._file.unlock();
    }
}

fn walk(dir: &Path, f: &mut dyn FnMut(&Path)) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let ft = entry.file_type()?;
        if ft.is_dir() {
            if name.starts_with('.') || SKIP_DIRS.contains(&name.as_ref())
                // A paper's folder: its LaTeX source may hold `.md` files that aren't scratchpads.
                || path.join("paper.toml").is_file()
            {
                continue;
            }
            walk(&path, f)?;
        } else if ft.is_file() {
            f(&path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_open_discover_lock() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = Workspace::init(tmp.path(), Some("demo")).unwrap();
        assert_eq!(ws.meta().name, "demo");
        assert!(Workspace::init(tmp.path(), None).is_err());
        fs::create_dir_all(tmp.path().join("scratch/deep")).unwrap();
        fs::write(tmp.path().join("scratch/deep/a.md"), "# A").unwrap();
        fs::write(tmp.path().join("scratch/b.md"), "# B").unwrap();
        fs::create_dir_all(tmp.path().join(".theorize/x")).unwrap();
        fs::write(tmp.path().join(".theorize/x/c.md"), "").unwrap();
        let again = Workspace::discover(&tmp.path().join("scratch/deep")).unwrap();
        assert_eq!(again.id(), ws.id());
        assert_eq!(
            again.document_paths().unwrap(),
            ["scratch/b.md", "scratch/deep/a.md"]
        );
        let _l = ws.lock().unwrap();
        assert!(matches!(again.lock(), Err(Error::Locked(_))));
        assert!(ws.resolve("../x").is_err());
    }
}
