---
title: Lean companions
summary: Link a paper to the Lean repository or folder that formalizes it, list its theorems and definitions, link the paper's statements to them (formalized), and read a declaration's source beside the paper. Needs the Lean add-on; nothing is built or run.
keywords: [lean, lean4, mathlib, formalization, formalized, companion, declaration, theorem, lemma, def, link, statements.toml, lean.lock, "paper:"]
related: [reading/papers, addons/add-ons, reference/imports]
---
# Lean companions

Some papers come with a **Lean formalization**: a repository of `.lean` files proving (some
of) their statements. In Theorize that repository is the paper's **Lean companion**. Link
it, and the paper pane lists its declarations; link a statement to the declaration that
formalizes it, and the statement is **formalized**: its Lean source opens beside the paper,
with a link to the repository at the pinned commit.

Theorize reads the `.lean` files as text. Nothing is built, downloaded beyond the companion
itself, or run, so this works without Lean installed. It needs the **Lean add-on**, which
downloads nothing (Settings › Add-ons; see [Add-ons](addons/add-ons)).

## Linking a companion

In the paper pane, press **Lean…** and give the companion:

- a GitHub repository: `github:owner/repo`, `github:owner/repo/folder@ref`, or a github.com
  link (`https://github.com/owner/repo/tree/main/folder`);
- or a folder on this computer (**Folder…** in the app).

Theorize fetches it as it fetches a library: a GitHub companion is pinned to the commit its
ref points at now. The link goes in `theorize.toml`, and the commit in `lean.lock`:

```toml
[[lean.companions]]
paper = "small-things"          # the paper's folder under papers/
github = "someone/small-things-lean"
ref = "main"                    # optional; also `dir` for a folder in the repository
```

The copy is kept in `.theorize/lean/companions/<paper>/`, with only `.lean` and Markdown
files and Lake's small project files (`lean-toolchain`, `lakefile.toml`,
`lake-manifest.json`). **Update** fetches the ref's newest commit. After a clone the copy
isn't there yet: **Download** fetches it at the commit in `lean.lock`.

A paper has one companion. **Remove** unlinks it (out of `theorize.toml`, `lean.lock` and
`.theorize/`); statements keep their links.

## Declarations

Theorize lists each file's `theorem`, `lemma`, `def`, `abbrev`, `structure`, `class`,
`inductive` and named `instance` declarations, with their full names:

```lean
namespace Boxes

/-- Every box holds a small thing. -/
@[simp] theorem holds_small (b : Box) : ∃ t, fits t b := by
  sorry

end Boxes
```

lists `Boxes.holds_small`. Namespaces nest, and `end` closes them (sections and `mutual`
blocks too); `theorem Thing.bar` inside `namespace Boxes` is `Boxes.Thing.bar`, and
`_root_.bar` is `bar`. Comments, nested `/- … -/` included, docstrings, attributes
(`@[simp]`) and `private`, `protected` and `noncomputable` are read past. Anonymous
instances (`instance : Inhabited Box`) aren't listed, since Lean names them itself.

At most 3000 `.lean` files are read, each up to 2 MB; the companion's line in the sheet says
how many were left unread.

## Linking statements

Open a statement in the paper pane and choose **Link to a Lean declaration…**, then search
the companion's declarations by name or file. The link is stored in the paper's
`statements.toml`:

```toml
[[statement]]
id = "lemma-1.2"
name = "Lemma"
number = "1.2"
lean = "Boxes.holds_small"
```

A companion can link statements itself. When it is linked or updated, Theorize links every
statement that has no link yet and that the companion names in one of these ways:

- a comment line before the declaration (above its docstring and attributes):

  ```lean
  -- paper: lemma-1.2
  theorem holds_small (b : Box) : ∃ t, fits t b := by
    sorry
  ```

- a line of its docstring that starts with `paper:`:

  ```lean
  /-- Every box holds a small thing.
  paper: Lemma 1.2 -/
  theorem holds_small (b : Box) : ∃ t, fits t b := by
    sorry
  ```

- a row of a Markdown table in the companion (a README, say) with the statement in one cell
  and the declaration in backticks in another:

  ```markdown
  | Paper     | Lean                |
  |-----------|---------------------|
  | Lemma 1.2 | `Boxes.holds_small` |
  ```

A statement is named by its anchor id (`lemma-1.2`) or as the paper heads it (`Lemma 1.2`);
several can be listed, separated by commas. In a table, a short name works when only one
declaration ends with it (`holds_small`). An update only adds links, never changing one
that's there; a statement you unlinked is linked again if the companion still names it.

## Formalized

A linked statement shows **formalized**. Click its declaration's name to open the source
beside the paper: the whole file, read-only and highlighted, at the declaration. For a
GitHub companion, the source has a link to the declaration at the pinned commit.

Without the Lean add-on the link stays, and the statement shows **formalized (not
opened)**. Add the add-on again to open it.

**Formalized** says only that a declaration is linked. It doesn't say Lean has checked the
proof: a declaration may still contain `sorry`.
