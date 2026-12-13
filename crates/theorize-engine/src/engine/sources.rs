//! Course sources: courses from a GitHub repository or a local folder, added to a
//! workspace's `courses/` next to any it already has.
//!
//! Sources are listed in `theorize.toml`:
//!
//! ```toml
//! [[courses]]
//! github = "someone/maths-courses"   # a public repository
//! ref = "v1.2"                       # branch, tag or commit (default: the default branch)
//! dir = "courses"                    # where in the repository: one course, or a folder of them
//!
//! [[courses]]
//! local = "~/teaching/my-course"
//! ```
//!
//! Fetching resolves a GitHub `ref` to its commit and downloads that commit's tarball
//! (no `git` needed); a local source is read from disk. Only course files are taken:
//! Markdown, `course.toml`, data and pictures, each a regular file inside the source,
//! within size limits. A pristine copy is kept in `.theorize/sources/<key>/` (for
//! resetting exercises) and the commits and courses are recorded in `courses.lock`.
//!
//! Installing copies each course into `courses/<name>/` the way the bundled courses are:
//! new files are added and `course.toml` refreshed, but a lesson already there keeps the
//! learner's answers. Lesson cells can run Python, so the app and the CLI show what a
//! source contains ([`Engine::preview_course_source`]) and ask before adding it.

use super::Engine;
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
pub use theorize_schema::protocol::{InstallReport, SourceCourse, SourceInfo, SourcePreview};

/// Largest file taken from a source.
const MAX_FILE: u64 = 20 * 1024 * 1024;
/// Largest source in all.
const MAX_TOTAL: u64 = 200 * 1024 * 1024;
const MAX_FILES: usize = 5000;
/// What a course may contain besides its lessons.
const ALLOWED: &[&str] = &[
    "md", "toml", "csv", "tsv", "json", "txt", "npy", "npz", "parquet", "png", "jpg", "jpeg",
    "gif", "svg", "webp",
];

/// Where courses come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CourseSource {
    Github {
        github: String,
        #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
        git_ref: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dir: Option<String>,
    },
    Local {
        local: String,
    },
}

impl CourseSource {
    /// Parse what a person types: `github:owner/repo[/dir][@ref]`, a github.com URL
    /// (`https://github.com/owner/repo[/tree/ref[/dir]]`), or a folder.
    pub fn parse(spec: &str) -> Result<CourseSource> {
        let s = spec.trim();
        let bad = |why: &str| Error::Protocol(format!("{s}: {why}"));
        let github = |path: &str, git_ref: Option<String>| -> Result<CourseSource> {
            let mut parts = path.trim_matches('/').splitn(3, '/');
            let (Some(owner), Some(repo)) = (parts.next(), parts.next()) else {
                return Err(bad("expected owner/repo"));
            };
            let repo = repo.trim_end_matches(".git");
            let ok = |x: &str| {
                !x.is_empty()
                    && x.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            };
            if !ok(owner) || !ok(repo) {
                return Err(bad("expected owner/repo"));
            }
            let dir = parts
                .next()
                .map(|d| d.trim_matches('/').to_owned())
                .filter(|d| !d.is_empty());
            if let Some(d) = &dir {
                safe_rel(d).ok_or_else(|| bad("the folder must stay inside the repository"))?;
            }
            Ok(CourseSource::Github {
                github: format!("{owner}/{repo}"),
                git_ref: git_ref.filter(|r| !r.is_empty()),
                dir,
            })
        };
        if let Some(rest) = s.strip_prefix("github:") {
            let (path, git_ref) = match rest.rsplit_once('@') {
                Some((p, r)) => (p, Some(r.to_owned())),
                None => (rest, None),
            };
            return github(path, git_ref);
        }
        for prefix in ["https://github.com/", "http://github.com/", "github.com/"] {
            if let Some(rest) = s.strip_prefix(prefix) {
                let rest = rest.trim_end_matches('/');
                let segs: Vec<&str> = rest.split('/').collect();
                if segs.len() >= 4 && segs[2] == "tree" {
                    let dir = segs[4..].join("/");
                    return github(
                        &format!("{}/{}/{dir}", segs[0], segs[1]),
                        Some(segs[3].to_owned()),
                    );
                }
                return github(rest, None);
            }
        }
        let path = expand_home(s);
        if !path.is_dir() {
            return Err(bad(
                "not a folder; for GitHub write github:owner/repo or a github.com URL",
            ));
        }
        let abs = path.canonicalize()?;
        Ok(CourseSource::Local {
            local: abs.display().to_string(),
        })
    }

