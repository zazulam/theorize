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

// ── the proof map: dependencies, "relied on", re-reading and adding source ─────

/// A made-up paper whose statements refer to each other, in their text and proofs.
fn chain_tex(extra_lemma: bool, with_theorem: bool) -> String {
    let mut t = String::from(
        r"\documentclass{article}
\newtheorem{theorem}{Theorem}[section]
\newtheorem{lemma}[theorem]{Lemma}
\newtheorem{definition}[theorem]{Definition}
\begin{document}
\section{Boxes}
\begin{definition}\label{def:box} A box holds things. \end{definition}
\begin{lemma}\label{lem:hold} Every box (as in Definition~\ref{def:box}) holds a small thing. \end{lemma}
",
    );
    if extra_lemma {
        t.push_str("\\begin{lemma}\\label{lem:new} A new lemma. \\end{lemma}\n");
    }
    t.push_str(
        r"\begin{lemma}\label{lem:two} Two boxes hold two things. \end{lemma}
\begin{proof} Apply Lemma~\ref{lem:hold} twice. \end{proof}
",
    );
    if with_theorem {
        t.push_str(
            r"\begin{theorem}\label{thm:main} All boxes hold things. \end{theorem}
\begin{proof} By \cref{lem:two} and \eqref{eq:count}. \begin{equation}\label{eq:count} n \ge 1 \end{equation} \end{proof}
",
        );
    }
    t.push_str("\\end{document}\n");
    t
}

fn deps<'a>(ps: &'a [PaperInfo], slug: &str, id: &str) -> Vec<&'a str> {
    statement(ps, slug, id)
        .statement
        .depends_on
        .iter()
        .map(String::as_str)
        .collect()
}

#[test]
fn dependencies_come_from_the_source_and_its_proofs() {
    let (tmp, mut e) = workspace();
    let slug = e
        .add_paper_with(
            "2101.00004",
            &arxiv(Some(gz(chain_tex(false, true).as_bytes()))),
        )
        .unwrap();
    let ps = e.papers().unwrap();
    assert_eq!(
        ids(paper(&ps, &slug)),
        [
            "section-1",
            "def-1.1",
            "lemma-1.2",
            "lemma-1.3",
            "theorem-1.4",
            "eq-1"
        ]
    );
    assert_eq!(deps(&ps, &slug, "lemma-1.2"), ["def-1.1"]);
    assert_eq!(deps(&ps, &slug, "lemma-1.3"), ["lemma-1.2"]);
    assert_eq!(deps(&ps, &slug, "theorem-1.4"), ["lemma-1.3", "eq-1"]);
    // Relied on: depended on, asserting something, and with nothing but read.
    let relied = |ps: &[PaperInfo], id: &str| {
        statement(ps, &slug, id)
            .statuses
            .contains(&StatementStatus::ReliedOn)
    };
    for id in ["lemma-1.2", "lemma-1.3", "eq-1"] {
        assert!(relied(&ps, id), "{id}");
    }
    // A definition isn't relied on; nothing depends on the theorem.
    assert!(!relied(&ps, "def-1.1") && !relied(&ps, "theorem-1.4"));
    // Empty lists aren't written to the file.
    let file = std::fs::read_to_string(
        tmp.path()
            .join("papers")
            .join(&slug)
            .join("statements.toml"),
    )
    .unwrap();
    assert!(
        file.contains("depends_on = [\"lemma-1.3\", \"eq-1\"]"),
        "{file}"
    );
    assert!(!file.contains("depends_added"), "{file}");

    // Checking a lemma ends its being taken on trust; being read doesn't.
    std::fs::write(
        tmp.path().join("read.md"),
        "# R\n\n```th\ncheck 1 + 1 == 2 \"two\" @lemma-1.2\n```\n",
    )
    .unwrap();
    let doc = e
        .open_document(&DocRef::Path {
            path: "read.md".into(),
        })
        .unwrap();
    e.run_document(&doc).unwrap();
    e.set_statement_read(&slug, "lemma-1.3", true).unwrap();
    let ps = e.papers().unwrap();
    assert_eq!(
        statement(&ps, &slug, "lemma-1.2").statuses,
        [StatementStatus::Instantiated, StatementStatus::Checked]
    );
    assert_eq!(
        statement(&ps, &slug, "lemma-1.3").statuses,
        [StatementStatus::Read, StatementStatus::ReliedOn]
    );
}

