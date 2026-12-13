//! The function reference (`theorize_native::reference`) is complete and true: every
//! example runs in the engine with all its claims holding, every built-in name has an
//! entry, and the generated help page and completions are up to date.

use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_native::reference::{self, ENTRIES};
use theorize_schema::protocol::DocRef;
use theorize_schema::records::CheckStatus;

#[test]
fn every_example_runs_and_its_claims_hold() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("ref")).unwrap();
    let mut e = Engine::open(ws).unwrap();
    let mut bad = Vec::new();
    for (n, entry) in ENTRIES.iter().enumerate() {
        let path = format!("ex{n}.md");
        std::fs::write(
            tmp.path().join(&path),
            format!("# {}\n\n```th\n{}\n```\n", entry.name, entry.example),
        )
        .unwrap();
        let doc = e.open_document(&DocRef::Path { path }).unwrap();
        e.run_document(&doc).unwrap();
        let diags: Vec<String> = e.diagnostics(&doc).into_iter().map(|d| d.message).collect();
        let checks = e.checks(&doc);
        let failing: Vec<String> = checks
            .iter()
            .filter(|c| c.status != CheckStatus::Pass)
            .map(|c| format!("{} is {:?}", c.label, c.status))
            .collect();
        if checks.is_empty() || !failing.is_empty() || !diags.is_empty() {
            bad.push(format!("{}: {failing:?} {diags:?}", entry.name));
        }
    }
    assert!(
        bad.is_empty(),
        "examples that don't hold:\n{}",
        bad.join("\n")
    );
}

#[test]
fn every_builtin_has_an_entry() {
    use theorize_expr::builtins::*;
    let names: Vec<&str> = reference::names().collect();
    let missing: Vec<&&str> = CFUN
        .iter()
        .chain(RFUN)
        .chain(CELL_FUNCS)
        .chain(CONSTANTS)
        .chain(CELL_CONSTANTS)
        .filter(|n| !names.contains(n))
        .collect();
    assert!(
        missing.is_empty(),
        "built-ins with no reference entry: {missing:?}"
    );
    let mut seen = std::collections::HashSet::new();
    for n in &names {
        assert!(seen.insert(n), "`{n}` is documented twice");
    }
}

#[test]
fn generated_files_are_current() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (file, text) in [
        ("help/reference/functions.md", reference::markdown()),
        ("web/src/editor/reference.json", reference::json()),
    ] {
        let path = root.join(file);
        if std::env::var_os("UPDATE_REFERENCE").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &text).unwrap();
        }
        // (Windows checkouts may have CRLF line ends.)
        let on_disk = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert!(
            on_disk == text,
            "{file} is out of date: run `UPDATE_REFERENCE=1 cargo test -p theorize-engine --test reference`"
        );
    }
}

#[test]
fn the_language_page_examples_run_and_hold() {
    page_examples_hold("help/reference/language.md", 6);
}

#[test]
fn the_reading_page_examples_run_and_hold() {
    page_examples_hold("help/reading/papers.md", 2);
}

/// Every `th` block of a help page runs without a problem and its claims hold, in a
/// workspace with a paper whose statements the examples cite.
fn page_examples_hold(page: &str, at_least: usize) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let page = std::fs::read_to_string(root.join(page))
        .unwrap()
        .replace("\r\n", "\n");
    let blocks: Vec<&str> = page
        .split("```th\n")
        .skip(1)
        .map(|b| b.split("\n```").next().unwrap())
        .collect();
    assert!(blocks.len() >= at_least, "found {} th blocks", blocks.len());
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("lang")).unwrap();
    let paper = tmp.path().join("papers/notes");
    std::fs::create_dir_all(&paper).unwrap();
    std::fs::write(
        paper.join("paper.toml"),
        "title = \"Notes\"\nadded = \"2026-01-01\"\n",
    )
    .unwrap();
    std::fs::write(
        paper.join("statements.toml"),
        "[[statement]]\nid = \"def-1.2\"\nkind = \"def\"\nname = \"Definition\"\nnumber = \"1.2\"\n\n\
         [[statement]]\nid = \"lemma-2.1\"\nkind = \"lemma\"\nname = \"Lemma\"\nnumber = \"2.1\"\n\n\
         [[statement]]\nid = \"eq-4\"\nkind = \"eq\"\nname = \"Equation\"\nnumber = \"4\"\n",
    )
    .unwrap();
    let mut e = Engine::open(ws).unwrap();
    let mut bad = Vec::new();
    for (n, b) in blocks.iter().enumerate() {
        let path = format!("lang{n}.md");
        std::fs::write(
            tmp.path().join(&path),
            format!("# example\n\n```th\n{b}\n```\n"),
        )
        .unwrap();
        let doc = e.open_document(&DocRef::Path { path }).unwrap();
        e.run_document(&doc).unwrap();
        let diags: Vec<String> = e.diagnostics(&doc).into_iter().map(|d| d.message).collect();
        let checks = e.checks(&doc);
        let failing: Vec<String> = checks
            .iter()
            .filter(|c| c.status != CheckStatus::Pass)
            .map(|c| format!("{} is {:?}", c.label, c.status))
            .collect();
        if checks.is_empty() || !failing.is_empty() || !diags.is_empty() {
            bad.push(format!("block {n}:\n{b}\n→ {failing:?} {diags:?}"));
        }
    }
    assert!(
        bad.is_empty(),
        "language page examples that don't hold:\n{}",
        bad.join("\n\n")
    );
}

/// The imports page: its first cell is `lib/dynamics.md`; the second imports from it.
#[test]
fn the_imports_page_example_runs_and_holds() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let page = std::fs::read_to_string(root.join("help/reference/imports.md"))
        .unwrap()
        .replace("\r\n", "\n");
    let blocks: Vec<&str> = page
        .split("```th\n")
        .skip(1)
        .map(|b| b.split("\n```").next().unwrap())
        .collect();
    assert_eq!(blocks.len(), 2, "a library cell and an importing cell");
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("lib")).unwrap();
    for (path, b) in [("lib/dynamics.md", blocks[0]), ("use.md", blocks[1])] {
        std::fs::write(
            tmp.path().join(path),
            format!("# example\n\n```th\n{b}\n```\n"),
        )
        .unwrap();
    }
    let ws = Workspace::init(tmp.path(), Some("imports")).unwrap();
    let mut e = Engine::open(ws).unwrap();
    for path in ["lib/dynamics.md", "use.md"] {
        let doc = e
            .open_document(&DocRef::Path { path: path.into() })
            .unwrap();
        e.run_document(&doc).unwrap();
        let checks = e.checks(&doc);
        assert!(!checks.is_empty(), "{path} has claims");
        for c in checks {
            assert_eq!(
                c.status,
                CheckStatus::Pass,
                "{path}: {} ({:?})",
                c.label,
                c.message
            );
        }
        assert!(
            e.diagnostics(&doc).is_empty(),
            "{path}: {:?}",
            e.diagnostics(&doc)
        );
    }
}