    /// A stable folder name for this source's pristine copy.
    pub fn key(&self) -> String {
        let raw = match self {
            CourseSource::Github { github, dir, .. } => match dir {
                Some(d) => format!("{github}-{d}"),
                None => github.clone(),
            },
            CourseSource::Local { local } => {
                let name = Path::new(local)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "local".into());
                let digest = crate::docs::sha256_hex(local.as_bytes());
                format!("local-{name}-{}", &digest[..8])
            }
        };
        slug(&raw)
    }

    /// How the source reads in messages (`github:owner/repo/dir@ref`, or the folder).
    pub fn describe(&self) -> String {
        match self {
            CourseSource::Github {
                github,
                git_ref,
                dir,
            } => {
                let mut s = format!("github:{github}");
                if let Some(d) = dir {
                    s.push('/');
                    s.push_str(d);
                }
                if let Some(r) = git_ref {
                    s.push('@');
                    s.push_str(r);
                }
                s
            }
            CourseSource::Local { local } => local.clone(),
        }
    }
}

pub(crate) fn expand_home(s: &str) -> PathBuf {
    match s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        Some(rest) => crate::pyenv::home_dir()
            .map(|h| h.join(rest))
            .unwrap_or_else(|| PathBuf::from(s)),
        None => PathBuf::from(s),
    }
}

pub(crate) fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(80).collect()
}

