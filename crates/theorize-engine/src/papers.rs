//! Papers in a workspace (product design §14.4): `papers/<slug>/` holds `paper.toml`,
//! the PDF, the LaTeX source when there is one (`source/`) and `statements.toml`.
//! Nothing here is uploaded; a download happens only when the reader adds a paper.
//!
//! A paper comes from a local PDF, an arXiv identifier (the PDF and, when arXiv has
//! it, the LaTeX source: a tarball, one gzipped `.tex`, or nothing) or a link to a PDF.
//! With LaTeX source, the statement map is read from it ([`crate::latex_map`]);
//! otherwise it starts empty and the reader adds statements.

use crate::error::{Error, Result};
use crate::{latex_map, proof_map};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use theorize_schema::papers::{MapReport, PaperMeta, Statement};

pub const DIR: &str = "papers";
const META: &str = "paper.toml";
const STATEMENTS: &str = "statements.toml";
const PDF: &str = "paper.pdf";
const SOURCE: &str = "source";
/// The most a paper's LaTeX source may unpack to, and how many files.
const MAX_SOURCE: u64 = 64 * 1024 * 1024;
const MAX_SOURCE_FILES: usize = 5000;
/// Files of a source worth keeping: text the statement map may read.
const SOURCE_EXTS: &[&str] = &[
    "tex", "sty", "cls", "bib", "bbl", "bst", "def", "clo", "cfg", "ltx", "txt",
];

/// What the reader asked to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaperSpec {
    /// A PDF on this computer.
    File(PathBuf),
    /// An arXiv identifier: `2101.00001`, `2101.00001v2`, `math/0601001`.
    Arxiv(String),
    /// A link to a PDF.
    Url(String),
}

impl PaperSpec {
    pub fn parse(s: &str) -> Result<PaperSpec> {
        let s = s.trim();
        if s.is_empty() {
            return Err(Error::Protocol(
                "Give a PDF on this computer, an arXiv identifier or a link to a PDF".into(),
            ));
        }
        let lower = s.to_lowercase();
        if let Some(rest) = lower.strip_prefix("arxiv:")
            && let Some(id) = arxiv_id(rest.trim())
        {
            return Ok(PaperSpec::Arxiv(id));
        }
        if lower.starts_with("http://") || lower.starts_with("https://") {
            let after = s.split_once("://").map_or("", |(_, r)| r);
            let (host, path) = after.split_once('/').unwrap_or((after, ""));
            let host = host.to_lowercase();
            if host == "arxiv.org" || host.ends_with(".arxiv.org") {
                let path = path.split(['?', '#']).next().unwrap_or("");
                for pre in ["abs/", "pdf/", "e-print/", "src/"] {
                    if let Some(rest) = path.strip_prefix(pre)
                        && let Some(id) = arxiv_id(rest.trim_end_matches(".pdf"))
                    {
                        return Ok(PaperSpec::Arxiv(id));
                    }
                }
            }
            return Ok(PaperSpec::Url(s.to_owned()));
        }
        if let Some(id) = arxiv_id(s)
            && !Path::new(s).exists()
        {
            return Ok(PaperSpec::Arxiv(id));
        }
        let path = crate::engine::sources::expand_home(s);
        if path.is_file() {
            return Ok(PaperSpec::File(path));
        }
        Err(Error::Protocol(format!(
            "`{s}` isn't a file here, an arXiv identifier (like 2101.00001) or a link"
        )))
    }
}

/// A well-formed arXiv identifier, or `None`: new style `YYMM.NNNN[N][vK]`, or old
/// style `archive[.XX]/YYMMNNN[vK]`.
pub fn arxiv_id(s: &str) -> Option<String> {
    let (base, version) = match s.rfind('v') {
        Some(k) if k > 0 && s[k + 1..].chars().all(|c| c.is_ascii_digit()) && k + 1 < s.len() => {
            (&s[..k], &s[k..])
        }
        _ => (s, ""),
    };
    let digits = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    let ok = if let Some((a, b)) = base.split_once('.')
        && !base.contains('/')
    {
        a.len() == 4 && digits(a) && (4..=5).contains(&b.len()) && digits(b)
    } else if let Some((arch, num)) = base.split_once('/') {
        let arch_ok = !arch.is_empty()
            && arch
                .chars()
                .all(|c| c.is_ascii_alphabetic() || c == '-' || c == '.');
        arch_ok && num.len() == 7 && digits(num)
    } else {
        false
    };
    ok.then(|| format!("{base}{version}"))
}

