---
title: Add-ons
summary: Optional parts of Theorize you add when you want them, in Settings › Add-ons. Each keeps everything in its own folder on this computer, and removing one never changes a workspace. Lean is the first.
keywords: [add-on, addons, settings, lean, install, remove, space, disk, requires, course.toml]
related: [reading/lean-companions, reading/papers, lessons/publishing]
---
# Add-ons

Some parts of Theorize are useful to some people and large or specialised for everyone
else. They come as **add-ons**: Theorize ships without them, nothing is downloaded until you
add one, and you can remove one at any time without touching your work.

Open **Settings › Add-ons** (⌘, or the command palette's *Settings: Add-ons*). Each add-on
shows:

- whether it is **added**, and the disk space its folder uses;
- its **parts**, each with what it gives and what adding it downloads;
- **Add** and **Remove**.

## Lean

The Lean add-on links papers to their Lean formalizations. It has two parts, so the cheap
one never waits on the large one:

| Part | Gives | Downloads |
|---|---|---|
| **Lean** | Lean companions for papers, their declarations, the **formalized** status, Lean source beside the paper | nothing (a companion is fetched like a library, when you add it) |
| **Checking** | `lean` cells, proofs as claims, goals in the inspector | the Lean toolchain and Mathlib (several GB); *not available yet* |

Adding Lean adds its first part: a folder and a small settings file, nothing more. See
[Lean companions](reading/lean-companions) for what it does.

## Where add-ons live

Each add-on has its own folder in Theorize's app data: `addons/<name>/` inside
`~/Library/Application Support/theorize` on macOS, `%LOCALAPPDATA%\theorize` on Windows,
or `~/.local/share/theorize` elsewhere (`THEORIZE_DATA_DIR` moves it). Settings shows the
folder.

Nothing in a workspace belongs to an add-on. What you make with one (a paper's Lean
companion, a statement's link to a declaration) is part of the workspace, in
`theorize.toml`, its lock files and `papers/`, so it travels with the workspace and stays
when the add-on goes.

## Removing an add-on

**Remove** deletes the add-on's folder and reports the space freed. It doesn't change any
workspace, and it never follows a link out of the folder, so a Lean install you already had
is left alone. Add it again and everything is picked up as it was.

Without the Lean add-on, statements linked to Lean declarations keep their links and show
**formalized (not opened)**: the name is there, but the source doesn't open.

## Courses and libraries that want an add-on

A course or a library that uses an add-on says so in its `course.toml`:

```toml
title = "Small things, formally"
lessons = ["01-boxes.md"]
requires = ["lean"]
```

When you add it (Courses… or Libraries…), Theorize says that it wants the add-on, with an
**Add** button. Everything else in it works without the add-on.
