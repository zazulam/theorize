//! The Lean add-on's L0 (product design §14.6, §14.6.1): add-ons, and Lean companions.
//!
//! A paper's **Lean companion** is a GitHub repository or a folder with its
//! formalization. It is workspace configuration, listed in `theorize.toml`:
//!
//! ```toml
//! [[lean.companions]]
//! paper = "small-things"            # the paper's folder under papers/
//! github = "someone/small-things-lean"  # also `ref` and `dir`, as for libraries
//! # or: local = "~/lean/small-things"
//! ```
//!
//! It is fetched the way a library is (pinned to a commit, recorded in `lean.lock`) into
//! `.theorize/lean/companions/<paper>/`, keeping only `.lean` and Markdown files and
//! Lake's small project files. Its declarations are read as text
//! ([`crate::lean_decls`]); nothing is built or run. A statement links to a declaration
//! with `lean = "Full.Name"` in `statements.toml`, by the reader or from the companion's
//! own tags (`-- paper: lemma-2.1`) and tables (a Markdown table row naming
//! `Lemma 2.1` and `` `Full.Name` ``).
//!
//! Companions, links and the lock live in the workspace, so they stay when the add-on is
//! removed; only adding, fetching and reading companions needs it.

use super::sources::{
    CourseSource, copy_files, download, expand_home, extract_files, resolve_commit,
};
use super::*;
use crate::addons;
use crate::papers as store;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use theorize_schema::addons::{AddonInfo, LeanCompanionInfo, LeanDecl, LeanSource};
use theorize_schema::papers::Statement;

const LOCK: &str = "lean.lock";
/// The most `.lean` files read from a companion, and the largest one read.
pub const MAX_LEAN_FILES: usize = 3000;
pub const MAX_LEAN_FILE: u64 = 2 * 1024 * 1024;
/// Markdown files read for tables of statements and declarations.
const MAX_MD_FILES: usize = 200;
const MAX_MD_FILE: u64 = 1024 * 1024;

/// What fetching a GitHub companion uses: the engine passes the network's; tests pass
/// fakes.
pub struct Fetch<'a> {
    /// The commit a ref (or the default branch) points at.
    pub resolve: &'a dyn Fn(&str, Option<&str>) -> Result<String>,
    pub download: &'a dyn Fn(&str) -> Result<Vec<u8>>,
}

fn network() -> Fetch<'static> {
    Fetch {
        resolve: &|repo, r| resolve_commit(repo, r),
        download: &download,
    }
}

/// A `[[lean.companions]]` entry of `theorize.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CompanionEntry {
    paper: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    github: Option<String>,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    git_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    local: Option<String>,
}

impl CompanionEntry {
    fn source(&self) -> Result<CourseSource> {
        match (&self.github, &self.local) {
            (Some(g), None) => Ok(CourseSource::Github {
                github: g.clone(),
                git_ref: self.git_ref.clone(),
                dir: self.dir.clone(),
            }),
            (None, Some(l)) => Ok(CourseSource::Local {
                local: expand_home(l).display().to_string(),
            }),
            _ => Err(Error::Protocol(
                "theorize.toml: each [[lean.companions]] needs `github` or `local`".into(),
            )),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LockFile {
    #[serde(default)]
    companion: Vec<LockEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LockEntry {
    paper: String,
    source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    commit: Option<String>,
    fetched: String,
}

/// What was read from a companion, kept beside its copy.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Index {
    files: u32,
    skipped: u32,
    decls: Vec<LeanDecl>,
    /// Links from the companion's Markdown tables: (statement as written, name).
    #[serde(default)]
    table: Vec<(String, String)>,
}

/// Files a companion copy keeps.
fn keep(rel: &Path) -> bool {
    if rel.components().any(|c| {
        let c = c.as_os_str().to_string_lossy();
        c.starts_with('.') || c == "lake-packages"
    }) {
        return false;
    }
    let name = rel
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    let ext = rel
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "lean" | "md")
        || matches!(
            name.as_ref(),
            "lean-toolchain" | "lakefile.toml" | "lake-manifest.json"
        )
}

/// Every file under `dir` with extension `ext`, relative and sorted.
fn files_in(dir: &Path, ext: &str) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                stack.push(p);
            } else if t.is_file()
                && p.extension().is_some_and(|x| x == ext)
                && let Ok(rel) = p.strip_prefix(dir)
            {
                out.push((rel.to_string_lossy().replace('\\', "/"), p));
            }
        }
    }
    out.sort();
    out
}