/// A relative path with no `..`, root or prefix, or `None`.
fn safe_rel(p: &str) -> Option<PathBuf> {
    let path = Path::new(p);
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Normal(n) => out.push(n),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LockFile {
    #[serde(default)]
    source: Vec<LockEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LockEntry {
    key: String,
    source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    commit: Option<String>,
    fetched: String,
    courses: Vec<String>,
}

const LOCK: &str = "courses.lock";

impl Engine {
    fn sources_dir(&self) -> PathBuf {
        self.workspace().state_dir().join("sources")
    }

    fn read_lock(&self) -> LockFile {
        std::fs::read_to_string(self.workspace().root.join(LOCK))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn write_lock(&self, lock: &LockFile) -> Result<()> {
        let text = format!(
            "# Written by Theorize: the commit and courses each course source was installed from.\n{}",
            toml::to_string(lock).map_err(|e| Error::Protocol(e.to_string()))?
        );
        std::fs::write(self.workspace().root.join(LOCK), text)?;
        Ok(())
    }

    /// The `[[courses]]` sources in `theorize.toml`.
    pub fn course_sources(&self) -> Result<Vec<CourseSource>> {
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            courses: Vec<CourseSource>,
        }
        let text = std::fs::read_to_string(self.workspace().root.join("theorize.toml"))?;
        let f: File = toml::from_str(&text)
            .map_err(|e| Error::Protocol(format!("theorize.toml: [[courses]]: {}", e.message())))?;
        Ok(f.courses)
    }

    /// Each source with what was last installed from it.
    pub fn course_source_info(&self) -> Result<Vec<SourceInfo>> {
        let lock = self.read_lock();
        Ok(self
            .course_sources()?
            .into_iter()
            .map(|s| {
                let key = s.key();
                let e = lock.source.iter().find(|e| e.key == key);
                SourceInfo {
                    source: s.describe(),
                    commit: e.and_then(|e| e.commit.clone()),
                    fetched: e.map(|e| e.fetched.clone()),
                    courses: e.map(|e| e.courses.clone()).unwrap_or_default(),
                    key,
                }
            })
            .collect())
    }

    /// Fetch a source into a staging folder and say what it holds; nothing is installed.
    pub fn preview_course_source(&self, spec: &str) -> Result<SourcePreview> {
        let source = CourseSource::parse(spec)?;
        let staged = self.stage(&source)?;
        Ok(staged.preview)
    }

    /// Add a source to `theorize.toml` and install its courses.
    pub fn add_course_source(&mut self, spec: &str) -> Result<InstallReport> {
        let source = CourseSource::parse(spec)?;
        let key = source.key();
        if self.course_sources()?.iter().any(|s| s.key() == key) {
            return Err(Error::Protocol(format!(
                "{} is already a course source here; update it instead",
                source.describe()
            )));
        }
        let staged = self.stage(&source)?;
        let report = self.install(&source, staged)?;
        append_source(&self.workspace().root.join("theorize.toml"), &source)?;
        Ok(report)
    }

    /// Fetch every source again (or the one with this key) and install what changed.
    pub fn update_course_sources(&mut self, key: Option<&str>) -> Result<Vec<InstallReport>> {
        let sources = self.course_sources()?;
        if let Some(k) = key
            && !sources.iter().any(|s| s.key() == k)
        {
            return Err(Error::Protocol(format!("no course source `{k}`")));
        }
        let mut out = Vec::new();
        for s in sources {
            if key.is_some_and(|k| k != s.key()) {
                continue;
            }
            let staged = self.stage(&s)?;
            out.push(self.install(&s, staged)?);
        }
        Ok(out)
    }

    /// Remove a source from `theorize.toml`, `courses.lock` and the pristine copies. Its
    /// courses stay in `courses/` (they hold the learner's answers) unless `delete_courses`.
    pub fn remove_course_source(&mut self, key: &str, delete_courses: bool) -> Result<Vec<String>> {
        let sources = self.course_sources()?;
        let Some(source) = sources.iter().find(|s| s.key() == key) else {
            return Err(Error::Protocol(format!("no course source `{key}`")));
        };
        remove_source(&self.workspace().root.join("theorize.toml"), source)?;
        let mut lock = self.read_lock();
        let courses = lock
            .source
            .iter()
            .find(|e| e.key == key)
            .map(|e| e.courses.clone())
            .unwrap_or_default();
        lock.source.retain(|e| e.key != key);
        self.write_lock(&lock)?;
        let _ = std::fs::remove_dir_all(self.sources_dir().join(key));
        if delete_courses {
            for c in &courses {
                let _ = std::fs::remove_dir_all(self.workspace().root.join("courses").join(c));
            }
        }
        Ok(courses)
    }

    /// The original text of a lesson from a course source (to reset an exercise or a
    /// lesson), without engine IDs.
    pub fn lesson_original(&self, path: &str) -> Option<String> {
        let rel = safe_rel(path.strip_prefix("courses/")?)?;
        let course = rel
            .components()
            .next()?
            .as_os_str()
            .to_string_lossy()
            .into_owned();
        let lock = self.read_lock();
        let entry = lock.source.iter().find(|e| e.courses.contains(&course))?;
        let text = std::fs::read_to_string(self.sources_dir().join(&entry.key).join(&rel)).ok()?;
        Some(super::lessons::strip_engine_ids(&text))
    }

    /// Fetch a source into `.theorize/sources/.staging-<key>` and check its courses.
    fn stage(&self, source: &CourseSource) -> Result<Staged> {
        let key = source.key();
        let staging = self.sources_dir().join(format!(".staging-{key}"));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging)?;
        let mut skipped = Vec::new();
        let commit = match source {
            CourseSource::Github {
                github,
                git_ref,
                dir,
            } => {
                let commit = resolve_commit(github, git_ref.as_deref())?;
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
        };
        // One course at the top, or a folder of courses.
        let tree = staging.join("tree");
        let (root_name, courses_root) = if staging.join("course.toml").exists() {
            let name = match source {
                CourseSource::Github { github, dir, .. } => dir
                    .as_deref()
                    .and_then(|d| d.rsplit('/').next())
                    .unwrap_or_else(|| github.rsplit('/').next().unwrap_or("course"))
                    .to_owned(),
                CourseSource::Local { local } => Path::new(local)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "course".into()),
            };
            (Some(slug(&name)), staging.clone())
        } else {
            (None, staging.clone())
        };
        std::fs::create_dir_all(&tree)?;
        let mut courses = Vec::new();
        let mut entries: Vec<(String, PathBuf)> = match &root_name {
            Some(n) => vec![(n.clone(), courses_root.clone())],
            None => std::fs::read_dir(&courses_root)?
                .flatten()
                .filter(|e| e.path().is_dir() && e.path().join("course.toml").exists())
                .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
                .collect(),
        };
        entries.sort();
        for (name, dir) in entries {
            let text = std::fs::read_to_string(dir.join("course.toml"))?;
            let cf: CourseToml = toml::from_str(&text)
                .map_err(|e| Error::Protocol(format!("{name}/course.toml: {}", e.message())))?;
            let mut python = false;
            for l in &cf.lessons {
                let p = safe_rel(l).map(|r| dir.join(r)).ok_or_else(|| {
                    Error::Protocol(format!(
                        "{name}/course.toml: lesson `{l}` leaves the course"
                    ))
                })?;
                let md = std::fs::read_to_string(&p).map_err(|_| {
                    Error::Protocol(format!("{name}/course.toml lists `{l}`, which isn't there"))
                })?;
                python |= md.contains("```python");
            }
            let dest = tree.join(&name);
            if dir == courses_root {
                // A single course at the top: move its files under tree/<name>.
                std::fs::create_dir_all(&dest)?;
                for e in std::fs::read_dir(&dir)?.flatten() {
                    if e.file_name() != "tree" {
                        std::fs::rename(e.path(), dest.join(e.file_name()))?;
                    }
                }
            } else {
                std::fs::rename(&dir, &dest)?;
            }
            courses.push(SourceCourse {
                name,
                title: cf.title,
                lessons: cf.lessons.len(),
                python,
                packs: cf.packs,
                requires: cf.requires,
            });
        }
        if courses.is_empty() {
            return Err(Error::Protocol(format!(
                "{}: no courses found (a course is a folder with a course.toml)",
                source.describe()
            )));
        }
        Ok(Staged {
            dir: staging,
            preview: SourcePreview {
                key,
                source: source.describe(),
                commit,
                courses,
                skipped,
            },
        })
    }

    /// Install staged courses into `courses/`, keep the pristine copy, update the lock.
    fn install(&mut self, source: &CourseSource, staged: Staged) -> Result<InstallReport> {
        let key = source.key();
        let mut lock = self.read_lock();
        let names: Vec<String> = staged
            .preview
            .courses
            .iter()
            .map(|c| c.name.clone())
            .collect();
        // A course folder belongs to one source; one already in courses/ that no source
        // installed is the learner's own (or a bundled course): never overwrite it.
        let courses_dir = self.workspace().root.join("courses");
        for n in &names {
            let owner = lock.source.iter().find(|e| e.courses.contains(n));
            let taken = match owner {
                Some(e) => e.key != key,
                None => courses_dir.join(n).exists(),
            };
            if taken {
                let _ = std::fs::remove_dir_all(&staged.dir);
                return Err(Error::Protocol(format!(
                    "courses/{n} already exists and didn't come from {}; rename one of them",
                    source.describe()
                )));
            }
        }
        let tree = staged.dir.join("tree");
        let mut added = Vec::new();
        let mut kept = 0;
        for n in &names {
            let mut stack = vec![tree.join(n)];
            while let Some(d) = stack.pop() {
                for e in std::fs::read_dir(&d)?.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        stack.push(p);
                        continue;
                    }
                    let rel = p.strip_prefix(&tree).expect("under tree");
                    let to = courses_dir.join(rel);
                    let is_md = p.extension().is_some_and(|x| x == "md");
                    if to.exists() && is_md {
                        kept += 1;
                        continue;
                    }
                    if let Some(parent) = to.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    if is_md {
                        let text = std::fs::read_to_string(&p)?;
                        std::fs::write(&to, super::lessons::strip_engine_ids(&text))?;
                        added.push(format!("courses/{}", rel.display()).replace('\\', "/"));
                    } else {
                        std::fs::copy(&p, &to)?;
                    }
                }
            }
        }
        // The pristine copy replaces the last one.
        let store = self.sources_dir().join(&key);
        let _ = std::fs::remove_dir_all(&store);
        std::fs::rename(&tree, &store)?;
        let _ = std::fs::remove_dir_all(&staged.dir);
        lock.source.retain(|e| e.key != key);
        lock.source.push(LockEntry {
            key: key.clone(),
            source: source.describe(),
            commit: staged.preview.commit.clone(),
            fetched: jiff::Timestamp::now().to_string(),
            courses: names.clone(),
        });
        self.write_lock(&lock)?;
        added.sort();
        // The Python packs the courses need, added to the workspace's own.
        let mut packs_added = Vec::new();
        for c in &staged.preview.courses {
            for p in &c.packs {
                if !self.ws.config.python.packs.contains(p) && !packs_added.contains(p) {
                    packs_added.push(p.clone());
                }
            }
        }
        if !packs_added.is_empty() {
            let mut packs = self.ws.config.python.packs.clone();
            packs.extend(packs_added.iter().cloned());
            set_packs(&self.ws.root.join("theorize.toml"), &packs)?;
            self.ws.config.python.packs = packs;
        }
        Ok(InstallReport {
            key,
            source: source.describe(),
            commit: staged.preview.commit,
            courses: names,
            added,
            kept,
            packs_added,
        })
    }
}