#[test]
fn rereading_the_source_keeps_ids_reads_and_the_readers_edits() {
    let (tmp, mut e) = workspace();
    let slug = e
        .add_paper_with(
            "2101.00005",
            &arxiv(Some(gz(chain_tex(false, true).as_bytes()))),
        )
        .unwrap();
    // The reader corrects the theorem's dependencies and reads a lemma.
    e.set_dependency(&slug, "theorem-1.4", "eq-1", false)
        .unwrap();
    e.set_dependency(&slug, "theorem-1.4", "def-1.1", true)
        .unwrap();
    assert!(
        e.set_dependency(&slug, "theorem-1.4", "theorem-1.4", true)
            .is_err()
    );
    assert!(
        e.set_dependency(&slug, "theorem-1.4", "lemma-9", true)
            .is_err()
    );
    e.set_statement_read(&slug, "lemma-1.3", true).unwrap();

    // A lemma is inserted in the source: those after it are renumbered.
    let main = tmp
        .path()
        .join("papers")
        .join(&slug)
        .join("source/main.tex");
    std::fs::write(&main, chain_tex(true, true)).unwrap();
    let r = e.rescan_paper(&slug).unwrap();
    assert_eq!(r.added, ["lemma-1.3-2"]);
    assert!(r.removed.is_empty());
    let ps = e.papers().unwrap();
    assert_eq!(
        ids(paper(&ps, &slug)),
        [
            "section-1",
            "def-1.1",
            "lemma-1.2",
            "lemma-1.3-2",
            "lemma-1.3",
            "theorem-1.4",
            "eq-1"
        ]
    );
    let two = &statement(&ps, &slug, "lemma-1.3").statement;
    assert_eq!(two.number, "1.4");
    assert!(two.read);
    assert_eq!(statement(&ps, &slug, "theorem-1.4").statement.number, "1.5");
    // The reader's removal and addition survive the refill.
    assert_eq!(deps(&ps, &slug, "theorem-1.4"), ["lemma-1.3", "def-1.1"]);

    // The theorem leaves the source: reported, and dependencies on it go too.
    std::fs::write(&main, chain_tex(true, false)).unwrap();
    let r = e.rescan_paper(&slug).unwrap();
    let gone: Vec<&str> = r.removed.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(gone, ["theorem-1.4", "eq-1"]);
    assert!(r.added.is_empty());
}

