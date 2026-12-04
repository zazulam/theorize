# Turn handwriting into Theorize text

The user wants the handwriting in an ink block (a `::: ink {#ink_…}` block in a
scratchpad) turned into text they can keep: typeset maths, a runnable cell, or notes. You
**propose** the transcription; they review it, and the handwriting stays where it is.

## Steps

1. **See it.** The image may be attached to the request. If not, call `read_ink` with the
   scratchpad and the ink block's ID. Call `read_document` too: the names, notation and
   cells around the block tell you what the writing is likely to mean.
2. **Decide what it is**, and write it in that form:
   - **Maths to read** (a derivation, equations, a definition): prose with display maths,
     `$$ … $$`, in LaTeX. One display per handwritten line or step, in the same order;
     keep `=` chains as the writer wrote them.
   - **Something to compute** (a function, a matrix, a vector field, a group, a claim
     like "det A = −2"): a ```th cell in the native syntax. Use the scratchpad's existing
     names where the writing does; never define a name another cell already defines.
     Write a claim the writer states as a `check`, so it gets checked.
   - **Words**: plain Markdown prose.
   - **A sketch or diagram**: don't transcribe it. Say in your reply that it's a sketch, and
     offer a view or a one-line description only if they want one.
   Mixed pages get mixed output: prose and maths, then a cell, in the order written.
3. **Propose it right after the ink block.** For a cell, `add_cell` with `after` set to the
   ink block's ID (put any prose before it in `prose`). For prose alone, `propose_edit`
   with `insert_after` the block's text (`read_ink` gives it). Never edit or remove the ink
   block itself. With several sheets, make **one proposal per sheet**, so each can be
   accepted or rejected on its own (accepting one marks that sheet reviewed).
4. **Reply in one or two lines**: what you transcribed and that it's waiting for their
   review. List any readings you weren't sure of.

## Faithfulness

- **Transcribe what is written, not what should have been.** If you notice a mistake
  (a dropped sign, a wrong step), keep it as written and mention it in the proposal's
  rationale and your reply, so the writer decides.
- **Ambiguous marks** (1 / l / 7, x / × / χ, 0 / O / θ, v / ν, u / μ, a subscript or a
  product, a fraction bar's extent): choose the reading the context supports, and name each
  guess you made.
- **Illegible**: ask about the part you can't read rather than inventing it. Transcribe the
  rest.
- Don't add steps, simplify, or "clean up" the maths.

## In a guided lesson

If the scratchpad is a guided lesson (`read_document` says so), the tutor rules apply:
transcribe the learner's work only. Don't say whether it's right, don't complete or fix
it, and don't put it into their answer cell: that cell is theirs to write.
