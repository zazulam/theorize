//! Papers: adding them (local PDF, arXiv with or without LaTeX source, a link), their
//! statement maps, anchors from scratchpads and the statuses they earn.

use std::io::Write;
use std::path::Path;
use theorize_engine::workspace::Workspace;
use theorize_engine::{Engine, Error, Result};
use theorize_schema::document::Severity;
use theorize_schema::papers::{CitationKind, PaperInfo, Statement, StatementStatus};
use theorize_schema::protocol::DocRef;

const PDF: &[u8] = b"%PDF-1.4\n% a stand-in for a paper\n%%EOF\n";

const TEX: &str = r"\documentclass{article}
\newtheorem{theorem}{Theorem}[section]
\newtheorem{lemma}[theorem]{Lemma}
\newtheorem{definition}[theorem]{Definition}
\title{Notes on Small Things}
\begin{document}
\section{Small things}
\begin{definition}\label{def:small}
A thing is small when it fits in a box.
\end{definition}
\begin{lemma}\label{lem:box}
Every box holds a small thing.
\end{lemma}
\begin{equation}\label{eq:size} s \le 1 \end{equation}
\end{document}
";

fn workspace() -> (tempfile::TempDir, Engine) {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("t")).unwrap();
    let e = Engine::open(ws).unwrap();
    (tmp, e)
}

fn tar_gz(files: &[(&str, &str)]) -> Vec<u8> {
    let mut b = tar::Builder::new(Vec::new());
    for (name, text) in files {
        let mut h = tar::Header::new_ustar();
        h.set_size(text.len() as u64);
        h.set_mode(0o644);
        h.set_entry_type(tar::EntryType::Regular);
        b.append_data(&mut h, name, text.as_bytes()).unwrap();
    }
    gz(&b.into_inner().unwrap())
}

fn gz(bytes: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(bytes).unwrap();
    e.finish().unwrap()
}

const ATOM: &str = "<feed><entry><title>Notes on Small Things</title><author><name>Ada Example</name></author></entry></feed>";

/// A fake arXiv: the PDF, the given e-print (or a failure) and the API's metadata.
fn arxiv(eprint: Option<Vec<u8>>) -> impl Fn(&str) -> Result<Vec<u8>> {
    move |url: &str| {
        if url.contains("/pdf/") {
            Ok(PDF.to_vec())
        } else if url.contains("/e-print/") {
            eprint
                .clone()
                .ok_or_else(|| Error::Protocol("no e-print".into()))
        } else if url.contains("export.arxiv.org") {
            Ok(ATOM.as_bytes().to_vec())
        } else {
            Err(Error::Protocol(format!("unexpected {url}")))
        }
    }
}

fn paper<'a>(papers: &'a [PaperInfo], slug: &str) -> &'a PaperInfo {
    papers.iter().find(|p| p.slug == slug).unwrap()
}

fn ids(p: &PaperInfo) -> Vec<&str> {
    p.statements
        .iter()
        .map(|s| s.statement.id.as_str())
        .collect()
}

#[test]
fn a_local_pdf_is_stored_in_the_workspace_with_an_empty_map() {
    let (tmp, mut e) = workspace();
    let pdf = tmp.path().join("Some Notes.pdf");
    std::fs::write(&pdf, PDF).unwrap();
    let never = |_: &str| -> Result<Vec<u8>> { panic!("no download for a local file") };
    let slug = e.add_paper_with(pdf.to_str().unwrap(), &never).unwrap();
    assert_eq!(slug, "some-notes");
    let dir = tmp.path().join("papers/some-notes");
    assert!(dir.join("paper.toml").is_file());
    assert!(dir.join("statements.toml").is_file());
    assert!(!dir.join("source").exists());
    let ps = e.papers().unwrap();
    let p = paper(&ps, "some-notes");
    assert_eq!(p.meta.title, "Some Notes");
    assert_eq!(p.meta.file.as_deref(), Some("Some Notes.pdf"));
    assert!(p.has_pdf && !p.has_source && p.statements.is_empty());
    assert_eq!(e.paper_pdf("some-notes").unwrap(), PDF);
    // Added again, it gets its own folder.
    let again = e.add_paper_with(pdf.to_str().unwrap(), &never).unwrap();
    assert_eq!(again, "some-notes-2");
    // Not a PDF: refused, and nothing is left behind.
    let txt = tmp.path().join("notes.txt");
    std::fs::write(&txt, "hello").unwrap();
    assert!(e.add_paper_with(txt.to_str().unwrap(), &never).is_err());
    e.remove_paper("some-notes-2").unwrap();
    assert_eq!(e.papers().unwrap().len(), 1);
}