/// Read a companion copy's declarations and tables.
fn index(dir: &Path) -> Index {
    let mut ix = Index::default();
    for (k, (rel, path)) in files_in(dir, "lean").into_iter().enumerate() {
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if k >= MAX_LEAN_FILES || size > MAX_LEAN_FILE {
            ix.skipped += 1;
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            ix.skipped += 1;
            continue;
        };
        ix.files += 1;
        ix.decls.extend(crate::lean_decls::scan(
            &rel,
            &String::from_utf8_lossy(&bytes),
        ));
    }
    for (rel, path) in files_in(dir, "md").into_iter().take(MAX_MD_FILES) {
        if rel.starts_with("lake-packages/") {
            continue;
        }
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if size > MAX_MD_FILE {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&path) {
            ix.table.extend(table_rows(&text));
        }
    }
    ix
}

/// Rows of Markdown tables that pair a statement (a cell) with a name in backticks.
fn table_rows(md: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in md.lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let names: Vec<String> = cells
            .iter()
            .flat_map(|c| c.split('`').skip(1).step_by(2))
            .map(|n| n.trim().to_owned())
            .filter(|n| !n.is_empty() && !n.contains(char::is_whitespace))
            .collect();
        if names.is_empty() {
            continue;
        }
        for c in &cells {
            let plain = c.replace(['*', '`'], "");
            let plain = plain.trim();
            if !plain.is_empty() && !names.iter().any(|n| n == plain) {
                for n in &names {
                    out.push((plain.to_owned(), n.clone()));
                }
            }
        }
    }
    out
}

fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The statement a tag or table cell names: its id (`lemma-2.1`) or its heading
/// (`Lemma 2.1`).
fn statement_named<'a>(statements: &'a [Statement], tag: &str) -> Option<&'a Statement> {
    let t = tag.trim().trim_start_matches('@');
    let t = t.rsplit(':').next().unwrap_or(t);
    let lower = t.to_lowercase();
    statements.iter().find(|s| s.id == lower).or_else(|| {
        let want = squash(t.trim_end_matches('.'));
        statements.iter().find(|s| {
            !s.number.is_empty()
                && (squash(&format!("{}{}", s.name, s.number)) == want
                    || squash(&format!("{}({})", s.name, s.number)) == want)
        })
    })
}

/// The declaration a name in a table means: its full name, or the only one it ends.
fn decl_named<'a>(decls: &'a [LeanDecl], name: &str) -> Option<&'a LeanDecl> {
    if let Some(d) = decls.iter().find(|d| d.name == name) {
        return Some(d);
    }
    let suffix = format!(".{name}");
    let mut found = decls.iter().filter(|d| d.name.ends_with(&suffix));
    let one = found.next()?;
    found.next().is_none().then_some(one)
}

/// The links a companion's tags and tables give, for statements that have none yet.
fn auto_links(statements: &[Statement], ix: &Index) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let take = |s: &Statement, name: &str, out: &mut Vec<(String, String)>| {
        if s.lean.is_none() && !out.iter().any(|(id, _)| *id == s.id) {
            out.push((s.id.clone(), name.to_owned()));
        }
    };
    for d in &ix.decls {
        for tag in &d.paper {
            if let Some(s) = statement_named(statements, tag) {
                take(s, &d.name, &mut out);
            }
        }
    }
    for (cell, name) in &ix.table {
        if let (Some(s), Some(d)) = (
            statement_named(statements, cell),
            decl_named(&ix.decls, name),
        ) {
            take(s, &d.name, &mut out);
        }
    }
    out
}

impl Engine {
    /// Use another folder for add-ons (tests).
    pub fn set_addons_dir(&mut self, dir: impl Into<PathBuf>) {
        self.addons_dir = dir.into();
    }

    pub fn addons(&self) -> Vec<AddonInfo> {
        addons::list(&self.addons_dir)
    }

    /// Add an add-on's first part (Lean: L0, which downloads nothing).
    pub fn add_addon(&mut self, id: &str) -> Result<()> {
        addons::add(&self.addons_dir, id)
    }