/// Downloads a URL's bytes (the engine passes [`crate::engine::sources`]' downloader;
/// tests pass a fake).
pub type Fetch<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>>;

/// The folder of every paper.
pub fn papers_dir(root: &Path) -> PathBuf {
    root.join(DIR)
}

pub fn paper_dir(root: &Path, slug: &str) -> Result<PathBuf> {
    check_slug(slug)?;
    Ok(papers_dir(root).join(slug))
}

fn check_slug(slug: &str) -> Result<()> {
    let ok = !slug.is_empty()
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if ok {
        Ok(())
    } else {
        Err(Error::Protocol(format!("`{slug}` doesn't name a paper")))
    }
}

/// The slugs of the workspace's papers (folders with a `paper.toml`), sorted.
pub fn slugs(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(papers_dir(root))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join(META).is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|s| check_slug(s).is_ok())
        .collect();
    out.sort();
    out
}

pub fn read_meta(dir: &Path) -> Result<PaperMeta> {
    let text = std::fs::read_to_string(dir.join(META))?;
    toml::from_str(&text).map_err(|e| Error::Protocol(format!("{META}: {}", e.message())))
}

fn write_meta(dir: &Path, meta: &PaperMeta) -> Result<()> {
    let text = format!(
        "# Written by Theorize when the paper was added; kept on this computer only.\n{}",
        toml::to_string(meta).map_err(|e| Error::Protocol(e.to_string()))?
    );
    std::fs::write(dir.join(META), text)?;
    Ok(())
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct StatementsFile {
    #[serde(default, rename = "statement")]
    statements: Vec<Statement>,
}

/// A paper's statement map (empty when it has none yet).
pub fn read_statements(dir: &Path) -> Result<Vec<Statement>> {
    let path = dir.join(STATEMENTS);
    if !path.is_file() {
        return Ok(vec![]);
    }
    let text = std::fs::read_to_string(path)?;
    let f: StatementsFile = toml::from_str(&text)
        .map_err(|e| Error::Protocol(format!("{STATEMENTS}: {}", e.message())))?;
    Ok(f.statements)
}

pub fn write_statements(dir: &Path, statements: &[Statement]) -> Result<()> {
    let f = StatementsFile {
        statements: statements.to_vec(),
    };
    // Empty lists (most statements' dependency edits) are left out of the file.
    let mut value = toml::Value::try_from(&f).map_err(|e| Error::Protocol(e.to_string()))?;
    if let Some(list) = value.get_mut("statement").and_then(|v| v.as_array_mut()) {
        for s in list.iter_mut().filter_map(|s| s.as_table_mut()) {
            s.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
        }
    }
    let text = format!(
        "# The paper's statements: what @anchors cite. Edit freely; an id stays as it is\n# once created, so citations keep working.\n\n{}",
        toml::to_string(&value).map_err(|e| Error::Protocol(e.to_string()))?
    );
    std::fs::write(dir.join(STATEMENTS), text)?;
    Ok(())
}

/// The PDF's path, if the paper has one.
pub fn pdf_path(dir: &Path, meta: &PaperMeta) -> Option<PathBuf> {
    let p = dir.join(meta.pdf.as_deref()?);
    p.is_file().then_some(p)
}

pub fn has_source(dir: &Path) -> bool {
    dir.join(SOURCE).is_dir()
}

/// Add or change a statement. `replaces` names the one it edits when the id changes;
/// otherwise a statement with the same id is replaced, or the new one is added.
pub fn put_statement(dir: &Path, mut st: Statement, replaces: Option<&str>) -> Result<()> {
    st.id = st.id.trim().to_lowercase();
    let new = st.id.is_empty();
    if new {
        if st.number.trim().is_empty() {
            return Err(Error::Protocol(
                "Give the statement the paper's number (2.1, 4, A.3), so anchors can name it"
                    .into(),
            ));
        }
        st.id = latex_map::statement_id(&st.kind, &st.number);
    }
    if theorize_expr::parse_anchor(&st.id).is_none_or(|(p, _)| p.is_some()) {
        return Err(Error::Protocol(format!(
            "`{}` can't be an anchor: start with a letter and use letters, digits, - _ and . (lemma-2.1)",
            st.id
        )));
    }
    if st.name.trim().is_empty() {
        st.name = st.kind.clone();
    }
    let mut all = read_statements(dir)?;
    let target = replaces.unwrap_or(&st.id).to_owned();
    if (new || st.id != target) && all.iter().any(|s| s.id == st.id) {
        return Err(Error::Protocol(format!(
            "This paper already has a statement `{}`",
            st.id
        )));
    }
    let id = st.id.clone();
    let existing = all.iter().position(|s| s.id == target);
    // Dependencies are edited apart (`set_dependency`), never by the form.
    st.depends_on.clear();
    st.depends_added.clear();
    st.depends_removed.clear();
    match existing.map(|k| &mut all[k]) {
        Some(s) => {
            st.depends_on = std::mem::take(&mut s.depends_on);
            st.depends_added = std::mem::take(&mut s.depends_added);
            st.depends_removed = std::mem::take(&mut s.depends_removed);
            *s = st;
            if target != id {
                proof_map::rename(&mut all, &target, &id);
            }
        }
        None => {
            // A new statement goes after the last one on an earlier or the same page.
            let at = match st.page {
                Some(p) => all
                    .iter()
                    .rposition(|s| s.page.is_some_and(|q| q <= p))
                    .map_or(0, |k| k + 1),
                None => all.len(),
            };
            let at = if st.page.is_some() && all.iter().all(|s| s.page.is_none()) {
                all.len()
            } else {
                at
            };
            all.insert(at, st);
        }
    }
    // Without source, every statement's dependencies come from its text, so a new or
    // changed one may add some anywhere. With source, they come from the source (and
    // its proofs) when it is read: only a statement new to the map is filled here.
    let with_source = has_source(dir);
    proof_map::fill(&mut all, &BTreeMap::new(), |s| {
        !with_source || (existing.is_none() && s.id == id)
    });
    write_statements(dir, &all)
}

/// The reader adds (`add`) or removes `id`'s dependency on `on`.
pub fn set_dependency(dir: &Path, id: &str, on: &str, add: bool) -> Result<()> {
    let mut all = read_statements(dir)?;
    if id == on {
        return Err(Error::Protocol("A statement can't depend on itself".into()));
    }
    if add && !all.iter().any(|s| s.id == on) {
        return Err(Error::Protocol(format!(
            "No statement `{on}` in this paper"
        )));
    }
    let Some(s) = all.iter_mut().find(|s| s.id == id) else {
        return Err(Error::Protocol(format!(
            "No statement `{id}` in this paper"
        )));
    };
    proof_map::set_dependency(s, on, add);
    write_statements(dir, &all)
}

pub fn remove_statement(dir: &Path, id: &str) -> Result<()> {
    let mut all = read_statements(dir)?;
    let n = all.len();
    all.retain(|s| s.id != id);
    if all.len() == n {
        return Err(Error::Protocol(format!(
            "No statement `{id}` in this paper"
        )));
    }
    proof_map::tidy(&mut all);
    write_statements(dir, &all)
}

pub fn set_read(dir: &Path, id: &str, read: bool) -> Result<()> {
    let mut all = read_statements(dir)?;
    let Some(s) = all.iter_mut().find(|s| s.id == id) else {
        return Err(Error::Protocol(format!(
            "No statement `{id}` in this paper"
        )));
    };
    s.read = read;
    write_statements(dir, &all)
}

/// Remove a paper's folder.
pub fn remove(root: &Path, slug: &str) -> Result<()> {
    let dir = paper_dir(root, slug)?;
    if !dir.join(META).is_file() {
        return Err(Error::Protocol(format!("No paper `{slug}` here")));
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

fn today() -> String {
    jiff::Timestamp::now()
        .to_string()
        .chars()
        .take(10)
        .collect()
}

fn is_pdf(b: &[u8]) -> bool {
    b.len() > 4 && b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-")
}

/// A slug from free text (`On Small Things.pdf` → `on-small-things`), unique among the
/// workspace's papers.
fn unique_slug(root: &Path, raw: &str) -> String {
    let mut base = String::new();
    for c in raw.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            base.push(c);
        } else if !base.is_empty() && !base.ends_with('-') {
            base.push('-');
        }
    }
    let mut base: String = base.trim_matches('-').chars().take(40).collect();
    base = base.trim_end_matches('-').to_owned();
    if base.is_empty() || !base.starts_with(|c: char| c.is_ascii_alphabetic()) {
        base = format!("paper-{base}").trim_end_matches('-').to_owned();
    }
    let dir = papers_dir(root);
    if !dir.join(&base).exists() {
        return base;
    }
    (2..)
        .map(|k| format!("{base}-{k}"))
        .find(|s| !dir.join(s).exists())
        .expect("some slug is free")
}

/// Add a paper; returns its slug. `fetch` downloads (arXiv and links only).
pub fn add(root: &Path, spec: &PaperSpec, fetch: Fetch<'_>) -> Result<String> {
    let mut meta = PaperMeta {
        added: today(),
        pdf: Some(PDF.into()),
        ..Default::default()
    };
    let (slug_from, pdf, eprint) = match spec {
        PaperSpec::File(path) => {
            let bytes = std::fs::read(path)?;
            if !is_pdf(&bytes) {
                return Err(Error::Protocol(format!("{} isn't a PDF", path.display())));
            }
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "paper".into());
            meta.title = stem.replace(['_', '-'], " ");
            meta.file = path.file_name().map(|n| n.to_string_lossy().into_owned());
            (stem, bytes, None)
        }
        PaperSpec::Url(url) => {
            let bytes = fetch(url)?;
            if !is_pdf(&bytes) {
                return Err(Error::Protocol(format!(
                    "{url} isn't a PDF (for an arXiv paper, give its identifier)"
                )));
            }
            let last = url
                .split(['?', '#'])
                .next()
                .unwrap_or(url)
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or("paper")
                .trim_end_matches(".pdf")
                .to_owned();
            meta.title = last.replace(['_', '-'], " ");
            meta.url = Some(url.clone());
            (last, bytes, None)
        }
        PaperSpec::Arxiv(id) => {
            let pdf = fetch(&format!("https://arxiv.org/pdf/{id}"))?;
            if !is_pdf(&pdf) {
                return Err(Error::Protocol(format!(
                    "arXiv didn't send a PDF for {id}; check the identifier"
                )));
            }
            // The source and the title are a bonus: the paper is added without them.
            let eprint = fetch(&format!("https://arxiv.org/e-print/{id}")).ok();
            if let Ok(atom) = fetch(&format!("https://export.arxiv.org/api/query?id_list={id}"))
                && let Some((title, authors)) = arxiv_atom(&String::from_utf8_lossy(&atom))
            {
                meta.title = title;
                meta.authors = authors;
            }
            if meta.title.is_empty() {
                meta.title = format!("arXiv:{id}");
            }
            meta.arxiv = Some(id.clone());
            let base = id.split('v').next().unwrap_or(id);
            let slug_from = match meta.authors.first() {
                Some(a) => format!(
                    "{}-{}",
                    a.split_whitespace().last().unwrap_or("arxiv"),
                    base.replace(['.', '/'], "-")
                ),
                None => format!("arxiv-{}", base.replace(['.', '/'], "-")),
            };
            (slug_from, pdf, eprint)
        }
    };
    std::fs::create_dir_all(papers_dir(root))?;
    let slug = unique_slug(root, &slug_from);
    let dir = papers_dir(root).join(&slug);
    std::fs::create_dir_all(&dir)?;
    let result = (|| -> Result<()> {
        std::fs::write(dir.join(PDF), &pdf)?;
        let mut statements = vec![];
        if let Some(e) = eprint
            && unpack_eprint(&e, &dir.join(SOURCE))?
        {
            let files = read_source(&dir.join(SOURCE));
            if let Some(main) = latex_map::find_main(&files) {
                let tex = latex_map::expand(&main, &files);
                let map = latex_map::map(&tex);
                statements = map.statements;
                proof_map::fill(&mut statements, &map.proofs, |_| true);
                if meta.title.starts_with("arXiv:")
                    && let Some(t) = latex_title(&tex)
                {
                    meta.title = t;
                }
                meta.main_tex = Some(main);
            }
        }
        write_meta(&dir, &meta)?;
        write_statements(&dir, &statements)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(slug)
}

/// Read a paper's LaTeX source again and merge the statements found into its map
/// ([`proof_map::merge`]), then fill every statement's dependencies again. With
/// `take_source`, statements the reader made take their content from the source.
pub fn rescan(dir: &Path, take_source: bool) -> Result<MapReport> {
    if !has_source(dir) {
        return Err(Error::Protocol(
            "This paper has no LaTeX source to read: add some first".into(),
        ));
    }
    let mut meta = read_meta(dir)?;
    let files = read_source(&dir.join(SOURCE));
    let main = meta
        .main_tex
        .clone()
        .filter(|m| files.contains_key(m))
        .or_else(|| latex_map::find_main(&files))
        .ok_or_else(|| {
            Error::Protocol(
                "The source has no main .tex file (one with \\documentclass and \\begin{document})"
                    .into(),
            )
        })?;
    let tex = latex_map::expand(&main, &files);
    let map = latex_map::map(&tex);
    let old = read_statements(dir)?;
    let merged = proof_map::merge(&old, map.statements, take_source);
    let proofs: BTreeMap<String, String> = map
        .proofs
        .into_iter()
        .filter_map(|(id, p)| Some((merged.ids.get(&id)?.clone(), p)))
        .collect();
    let mut statements = merged.statements;
    proof_map::fill(&mut statements, &proofs, |_| true);
    if meta.main_tex.as_deref() != Some(main.as_str()) {
        meta.main_tex = Some(main);
        write_meta(dir, &meta)?;
    }
    write_statements(dir, &statements)?;
    Ok(MapReport {
        slug: dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        added: merged.added,
        removed: merged.removed,
        merged: merged.merged,
    })
}

/// Give a paper LaTeX source, then map it, merging with the statements the reader
/// added ([`rescan`] with `take_source`). `spec` is a `.tex`, `.zip`, `.tar.gz`/`.tgz`
/// or `.tar` on this computer, a folder of source, or an arXiv identifier; `None`
/// takes the e-print of the paper's own arXiv identifier. Source the paper already
/// had is replaced only once the new source has a main file.
pub fn add_source(dir: &Path, spec: Option<&str>, fetch: Fetch<'_>) -> Result<MapReport> {
    let meta = read_meta(dir)?;
    let tmp = dir.join("source.new");
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    let eprint = |id: &str| -> Result<bool> {
        let bytes = fetch(&format!("https://arxiv.org/e-print/{id}"))?;
        unpack_eprint(&bytes, &tmp)
    };
    let result = (|| -> Result<String> {
        let any = match spec.map(str::trim).filter(|s| !s.is_empty()) {
            None => {
                let id = meta.arxiv.as_deref().ok_or_else(|| {
                    Error::Protocol(
                        "This paper didn't come from arXiv: give a .tex, .zip or .tar.gz file"
                            .into(),
                    )
                })?;
                eprint(id)?
            }
            Some(s) => {
                let path = crate::engine::sources::expand_home(s);
                let lower = s.to_lowercase();
                let arxiv = arxiv_id(lower.strip_prefix("arxiv:").unwrap_or(s).trim());
                if path.is_dir() {
                    copy_source_dir(&path, &tmp)?
                } else if path.is_file() {
                    unpack_file(&path, &tmp)?
                } else if let Some(id) = arxiv {
                    eprint(&id)?
                } else {
                    return Err(Error::Protocol(format!(
                        "`{s}` isn't a file or folder here, or an arXiv identifier"
                    )));
                }
            }
        };
        if !any {
            return Err(Error::Protocol(
                "No LaTeX source there (only .tex, .sty, .cls, .bib and similar files are read)"
                    .into(),
            ));
        }
        latex_map::find_main(&read_source(&tmp)).ok_or_else(|| {
            Error::Protocol(
                "The source has no main .tex file (one with \\documentclass and \\begin{document})"
                    .into(),
            )
        })
    })();
    let main = match result {
        Ok(m) => m,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };
    let src = dir.join(SOURCE);
    if src.exists() {
        std::fs::remove_dir_all(&src)?;
    }
    std::fs::rename(&tmp, &src)?;
    let mut meta = meta;
    meta.main_tex = Some(main);
    write_meta(dir, &meta)?;
    rescan(dir, true)
}

/// A source file on this computer: a zip, a (gzipped) tarball, or one `.tex`.
fn unpack_file(path: &Path, to: &Path) -> Result<bool> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > MAX_SOURCE {
        return Err(Error::Protocol("the paper's source is too large".into()));
    }
    let bytes = std::fs::read(path)?;
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return extract_zip(&bytes, to);
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.to_lowercase().ends_with(".tex") && !bytes.starts_with(&[0x1f, 0x8b]) {
        std::fs::create_dir_all(to)?;
        std::fs::write(to.join(&name), &bytes)?;
        return Ok(true);
    }
    unpack_eprint(&bytes, to)
}

fn keep_source_file(rel: &Path) -> bool {
    rel.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SOURCE_EXTS.contains(&e.to_lowercase().as_str()))
}