#[test]
fn an_arxiv_paper_brings_its_latex_source_and_statement_map() {
    let (tmp, mut e) = workspace();
    let eprint = tar_gz(&[
        ("main.tex", TEX),
        ("README.md", "# not a scratchpad"),
        ("figure.png", "binary"),
    ]);
    let slug = e
        .add_paper_with("arXiv:2101.00001v2", &arxiv(Some(eprint)))
        .unwrap();
    assert_eq!(slug, "example-2101-00001");
    let dir = tmp.path().join("papers").join(&slug);
    assert!(dir.join("source/main.tex").is_file());
    assert!(!dir.join("source/figure.png").exists(), "only text is kept");
    let ps = e.papers().unwrap();
    let p = paper(&ps, &slug);
    assert_eq!(p.meta.title, "Notes on Small Things");
    assert_eq!(p.meta.authors, ["Ada Example"]);
    assert_eq!(p.meta.arxiv.as_deref(), Some("2101.00001v2"));
    assert_eq!(p.meta.main_tex.as_deref(), Some("main.tex"));
    assert_eq!(ids(p), ["section-1", "def-1.1", "lemma-1.2", "eq-1"]);
    let lemma = &p.statements[2].statement;
    assert_eq!(lemma.label.as_deref(), Some("lem:box"));
    assert_eq!(
        lemma.text,
        "\\label{lem:box}\nEvery box holds a small thing."
    );
    // The source's Markdown isn't listed as a scratchpad.
    assert!(e.list_documents().unwrap().is_empty());
}

#[test]
fn an_eprint_may_be_one_gzipped_file_or_absent() {
    let (_tmp, mut e) = workspace();
    let one = e
        .add_paper_with("2101.00002", &arxiv(Some(gz(TEX.as_bytes()))))
        .unwrap();
    let pdf_only = e
        .add_paper_with("2101.00003", &arxiv(Some(PDF.to_vec())))
        .unwrap();
    let failed = e.add_paper_with("math/0601001", &arxiv(None)).unwrap();
    let ps = e.papers().unwrap();
    assert_eq!(ids(paper(&ps, &one)).len(), 4);
    assert!(paper(&ps, &one).has_source);
    for slug in [&pdf_only, &failed] {
        let p = paper(&ps, slug);
        assert!(
            !p.has_source && p.statements.is_empty() && p.has_pdf,
            "{p:?}"
        );
    }
    assert_eq!(
        paper(&ps, &failed).meta.arxiv.as_deref(),
        Some("math/0601001")
    );
}

#[test]
fn a_link_must_be_a_pdf() {
    let (_tmp, mut e) = workspace();
    let html = |_: &str| Ok(b"<html>not a pdf</html>".to_vec());
    let err = e
        .add_paper_with("https://example.org/page", &html)
        .unwrap_err();
    assert!(err.to_string().contains("isn't a PDF"), "{err}");
    let pdf = |_: &str| Ok(PDF.to_vec());
    let slug = e
        .add_paper_with("https://example.org/files/small-things.pdf?dl=1", &pdf)
        .unwrap();
    assert_eq!(slug, "small-things");
    let ps = e.papers().unwrap();
    assert_eq!(
        paper(&ps, &slug).meta.url.as_deref(),
        Some("https://example.org/files/small-things.pdf?dl=1")
    );
}