    /// Remove an add-on's folder; returns the bytes freed. Nothing in the workspace
    /// changes: companions and links stay.
    pub fn remove_addon(&mut self, id: &str) -> Result<u64> {
        addons::remove(&self.addons_dir, id)
    }

    pub fn lean_added(&self) -> bool {
        addons::is_added(&self.addons_dir, addons::LEAN)
    }

    fn need_lean(&self) -> Result<()> {
        if self.lean_added() {
            Ok(())
        } else {
            Err(Error::Protocol(
                "Lean companions need the Lean add-on: add it in Settings › Add-ons (it downloads nothing)".into(),
            ))
        }
    }

    fn companions_dir(&self) -> PathBuf {
        self.workspace().state_dir().join("lean").join("companions")
    }

    fn companion_dir(&self, paper: &str) -> PathBuf {
        self.companions_dir().join(paper)
    }

    fn companion_entries(&self) -> Result<Vec<CompanionEntry>> {
        #[derive(Deserialize, Default)]
        struct Lean {
            #[serde(default)]
            companions: Vec<CompanionEntry>,
        }
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            lean: Lean,
        }
        let text = std::fs::read_to_string(self.workspace().root.join("theorize.toml"))?;
        let f: File = toml::from_str(&text).map_err(|e| {
            Error::Protocol(format!(
                "theorize.toml: [[lean.companions]]: {}",
                e.message()
            ))
        })?;
        Ok(f.lean.companions)
    }

    fn companion_entry(&self, paper: &str) -> Result<CompanionEntry> {
        self.companion_entries()?
            .into_iter()
            .find(|e| e.paper == paper)
            .ok_or_else(|| Error::Protocol(format!("The paper `{paper}` has no Lean companion")))
    }

    fn read_lean_lock(&self) -> LockFile {
        std::fs::read_to_string(self.workspace().root.join(LOCK))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn write_lean_lock(&self, lock: &LockFile) -> Result<()> {
        let text = format!(
            "# Written by Theorize: the commit each paper's Lean companion was fetched at.\n{}",
            toml::to_string(lock).map_err(|e| Error::Protocol(e.to_string()))?
        );
        std::fs::write(self.workspace().root.join(LOCK), text)?;
        Ok(())
    }

    /// A companion's declarations and tables, read once and kept beside the copy.
    fn companion_index(&self, paper: &str) -> Option<Index> {
        let dir = self.companion_dir(paper);
        if !dir.is_dir() {
            return None;
        }
        let file = self.companions_dir().join(format!("{paper}.json"));
        if let Some(ix) = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Index>(&b).ok())
        {
            return Some(ix);
        }
        let ix = index(&dir);
        if let Ok(b) = serde_json::to_vec(&ix) {
            let _ = std::fs::write(&file, b);
        }
        Some(ix)
    }

    /// A paper's companion as the paper pane shows it.
    pub(super) fn lean_companion_info(&self, paper: &str) -> Option<LeanCompanionInfo> {
        let entry = self
            .companion_entries()
            .ok()?
            .into_iter()
            .find(|e| e.paper == paper)?;
        let source = entry.source().ok()?;
        let lock = self.read_lean_lock();
        let l = lock.companion.iter().find(|l| l.paper == paper);
        let commit = l.and_then(|l| l.commit.clone());
        let ix = self.companion_index(paper);
        Some(LeanCompanionInfo {
            url: browse_url(&source, commit.as_deref(), None),
            source: source.describe(),
            fetched: l.map(|l| l.fetched.clone()),
            commit,
            downloaded: ix.is_some(),
            files: ix.as_ref().map_or(0, |i| i.files),
            declarations: ix.as_ref().map_or(0, |i| i.decls.len() as u32),
            skipped: ix.as_ref().map_or(0, |i| i.skipped),
        })
    }

    /// Link a paper to a Lean companion and fetch it. Returns the statements its tags
    /// and tables linked.
    pub fn add_lean_companion(&mut self, paper: &str, spec: &str) -> Result<Vec<String>> {
        self.add_lean_companion_with(paper, spec, &network())
    }

    pub fn add_lean_companion_with(
        &mut self,
        paper: &str,
        spec: &str,
        fetch: &Fetch<'_>,
    ) -> Result<Vec<String>> {
        self.need_lean()?;
        self.paper(paper)?;
        if self.companion_entries()?.iter().any(|e| e.paper == paper) {
            return Err(Error::Protocol(format!(
                "The paper `{paper}` already has a Lean companion; remove it first to link another"
            )));
        }
        let source = CourseSource::parse(spec)?;
        self.install_companion(paper, &source, None, fetch)?;
        append_companion(&self.workspace().root.join("theorize.toml"), paper, &source)?;
        self.auto_link(paper)
    }

    /// Fetch a companion again: `locked`, at the commit in `lean.lock` (after a clone,
    /// when it isn't here yet); otherwise the newest commit of its ref.
    pub fn update_lean_companion(&mut self, paper: &str, locked: bool) -> Result<Vec<String>> {
        self.update_lean_companion_with(paper, locked, &network())
    }

    pub fn update_lean_companion_with(
        &mut self,
        paper: &str,
        locked: bool,
        fetch: &Fetch<'_>,
    ) -> Result<Vec<String>> {
        self.need_lean()?;
        let entry = self.companion_entry(paper)?;
        let pinned = locked
            .then(|| {
                self.read_lean_lock()
                    .companion
                    .into_iter()
                    .find(|l| l.paper == paper)
                    .and_then(|l| l.commit)
            })
            .flatten();
        self.install_companion(paper, &entry.source()?, pinned, fetch)?;
        self.auto_link(paper)
    }

    /// Unlink a paper's companion: out of `theorize.toml`, `lean.lock` and `.theorize/`.
    /// Statements keep their `lean` links (they show the name, unopened).
    pub fn remove_lean_companion(&mut self, paper: &str) -> Result<()> {
        self.companion_entry(paper)?;
        remove_companion(&self.workspace().root.join("theorize.toml"), paper)?;
        let mut lock = self.read_lean_lock();
        lock.companion.retain(|l| l.paper != paper);
        self.write_lean_lock(&lock)?;
        let _ = std::fs::remove_dir_all(self.companion_dir(paper));
        let _ = std::fs::remove_file(self.companions_dir().join(format!("{paper}.json")));
        Ok(())
    }

    /// The declarations of a paper's companion.
    pub fn lean_declarations(&self, paper: &str) -> Result<Vec<LeanDecl>> {
        self.need_lean()?;
        self.companion_entry(paper)?;
        self.companion_index(paper)
            .map(|ix| ix.decls)
            .ok_or_else(|| not_downloaded(paper))
    }

    /// Link a statement to a declaration of its paper's companion (`None` unlinks).
    pub fn link_lean(&mut self, paper: &str, statement: &str, name: Option<&str>) -> Result<()> {
        let dir = self.paper(paper)?;
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        if let Some(n) = name {
            self.need_lean()?;
            let decls = self.lean_declarations(paper)?;
            if !decls.iter().any(|d| d.name == n) {
                return Err(Error::Protocol(format!(
                    "The Lean companion has no declaration `{n}`"
                )));
            }
        }
        let mut all = store::read_statements(&dir)?;
        let Some(s) = all.iter_mut().find(|s| s.id == statement) else {
            return Err(Error::Protocol(format!(
                "No statement `{statement}` in this paper"
            )));
        };
        s.lean = name.map(str::to_owned);
        store::write_statements(&dir, &all)
    }

    /// A declaration's source (the whole file, with where the declaration is).
    pub fn lean_source(&self, paper: &str, name: &str) -> Result<LeanSource> {
        self.need_lean()?;
        let entry = self.companion_entry(paper)?;
        let ix = self
            .companion_index(paper)
            .ok_or_else(|| not_downloaded(paper))?;
        let decl = ix
            .decls
            .into_iter()
            .find(|d| d.name == name)
            .ok_or_else(|| {
                Error::Protocol(format!("The Lean companion has no declaration `{name}`"))
            })?;
        let bytes = std::fs::read(self.companion_dir(paper).join(&decl.file))?;
        let commit = self
            .read_lean_lock()
            .companion
            .into_iter()
            .find(|l| l.paper == paper)
            .and_then(|l| l.commit);
        Ok(LeanSource {
            url: browse_url(&entry.source()?, commit.as_deref(), Some(&decl)),
            text: String::from_utf8_lossy(&bytes).into_owned(),
            decl,
        })
    }

    /// Fetch `source` (at `commit`, or its ref's newest) into the companion's folder,
    /// read it, and record it in `lean.lock`.
    fn install_companion(
        &mut self,
        paper: &str,
        source: &CourseSource,
        commit: Option<String>,
        fetch: &Fetch<'_>,
    ) -> Result<()> {
        let root = self.companions_dir();
        let staging = root.join(format!(".staging-{paper}"));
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
                        None => (fetch.resolve)(github, git_ref.as_deref())?,
                    };
                    let tarball = (fetch.download)(&format!(
                        "https://codeload.github.com/{github}/tar.gz/{commit}"
                    ))?;
                    extract_files(&tarball, dir.as_deref(), &staging, &mut skipped, &keep)?;
                    Some(commit)
                }
                CourseSource::Local { local } => {
                    copy_files(Path::new(local), &staging, &mut skipped, &keep)?;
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
        if files_in(&staging, "lean").is_empty() {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(Error::Protocol(format!(
                "{}: no Lean files (.lean) to read",
                source.describe()
            )));
        }
        let ix = index(&staging);
        let dest = self.companion_dir(paper);
        let _ = std::fs::remove_dir_all(&dest);
        std::fs::rename(&staging, &dest)?;
        std::fs::write(
            root.join(format!("{paper}.json")),
            serde_json::to_vec(&ix).map_err(|e| Error::Protocol(e.to_string()))?,
        )?;
        let mut lock = self.read_lean_lock();
        lock.companion.retain(|l| l.paper != paper);
        lock.companion.push(LockEntry {
            paper: paper.to_owned(),
            source: source.describe(),
            commit,
            fetched: jiff::Timestamp::now().to_string(),
        });
        lock.companion.sort_by(|a, b| a.paper.cmp(&b.paper));
        self.write_lean_lock(&lock)
    }

    /// Link the statements the companion's tags and tables name (only those without a
    /// link): returns their ids.
    fn auto_link(&mut self, paper: &str) -> Result<Vec<String>> {
        let dir = self.paper(paper)?;
        let Some(ix) = self.companion_index(paper) else {
            return Ok(vec![]);
        };
        let mut all = store::read_statements(&dir)?;
        let links = auto_links(&all, &ix);
        if links.is_empty() {
            return Ok(vec![]);
        }
        for (id, name) in &links {
            if let Some(s) = all.iter_mut().find(|s| s.id == *id) {
                s.lean = Some(name.clone());
            }
        }
        store::write_statements(&dir, &all)?;
        Ok(links.into_iter().map(|(id, _)| id).collect())
    }
}

