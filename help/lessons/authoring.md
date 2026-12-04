---
title: Writing lessons
summary: The reference for the lesson format (exercises, answers, checks, hints, solutions), course.toml, and checking a course.
keywords: [lessons, course, exercise, hint, solution, authoring, teaching]
related: [lessons/first-course, lessons/exercise-patterns, lessons/publishing, lessons/learning]
---
# Writing lessons

A lesson is an ordinary scratchpad with **exercises**. A course is a folder of lessons in
`courses/` with a `course.toml`. The Lessons workspace (Launcher → Lessons) is built this
way, and you can write your own courses beside it.

This page is the reference. To learn by doing, start with
[Write your first course](first-course.md); for ways to check answers, see
[Exercise patterns](exercise-patterns.md); to share a course, see
[Publishing a course](publishing.md).

## A course

```toml
# courses/linear-algebra/course.toml
title = "Linear algebra"
summary = "Vectors, matrices as maps, determinants, eigenvalues and the SVD."
order = 1                                  # position in the Lessons panel
lessons = ["01-vectors.md", "02-matrices.md"]
packs = ["torch"]                          # optional: Python packs the lessons need
tutor = "guide"                            # optional: "guide" (the default) or "open"
```

`packs` lists [Python packs](https://zazulam.github.io/theorize/guide/install#python) or PyPI requirements. Installing the
course from a [course source](publishing.md) adds them to the learner's workspace.

`tutor` decides how AI agents help with the course's exercises. With `"guide"`, the
default, an agent tutors with questions and never gives the final answer to an unfinished
exercise. Its tools hide that exercise's checks and solution, and refuse to edit the
learner's answer cell. `"open"` lets agents answer directly; use it for reference
material rather than practice.

## An exercise

````markdown
::: exercise {#sum title="Adding vectors"}
Let $a = (2, 5)$ and $b = (-1, 3)$. Compute $a + b$ and store it as `s`.
:::

```th {answer=sum}
s = ???
```

```th {check=sum hide=code}
check s == (1, 8) "s = a + b"
```

::: hint
Add the first components together, then the second.
:::

::: solution
$a + b = (2 - 1,\ 5 + 3) = (1, 8)$.

```th
s = (1, 8)
```
:::
````

- `::: exercise {#name title="…"}`: the prompt. The name is unique in the lesson.
- **Answer cell** (`answer=name`): what the learner edits. It starts with the
  placeholder `???`; while `???` is there the cell isn't run and the exercise waits, with
  no error. Say in the prompt which name to define.
- **Check cells** (`check=name`, usually `hide=code` so the answer isn't on show):
  `check` claims (or `th.check(...)` in Python) that pass exactly when the answer is
  right. Use `~=` for numbers that come from floating point. Label every claim with what
  it tests ("s = a + b"), not the expected value.
- `::: hint` (any number) and `::: solution` follow the exercise, folded until asked for.
  The solution explains, then gives the answer cell's code in its **first code block**:
  `theorize lessons check` puts that code in the answer cell to prove the exercise can
  be solved.

A name can be defined in only one cell of a lesson, and that includes loop variables
and imports' names: give temporaries a leading underscore (`_i`, `_rng`), which keeps them
private to their cell.

In Python the answer can be a function to write: `def my_softmax(z):` with `???` as its
body. Code blocks inside an exercise prompt are shown, not run: put setup the exercise
needs in a cell before it.

An exercise is **done** when every claim in its check cells passes, **wrong** when one
fails, and **to do** before that. Python works the same way (`answer = ???` is fine:
the cell isn't run until `???` is gone).

## Checking a course

With the `theorize` command-line tool (it isn't installed with the app: build it from a
source checkout with `cargo install --locked --path crates/theorize-cli`):

```
theorize lessons check linear-algebra
```

runs every lesson twice, on copies (your files aren't touched): **as written** (no cell
fails, every claim outside exercises passes, every exercise waits) and **solved** (with
each solution's code in its answer cell, every exercise is done). Fix everything it
reports. A third pass puts a **wrong answer** in each answer cell and fails if any
exercise still turns done, which catches a check that doesn't read the answer.
`theorize lessons list` shows progress.

## Style

- Start from what the learner can see: a picture or a computation, then the definition.
- Short sections, each with a live cell or a view they can play with (`param` sliders).
- Worked example before every exercise kind; exercises go from routine to thoughtful.
- Claims in the explanation (`check …`) show facts are true, not just stated.
