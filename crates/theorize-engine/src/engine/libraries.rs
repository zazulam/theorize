//! Libraries: scratchpads to import from that live outside the workspace's own files.
//!
//! - **Installed libraries** come from a GitHub repository or a folder, listed in
//!   `theorize.toml`:
//!
//!   ```toml
//!   [[libraries]]
//!   github = "someone/dynamics-lib"   # also `ref` and `dir`, as for course sources
//!   name = "dynamics"                 # how imports name it (default: the repository's)
//!   ```
//!
//!   They are fetched (pinned to a commit, recorded in `libraries.lock`) into
//!   `.theorize/libraries/<name>/`, outside the scratchpads, so they can't be edited by
//!   mistake, and imported as `from dynamics/hopf import F`. Its native definitions
//!   never run code on this computer; its Python definitions run (when imported) only
//!   once it is allowed to (`python = true`, [`Engine::allow_library_python`]).
//! - **Your library** is a folder of your own (`~/Theorize Library`, or
//!   `THEORIZE_LIBRARY`) that every workspace imports from as `from my/hopf import F`.
//!   It is an ordinary workspace: open it in the app to edit it. Edits saved there
//!   re-run the scratchpads that import them ([`Engine::poll_library_changes`]).
//!
//! Inside a library, imports resolve against that library first, so a library's
//! scratchpads import each other by the paths they have in it.

use super::sources::{
    CourseSource, copy_tree, download, expand_home, extract_tarball, resolve_commit, slug,
};
use super::*;
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
pub use theorize_schema::protocol::{Libraries, LibraryInfo, LibraryPad};

/// The prefix that names your own library in imports.
pub const MY: &str = "my";
const LOCK: &str = "libraries.lock";

/// Where a scratchpad being imported lives; its own imports resolve against it first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Root {
    Workspace,
    Library(String),
    Personal,
}

/// A resolved import path.
pub(super) struct Located {
    /// How the scratchpad is named in imports, from the workspace's point of view
    /// (`lib/dynamics`, `dynamics/hopf`, `my/hopf`).
    pub key: String,
    pub root: Root,
    /// Workspace-relative path (for open documents) or a file.
    pub file: Option<PathBuf>,
    pub rel: String,
}

/// Your library's folder: `THEORIZE_LIBRARY`, else `~/Theorize Library`.
pub fn personal_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("THEORIZE_LIBRARY").filter(|d| !d.is_empty()) {
        return expand_home(&d.to_string_lossy());
    }
    crate::pyenv::home_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Theorize Library")
}

/// A `[[libraries]]` entry of `theorize.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct LibraryEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    github: Option<String>,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    git_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    local: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// Whether its Python definitions may run here (they run when imported).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    python: bool,
}

impl LibraryEntry {
    fn source(&self) -> Result<CourseSource> {
        match (&self.github, &self.local) {
            (Some(g), None) => Ok(CourseSource::Github {
                github: g.clone(),
                git_ref: self.git_ref.clone(),
                dir: self.dir.clone(),
            }),
            (None, Some(l)) => Ok(CourseSource::Local { local: l.clone() }),
            _ => Err(Error::Protocol(
                "theorize.toml: each [[libraries]] needs `github` or `local`".into(),
            )),
        }
    }

    fn name(&self) -> Result<String> {
        Ok(match &self.name {
            Some(n) => n.clone(),
            None => default_name(&self.source()?),
        })
    }
}

/// The name a source gets unless one is given: the folder's or the repository's.
fn default_name(source: &CourseSource) -> String {
    let raw = match source {
        CourseSource::Github { github, dir, .. } => dir
            .as_deref()
            .and_then(|d| d.rsplit('/').next())
            .unwrap_or_else(|| github.rsplit('/').next().unwrap_or("library"))
            .to_owned(),
        CourseSource::Local { local } => Path::new(local)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "library".into()),
    };
    let s = slug(&raw);
    if s.is_empty() { "library".into() } else { s }
}

