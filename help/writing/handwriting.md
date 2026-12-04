---
title: Handwriting
summary: Write by hand in a scratchpad with Apple Pencil, a stylus, a mouse or a trackpad; handwriting is saved beside the scratchpad and included in exports.
keywords: [handwriting, ink, pencil, apple pencil, stylus, draw, sketch, ipad, notes, eraser]
related: [history/export]
---
# Handwriting

A **handwriting block** is a sheet of paper inside a scratchpad: work a derivation by
hand, sketch a diagram, annotate an idea.

## Add one

Type `/` on an empty line and choose **Handwriting**. It inserts:

```markdown
::: ink {#ink_01JZ… height=360}
:::
```

`height` sets how tall the sheet is (the width always fills the page); text between the
two `:::` lines is a caption shown under it.

## Write

- **A pen draws:** Apple Pencil (with pressure, so strokes thicken as you press), a
  stylus, a mouse or a trackpad.
- **Your hand can rest on the screen:** once a pen has been used, touches are ignored, so
  your palm doesn't draw.
- **A finger scrolls the page.** On a device with no pen, turn on **draw with finger** (the
  hand button).
- **The eraser** removes whole strokes it touches.
- **Undo and redo** work stroke by stroke; **clear** empties the sheet (undo brings it
  back).
- Four ink colours, chosen to read well on the paper in light and dark themes.

## Where it's saved

The strokes are saved as you write, in `ink/<id>.json` next to your scratchpads. The
scratchpad itself holds only the short `::: ink` block, so the Markdown stays readable,
and the handwriting is versioned with it if you use git.

## In exports

[Export as HTML](history/export) draws handwriting as a picture on the same paper,
so it looks as it did on screen.
