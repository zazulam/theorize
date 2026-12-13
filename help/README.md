---
title: About these help pages
summary: How Theorize's built-in help is organised, and how to add a page.
keywords: [help, docs, contributing]
---
# About these help pages

These pages are the help Theorize shows inside the app (and the reference agents get). Each
page is a Markdown file with front matter:

```yaml
---
title: Spectra of random and data matrices     # shown in the help index
summary: One sentence for search results.
keywords: [marchenko-pastur, semicircle, ks]    # extra search terms
related: [ml/optimizer-lab, views/spectrum]     # other pages, by path without .md
---
```

- One topic per page; start from what the user wants to do, then the details.
- Examples are runnable: copy a `th` or Python block into a scratchpad cell.
- Folders: `reference/` (the native cell language and every built-in function), `views/` (each view
  kind: what it shows, its tools and keys), `writing/` (handwriting), `ml/` (models, data, spectra,
  optimizers), `algebra/` (character tables, representations, equivariance), `history/` (runs,
  figures, export), `interop/` (Jupyter), `lessons/` (learning with and writing lessons),
  `reading/` (papers: the paper pane, statements and anchors, Lean companions), `addons/`
  (optional parts: Lean).
- `reference/functions.md` is generated from the engine: edit `crates/theorize-native/src/reference.rs`
  and run `UPDATE_REFERENCE=1 cargo test -p theorize-engine --test reference`.