fn check_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
    if !ok {
        return Err(Error::Protocol(format!(
            "`{name}` can't name a library: use letters, digits, - and _, starting with a letter"
        )));
    }
    if name == MY {
        return Err(Error::Protocol(
            "`my` names your own library; choose another name".into(),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LockFile {
    #[serde(default)]
    library: Vec<LockEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LockEntry {
    name: String,
    source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    commit: Option<String>,
    fetched: String,
}

/// Every scratchpad under `dir` (import paths, without `.md`), sorted.
fn pads_in(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else if let Some(stem) = name.strip_suffix(".md")
                && let Ok(rel) = p.parent().unwrap_or(dir).strip_prefix(dir)
            {
                let rel = rel.to_string_lossy().replace('\\', "/");
                out.push(if rel.is_empty() {
                    stem.to_owned()
                } else {
                    format!("{rel}/{stem}")
                });
            }
        }
    }
    out.sort();
    out
}

/// The names a scratchpad's native and Python cells define (what can be imported
/// from it), without private `_names`.
pub(super) fn importable_names(rel: &str, text: &str) -> Vec<String> {
    let mut st = DocState::new(text.to_owned(), docs::index(rel, text));
    analyse(&mut st);
    let mut names: Vec<String> = st
        .definer
        .iter()
        .filter(|(n, c)| {
            !n.starts_with('_')
                && st
                    .cell(c)
                    .is_some_and(|c| matches!(c.lang, CellLang::Th | CellLang::Python))
        })
        .map(|(n, _)| n.clone())
        .collect();
    names.sort_unstable();
    names
}

/// The add-ons a library wants: `requires` in a `course.toml` at its top.
fn requires(dir: &Path) -> Vec<String> {
    #[derive(Deserialize)]
    struct CourseToml {
        #[serde(default)]
        requires: Vec<String>,
    }
    std::fs::read_to_string(dir.join("course.toml"))
        .ok()
        .and_then(|t| toml::from_str::<CourseToml>(&t).ok())
        .map(|c| c.requires)
        .unwrap_or_default()
}

fn describe_pads(dir: &Path, prefix: &str) -> Vec<LibraryPad> {
    pads_in(dir)
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(dir.join(format!("{p}.md"))).unwrap_or_default();
            LibraryPad {
                names: importable_names(&format!("{p}.md"), &text),
                path: format!("{prefix}/{p}"),
            }
        })
        .collect()
}

impl Engine {
    fn libraries_dir(&self) -> PathBuf {
        self.workspace().state_dir().join("libraries")
    }

    fn read_library_lock(&self) -> LockFile {
        std::fs::read_to_string(self.workspace().root.join(LOCK))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn write_library_lock(&self, lock: &LockFile) -> Result<()> {
        let text = format!(
            "# Written by Theorize: the commit each library was installed from.\n{}",
            toml::to_string(lock).map_err(|e| Error::Protocol(e.to_string()))?
        );
        std::fs::write(self.workspace().root.join(LOCK), text)?;
        Ok(())
    }

    fn library_entries(&self) -> Result<Vec<LibraryEntry>> {
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            libraries: Vec<LibraryEntry>,
        }
        let text = std::fs::read_to_string(self.workspace().root.join("theorize.toml"))?;
        let f: File = toml::from_str(&text).map_err(|e| {
            Error::Protocol(format!("theorize.toml: [[libraries]]: {}", e.message()))
        })?;
        Ok(f.libraries)
    }

    /// Names of the libraries this workspace lists.
    fn library_names(&self) -> BTreeSet<String> {
        let mut names: BTreeSet<String> = self
            .library_entries()
            .unwrap_or_default()
            .iter()
            .filter_map(|e| e.name().ok())
            .collect();
        names.extend(self.read_library_lock().library.into_iter().map(|e| e.name));
        names
    }

    /// Installed libraries and your own, with their scratchpads and what each defines.
    pub fn libraries(&self) -> Result<Libraries> {
        let lock = self.read_library_lock();
        let mut installed = Vec::new();
        for e in self.library_entries()? {
            let name = e.name()?;
            let source = e.source()?;
            let l = lock.library.iter().find(|l| l.name == name);
            let dir = self.libraries_dir().join(&name);
            installed.push(LibraryInfo {
                source: source.describe(),
                commit: l.and_then(|l| l.commit.clone()),
                fetched: l.map(|l| l.fetched.clone()),
                downloaded: dir.is_dir(),
                scratchpads: describe_pads(&dir, &name),
                python: e.python,
                requires: requires(&dir),
                name,
            });
        }
        let personal = personal_dir();
        Ok(Libraries {
            installed,
            personal_path: personal.display().to_string(),
            personal: describe_pads(&personal, MY),
        })
    }

