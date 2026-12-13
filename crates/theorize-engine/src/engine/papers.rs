//! Papers (product design §14.4): adding them, their statement maps, the anchors that
//! cite statements from scratchpads, and each statement's status.
//!
//! - An anchor (`check … @lemma-2.1`, `assume … @def-1`, `{@lemma-2.1}` in prose) names
//!   a statement by id, or `@<paper>:<id>` when several papers have that id. One that
//!   names no statement is a warning, never an error that stops the cell.
//! - Statuses are computed from what cites a statement: **read** (marked by the
//!   reader), **instantiated** (an assumption citing it holds, or a cell cites it with a
//!   claim about an example) and **checked** (the claims citing it pass, and none fails),
//!   then **relied on**: another statement depends on it directly and it has none of
//!   those but read (§14.4).

use super::*;
use crate::papers::{self as store, PaperSpec};
use std::path::Path;
use theorize_expr::Anchor;
use theorize_schema::document::TextRange;
use theorize_schema::papers::{
    Citation, CitationKind, MapReport, PaperInfo, Statement, StatementInfo, StatementStatus,
};
use theorize_schema::records::CheckStatus;

/// Each paper's statement ids, by slug.
pub(super) type PaperIndex = BTreeMap<String, BTreeSet<String>>;

pub(super) fn load_index(root: &Path) -> PaperIndex {
    store::slugs(root)
        .into_iter()
        .map(|slug| {
            let ids = store::read_statements(&store::papers_dir(root).join(&slug))
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.id)
                .collect();
            (slug, ids)
        })
        .collect()
}

/// The (paper, statement id) an anchor names, or why it names none.
pub(super) fn resolve(
    ix: &PaperIndex,
    paper: Option<&str>,
    id: &str,
) -> std::result::Result<(String, String), String> {
    if let Some(p) = paper {
        return match ix.get(p) {
            None => Err(format!("There's no paper `{p}` in this workspace")),
            Some(ids) if ids.contains(id) => Ok((p.to_owned(), id.to_owned())),
            Some(_) => Err(format!("The paper `{p}` has no statement `{id}`")),
        };
    }
    let have: Vec<&String> = ix
        .iter()
        .filter(|(_, ids)| ids.contains(id))
        .map(|(p, _)| p)
        .collect();
    match have.as_slice() {
        [p] => Ok(((*p).clone(), id.to_owned())),
        [] if ix.is_empty() => Err(format!(
            "No paper here has a statement `{id}`: add the paper with Papers…"
        )),
        [] => Err(format!("No paper here has a statement `{id}`")),
        many => Err(format!(
            "`{id}` is in several papers ({}): name one, as @{}:{id}",
            many.iter()
                .map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            many[0]
        )),
    }
}

impl Engine {
    fn papers_root(&self) -> &Path {
        &self.ws.root
    }

    /// Reload the anchor index after a change and re-check open scratchpads' anchors.
    fn papers_changed(&mut self) {
        self.paper_index = load_index(self.papers_root());
        let ids: Vec<DocId> = self.docs.keys().cloned().collect();
        for id in ids {
            self.emit(EngineMsg::Diagnostics {
                doc: id.clone(),
                diagnostics: self.diagnostics(&id),
            });
        }
    }