fn not_downloaded(paper: &str) -> Error {
    Error::Protocol(format!(
        "The Lean companion of `{paper}` isn't downloaded on this computer yet: download it from the paper pane"
    ))
}

/// The companion (or a declaration in it) on GitHub at the commit.
fn browse_url(
    source: &CourseSource,
    commit: Option<&str>,
    decl: Option<&LeanDecl>,
) -> Option<String> {
    let CourseSource::Github { github, dir, .. } = source else {
        return None;
    };
    let commit = commit?;
    let base = dir.as_deref().map(|d| format!("{d}/")).unwrap_or_default();
    Some(match decl {
        None => format!(
            "https://github.com/{github}/tree/{commit}{}",
            dir.as_deref().map(|d| format!("/{d}")).unwrap_or_default()
        ),
        Some(d) => format!(
            "https://github.com/{github}/blob/{commit}/{base}{}#L{}-L{}",
            d.file, d.start, d.end
        ),
    })
}

/// Add a `[[lean.companions]]` entry to `theorize.toml`, keeping the rest of the file.
fn append_companion(toml_path: &Path, paper: &str, source: &CourseSource) -> Result<()> {
    let text = std::fs::read_to_string(toml_path)?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| Error::Protocol(e.to_string()))?;
    let mut t = toml_edit::Table::new();
    t["paper"] = toml_edit::value(paper);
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
    if doc.get("lean").is_none() {
        let mut lean = toml_edit::Table::new();
        lean.set_implicit(true);
        doc["lean"] = toml_edit::Item::Table(lean);
    }
    let lean = doc["lean"]
        .as_table_mut()
        .ok_or_else(|| Error::Protocol("theorize.toml: `lean` isn't a table".into()))?;
    match lean
        .get_mut("companions")
        .and_then(|c| c.as_array_of_tables_mut())
    {
        Some(arr) => arr.push(t),
        None => {
            let mut arr = toml_edit::ArrayOfTables::new();
            arr.push(t);
            lean["companions"] = toml_edit::Item::ArrayOfTables(arr);
        }
    }
    std::fs::write(toml_path, doc.to_string())?;
    Ok(())
}