    /// Add a library source to `theorize.toml` and install it.
    pub fn add_library(&mut self, spec: &str, name: Option<&str>) -> Result<Libraries> {
        let source = CourseSource::parse(spec)?;
        let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) => n.to_owned(),
            None => default_name(&source),
        };
        check_name(&name)?;
        if self.library_names().contains(&name) {
            return Err(Error::Protocol(format!(
                "There's already a library called `{name}` here; give this one another name"
            )));
        }
        if self.workspace().root.join(&name).is_dir() {
            return Err(Error::Protocol(format!(
                "This workspace has a folder `{name}`, so imports from `{name}/…` would be ambiguous; give the library another name"
            )));
        }
        self.install_library(&name, &source, None)?;
        append_library(
            &self.workspace().root.join("theorize.toml"),
            &source,
            (name != default_name(&source)).then_some(name.as_str()),
        )?;
        self.libraries()
    }

    /// Let the installed library `name` run its Python definitions on this computer
    /// (they run when imported), or stop it; the scratchpads importing it re-run.
    pub fn allow_library_python(&mut self, name: &str, allow: bool) -> Result<Libraries> {
        let toml_path = self.workspace().root.join("theorize.toml");
        let text = std::fs::read_to_string(&toml_path)?;
        let mut doc: toml_edit::DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| Error::Protocol(e.to_string()))?;
        let mut found = false;
        if let Some(arr) = doc
            .get_mut("libraries")
            .and_then(|c| c.as_array_of_tables_mut())
        {
            for t in arr.iter_mut() {
                let is = toml::from_str::<LibraryEntry>(&t.to_string())
                    .ok()
                    .and_then(|e| e.name().ok())
                    .is_some_and(|n| n == name);
                if is {
                    found = true;
                    if allow {
                        t["python"] = toml_edit::value(true);
                    } else {
                        t.remove("python");
                    }
                }
            }
        }
        if !found {
            return Err(Error::Protocol(format!(
                "There's no library called `{name}` here"
            )));
        }
        std::fs::write(&toml_path, doc.to_string())?;
        self.rerun_all_importers()?;
        self.libraries()
    }

    /// Fetch libraries again (all, or one). `locked`: the commits in `libraries.lock`,
    /// and only for libraries not downloaded on this computer yet (after a clone);
    /// otherwise the newest commit of each library's ref.
    pub fn update_libraries(&mut self, name: Option<&str>, locked: bool) -> Result<Libraries> {
        let entries = self.library_entries()?;
        if let Some(n) = name
            && !entries.iter().any(|e| e.name().is_ok_and(|x| x == n))
        {
            return Err(Error::Protocol(format!("no library `{n}`")));
        }
        let lock = self.read_library_lock();
        for e in entries {
            let n = e.name()?;
            if name.is_some_and(|x| x != n) {
                continue;
            }
            let pinned = lock
                .library
                .iter()
                .find(|l| l.name == n)
                .and_then(|l| l.commit.clone());
            if locked && self.libraries_dir().join(&n).is_dir() {
                continue;
            }
            self.install_library(&n, &e.source()?, if locked { pinned } else { None })?;
        }
        self.rerun_all_importers()?;
        self.libraries()
    }

    /// Stop using a library: out of `theorize.toml`, `libraries.lock` and `.theorize/`.
    pub fn remove_library(&mut self, name: &str) -> Result<Libraries> {
        let entries = self.library_entries()?;
        let Some(e) = entries.iter().find(|e| e.name().is_ok_and(|n| n == name)) else {
            return Err(Error::Protocol(format!("no library `{name}`")));
        };
        remove_library_entry(&self.workspace().root.join("theorize.toml"), &e.source()?)?;
        let mut lock = self.read_library_lock();
        lock.library.retain(|l| l.name != name);
        self.write_library_lock(&lock)?;
        let _ = std::fs::remove_dir_all(self.libraries_dir().join(name));
        self.libraries()
    }

    /// Copy a scratchpad into your library (as `my/<its file name>`).
    pub fn add_to_personal_library(&mut self, doc: &DocId, overwrite: bool) -> Result<Libraries> {
        let st = self
            .docs
            .get(doc)
            .ok_or_else(|| Error::NoDocument(doc.to_string()))?;
        let file = Path::new(&st.ix.doc.path)
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| "scratchpad.md".into());
        let dir = personal_dir();
        if !dir.join(crate::workspace::CONFIG_FILE).exists() {
            crate::workspace::Workspace::init(&dir, Some("My library"))?;
        }
        let to = dir.join(&file);
        if to.exists() && !overwrite {
            return Err(Error::Protocol(format!(
                "Your library already has {file}; replace it?"
            )));
        }
        std::fs::write(&to, &st.text)?;
        self.libraries()
    }

    /// Fetch `source` (at `commit`, or its ref's newest) into `.theorize/libraries/<name>`.
    fn install_library(
        &mut self,
        name: &str,
        source: &CourseSource,
        commit: Option<String>,
    ) -> Result<()> {
        let staging = self.libraries_dir().join(format!(".staging-{name}"));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging)?;
        let mut skipped = Vec::new();
        let fetched = (|| -> Result<Option<String>> {
            Ok(match source {
                CourseSource::Github {
                    github,
                    git_ref,
                    dir,
                } => {
                    let commit = match commit {
                        Some(c) => c,
                        None => resolve_commit(github, git_ref.as_deref())?,
                    };
                    let tarball = download(&format!(
                        "https://codeload.github.com/{github}/tar.gz/{commit}"
                    ))?;
                    extract_tarball(&tarball, dir.as_deref(), &staging, &mut skipped)?;
                    Some(commit)
                }
                CourseSource::Local { local } => {
                    copy_tree(Path::new(local), &staging, &mut skipped)?;
                    None
                }
            })
        })();
        let commit = match fetched {
            Ok(c) => c,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(e);
            }
        };
        if pads_in(&staging).is_empty() {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(Error::Protocol(format!(
                "{}: no scratchpads (.md files) to import from",
                source.describe()
            )));
        }
        let dest = self.libraries_dir().join(name);
        let _ = std::fs::remove_dir_all(&dest);
        std::fs::rename(&staging, &dest)?;
        let mut lock = self.read_library_lock();
        lock.library.retain(|l| l.name != name);
        lock.library.push(LockEntry {
            name: name.to_owned(),
            source: source.describe(),
            commit,
            fetched: jiff::Timestamp::now().to_string(),
        });
        lock.library.sort_by(|a, b| a.name.cmp(&b.name));
        self.write_library_lock(&lock)
    }

    /// Whether the installed library `name` may run its Python definitions here.
    pub(super) fn library_allows_python(&self, name: &str) -> bool {
        self.library_entries()
            .ok()
            .into_iter()
            .flatten()
            .any(|e| e.python && e.name().ok().as_deref() == Some(name))
    }

    /// Notice edits to your library made outside this engine (in another window, or
    /// another editor) and re-run the open scratchpads that import what changed. Cheap:
    /// it only looks at file times and sizes. Returns whether anything changed.
    pub fn poll_library_changes(&mut self) -> Result<bool> {
        let dir = personal_dir();
        let now: BTreeMap<String, (Option<std::time::SystemTime>, u64)> = pads_in(&dir)
            .into_iter()
            .map(|p| {
                let m = std::fs::metadata(dir.join(format!("{p}.md"))).ok();
                let stamp = (
                    m.as_ref().and_then(|m| m.modified().ok()),
                    m.map(|m| m.len()).unwrap_or(0),
                );
                (p, stamp)
            })
            .collect();
        let Some(before) = self.personal_seen.replace(now.clone()) else {
            return Ok(false);
        };
        let changed: BTreeSet<String> = now
            .iter()
            .filter(|(p, s)| before.get(*p) != Some(*s))
            .map(|(p, _)| p)
            .chain(before.keys().filter(|p| !now.contains_key(*p)))
            .map(|p| format!("{MY}/{p}"))
            .collect();
        if changed.is_empty() {
            return Ok(false);
        }
        self.rerun_importers_of(&changed, None)?;
        Ok(true)
    }

    /// Re-run every open scratchpad's cells that import from anything.
    fn rerun_all_importers(&mut self) -> Result<()> {
        let targets: Vec<(DocId, Vec<CellId>)> = self
            .docs
            .iter()
            .map(|(id, st)| {
                let cells = st
                    .cells()
                    .filter(|c| {
                        c.lang == CellLang::Th
                            && (st.import_deps.contains_key(&c.id)
                                || !super::imports::imports_in(&c.source).is_empty())
                    })
                    .map(|c| c.id.clone())
                    .collect::<Vec<_>>();
                (id.clone(), cells)
            })
            .filter(|(_, c)| !c.is_empty())
            .collect();
        for (doc, cells) in targets {
            self.run_cells(&doc, &cells, true)?;
        }
        Ok(())
    }

    /// Where an import path written in a scratchpad under `root` points.
    pub(super) fn locate(&self, root: &Root, path: &str) -> std::result::Result<Located, String> {
        let file_in = |dir: &Path, rel: &str| dir.join(format!("{rel}.md"));
        if let Some(rest) = path.strip_prefix("my/") {
            let f = file_in(&personal_dir(), rest);
            if !f.is_file() {
                return Err(format!(
                    "Your library ({}) has no scratchpad `{rest}.md`",
                    personal_dir().display()
                ));
            }
            return Ok(Located {
                key: path.to_owned(),
                root: Root::Personal,
                file: Some(f),
                rel: format!("{rest}.md"),
            });
        }
        // Inside a library, its own scratchpads first.
        match root {
            Root::Library(name) => {
                let f = file_in(&self.libraries_dir().join(name), path);
                if f.is_file() {
                    return Ok(Located {
                        key: format!("{name}/{path}"),
                        root: root.clone(),
                        file: Some(f),
                        rel: format!("{path}.md"),
                    });
                }
            }
            Root::Personal => {
                let f = file_in(&personal_dir(), path);
                if f.is_file() {
                    return Ok(Located {
                        key: format!("{MY}/{path}"),
                        root: Root::Personal,
                        file: Some(f),
                        rel: format!("{path}.md"),
                    });
                }
            }
            Root::Workspace => {}
        }
        let (first, rest) = path.split_once('/').unwrap_or((path, ""));
        if self.library_names().contains(first) {
            let dir = self.libraries_dir().join(first);
            if !dir.is_dir() {
                return Err(format!(
                    "The library `{first}` isn't downloaded on this computer yet: download it from Libraries (or run `theorize library update --locked`)"
                ));
            }
            let f = file_in(&dir, rest);
            if rest.is_empty() || !f.is_file() {
                let pads = pads_in(&dir);
                return Err(format!(
                    "The library `{first}` has no scratchpad `{}`. It has: {}",
                    if rest.is_empty() {
                        "(none named)"
                    } else {
                        rest
                    },
                    pads.join(", ")
                ));
            }
            return Ok(Located {
                key: path.to_owned(),
                root: Root::Library(first.to_owned()),
                file: Some(f),
                rel: format!("{rest}.md"),
            });
        }
        match root {
            Root::Workspace => Ok(Located {
                key: path.to_owned(),
                root: Root::Workspace,
                file: None,
                rel: format!("{path}.md"),
            }),
            Root::Library(name) => Err(format!(
                "The library `{name}` has no scratchpad `{path}.md`"
            )),
            Root::Personal => Err(format!("Your library has no scratchpad `{path}.md`")),
        }
    }
}

