---
title: Reading a paper
summary: Add a paper (a PDF, an arXiv identifier or a link) to the workspace, read it in the paper pane, and cite its theorems, lemmas and equations from claims with @anchors, so each statement shows whether it has an example and whether its claims pass.
keywords: [paper, pdf, arxiv, latex, statement, theorem, lemma, definition, equation, anchor, cite, "@", read, instantiated, checked, paper pane]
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
one in a cell) to open the paper pane at that statement: the PDF jumps to its page and
the claims citing it are listed. Click one to go to its cell.

## What each status means

| Status | When |
|---|---|
| **read** | you ticked Read |
| **instantiated** | it has a concrete example: an `assume` citing it holds, or a cell cites it (a claim about something that isn't an example doesn't count) |
| **checked** | a claim citing it passes, across its family if it has one, and none fails |
| **formalized** | a Lean declaration is linked to it (see [Lean companions](lean-companions)) |

A statement whose claims fail shows how many (✗), and isn't **checked**.

```th
# Definition 1.2: a matrix is "balanced" when its rows sum to the same value.
B = mat(1, 2; 2, 1)
assume B * (1, 1) == (3, 3) "B is balanced" @def-1.2
# Lemma 2.1: a balanced matrix has its row sum as an eigenvalue.
check eig(B) == (3, -1) "row sum is an eigenvalue" @lemma-2.1
```
