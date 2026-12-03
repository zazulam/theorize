---
title: Export as HTML
summary: Export a scratchpad as one self-contained HTML file — prose, typeset maths, figures, outputs and claims, and optionally the code — from the app or with `theorize export`.
keywords: [export, html, share, publish, write-up, static, self-contained, print, theorize export, include code, no-run]
related: [history/figures, history/runs]
---
# Export as HTML

Export turns a scratchpad into **one self-contained HTML file** you can send, open in any
browser or print: the prose, the maths typeset (KaTeX, with its fonts inside the file),
figures, each cell's recorded outputs and claims (✓/✗ with their values), and, if you ask
for it, the code.

## From the app

**Export as HTML…** from the command palette (⌘K) or ⌘⇧E. Choose:

- **Include code**: the code cells above their outputs. Without it the page shows outputs
  and claims only (the choice is remembered).
- **Save to**: a path in the workspace; empty means `export/<name>.html`.

When it's done a message shows where the file is; **Reveal** shows it in Finder.

**Views become pictures.** Each live view on screen in the scratchpad goes in as a
picture of what it shows right now (its current parameter values, zoom and selection).
Views not on screen are drawn by the engine's own renderer where it can; a view it
can't draw (e.g. a view of a Python-only object) is left as a note in the page. To be
sure a view is exported as you see it, scroll it into view first, or freeze it as a
[figure](figures.md).

## From the command line

The `theorize` command-line tool isn't installed with the app. Build it from a source
checkout with [Rust](https://rustup.rs): `cargo install --locked --path crates/theorize-cli`.

```sh
theorize export doc.md                 # runs it, writes export/doc.html
theorize export doc.md --code          # with the code cells
theorize export doc.md -o out.html     # somewhere else
theorize export doc.md --no-run        # use the recorded outputs, don't run
```

`theorize export` runs the scratchpad first (unless `--no-run`), so outputs and claims
are fresh. Headless, there's no screen: the engine draws every view it can with its
native renderer, and notes the views it cannot draw ("not exported: export from the
app to include it"). Figures always export, since their pictures are stored.
