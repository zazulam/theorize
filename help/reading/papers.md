---
title: Reading a paper
summary: Add a paper (a PDF, an arXiv identifier or a link) to the workspace, read it in the paper pane, cite its theorems, lemmas and equations from claims with @anchors, and see in the proof map which statements rest on which, so each shows whether it has an example, whether its claims pass, and whether you're taking it on trust.
keywords: [paper, pdf, arxiv, latex, statement, theorem, lemma, definition, equation, anchor, cite, "@", read, instantiated, checked, relied on, depends on, dependency, proof map, re-read source, add source, paper pane]
related: [reference/language, history/runs]
---
# Reading a paper

Theorize keeps a paper beside your scratchpads: its PDF, the list of its statements
(definitions, theorems, lemmas, numbered equations, sections) with the paper's own
numbers, and, for each statement, what you've done with it. You make a statement
concrete in a scratchpad and **cite** it from the claims that check it:

```th
A = mat(2, 1; 1, 2)
assume det(A) != 0 "A is invertible" @def-1.2
check rank(A) == 2 "full rank" @lemma-2.1
```

## Adding a paper

Open **Papers…** (the command palette, or the paper pane's header) and give one of:

| Give | Theorize stores |
|---|---|
| a PDF on this computer (or press **PDF…**) | a copy of the PDF |
| an arXiv identifier: `2101.00001`, `arXiv:2101.00001v2`, an arxiv.org link | the PDF, its title and authors, and the LaTeX source when arXiv has it |
| a link to a PDF | the PDF |

The paper goes in the workspace's `papers/<name>/` folder: `paper.toml` (title, authors,
where it came from, when it was added), the PDF, the LaTeX source in `source/` when there
is one, and `statements.toml`, the statement map. Nothing is uploaded anywhere, and
nothing is downloaded until you press **Add**.

## The statement map

With LaTeX source, Theorize lists the paper's statements from it: every environment
declared with `\newtheorem` (sharing counters as `\newtheorem{lemma}[theorem]{Lemma}` does,
numbered within sections as `[section]` asks), the usual `theorem`, `lemma`,
`definition` and so on, numbered equations (`equation`, `align` and the like, with
`\tag`, `\nonumber` and `subequations`), and sections, including an appendix's. It works
the numbers out as LaTeX would; when a paper numbers things its own way, correct them.
The text shown for a statement is always the paper's own source, verbatim.

A paper without LaTeX source starts with an empty map. **Select a statement's text in
the PDF** and choose **Add statement**, then give its kind (Lemma, Definition, …) and the
paper's number. The **+** in the pane's header adds one without selecting.

### The source changed, or arrived later

- **Re-read source** (above the statements) reads the LaTeX again after it changed, for
  instance after you replaced the files in `papers/<name>/source/` with a newer version.
  Each statement keeps its anchor, its Read mark and your corrections: it is matched by
  its `\label`, then by its unchanged text (so a renumbered lemma keeps its anchor), then
  by kind and number. A message says what is new and what is no longer in the source;
  citations of a statement that left say so with a warning.
- **Add LaTeX source…** gives a paper that has none its source: a `.tex`, a `.zip` or
  `.tar.gz` of the source, or a folder, on this computer; or, for a paper from arXiv,
  **From arXiv** downloads its source then. The statements are read from it, and the ones
  you added by hand are matched by kind and number: they take the source's text and keep
  their anchors, pages and Read marks. Statements the source doesn't have stay.

Each statement has an **anchor**, `<kind>-<number>`: `lemma-2.1`, `theorem-3`, `def-1.2`,
`eq-4`, `section-2`. Click a statement to see its source, copy its anchor and see what
cites it. **Edit** corrects its number, title or text; the anchor stays as it was, so
citations keep working (change it in the same form only to fix it).

## Citing a statement

- **From a claim or an assumption:** write one or more anchors at the end of the line:
  `check … "label" @lemma-2.1 @eq-4`. They don't change what the claim checks.
- **From prose:** write `{@lemma-2.1}`. It shows as a chip; click it to open the paper at
  the statement.
- **With several papers** that have the same statement, name the paper:
  `@<paper>:lemma-2.1` (the paper's folder name, shown in **Papers…**).

An anchor that names no statement is underlined as a warning. The claim still runs.

Click an anchor (the chip after a claim's result, a prose chip, or ⌘-click/Ctrl-click
one in a cell) to open the paper pane at that statement: the PDF scrolls to it and
highlights it on its page, and the claims citing it are listed. Click one to go to its
cell.

In an [HTML export](history/export) an anchor reads as the statement's number,
"Lemma 2.1", linked to the paper's arXiv page (or the link it came from); `theorize run`
and `theorize check` list a claim's statements the same way: `✓ full rank [Lemma 2.1]`.

## What a statement uses

Each statement lists what it **uses**: the statements it depends on. Theorize finds them
in the paper's own text:

- with LaTeX source, the `\ref`, `\cref`, `\eqref`, `\autoref` (and the like) to other
  statements' labels, in the statement and in the `proof` that follows it (or the one
  whose heading names it: `\begin{proof}[Proof of Lemma~\ref{…}]`);
- in any paper, mentions by name and number: "by Lemma 2.1", "Theorems 3 and 4",
  "Eq. (4)", or a bare "(4)" when the paper has an equation (4).

Sections are never dependencies. The paper can be wrong, or terse, so **you correct it**:
open a statement, then **×** on one it doesn't use, or **+ uses…** to add one. Your
corrections are kept when the statements are read again (a dependency you added shows
with a dashed border). **Used by** lists the statements that use it.

### The proof map

**Map** (above the statements) shows the same statements as a graph: each statement sits
below the ones it uses, so the paper's foundations are at the top and its main results
lower down, and each is coloured by its status. Click one to pick it, as in the list:
the PDF goes to it. To keep a long paper readable, sections are hidden (tick
**Sections** to show them), **Equations** can be hidden, and **What it rests on** shows
only the picked statement and everything it depends on, all the way up.

## What each status means

| Status | When |
|---|---|
| **read** | you ticked Read |
| **instantiated** | it has a concrete example: an `assume` citing it holds, or a cell cites it (a claim about something that isn't an example doesn't count) |
| **checked** | a claim citing it passes, across its family if it has one, and none fails |
| **relied on** | another statement uses it, and it has no status but read: a fact your reading takes on trust |

A statement whose claims fail shows how many (✗), and isn't **checked**.

**Relied on** is a warning, in amber: these are the paper's load-bearing facts you
haven't made concrete. It counts only statements that use one directly (if Theorem 3
uses Lemma 2 and Lemma 2 uses Lemma 1, both lemmas can be relied on; Theorem 3 isn't),
and only statements that assert something: definitions and notation are never relied
on. Instantiate or check one and it stops being relied on; reading it isn't enough.

```th
# Definition 1.2: a matrix is "balanced" when its rows sum to the same value.
B = mat(1, 2; 2, 1)
assume B * (1, 1) == (3, 3) "B is balanced" @def-1.2
# Lemma 2.1: a balanced matrix has its row sum as an eigenvalue.
check eig(B) == (3, -1) "row sum is an eigenvalue" @lemma-2.1
```