struct Staged {
    dir: PathBuf,
    preview: SourcePreview,
}

#[derive(Deserialize)]
struct CourseToml {
    title: String,
    #[serde(default)]
    lessons: Vec<String>,
    #[serde(default)]
    packs: Vec<String>,
    /// Add-ons it wants (`requires = ["lean"]`).
    #[serde(default)]
    requires: Vec<String>,
}

/// Is this a file a course may contain?
fn allowed(rel: &Path) -> bool {
    let name = rel
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    if name.starts_with('.')
        || rel
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
    {
        return false;
    }
    let ext = rel
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "toml" {
        return name == "course.toml";
    }
    ALLOWED.contains(&ext.as_str())
}

/// Copy a local source's course files into `to`.
pub(super) fn copy_tree(from: &Path, to: &Path, skipped: &mut Vec<String>) -> Result<()> {
    copy_files(from, to, skipped, &allowed)
}

/// Copy the files of `from` that `keep` takes into `to` (no links, within size limits).
pub(super) fn copy_files(
    from: &Path,
    to: &Path,
    skipped: &mut Vec<String>,
    keep: &dyn Fn(&Path) -> bool,
) -> Result<()> {
    let mut total = 0u64;
    let mut files = 0usize;
    let mut stack = vec![from.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)?.flatten() {
            let p = e.path();
            let rel = p
                .strip_prefix(from)
                .expect("under the source")
                .to_path_buf();
            let meta = std::fs::symlink_metadata(&p)?;
            let shown = rel.display().to_string();
            if meta.file_type().is_symlink() {
                skipped.push(format!("{shown} (a link)"));
                continue;
            }
            if meta.is_dir() {
                if !rel.to_string_lossy().starts_with('.') {
                    stack.push(p);
                }
                continue;
            }
            if !keep(&rel) {
                skipped.push(shown);
                continue;
            }
            if meta.len() > MAX_FILE {
                skipped.push(format!("{shown} (over {} MB)", MAX_FILE >> 20));
                continue;
            }
            total += meta.len();
            files += 1;
            if total > MAX_TOTAL || files > MAX_FILES {
                return Err(Error::Protocol(format!(
                    "{}: more than {} MB or {MAX_FILES} files",
                    from.display(),
                    MAX_TOTAL >> 20
                )));
            }
            let dest = to.join(&rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&p, &dest)?;
        }
    }
    Ok(())
}

