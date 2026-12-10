//! The block structure of the documents in `tests/fixtures/blocks/`, as the engine scans
//! it, kept in `blocks.golden.json`. The web editor scans the same documents with its own
//! scanner (web/src/editor/blocks.test.ts) and must agree with this file, so a change to
//! either scanner that the other doesn't make fails one of the two tests.
//!
//! After an intended change: `UPDATE_GOLDEN=1 cargo test -p theorize-engine --test blocks_golden`.

use serde_json::{Value, json};
use theorize_engine::docs::index;
use theorize_schema::document::{Block, CellLang};

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/blocks")
}

fn range(r: &theorize_schema::document::TextRange) -> Value {
    json!([r.start, r.end])
}

fn scan(text: &str, path: &str) -> Value {
    let d = index(path, text).doc;
    let mut cells = Vec::new();
    let mut directives = Vec::new();
    for b in &d.blocks {
        match b {
            Block::Prose(_) => {}
            Block::Cell(c) => cells.push(json!({
                "lang": match &c.lang {
                    CellLang::Th => "th".to_string(),
                    CellLang::Python => "python".to_string(),
                    CellLang::Other(s) => s.clone(),
                },
                "range": range(&c.range),
                "source": range(&c.source_range),
            })),
            Block::View(v) => directives.push(json!({ "kind": "view", "range": range(&v.range) })),
            Block::Figure(f) => {
                directives.push(json!({ "kind": "figure", "range": range(&f.range) }))
            }
            Block::Exercise(x) => {
                directives.push(json!({ "kind": "exercise", "range": range(&x.range) }))
            }
            Block::Hint(x) => directives.push(json!({ "kind": "hint", "range": range(&x.range) })),
            Block::Solution(x) => {
                directives.push(json!({ "kind": "solution", "range": range(&x.range) }))
            }
            Block::Ink(x) => directives.push(json!({ "kind": "ink", "range": range(&x.range) })),
        }
    }
    json!({ "cells": cells, "directives": directives })
}

#[test]
fn block_ranges_match_the_golden_file() {
    let mut names: Vec<String> = std::fs::read_dir(dir())
        .unwrap()
        .filter_map(|e| {
            let n = e.unwrap().file_name().into_string().unwrap();
            n.ends_with(".md").then_some(n)
        })
        .collect();
    names.sort();
    assert!(names.len() >= 5, "fixtures missing: {names:?}");
    let mut all = serde_json::Map::new();
    for n in &names {
        let text = std::fs::read_to_string(dir().join(n)).unwrap();
        all.insert(n.clone(), scan(&text, n));
    }
    let got = serde_json::to_string_pretty(&Value::Object(all)).unwrap() + "\n";
    let golden = dir().join("blocks.golden.json");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&golden).unwrap_or_default();
    assert!(
        got == want,
        "the engine's block ranges changed; check web/src/editor/blocks.ts agrees, then \
         UPDATE_GOLDEN=1 cargo test -p theorize-engine --test blocks_golden\n{got}"
    );
}
