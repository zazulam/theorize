---
title: Publishing a course
summary: Share a course on GitHub or in a shared folder so others can add it in one step, declare the Python it needs, release versions, and check it automatically on every change.
keywords: [publish, share, github, course, source, repository, version, release, ci, actions, packs, teacher, class]
related: [lessons/first-course, lessons/learning, lessons/authoring]
---
# Publishing a course

A course is a folder, so sharing one means putting the folder where others can reach it:
a GitHub repository, or a shared folder for a class. Learners add it to their Lessons
workspace (or any workspace) in one step, and get your updates when they choose.

## Lay out the repository

Make the repository a Theorize workspace with your courses in `courses/`. That's what
you've been writing in already, and it lets you check the courses there:

```
maths-courses/
├── theorize.toml
├── courses.lock                 # (only if you use other course sources)
└── courses/
    ├── compound-interest/
    │   ├── course.toml
    │   ├── 01-growth.md
    │   ├── 02-continuous.md
    │   └── data/rates.csv
    └── another-course/
        └── …
```

Learners add `github:you/maths-courses/courses`: every folder in it with a `course.toml`
becomes a course. A repository can also hold a single course at its top level (with
`course.toml` beside the lessons); then add it as `github:you/the-course`.

Commit the lessons **without engine IDs**. Opening a lesson in the app writes IDs into it
(`{#c_…}` on cells); `theorize lessons clean` takes them out again.

## What gets copied

Only course files are taken from a source:

- lessons (`.md`) and `course.toml`;
- data: `.csv`, `.tsv`, `.json`, `.txt`, `.npy`, `.npz`, `.parquet`;
- pictures: `.png`, `.jpg`, `.gif`, `.svg`, `.webp`.

Anything else (scripts, notebooks, hidden files, links) is left out, and the learner sees
what was left out before installing. Files over 20 MB are left out too, and a source may
hold 200 MB in all.

**Paths in lessons start at the workspace,** because cells run there. A lesson in
`courses/compound-interest/` reads its data as
`courses/compound-interest/data/rates.csv`.

## Declare the Python it needs

If lessons import torch, scikit-learn or anything beyond NumPy and SymPy, list it in
`course.toml`:

```toml
title = "Gradient boosting"
lessons = ["01-trees.md", "02-boosting.md"]
packs = ["boost"]               # or "torch", "jax", "sage", or PyPI requirements like "scipy>=1.13"
```

Installing the course adds these packs to the learner's `[python] packs`, and Theorize
sets up the environment the first time a Python cell runs. The learner sees the packs,
and that the lessons contain Python, before they install.

## Release versions

Learners can follow a branch or pin a release:

```sh
theorize lessons add github:you/maths-courses/courses            # the default branch
theorize lessons add github:you/maths-courses/courses@v1.0       # a tag
```

Either way, Theorize records the exact commit it installed in the learner's
`courses.lock`, and nothing changes until they update.

When a learner updates:

- **new lessons and new files are added;**
- `course.toml` and data files are refreshed;
- **a lesson the learner already has is kept as it is,** with their answers in it.

So fix mistakes before you publish a lesson, and add new lessons rather than renaming
files: a renamed lesson arrives as a new one beside the old. Learners can reset any
exercise to your latest version of it.

## Check it on every change

Run `theorize lessons check` in GitHub Actions, so a lesson that breaks is caught before
anyone installs it. Save this as `.github/workflows/check.yml` in the course repository:

```yaml
name: check courses
on: [push, pull_request]

jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - uses: astral-sh/setup-uv@v6          # Theorize makes the Python environment with uv
      - name: Install the theorize command
        run: cargo install --locked --git https://github.com/zazulam/theorize theorize-cli
      - name: Check every course
        run: theorize lessons check
```

The first run builds the command (several minutes); later runs reuse it from the cache.
The check runs every lesson as written, with its solutions, and with wrong answers, and
fails the workflow if anything is off.

## Tell learners how to add it

In your README:

> Open Theorize, click **+** in the **Lessons** panel (or run *Add courses from GitHub or
> a folder* from the command palette), and enter `github:you/maths-courses/courses`.
>
> From a terminal: `theorize lessons add github:you/maths-courses/courses`.

A github.com link works as well: `https://github.com/you/maths-courses/tree/main/courses`.

## Private repositories and classes

- **A private repository:** learners set `GITHUB_TOKEN` (or `GH_TOKEN`) to a token that
  can read it before adding or updating. With the GitHub CLI: ``export GITHUB_TOKEN=$(gh auth token)``.
- **A class on a shared drive:** a folder works as a source, so put the courses on the
  drive and have students add that folder. Updating copies your latest version, under the
  same rules as GitHub.

## Be clear about Python

Lesson cells can run any Python on the learner's computer. Theorize shows learners when a
course has Python cells and asks before installing. Keep lessons to what they teach: no
network calls, no writing outside the workspace, nothing a reader of the lesson wouldn't
expect.