/// Unpack a GitHub tarball's course files under `dir` (inside the repository) into `to`.
pub(super) fn extract_tarball(
    gz: &[u8],
    dir: Option<&str>,
    to: &Path,
    skipped: &mut Vec<String>,
) -> Result<()> {
    extract_files(gz, dir, to, skipped, &allowed)
}

/// Unpack the files of a GitHub tarball under `dir` that `keep` takes into `to`.
pub(super) fn extract_files(
    gz: &[u8],
    dir: Option<&str>,
    to: &Path,
    skipped: &mut Vec<String>,
    keep: &dyn Fn(&Path) -> bool,
) -> Result<()> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(gz));
    let want = dir.and_then(safe_rel);
    let mut total = 0u64;
    let mut files = 0usize;
    let mut found_dir = want.is_none();
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        // GitHub puts everything under `<repo>-<commit>/`.
        let Some(inside) = path
            .to_str()
            .and_then(|p| p.split_once('/'))
            .map(|(_, r)| r.to_owned())
        else {
            continue;
        };
        let Some(rel) = safe_rel(&inside) else {
            continue;
        };
        let rel = match &want {
            Some(w) => match rel.strip_prefix(w) {
                Ok(r) => {
                    found_dir = true;
                    r.to_path_buf()
                }
                Err(_) => continue,
            },
            None => rel,
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let shown = rel.display().to_string();
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            continue;
        }
        if !kind.is_file() {
            skipped.push(format!("{shown} (a link)"));
            continue;
        }
        if !keep(&rel) {
            skipped.push(shown);
            continue;
        }
        let size = entry.header().size()?;
        if size > MAX_FILE {
            skipped.push(format!("{shown} (over {} MB)", MAX_FILE >> 20));
            continue;
        }
        total += size;
        files += 1;
        if total > MAX_TOTAL || files > MAX_FILES {
            return Err(Error::Protocol(format!(
                "more than {} MB or {MAX_FILES} files",
                MAX_TOTAL >> 20
            )));
        }
        let dest = to.join(&rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut bytes = Vec::with_capacity(size as usize);
        entry.read_to_end(&mut bytes)?;
        std::fs::write(&dest, bytes)?;
    }
    if !found_dir {
        return Err(Error::Protocol(format!(
            "the repository has no folder `{}`",
            dir.unwrap_or_default()
        )));
    }
    Ok(())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(120)))
        .user_agent(concat!("theorize/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// A GitHub token from the environment, for private repositories and rate limits.
fn github_token() -> Option<String> {
    ["GITHUB_TOKEN", "GH_TOKEN"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .filter(|t| !t.trim().is_empty())
}

/// The commit a branch, tag or commit (or the default branch) points at.
pub(crate) fn resolve_commit(repo: &str, git_ref: Option<&str>) -> Result<String> {
    let r = git_ref.unwrap_or("HEAD");
    let url = format!("https://api.github.com/repos/{repo}/commits/{r}");
    let mut req = agent()
        .get(&url)
        .header("Accept", "application/vnd.github.sha");
    if let Some(t) = github_token() {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }
    let mut res = req.call().map_err(|e| match e {
        ureq::Error::StatusCode(404 | 422) => Error::Protocol(format!(
            "github:{repo}: no such repository or ref `{r}` (a private repository needs GITHUB_TOKEN)"
        )),
        ureq::Error::StatusCode(403 | 429) => Error::Protocol(format!(
            "github:{repo}: GitHub's rate limit; try again later or set GITHUB_TOKEN"
        )),
        e => Error::Protocol(format!("github:{repo}: {e}")),
    })?;
    let sha = res
        .body_mut()
        .read_to_string()
        .map_err(|e| Error::Protocol(e.to_string()))?
        .trim()
        .to_owned();
    if sha.len() != 40 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Protocol(format!(
            "github:{repo}: unexpected reply resolving `{r}`"
        )));
    }
    Ok(sha)
}

pub(crate) fn download(url: &str) -> Result<Vec<u8>> {
    let mut req = agent().get(url);
    if let Some(t) = github_token() {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }
    let mut res = req
        .call()
        .map_err(|e| Error::Protocol(format!("{url}: {e}")))?;
    res.body_mut()
        .with_config()
        .limit(MAX_TOTAL * 2)
        .read_to_vec()
        .map_err(|e| Error::Protocol(format!("{url}: {e}")))
}

/// Add a `[[courses]]` entry to `theorize.toml`, keeping the rest of the file as it is.
fn append_source(toml_path: &Path, source: &CourseSource) -> Result<()> {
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
    match doc
        .get_mut("courses")
        .and_then(|c| c.as_array_of_tables_mut())
    {
        Some(arr) => arr.push(t),
        None => {
            let mut arr = toml_edit::ArrayOfTables::new();
            arr.push(t);
            doc["courses"] = toml_edit::Item::ArrayOfTables(arr);
        }
    }
    std::fs::write(toml_path, doc.to_string())?;
    Ok(())
}

/// Set `[python] packs` in `theorize.toml`, keeping the rest of the file as it is.
fn set_packs(toml_path: &Path, packs: &[String]) -> Result<()> {
    let text = std::fs::read_to_string(toml_path)?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| Error::Protocol(e.to_string()))?;
    if doc.get("python").is_none() {
        doc["python"] = toml_edit::table();
    }
    let mut arr = toml_edit::Array::new();
    for p in packs {
        arr.push(p.as_str());
    }
    doc["python"]["packs"] = toml_edit::value(arr);
    std::fs::write(toml_path, doc.to_string())?;
    Ok(())
}