/// A workspace with one LaTeX paper and a scratchpad citing it.
fn cited(scratchpad: &str) -> (tempfile::TempDir, Engine, String, theorize_schema::DocId) {
    let (tmp, mut e) = workspace();
    let slug = e
        .add_paper_with("2101.00001", &arxiv(Some(gz(TEX.as_bytes()))))
        .unwrap();
    std::fs::write(tmp.path().join("read.md"), scratchpad).unwrap();
    let doc = e
        .open_document(&DocRef::Path {
            path: "read.md".into(),
        })
        .unwrap();
    (tmp, e, slug, doc)
}

fn statement<'a>(
    ps: &'a [PaperInfo],
    slug: &str,
    id: &str,
) -> &'a theorize_schema::papers::StatementInfo {
    paper(ps, slug)
        .statements
        .iter()
        .find(|s| s.statement.id == id)
        .unwrap()
}

#[test]
fn claims_and_assumptions_citing_a_statement_give_it_a_status() {
    let pad = "# Reading\n\nBy {@lemma-1.2}, boxes hold things.\n\n```th\nbox = 3\nassume box > 0 \"a box\" @def-1.1\ncheck box + 1 > box \"holds\" @lemma-1.2\n```\n\n```th\ncheck 1 == 2 \"wrong\" @eq-1\ncheck 2 == 2 @eq-1\n```\n\n```th\nassume 1 > 2 @section-1\n```\n";
    let (_tmp, mut e, slug, doc) = cited(pad);
    // Before running: cited, so instantiated, but not checked.
    let ps = e.papers().unwrap();
    let lemma = statement(&ps, &slug, "lemma-1.2");
    assert_eq!(lemma.statuses, [StatementStatus::Instantiated]);
    let kinds: Vec<CitationKind> = lemma.citations.iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [CitationKind::Claim, CitationKind::Prose]);
    assert!(lemma.citations[0].status.is_none());

    e.run_document(&doc).unwrap();
    let ps = e.papers().unwrap();
    let lemma = statement(&ps, &slug, "lemma-1.2");
    assert_eq!(
        lemma.statuses,
        [StatementStatus::Instantiated, StatementStatus::Checked]
    );
    assert_eq!(lemma.citations[0].label, "holds");
    assert!(lemma.citations[0].check.is_some());
    // The assumption holds: an example of the definition.
    let def = statement(&ps, &slug, "def-1.1");
    assert_eq!(def.statuses, [StatementStatus::Instantiated]);
    assert_eq!(def.citations[0].kind, CitationKind::Assumption);
    // One claim fails: not checked.
    let eq = statement(&ps, &slug, "eq-1");
    assert_eq!(eq.citations.len(), 2);
    assert!(!eq.statuses.contains(&StatementStatus::Checked));
    // An assumption that doesn't hold isn't an example.
    let sec = statement(&ps, &slug, "section-1");
    assert!(sec.statuses.is_empty(), "{:?}", sec.statuses);

    // Read is the reader's mark.
    e.set_statement_read(&slug, "section-1", true).unwrap();
    let ps = e.papers().unwrap();
    assert_eq!(
        statement(&ps, &slug, "section-1").statuses,
        [StatementStatus::Read]
    );
    // Anchors cost the claims nothing: every cell ran without a warning.
    assert!(e.diagnostics(&doc).is_empty(), "{:?}", e.diagnostics(&doc));
}