fn remove_companion(toml_path: &Path, paper: &str) -> Result<()> {
    let text = std::fs::read_to_string(toml_path)?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| Error::Protocol(e.to_string()))?;
    if let Some(lean) = doc.get_mut("lean").and_then(|l| l.as_table_mut()) {
        if let Some(arr) = lean
            .get_mut("companions")
            .and_then(|c| c.as_array_of_tables_mut())
        {
            arr.retain(|t| t.get("paper").and_then(|p| p.as_str()) != Some(paper));
            if arr.is_empty() {
                lean.remove("companions");
            }
        }
        if lean.is_empty() {
            doc.remove("lean");
        }
    }
    std::fs::write(toml_path, doc.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(id: &str, name: &str, number: &str) -> Statement {
        Statement {
            id: id.into(),
            kind: id.split('-').next().unwrap().into(),
            name: name.into(),
            number: number.into(),
            ..Default::default()
        }
    }

    #[test]
    fn tags_and_table_cells_name_statements() {
        let all = [
            st("lemma-2.1", "Lemma", "2.1"),
            st("def-1", "Definition", "1"),
        ];
        let id = |t: &str| statement_named(&all, t).map(|s| s.id.as_str());
        assert_eq!(id("lemma-2.1"), Some("lemma-2.1"));
        assert_eq!(id("@Lemma-2.1"), Some("lemma-2.1"));
        assert_eq!(id("Lemma 2.1"), Some("lemma-2.1"));
        assert_eq!(id("lemma 2.1."), Some("lemma-2.1"));
        assert_eq!(id("notes:def-1"), Some("def-1"));
        assert_eq!(id("Definition 1"), Some("def-1"));
        assert_eq!(id("Lemma 2.10"), None);
    }

    #[test]
    fn markdown_tables_pair_statements_with_names() {
        let md = "\
| Paper | Lean |
|---|---|
| **Lemma 2.1** | `Boxes.holds` |
| Definition 1 | `small` (in `Boxes`) |
| Remark | no backticks here |
";
        let rows = table_rows(md);
        assert!(rows.contains(&("Lemma 2.1".into(), "Boxes.holds".into())));
        assert!(rows.contains(&("Definition 1".into(), "small".into())));
        let decls = vec![
            LeanDecl {
                name: "Boxes.small".into(),
                kind: "def".into(),
                file: "B.lean".into(),
                line: 1,
                start: 1,
                end: 1,
                paper: vec![],
            },
            LeanDecl {
                name: "Boxes.holds".into(),
                kind: "theorem".into(),
                file: "B.lean".into(),
                line: 2,
                start: 2,
                end: 2,
                paper: vec!["def-1".into()],
            },
        ];
        assert_eq!(decl_named(&decls, "small").unwrap().name, "Boxes.small");
        assert!(decl_named(&decls, "mall").is_none());
        let all = [
            st("lemma-2.1", "Lemma", "2.1"),
            st("def-1", "Definition", "1"),
        ];
        let ix = Index {
            files: 1,
            skipped: 0,
            decls,
            table: rows,
        };
        // The tag comes first; the table fills in the rest.
        assert_eq!(
            auto_links(&all, &ix),
            [
                ("def-1".to_owned(), "Boxes.holds".to_owned()),
                ("lemma-2.1".to_owned(), "Boxes.holds".to_owned())
            ]
        );
    }

    #[test]
    fn only_lean_and_project_files_are_kept() {
        for ok in [
            "A.lean",
            "src/B/C.lean",
            "README.md",
            "lean-toolchain",
            "lakefile.toml",
        ] {
            assert!(keep(Path::new(ok)), "{ok}");
        }
        for no in [
            ".lake/build/x.lean",
            "lake-packages/m/A.lean",
            "run.sh",
            "x.olean",
            ".git/HEAD",
        ] {
            assert!(!keep(Path::new(no)), "{no}");
        }
    }
}