    /// Warnings for anchors (in claims and prose) that name no statement.
    pub(super) fn anchor_diagnostics(&self, st: &DocState) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let mut warn = |a: &Anchor, start: usize, cell: Option<CellId>| {
            if let Err(message) = resolve(&self.paper_index, a.paper.as_deref(), &a.id) {
                out.push(Diagnostic {
                    severity: Severity::Warning,
                    message,
                    range: Some(TextRange {
                        start: start + a.span.start,
                        end: start + a.span.end,
                    }),
                    cell,
                });
            }
        };
        for c in st.cells() {
            if let Some(a) = st.analysis.get(&c.id) {
                for anchor in &a.anchors {
                    warn(anchor, c.source_range.start, Some(c.id.clone()));
                }
            }
        }
        for anchor in prose_anchors(st) {
            warn(&anchor, 0, None);
        }
        out
    }

    /// The workspace's papers, with their statements' statuses and citations.
    pub fn papers(&mut self) -> Result<Vec<PaperInfo>> {
        self.paper_index = load_index(self.papers_root());
        // Every scratchpad, so citations from ones not open in the app count too.
        self.list_documents()?;
        let mut cites: BTreeMap<(String, String), Vec<Citation>> = BTreeMap::new();
        let mut docs: Vec<&DocState> = self.docs.values().collect();
        docs.sort_by(|a, b| a.ix.doc.path.cmp(&b.ix.doc.path));
        for st in docs {
            for (key, c) in self.citations(st) {
                cites.entry(key).or_default().push(c);
            }
        }
        let root = self.papers_root().to_path_buf();
        let mut out = Vec::new();
        for slug in store::slugs(&root) {
            let dir = store::papers_dir(&root).join(&slug);
            let Ok(meta) = store::read_meta(&dir) else {
                continue;
            };
            let all = store::read_statements(&dir)?;
            let used: BTreeSet<String> = crate::proof_map::depended_on(&all)
                .into_iter()
                .map(str::to_owned)
                .collect();
            let statements = all
                .into_iter()
                .map(|s| {
                    let citations = cites
                        .remove(&(slug.clone(), s.id.clone()))
                        .unwrap_or_default();
                    let mut statuses = statuses(&s, &citations);
                    if relied_on(&s, &statuses, used.contains(&s.id)) {
                        statuses.push(StatementStatus::ReliedOn);
                    }
                    StatementInfo {
                        statuses,
                        statement: s,
                        citations,
                    }
                })
                .collect();
            out.push(PaperInfo {
                has_pdf: store::pdf_path(&dir, &meta).is_some(),
                has_source: store::has_source(&dir),
                slug,
                meta,
                statements,
            });
        }
        Ok(out)
    }

    pub(super) fn papers_msg(
        &mut self,
        added: Option<String>,
        report: Option<MapReport>,
    ) -> Result<Outgoing> {
        Ok(EngineMsg::Papers {
            papers: self.papers()?,
            added,
            report,
        }
        .into())
    }

    /// The reader adds (or removes) a statement's dependency on another.
    pub fn set_dependency(&mut self, slug: &str, id: &str, on: &str, add: bool) -> Result<()> {
        store::set_dependency(&self.paper(slug)?, id, on, add)
    }

    /// Read a paper's LaTeX source again and update its map (ids, read marks and the
    /// reader's edits are kept).
    pub fn rescan_paper(&mut self, slug: &str) -> Result<MapReport> {
        let report = store::rescan(&self.paper(slug)?, false)?;
        self.papers_changed();
        Ok(report)
    }

    /// Give a paper LaTeX source and map it (downloading only for arXiv).
    pub fn add_paper_source(&mut self, slug: &str, source: Option<&str>) -> Result<MapReport> {
        self.add_paper_source_with(slug, source, &sources::download)
    }

    /// [`Engine::add_paper_source`] with the downloads made by `fetch`.
    pub fn add_paper_source_with(
        &mut self,
        slug: &str,
        source: Option<&str>,
        fetch: store::Fetch<'_>,
    ) -> Result<MapReport> {
        let report = store::add_source(&self.paper(slug)?, source, fetch)?;
        self.papers_changed();
        Ok(report)
    }

    /// How anchors read in exports and the CLI: each statement's heading
    /// (`Lemma 2.1`) and its paper.
    pub fn anchor_names(&self) -> AnchorNames {
        let root = self.papers_root();
        let mut papers = BTreeMap::new();
        for slug in store::slugs(root) {
            let dir = store::papers_dir(root).join(&slug);
            let Ok(meta) = store::read_meta(&dir) else {
                continue;
            };
            let link = meta
                .arxiv
                .as_ref()
                .map(|id| format!("https://arxiv.org/abs/{id}"))
                .or(meta.url.clone());
            let headings = store::read_statements(&dir)
                .unwrap_or_default()
                .iter()
                .map(|s| (s.id.clone(), crate::proof_map::heading(s)))
                .collect();
            papers.insert(
                slug,
                PaperNames {
                    title: meta.title,
                    link,
                    headings,
                },
            );
        }
        AnchorNames {
            index: self.paper_index.clone(),
            papers,
        }
    }

    /// Where a scratchpad cites statements: its claims (with their latest status), the
    /// claims that haven't run yet, and prose.
    fn citations(&self, st: &DocState) -> Vec<((String, String), Citation)> {
        let ix = &self.paper_index;
        let doc = &st.ix.doc;
        let mut out = Vec::new();
        for c in st.cells() {
            let Some(a) = st.analysis.get(&c.id) else {
                continue;
            };
            if a.anchors.is_empty() {
                continue;
            }
            let base = c.source_range.start;
            // Each written anchor, in order; claims that ran take them up one by one.
            let mut written: Vec<(&Anchor, bool)> = a.anchors.iter().map(|x| (x, false)).collect();
            let mut checks: Vec<&Check> = st.checks.values().filter(|k| k.cell == c.id).collect();
            checks.sort_by_key(|k| {
                st.check_ids
                    .iter()
                    .find(|(_, id)| **id == k.id)
                    .map_or(usize::MAX, |((_, n), _)| *n)
            });
            for k in checks {
                for key in &k.anchors {
                    let Some(slot) = written
                        .iter_mut()
                        .find(|(w, used)| !*used && w.key() == *key)
                    else {
                        continue; // a claim recorded before its anchor was removed
                    };
                    slot.1 = true;
                    let at = base + slot.0.span.start;
                    let Ok(target) = resolve(ix, slot.0.paper.as_deref(), &slot.0.id) else {
                        continue;
                    };
                    out.push((
                        target,
                        Citation {
                            kind: if k.assume {
                                CitationKind::Assumption
                            } else {
                                CitationKind::Claim
                            },
                            doc: doc.id.clone(),
                            path: doc.path.clone(),
                            cell: Some(c.id.clone()),
                            check: Some(k.id.clone()),
                            label: k.label.clone(),
                            status: Some(k.status),
                            at: at as u32,
                        },
                    ));
                }
            }
            for (w, used) in written {
                if used {
                    continue;
                }
                let Ok(target) = resolve(ix, w.paper.as_deref(), &w.id) else {
                    continue;
                };
                let line = line_at(&c.source, w.span.start);
                out.push((
                    target,
                    Citation {
                        kind: if line.starts_with("assume") {
                            CitationKind::Assumption
                        } else {
                            CitationKind::Claim
                        },
                        doc: doc.id.clone(),
                        path: doc.path.clone(),
                        cell: Some(c.id.clone()),
                        check: None,
                        label: line,
                        status: None,
                        at: (base + w.span.start) as u32,
                    },
                ));
            }
        }
        for a in prose_anchors(st) {
            if let Ok(target) = resolve(ix, a.paper.as_deref(), &a.id) {
                out.push((
                    target,
                    Citation {
                        kind: CitationKind::Prose,
                        doc: doc.id.clone(),
                        path: doc.path.clone(),
                        cell: None,
                        check: None,
                        label: line_at(&st.text, a.span.start),
                        status: None,
                        at: a.span.start as u32,
                    },
                ));
            }
        }
        out
    }

    /// Add a paper from a local PDF, an arXiv identifier or a link (downloading only now).
    pub fn add_paper(&mut self, source: &str) -> Result<String> {
        self.add_paper_with(source, &sources::download)
    }

    /// [`Engine::add_paper`] with the downloads made by `fetch`.
    pub fn add_paper_with(&mut self, source: &str, fetch: store::Fetch<'_>) -> Result<String> {
        let spec = PaperSpec::parse(source)?;
        let slug = store::add(self.papers_root(), &spec, fetch)?;
        self.papers_changed();
        Ok(slug)
    }

    pub fn remove_paper(&mut self, slug: &str) -> Result<()> {
        store::remove(self.papers_root(), slug)?;
        self.papers_changed();
        Ok(())
    }

    /// A paper's PDF.
    pub fn paper_pdf(&self, slug: &str) -> Result<Vec<u8>> {
        let dir = store::paper_dir(self.papers_root(), slug)?;
        let meta = store::read_meta(&dir)?;
        let path = store::pdf_path(&dir, &meta)
            .ok_or_else(|| Error::Protocol(format!("The paper `{slug}` has no PDF")))?;
        Ok(std::fs::read(path)?)
    }

    fn paper(&self, slug: &str) -> Result<std::path::PathBuf> {
        let dir = store::paper_dir(self.papers_root(), slug)?;
        if !dir.join("paper.toml").is_file() {
            return Err(Error::Protocol(format!("No paper `{slug}` here")));
        }
        Ok(dir)
    }

    pub fn put_statement(
        &mut self,
        slug: &str,
        statement: Statement,
        replaces: Option<&str>,
    ) -> Result<()> {
        store::put_statement(&self.paper(slug)?, statement, replaces)?;
        self.papers_changed();
        Ok(())
    }

    pub fn remove_statement(&mut self, slug: &str, id: &str) -> Result<()> {
        store::remove_statement(&self.paper(slug)?, id)?;
        self.papers_changed();
        Ok(())
    }

    pub fn set_statement_read(&mut self, slug: &str, id: &str, read: bool) -> Result<()> {
        store::set_read(&self.paper(slug)?, id, read)
    }
}