#[test]
fn an_unknown_or_ambiguous_anchor_is_a_warning() {
    let pad = "# R\n\nSee {@theorem-9}.\n\n```th\ncheck 1 == 1 @lemma-7\n```\n";
    let (_tmp, mut e, slug, doc) = cited(pad);
    let d = e.diagnostics(&doc);
    assert_eq!(d.len(), 2, "{d:?}");
    assert!(d.iter().all(|x| x.severity == Severity::Warning));
    assert!(d.iter().any(|x| x.message.contains("`lemma-7`")), "{d:?}");
    // The claim still runs and passes.
    e.run_document(&doc).unwrap();
    assert_eq!(
        e.checks(&doc)[0].status,
        theorize_schema::records::CheckStatus::Pass
    );

    // A second paper with the same statement: the bare anchor is ambiguous...
    let other = e
        .add_paper_with("2101.00009", &arxiv(Some(gz(TEX.as_bytes()))))
        .unwrap();
    let text = e.document_text(&doc).unwrap().to_owned();
    let edited = text.replace("@lemma-7", "@lemma-1.2");
    std::fs::write(_tmp.path().join("read.md"), &edited).unwrap();
    let st = e.document(&doc).unwrap().hash.clone();
    e.edit_document(
        &doc,
        &[theorize_schema::document::TextEdit {
            range: theorize_schema::document::TextRange {
                start: 0,
                end: text.len(),
            },
            text: edited.clone(),
        }],
        &st,
    )
    .unwrap();
    let d = e.diagnostics(&doc);
    assert!(
        d.iter().any(|x| x.message.contains("several papers")),
        "{d:?}"
    );
    // ...and naming the paper settles it.
    let named = edited.replace("@lemma-1.2", &format!("@{slug}:lemma-1.2"));
    let h = e.document(&doc).unwrap().hash.clone();
    let len = e.document_text(&doc).unwrap().len();
    e.edit_document(
        &doc,
        &[theorize_schema::document::TextEdit {
            range: theorize_schema::document::TextRange { start: 0, end: len },
            text: named,
        }],
        &h,
    )
    .unwrap();
    let d = e.diagnostics(&doc);
    assert!(!d.iter().any(|x| x.message.contains("lemma")), "{d:?}");
    let ps = e.papers().unwrap();
    assert_eq!(statement(&ps, &slug, "lemma-1.2").citations.len(), 1);
    assert!(statement(&ps, &other, "lemma-1.2").citations.is_empty());
}

#[test]
fn readers_add_and_correct_statements_and_ids_stay_put() {
    let (tmp, mut e) = workspace();
    let pdf = tmp.path().join("scan.pdf");
    std::fs::write(&pdf, PDF).unwrap();
    let never = |_: &str| -> Result<Vec<u8>> { unreachable!() };
    let slug = e.add_paper_with(pdf.to_str().unwrap(), &never).unwrap();
    let st = |id: &str, number: &str, page: u32| Statement {
        id: id.into(),
        kind: "lemma".into(),
        name: "Lemma".into(),
        number: number.into(),
        text: "Every box holds a small thing.".into(),
        page: Some(page),
        origin: theorize_schema::papers::StatementOrigin::Reader,
        ..Default::default()
    };
    // An empty id comes from the kind and number.
    e.put_statement(&slug, st("", "3", 4), None).unwrap();
    e.put_statement(&slug, st("theorem-1", "1", 1), None)
        .unwrap();
    let ps = e.papers().unwrap();
    assert_eq!(ids(paper(&ps, &slug)), ["theorem-1", "lemma-3"]);
    // Correcting the number keeps the id anchors cite.
    e.put_statement(&slug, st("lemma-3", "2", 4), None).unwrap();
    let ps = e.papers().unwrap();
    let s = &paper(&ps, &slug).statements[1].statement;
    assert_eq!((s.id.as_str(), s.number.as_str()), ("lemma-3", "2"));
    // Renaming it is explicit, and can't take an id in use.
    assert!(
        e.put_statement(&slug, st("theorem-1", "2", 4), Some("lemma-3"))
            .is_err()
    );
    e.put_statement(&slug, st("lemma-2", "2", 4), Some("lemma-3"))
        .unwrap();
    assert!(e.put_statement(&slug, st("2.1", "2", 4), None).is_err());
    e.remove_statement(&slug, "theorem-1").unwrap();
    let ps = e.papers().unwrap();
    assert_eq!(ids(paper(&ps, &slug)), ["lemma-2"]);
    // Stored as TOML, with the text verbatim.
    let toml = std::fs::read_to_string(
        Path::new(&tmp.path().join("papers").join(&slug)).join("statements.toml"),
    )
    .unwrap();
    assert!(toml.contains("Every box holds a small thing."), "{toml}");
}