/// Take a source's `[[courses]]` entry out of `theorize.toml`.
fn remove_source(toml_path: &Path, source: &CourseSource) -> Result<()> {
    let text = std::fs::read_to_string(toml_path)?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| Error::Protocol(e.to_string()))?;
    if let Some(arr) = doc
        .get_mut("courses")
        .and_then(|c| c.as_array_of_tables_mut())
    {
        let key = source.key();
        arr.retain(|t| {
            toml::from_str::<CourseSource>(&t.to_string())
                .map(|s| s.key() != key)
                .unwrap_or(true)
        });
        if arr.is_empty() {
            doc.remove("courses");
        }
    }
    std::fs::write(toml_path, doc.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_specs_and_urls() {
        let g = |s: &str| CourseSource::parse(s).unwrap();
        assert_eq!(
            g("github:me/maths"),
            CourseSource::Github {
                github: "me/maths".into(),
                git_ref: None,
                dir: None
            }
        );
        assert_eq!(
            g("github:me/maths/courses/la@v2"),
            CourseSource::Github {
                github: "me/maths".into(),
                git_ref: Some("v2".into()),
                dir: Some("courses/la".into())
            }
        );
        assert_eq!(
            g("https://github.com/me/maths/tree/main/courses"),
            CourseSource::Github {
                github: "me/maths".into(),
                git_ref: Some("main".into()),
                dir: Some("courses".into())
            }
        );
        assert_eq!(g("https://github.com/me/maths.git"), g("github:me/maths"));
        assert!(CourseSource::parse("github:me").is_err());
        assert!(CourseSource::parse("github:me/maths/../../etc").is_err());
        assert!(CourseSource::parse("/no/such/folder/anywhere").is_err());
        assert_eq!(g("github:Me/Maths/x@main").key(), "me-maths-x");
    }

    #[test]
    fn only_course_files_are_allowed() {
        for ok in ["a/01.md", "a/course.toml", "a/data/x.csv", "a/img/p.png"] {
            assert!(allowed(Path::new(ok)), "{ok}");
        }
        for no in [
            "a/setup.py",
            "a/Cargo.toml",
            "a/.hidden.md",
            ".git/config",
            "a/run.sh",
            "a/x.exe",
        ] {
            assert!(!allowed(Path::new(no)), "{no}");
        }
    }

    fn tarball(entries: &[(&str, &[u8])], link: Option<(&str, &str)>) -> Vec<u8> {
        let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        for (p, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, format!("repo-abc/{p}"), *data)
                .unwrap();
        }
        if let Some((p, target)) = link {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(tar::EntryType::Symlink);
            h.set_size(0);
            h.set_cksum();
            b.append_link(&mut h, format!("repo-abc/{p}"), target)
                .unwrap();
        }
        b.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn tarballs_keep_course_files_under_the_folder_only() {
        let gz = tarball(
            &[
                ("README.md", b"top"),
                (
                    "courses/la/course.toml",
                    b"title = \"LA\"\nlessons = [\"01.md\"]\n",
                ),
                ("courses/la/01.md", b"# One"),
                ("courses/la/build.py", b"import os"),
            ],
            Some(("courses/la/evil.md", "/etc/passwd")),
        );
        let tmp = tempfile::tempdir().unwrap();
        let mut skipped = vec![];
        extract_tarball(&gz, Some("courses"), tmp.path(), &mut skipped).unwrap();
        assert!(tmp.path().join("la/course.toml").exists());
        assert!(tmp.path().join("la/01.md").exists());
        assert!(!tmp.path().join("README.md").exists());
        assert!(!tmp.path().join("la/build.py").exists());
        assert!(!tmp.path().join("la/evil.md").exists());
        assert_eq!(skipped.len(), 2, "{skipped:?}");
        let err = extract_tarball(&gz, Some("nope"), tmp.path(), &mut vec![]).unwrap_err();
        assert!(err.to_string().contains("no folder"), "{err}");
    }
}