/// One paper's statement headings, for [`AnchorNames`].
#[derive(Debug, Clone, Default)]
pub struct PaperNames {
    pub title: String,
    /// Where the paper can be read: its arXiv page or the link it came from.
    pub link: Option<String>,
    pub headings: BTreeMap<String, String>,
}

/// What anchors name, as text: `@lemma-2.1` → "Lemma 2.1".
#[derive(Debug, Clone, Default)]
pub struct AnchorNames {
    index: PaperIndex,
    papers: BTreeMap<String, PaperNames>,
}

/// An anchor, named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedAnchor {
    /// The statement's heading (`Lemma 2.1`).
    pub heading: String,
    pub paper: String,
    pub paper_title: String,
    pub link: Option<String>,
}

impl AnchorNames {
    /// The statement an anchor (`lemma-2.1`, `notes:lemma-2.1`, with or without `@`)
    /// names, or `None` when it names none.
    pub fn get(&self, key: &str) -> Option<NamedAnchor> {
        let (paper, id) = theorize_expr::parse_anchor(key.trim_start_matches('@'))?;
        let (slug, id) = resolve(&self.index, paper.as_deref(), &id).ok()?;
        let p = self.papers.get(&slug)?;
        Some(NamedAnchor {
            heading: p.headings.get(&id)?.clone(),
            paper_title: p.title.clone(),
            link: p.link.clone(),
            paper: slug,
        })
    }

