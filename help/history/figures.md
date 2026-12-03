---
title: Figures
summary: Freeze a view as a figure — a picture of it now, with a caption, kept in the scratchpad — and copy a view as a snapshot.
keywords: [figure, freeze, frozen, freeze as figure, caption, snapshot, copy as snapshot, picture, image, png, screenshot, write-up]
related: [history/runs, history/export]
---
# Figures

A **figure** is a frozen view: a picture of a view exactly as it is now, with a caption,
kept in the scratchpad. Live views change when the code or a parameter does; a figure
doesn't. Use figures to keep a result you want to point at ("the limit cycle at μ = 0.4")
while you keep exploring.

## Freezing a view

In any view, open **⋯** and choose **Freeze as figure**:

- an **embedded view** (a `::: view` block in the scratchpad) gets its figure right below
  it;
- a view in the **view area** puts its figure at the editor's cursor.

The caption starts as the view and the parameter values it was drawn at, e.g. "Phase
plane of $F$ at $mu = 0.4$"; edit it like any text (⋯ → **Edit caption** puts the cursor
in the block). The picture is what the view shows on screen, at twice its size, without
the floating tool bars. If the view can't be pictured in the app, the engine draws it
itself where it can.

In the scratchpad a figure looks like an embedded view with a thin frame and a **frozen**
tag; the header names the view, its object and the parameter values. In the text it is a
block:

```markdown
::: figure {#f_01… from="v_01…" snap="snap_01…"}
Phase plane of $F$ at $mu = 0.4$
:::
```

`from` is the view it was frozen from; `snap` is the stored snapshot: the PNG (kept in the
workspace's `.theorize/blobs`) plus the object, view kind, view state and parameter values.
The caption is Markdown with maths. A figure's ⋯ menu also has **Open live view** (the
view it came from, as it is now) and **Remove**.

Figures belong to the run they were frozen in, so they appear when you open or compare
runs (see [Runs](runs.md)), and they are part of an [HTML export](export.md).

## Copy as snapshot

⋯ → **Copy as snapshot** (or **Snapshot** in the title bar, ⌘⇧S, for the active view)
copies the view's picture to the clipboard as a PNG, without changing the scratchpad.