/// A zip archive of text files, stored or deflated.
fn zip(files: &[(&str, &str, bool)]) -> Vec<u8> {
    let crc = |b: &[u8]| {
        let mut c = 0xffff_ffffu32;
        for &x in b {
            c ^= u32::from(x);
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    (c >> 1) ^ 0xedb8_8320
                } else {
                    c >> 1
                };
            }
        }
        !c
    };
    let (mut out, mut cd) = (Vec::new(), Vec::new());
    for (name, text, deflate) in files {
        let raw = text.as_bytes();
        let body = if *deflate {
            let mut d =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            d.write_all(raw).unwrap();
            d.finish().unwrap()
        } else {
            raw.to_vec()
        };
        let method: u16 = if *deflate { 8 } else { 0 };
        let offset = out.len() as u32;
        let head = |sig: &[u8], central: bool| {
            let mut h = sig.to_vec();
            if central {
                h.extend(20u16.to_le_bytes());
            }
            h.extend(20u16.to_le_bytes());
            h.extend(0u16.to_le_bytes());
            h.extend(method.to_le_bytes());
            h.extend([0u8; 4]);
            h.extend(crc(raw).to_le_bytes());
            h.extend((body.len() as u32).to_le_bytes());
            h.extend((raw.len() as u32).to_le_bytes());
            h.extend((name.len() as u16).to_le_bytes());
            h.extend(0u16.to_le_bytes());
            if central {
                h.extend([0u8; 6]);
                h.extend(0u32.to_le_bytes());
                h.extend(offset.to_le_bytes());
            }
            h.extend(name.as_bytes());
            h
        };
        out.extend(head(b"PK\x03\x04", false));
        out.extend(&body);
        cd.extend(head(b"PK\x01\x02", true));
    }
    let cd_at = out.len() as u32;
    out.extend(&cd);
    out.extend(b"PK\x05\x06");
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((cd.len() as u32).to_le_bytes());
    out.extend(cd_at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

#[test]
fn source_added_to_a_pdf_only_paper_merges_with_the_readers_statements() {
    let (tmp, mut e) = workspace();
    let pdf = tmp.path().join("boxes.pdf");
    std::fs::write(&pdf, PDF).unwrap();
    let never = |_: &str| -> Result<Vec<u8>> { panic!("no download") };
    let slug = e.add_paper_with(pdf.to_str().unwrap(), &never).unwrap();
    let st = |name: &str, number: &str, text: &str| Statement {
        kind: theorize_engine::latex_map::kind_of(name),
        name: name.into(),
        number: number.into(),
        text: text.into(),
        page: Some(2),
        origin: theorize_schema::papers::StatementOrigin::Reader,
        ..Default::default()
    };
    // Without source, dependencies come from mentions in the text selected in the PDF,
    // once the statement mentioned is in the map.
    e.put_statement(
        &slug,
        st(
            "Theorem",
            "1.4",
            "Theorem 1.4. By Lemma 1.3 and (1), all boxes hold things.",
        ),
        None,
    )
    .unwrap();
    let ps = e.papers().unwrap();
    assert!(deps(&ps, &slug, "theorem-1.4").is_empty());
    e.put_statement(
        &slug,
        st("Lemma", "1.3", "Lemma 1.3. Two boxes hold two things."),
        None,
    )
    .unwrap();
    e.put_statement(&slug, st("Equation", "1", "n ≥ 1 (1)"), None)
        .unwrap();
    e.put_statement(
        &slug,
        st("Remark", "9", "Remark 9. Not in the source."),
        None,
    )
    .unwrap();
    e.set_statement_read(&slug, "lemma-1.3", true).unwrap();
    let ps = e.papers().unwrap();
    assert_eq!(deps(&ps, &slug, "theorem-1.4"), ["lemma-1.3", "eq-1"]);

    // Not from arXiv: no e-print to take.
    assert!(e.add_paper_source_with(&slug, None, &never).is_err());
    // A folder with no LaTeX in it is refused, and the paper keeps no source.
    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(
        e.add_paper_source_with(&slug, Some(empty.to_str().unwrap()), &never)
            .is_err()
    );
    assert!(!paper(&e.papers().unwrap(), &slug).has_source);

    // A zip of the source (stored and deflated entries).
    let archive = tmp.path().join("source.zip");
    std::fs::write(
        &archive,
        zip(&[
            ("paper/main.tex", &chain_tex(false, true), true),
            ("paper/notes.txt", "notes", false),
            ("paper/figure.png", "binary", false),
        ]),
    )
    .unwrap();
    let r = e
        .add_paper_source_with(&slug, Some(archive.to_str().unwrap()), &never)
        .unwrap();
    let mut merged = r.merged.clone();
    merged.sort();
    assert_eq!(merged, ["eq-1", "lemma-1.3", "theorem-1.4"]);
    assert!(r.removed.is_empty());
    let ps = e.papers().unwrap();
    let p = paper(&ps, &slug);
    assert!(p.has_source);
    assert_eq!(p.meta.main_tex.as_deref(), Some("paper/main.tex"));
    let dir = tmp.path().join("papers").join(&slug);
    assert!(dir.join("source/paper/notes.txt").is_file());
    assert!(!dir.join("source/paper/figure.png").exists());
    let lemma = &statement(&ps, &slug, "lemma-1.3").statement;
    assert!(lemma.read && lemma.page == Some(2));
    assert_eq!(lemma.label.as_deref(), Some("lem:two"));
    assert_eq!(deps(&ps, &slug, "lemma-1.3"), ["lemma-1.2"]);
    // The reader's remark, not in the source, stays.
    assert!(ids(p).contains(&"remark-9"));

    // A single .tex and a tarball work too, replacing the source.
    let tex = tmp.path().join("boxes.tex");
    std::fs::write(&tex, chain_tex(true, true)).unwrap();
    let r = e
        .add_paper_source_with(&slug, Some(tex.to_str().unwrap()), &never)
        .unwrap();
    assert_eq!(r.added.len(), 1);
    assert!(dir.join("source/boxes.tex").is_file() && !dir.join("source/paper").exists());
    let tgz = tmp.path().join("boxes.tar.gz");
    std::fs::write(&tgz, tar_gz(&[("main.tex", &chain_tex(false, true))])).unwrap();
    let r = e
        .add_paper_source_with(&slug, Some(tgz.to_str().unwrap()), &never)
        .unwrap();
    let gone: Vec<&str> = r.removed.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(gone.len(), 1, "{gone:?}");
}

#[test]
fn an_arxiv_paper_without_source_can_fetch_it_later() {
    let (_tmp, mut e) = workspace();
    let slug = e.add_paper_with("2101.00006", &arxiv(None)).unwrap();
    assert!(e.rescan_paper(&slug).is_err(), "no source to read yet");
    let r = e
        .add_paper_source_with(&slug, None, &arxiv(Some(gz(TEX.as_bytes()))))
        .unwrap();
    assert_eq!(r.added.len(), 4);
    let ps = e.papers().unwrap();
    assert_eq!(
        ids(paper(&ps, &slug)),
        ["section-1", "def-1.1", "lemma-1.2", "eq-1"]
    );
}

#[test]
fn anchors_read_as_statement_numbers_in_exports() {
    let pad = "# Reading\n\nBoxes hold things, by {@lemma-1.2} and {@theorem-9}.\n\n```th\ncheck 1 + 1 == 2 \"two\" @lemma-1.2 @eq-1\n```\n";
    let (_tmp, mut e, _slug, doc) = cited(pad);
    e.run_document(&doc).unwrap();
    let names = e.anchor_names();
    assert_eq!(names.text("lemma-1.2"), "Lemma 1.2");
    assert_eq!(names.text("@eq-1"), "Equation (1)");
    assert_eq!(names.text("theorem-9"), "@theorem-9");
    let a = names.get("lemma-1.2").unwrap();
    assert_eq!(a.link.as_deref(), Some("https://arxiv.org/abs/2101.00001"));
    let html = e
        .export_html(&doc, &theorize_engine::export::ExportOptions::default())
        .unwrap();
    assert!(
        html.contains(r#"href="https://arxiv.org/abs/2101.00001" title="Notes on Small Things: Lemma 1.2">Lemma 1.2</a> and <span class="anchor missing">@theorem-9</span>"#),
        "{}",
        &html[html.find("<main>").unwrap()..]
    );
    assert!(html.contains(r#"<span class="anchors"><a class="anchor""#));
    assert!(html.contains(">Equation (1)</a></span>"));
}