    /// An anchor's heading, or the anchor as written (`@key`) when it names nothing.
    pub fn text(&self, key: &str) -> String {
        self.get(key)
            .map(|a| a.heading)
            .unwrap_or_else(|| format!("@{}", key.trim_start_matches('@')))
    }
}

/// `{@…}` anchors in a scratchpad's prose (outside cells), with spans in the document.
fn prose_anchors(st: &DocState) -> Vec<Anchor> {
    if !st.text.contains("{@") {
        return vec![];
    }
    let cells: Vec<(usize, usize)> = st.cells().map(|c| (c.range.start, c.range.end)).collect();
    theorize_expr::prose_anchors(&st.text)
        .into_iter()
        .filter(|a| {
            !cells
                .iter()
                .any(|(s, e)| a.span.start >= *s && a.span.start < *e)
        })
        .collect()
}

/// The trimmed line of `text` holding byte `at` (at most 160 characters).
fn line_at(text: &str, at: usize) -> String {
    let at = at.min(text.len());
    let start = text[..at].rfind('\n').map_or(0, |k| k + 1);
    let end = text[at..].find('\n').map_or(text.len(), |k| at + k);
    let line = text[start..end].trim();
    let mut s: String = line.chars().take(160).collect();
    if line.chars().count() > 160 {
        s.push('…');
    }
    s
}

/// Whether a statement is **relied on**: another statement depends on it (`used`), it
/// asserts something (not a definition, notation or a section), and it has no status
/// beyond read. A status added later (formalized, proved here) ends it too.
pub fn relied_on(s: &Statement, statuses: &[StatementStatus], used: bool) -> bool {
    used && !crate::proof_map::asserts_nothing(s)
        && statuses.iter().all(|x| *x == StatementStatus::Read)
}

/// A statement's statuses, from the reader's mark and what cites it.
pub fn statuses(s: &Statement, citations: &[Citation]) -> Vec<StatementStatus> {
    let mut out = Vec::new();
    if s.read {
        out.push(StatementStatus::Read);
    }
    let code = |c: &&Citation| c.kind != CitationKind::Prose;
    let instantiated = citations.iter().filter(code).any(|c| match c.kind {
        CitationKind::Assumption => c.status == Some(CheckStatus::Pass),
        // A claim about something that isn't an example doesn't count.
        _ => c.status != Some(CheckStatus::Unmet),
    });
    if instantiated {
        out.push(StatementStatus::Instantiated);
    }
    let claims: Vec<&Citation> = citations
        .iter()
        .filter(|c| c.kind == CitationKind::Claim)
        .collect();
    let passes = claims.iter().any(|c| c.status == Some(CheckStatus::Pass));
    let fails = claims
        .iter()
        .any(|c| matches!(c.status, Some(CheckStatus::Fail | CheckStatus::Error)));
    if passes && !fails {
        out.push(StatementStatus::Checked);
    }
    out
}