/// Copy a folder's source files (text only, within the limits) into `to`.
fn copy_source_dir(from: &Path, to: &Path) -> Result<bool> {
    let (mut total, mut files) = (0u64, 0usize);
    let mut stack = vec![from.to_path_buf()];
    let mut any = false;
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)?.flatten() {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                // Not the workspace's own state, nor version control.
                if !e.file_name().to_string_lossy().starts_with('.') {
                    stack.push(p);
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let Ok(rel) = p.strip_prefix(from) else {
                continue;
            };
            if !keep_source_file(rel) {
                continue;
            }
            total += e.metadata().map(|m| m.len()).unwrap_or(0);
            files += 1;
            if total > MAX_SOURCE || files > MAX_SOURCE_FILES {
                return Err(Error::Protocol("the paper's source is too large".into()));
            }
            let dest = to.join(rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&p, dest)?;
            any = true;
        }
    }
    Ok(any)
}

/// Unpack a zip archive's source files (stored or deflated) into `to`.
fn extract_zip(data: &[u8], to: &Path) -> Result<bool> {
    let bad = || Error::Protocol("the zip archive is damaged".into());
    let u16_at = |i: usize| -> Option<usize> {
        Some(u16::from_le_bytes(data.get(i..i + 2)?.try_into().ok()?) as usize)
    };
    let u32_at = |i: usize| -> Option<usize> {
        Some(u32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?) as usize)
    };
    if data.len() < 22 {
        return Err(bad());
    }
    let from = data.len().saturating_sub(22 + 65535);
    let eocd = (from..=data.len() - 22)
        .rev()
        .find(|&i| &data[i..i + 4] == b"PK\x05\x06")
        .ok_or_else(bad)?;
    let count = u16_at(eocd + 10).ok_or_else(bad)?;
    let mut p = u32_at(eocd + 16).ok_or_else(bad)?;
    let (mut total, mut files) = (0u64, 0usize);
    let mut any = false;
    for _ in 0..count {
        if data.get(p..p + 4) != Some(b"PK\x01\x02") {
            return Err(bad());
        }
        let field = |o: usize| u16_at(p + o).ok_or_else(bad);
        let method = field(10)?;
        let csize = u32_at(p + 20).ok_or_else(bad)?;
        let size = u32_at(p + 24).ok_or_else(bad)?;
        let (nlen, xlen, clen) = (field(28)?, field(30)?, field(32)?);
        let local = u32_at(p + 42).ok_or_else(bad)?;
        let name =
            String::from_utf8_lossy(data.get(p + 46..p + 46 + nlen).ok_or_else(bad)?).into_owned();
        p += 46 + nlen + xlen + clen;
        if name.ends_with('/') {
            continue;
        }
        let Some(rel) = safe_rel(Path::new(&name)) else {
            continue;
        };
        if !keep_source_file(&rel) || rel.components().any(|c| c.as_os_str() == "__MACOSX") {
            continue;
        }
        total += size as u64;
        files += 1;
        if total > MAX_SOURCE || files > MAX_SOURCE_FILES {
            return Err(Error::Protocol("the paper's source is too large".into()));
        }
        if data.get(local..local + 4) != Some(b"PK\x03\x04") {
            return Err(bad());
        }
        let start = local
            + 30
            + u16_at(local + 26).ok_or_else(bad)?
            + u16_at(local + 28).ok_or_else(bad)?;
        let body = data.get(start..start + csize).ok_or_else(bad)?;
        let bytes = match method {
            0 => body.to_vec(),
            8 => {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(body)
                    .take(MAX_SOURCE + 1)
                    .read_to_end(&mut out)
                    .map_err(|_| bad())?;
                out
            }
            _ => continue,
        };
        let dest = to.join(&rel);
        if let Some(d) = dest.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(dest, bytes)?;
        any = true;
    }
    Ok(any)
}

