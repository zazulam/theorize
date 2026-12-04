---
title: Handwriting
summary: Write by hand in a scratchpad with Apple Pencil, a stylus, a mouse or a trackpad; handwriting is saved beside the scratchpad and included in exports.
keywords: [handwriting, ink, pencil, apple pencil, stylus, draw, sketch, ipad, notes, eraser, recognise, recognize, transcribe, ocr]
related: [history/export, lessons/learning]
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

## Turn it into maths

**Recognise** (in the sheet's toolbar) hands the handwriting to your agent, the one you
use in the agent panel, signed in with your own account. It reads the page and proposes
text right after the sheet:

- equations and derivations as typeset maths (`$$ … $$`);
- things you can compute, such as a function, a matrix or "det A = −2", as a `th` cell, with
  stated results as claims, so they get checked;
- words as notes.

Nothing changes until you accept the proposal, and the handwriting stays. The agent
writes what you wrote, not what you meant: if it spots a slip, it says so instead of fixing
it, and it lists any symbols it wasn't sure of (1 or l, x or ×, ν or v). In a guided lesson
it only transcribes: it won't say whether your working is right.

### Written on another device

Handwriting written somewhere else, such as an iPad with the scratchpad in a synced folder
(iCloud Drive, say), is waiting when you open the scratchpad on your Mac. A bar at the
top lists the sheets that haven't been reviewed as text:

- **Review with agent** sends them all to your agent, which proposes a transcription for
  each sheet. Accepting one marks that sheet reviewed.
- **Not needed** keeps them as handwriting (sketches, say) and stops asking.

If you write more on a sheet later, it asks again. Recognition makes mistakes, so it
always comes as a proposal: nothing is changed until you check it and accept it.

Agents in a terminal can do the same: the `read_ink` tool shows them a sheet, and the
`handwriting` prompt gives them these instructions.

## Where it's saved

The strokes are saved as you write, in `ink/<id>.json` next to your scratchpads. The
scratchpad itself holds only the short `::: ink` block, so the Markdown stays readable,
and the handwriting is versioned with it if you use git.

## In exports

[Export as HTML](history/export) draws handwriting as a picture on the same paper,
so it looks as it did on screen.