/// Add a `[[libraries]]` entry to `theorize.toml`, keeping the rest of the file.
fn append_library(toml_path: &Path, source: &CourseSource, name: Option<&str>) -> Result<()> {
    let text = std::fs::read_to_string(toml_path)?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| Error::Protocol(e.to_string()))?;
    let mut t = toml_edit::Table::new();
    match source {
        CourseSource::Github {
            github,
            git_ref,
            dir,
        } => {
            t["github"] = toml_edit::value(github.as_str());
            if let Some(r) = git_ref {
                t["ref"] = toml_edit::value(r.as_str());
            }
            if let Some(d) = dir {
                t["dir"] = toml_edit::value(d.as_str());
            }
        }
        CourseSource::Local { local } => t["local"] = toml_edit::value(local.as_str()),
    }
    if let Some(n) = name {
        t["name"] = toml_edit::value(n);
    }
    match doc
        .get_mut("libraries")
        .and_then(|c| c.as_array_of_tables_mut())
    {
        Some(arr) => arr.push(t),
        None => {
            let mut arr = toml_edit::ArrayOfTables::new();
            arr.push(t);
            doc["libraries"] = toml_edit::Item::ArrayOfTables(arr);
        }
    }
    std::fs::write(toml_path, doc.to_string())?;
    Ok(())
}

fn remove_library_entry(toml_path: &Path, source: &CourseSource) -> Result<()> {
    let text = std::fs::read_to_string(toml_path)?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| Error::Protocol(e.to_string()))?;
    if let Some(arr) = doc
        .get_mut("libraries")
        .and_then(|c| c.as_array_of_tables_mut())
    {
        let key = source.key();
        arr.retain(|t| {
            toml::from_str::<LibraryEntry>(&t.to_string())
                .ok()
                .and_then(|e| e.source().ok())
                .is_none_or(|s| s.key() != key)
        });
        if arr.is_empty() {
            doc.remove("libraries");
        }
    }
    std::fs::write(toml_path, doc.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let g = |s: &str| default_name(&CourseSource::parse(s).unwrap());
        assert_eq!(g("github:me/Dynamics-Lib"), "dynamics-lib");
        assert_eq!(g("github:me/maths/libs/groups@v1"), "groups");
        assert!(check_name("my").is_err());
        assert!(check_name("9lives").is_err());
        assert!(check_name("a/b").is_err());
        assert!(check_name("dynamics_2").is_ok());
    }
}