/// `<title>` and `<author><name>` of the one entry in an arXiv API (Atom) reply.
pub fn arxiv_atom(xml: &str) -> Option<(String, Vec<String>)> {
    let entry = &xml[xml.find("<entry")?..];
    let tag = |s: &str, name: &str| -> Option<String> {
        let open = s.find(&format!("<{name}"))?;
        let body = &s[open..];
        let start = body.find('>')? + 1;
        let end = body.find(&format!("</{name}>"))?;
        (end >= start).then(|| unescape_xml(&body[start..end]))
    };
    let title = tag(entry, "title")?;
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() || title == "Error" {
        return None;
    }
    let mut authors = Vec::new();
    let mut rest = entry;
    while let Some(k) = rest.find("<author") {
        rest = &rest[k..];
        if let Some(n) = tag(rest, "name") {
            authors.push(n.trim().to_owned());
        }
        rest = &rest[rest.find("</author>").map_or(rest.len(), |e| e + 9)..];
    }
    Some((title, authors))
}

fn unescape_xml(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// `\title{…}`, plainly, if the source has one.
fn latex_title(tex: &str) -> Option<String> {
    let k = tex.find("\\title")?;
    let rest = &tex[k + 6..];
    let rest = match rest.trim_start().strip_prefix('[') {
        Some(r) => &r[r.find(']')? + 1..],
        None => rest,
    };
    let rest = rest.trim_start().strip_prefix('{')?;
    let mut depth = 1;
    let mut end = None;
    for (i, c) in rest.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let t = rest[..end?]
        .replace("\\\\", " ")
        .replace(['{', '}', '~'], " ");
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    (!t.is_empty()).then_some(t)
}

/// Unpack an arXiv e-print into `to`: a gzipped tarball, a gzipped single `.tex`, a plain
/// tarball, or plain TeX. Returns whether there was any source (arXiv sends the PDF
/// itself when it has none).
pub fn unpack_eprint(bytes: &[u8], to: &Path) -> Result<bool> {
    if is_pdf(bytes) {
        return Ok(false);
    }
    let data: Vec<u8> = if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(bytes)
            .take(MAX_SOURCE + 1)
            .read_to_end(&mut out)
            .map_err(|e| Error::Protocol(format!("the paper's source didn't unpack: {e}")))?;
        if out.len() as u64 > MAX_SOURCE {
            return Err(Error::Protocol("the paper's source is too large".into()));
        }
        out
    } else {
        bytes.to_vec()
    };
    if is_tar(&data) {
        return extract_tar(&data, to);
    }
    if is_pdf(&data) {
        return Ok(false);
    }
    let head = &data[..data.len().min(8192)];
    if !head.contains(&0) && head.contains(&b'\\') {
        std::fs::create_dir_all(to)?;
        std::fs::write(to.join("main.tex"), &data)?;
        return Ok(true);
    }
    Ok(false)
}

