---
title: Runs
summary: Every run of a scratchpad is recorded with its text, parameters, objects and claims; reopen one read-only, compare two, restore an old run's code, label and star runs.
keywords: [runs, history, run history, compare, comparison, diff, restore, revert, label, star, pin, manifest, reopen, previous run, claims history, theorize runs]
related: [history/figures, history/export]
---
# Runs

Each time a scratchpad runs (the Run button, ⌘⇧↵, a cell, a parameter move that re-runs
cells, or an agent), Theorize records a **run**: when and by whom, the cells it executed
and their outputs, and the state it left behind: the scratchpad's text, the parameter
values, a summary and facts for each object, and every claim's result. Nothing is lost
when you edit: you can always go back and look.

## The Runs panel

**Runs** in the explorer lists the active scratchpad's runs, newest first. Each row shows:

- a **star** (☆/★): click it to star the run. Starred runs are kept when old runs are
  pruned, and are easy to find again;
- its **number**: 1 is the scratchpad's first run, so the newest has the highest number;
- its **label**, if you gave it one;
- the **claims tally**, e.g. `2✓ 1✗` (passed, and failed or errored);
- the **time** (today's runs show just the time; older ones the date too).

Click a run to select it; **⇧-click** (or ⌘-click) a second to select two. With one run
selected you get **Open run** and **Label…**; with two, **Compare**.

## Labels and stars

Double-click a run's label (or select it and press **Label…**) to name it, e.g. "after the
limit-cycle fix". Enter saves, Esc cancels, an empty label removes it. The star toggles
on hover, or from the banner of an open run.

## Opening a run

Double-click a run (or select it and press **Open run**, or Enter) to see the scratchpad
**as it was**: its text at that run, read-only, with that run's recorded outputs and
claims under each cell. A banner at the top says which run you're viewing, its time,
who ran it, its claims and parameter values:

> Viewing run 13 · Restore this code · Back to current

- **Back to current** (or Esc) returns to the live scratchpad.
- **Restore this code** replaces the scratchpad's text with the run's, as one edit (⌘Z
  undoes it). It doesn't run anything: press Run to see its results again.

Live views in an old run show the picture the run kept of them (a figure frozen during
that run, or an agent's snapshot), or a note that the view wasn't recorded; the live view
is in the current scratchpad. Cells the run didn't execute (a parameter move re-runs only
the cells that depend on it) show what they last printed before it.

Runs recorded before Theorize kept each run's state open with a note that no state was
recorded, and show the cells' outputs only.

## Comparing two runs

Select two runs and press **Compare**. The sheet reads from the older to the newer
("Compare run 13 → 14", with how far apart they were and who ran them):

- **Code**: each cell that changed, was added or was removed, as a line diff (added lines
  tinted green, removed red, unchanged context around them). If text outside the cells
  changed, "Text around the cells changed" expands to the whole document's diff.
- **Params**: each parameter's value, `μ 0.3 → 0.4` when it changed.
- **Claims**: claims that changed, `✗ → ✓ radius = √μ`, with their values on both sides
  (`0.548 vs 0.55 → 0.632 vs 0.632`); the unchanged ones fold into a summary line.
- **Objects**: objects added, removed or changed: the summary before and after, and each
  fact that changed (`det −2 → −3`).
- **Views**: the snapshots kept with each run (figures, agents' snapshots), side by side.

**Restore run 13 code** in the sheet restores the older run's text.

## From the command line

The `theorize` command-line tool isn't installed with the app. Build it from a source
checkout with [Rust](https://rustup.rs): `cargo install --locked --path crates/theorize-cli`.

```sh
theorize runs doc.md                 # the newest 20 runs: number, ★, time, status, claims, label
theorize runs doc.md --limit 50
theorize runs doc.md --compare 3 latest  # what changed from run 3 to the newest
```

On the command line runs have the same numbers as in the app (1 is the first run);
`--compare` also takes `latest` and run IDs (`run_…`). Agents use the same numbers.