fn is_tar(b: &[u8]) -> bool {
    b.len() > 262 && &b[257..262] == b"ustar"
}

fn safe_rel(p: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(n) => out.push(n),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn extract_tar(data: &[u8], to: &Path) -> Result<bool> {
    let mut archive = tar::Archive::new(data);
    let (mut total, mut files) = (0u64, 0usize);
    let mut any = false;
    for entry in archive.entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?.into_owned();
        let Some(rel) = safe_rel(&path) else { continue };
        if !keep_source_file(&rel) {
            continue;
        }
        total += entry.size();
        files += 1;
        if total > MAX_SOURCE || files > MAX_SOURCE_FILES {
            return Err(Error::Protocol("the paper's source is too large".into()));
        }
        let dest = to.join(&rel);
        if let Some(d) = dest.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;
        std::fs::write(dest, buf)?;
        any = true;
    }
    Ok(any)
}

/// The text files of a paper's source, by path relative to `source/`.
pub fn read_source(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(rel) = p.strip_prefix(dir)
                && let Ok(bytes) = std::fs::read(&p)
            {
                let rel = rel.to_string_lossy().replace('\\', "/");
                out.insert(rel, String::from_utf8_lossy(&bytes).into_owned());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_parse() {
        let a = |s: &str| PaperSpec::parse(s).unwrap();
        assert_eq!(a("2101.00001"), PaperSpec::Arxiv("2101.00001".into()));
        assert_eq!(
            a("arXiv:2101.00001v2"),
            PaperSpec::Arxiv("2101.00001v2".into())
        );
        assert_eq!(a("math/0601001"), PaperSpec::Arxiv("math/0601001".into()));
        assert_eq!(
            a("https://arxiv.org/abs/2101.12345v3"),
            PaperSpec::Arxiv("2101.12345v3".into())
        );
        assert_eq!(
            a("https://arxiv.org/pdf/2101.12345.pdf"),
            PaperSpec::Arxiv("2101.12345".into())
        );
        assert_eq!(
            a("https://example.org/notes.pdf"),
            PaperSpec::Url("https://example.org/notes.pdf".into())
        );
        assert!(PaperSpec::parse("not a thing").is_err());
        assert!(PaperSpec::parse("").is_err());
        assert_eq!(arxiv_id("21.00001"), None);
        assert_eq!(arxiv_id("2101.001"), None);
    }

    #[test]
    fn atom_titles_and_authors() {
        let xml = "<feed><title>query</title><entry><id>x</id><title>Small  Things\n and &amp; Large</title><author><name>Ada Example</name></author><author><name>Bo Sample</name></author></entry></feed>";
        let (t, a) = arxiv_atom(xml).unwrap();
        assert_eq!(t, "Small Things and & Large");
        assert_eq!(a, ["Ada Example", "Bo Sample"]);
        assert_eq!(arxiv_atom("<feed></feed>"), None);
    }

    #[test]
    fn titles_from_latex() {
        assert_eq!(
            latex_title("\\title[Short]{A Long \\\\ Title}").as_deref(),
            Some("A Long Title")
        );
        assert_eq!(latex_title("no title"), None);
    }
}
