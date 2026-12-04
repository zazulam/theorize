// Editor commands and behaviours: run cells (⇧↵ / ⌘↵), run all, source view (⌘/), save,
// the `/` insert menu, dropping object chips (→ embedded view), stale-cell tracking.

import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { EditorSelection, type Extension } from "@codemirror/state";
import { EditorView, ViewPlugin, keymap, type ViewUpdate } from "@codemirror/view";
import { interrupt, runCell, runDoc, toast, useApp } from "../engine/store";
import { viewKind } from "../views/registry";
import { cellAt, type CellInfo } from "./blocks";
import { OBJECT_MIME } from "./outputs";
import { blocksField, liveField, setLive } from "./state";
import { syncFor } from "./sync";
import { sha256Hex } from "./utf8";

const runnable = (v: EditorView) => v.state.field(blocksField).cells.filter((c) => c.runnable);

/** Run the cell at `pos` (sending unsent edits first, so the engine runs what you see). */
export async function runCellAt(view: EditorView, pos: number, move: boolean): Promise<boolean> {
  const blocks = view.state.field(blocksField);
  const c = cellAt(blocks, pos);
  if (!c) return false;
  const doc = view.state.field(liveField).doc;
  const index = runnable(view).indexOf(c);
  if (move) moveAfter(view, c);
  const sync = syncFor(doc);
  if (sync) await sync.flush();
  // The engine may have just written the cell's ID; find the cell again.
  const now = runnable(view)[index];
  const id = now?.id ?? null;
  if (!id) {
    toast("This cell has no ID yet; try again in a moment.", "error");
    return true;
  }
  void runCell(doc, id);
  return true;
}

/** Put the cursor in the next cell, or on the line after this one (adding it if needed). */
function moveAfter(view: EditorView, c: CellInfo) {
  const cells = runnable(view);
  const next = cells.find((x) => x.from > c.to);
  const doc = view.state.doc;
  if (next) {
    const n = Math.min(next.open + 1, next.close ?? doc.lines);
    const l = doc.line(n);
    view.dispatch({ selection: EditorSelection.cursor(n === next.close ? l.from : l.to), scrollIntoView: true });
    return;
  }
  if (c.to >= doc.length) {
    view.dispatch({ changes: { from: doc.length, insert: "\n\n" }, selection: EditorSelection.cursor(doc.length + 2), scrollIntoView: true });
  } else {
    const l = doc.lineAt(c.to + 1);
    view.dispatch({ selection: EditorSelection.cursor(l.from), scrollIntoView: true });
  }
}

async function runAll(view: EditorView) {
  const doc = view.state.field(liveField).doc;
  await syncFor(doc)?.flush();
  void runDoc(doc);
}

export function toggleSource(view: EditorView) {
  view.dispatch({ effects: setLive.of({ source: !view.state.field(liveField).source }) });
  return true;
}

export const scratchpadKeymap = keymap.of([
  {
    key: "Shift-Enter",
    run: (v) => {
      if (!cellAt(v.state.field(blocksField), v.state.selection.main.head)) return false;
      void runCellAt(v, v.state.selection.main.head, true);
      return true;
    },
  },
  {
    key: "Mod-Enter",
    run: (v) => {
      if (!cellAt(v.state.field(blocksField), v.state.selection.main.head)) return false;
      void runCellAt(v, v.state.selection.main.head, false);
      return true;
    },
  },
  { key: "Mod-Shift-Enter", run: (v) => (void runAll(v), true), stopPropagation: true },
  { key: "Mod-/", run: toggleSource, stopPropagation: true },
  {
    key: "Mod-s",
    run: (v) => {
      void syncFor(v.state.field(liveField).doc)?.save();
      return true;
    },
    stopPropagation: true,
  },
  {
    key: "Mod-.",
    run: (v) => {
      void interrupt(v.state.field(liveField).doc);
      return true;
    },
    stopPropagation: true,
  },
]);

// ── insert menu ─────────────────────────────────────────────────────────────

function block(text: string, cursorAt: string): Completion["apply"] {
  return (view, _c, from, to) => {
    const line = view.state.doc.lineAt(from);
    const at = text.indexOf(cursorAt);
    const insert = text.replace(cursorAt, "");
    view.dispatch({
      changes: { from: line.from, to, insert },
      selection: EditorSelection.cursor(line.from + (at >= 0 ? at : insert.length)),
      userEvent: "input.complete",
    });
  };
}

const CROCKFORD = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/** A new ULID-style id with a prefix (time, then randomness, in Crockford base 32). */
export function newId(prefix: string): string {
  let t = Date.now();
  let time = "";
  for (let i = 0; i < 10; i++) {
    time = CROCKFORD[t % 32] + time;
    t = Math.floor(t / 32);
  }
  const rand = crypto.getRandomValues(new Uint8Array(16));
  return prefix + time + Array.from(rand, (b) => CROCKFORD[b % 32]).join("");
}

/** A new ink block, with its own id (made when chosen, not when the menu opens). */
function inkBlock() {
  return block(`::: ink {#${newId("ink_")} height=360}\n:::\n§`, "§") as (view: EditorView, c: Completion, from: number, to: number) => void;
}

/** `/` on an empty line: Cell, View of…, Maths block, Handwriting, Figure, Claim, Heading, templates. */
export function insertMenu(ctx: CompletionContext): CompletionResult | null {
  const line = ctx.state.doc.lineAt(ctx.pos);
  const before = line.text.slice(0, ctx.pos - line.from);
  const m = /^\/([\w ]*)$/.exec(before);
  if (!m || line.text.slice(ctx.pos - line.from).trim()) return null;
  const blocks = ctx.state.field(blocksField);
  if (cellAt(blocks, ctx.pos) || blocks.directives.some((d) => ctx.pos >= d.from && ctx.pos <= d.to)) return null;
  const doc = ctx.state.field(liveField).doc;
  const objects = Object.values(useApp.getState().open[doc]?.objects ?? {});
  const options: Completion[] = [
    { label: "Cell", detail: "Python", type: "keyword", boost: 10, apply: block("```python\n§\n```\n", "§") },
    { label: "Native cell", detail: "th", type: "keyword", boost: 9, apply: block("```th\n§\n```\n", "§") },
    { label: "Maths block", detail: "$$ … $$", type: "keyword", boost: 8, apply: block("$$\n§\n$$\n", "§") },
    { label: "Claim", detail: "th.check", type: "keyword", boost: 7, apply: block('```python\nth.check(§, label="")\n```\n', "§") },
    { label: "Heading", detail: "##", type: "keyword", boost: 6, apply: block("## §", "§") },
    { label: "Handwriting", detail: "Apple Pencil, stylus or mouse", type: "keyword", boost: 5, apply: (view, c, from, to) => inkBlock()(view, c, from, to) },
    { label: "Figure", detail: "frozen view", type: "keyword", boost: 1, apply: block('::: figure {from=""}\n§\n:::\n', "§") },
  ];
  for (const o of objects) {
    const name = o.names[0];
    for (const k of o.views) {
      options.push({
        label: `View of ${name}`,
        detail: viewKind(k)?.title ?? k,
        type: "variable",
        boost: 5,
        apply: block(`::: view {of="${name}" kind="${k}" height=360}\n:::\n§`, "§"),
      });
    }
  }
  options.push(
    {
      label: "Phase portrait of…",
      detail: "template",
      type: "text",
      apply: block(
        '```python\nmu = th.param("mu", 0.3, -1, 1)\nF = th.VectorField(lambda x, y: (mu*x - y, x + mu*y))\n```\n\n::: view {of="F" kind="phase" height=360}\n:::\n§',
        "§",
      ),
    },
    {
      label: "Surface of…",
      detail: "template",
      type: "text",
      apply: block('```python\na = th.param("a", 1, -2, 2)\nf = th.Surface(lambda x, y: x**4 + y**4 - a*(x**2 + y**2))\n```\n§', "§"),
    },
    { label: "Group…", detail: "template", type: "text", apply: block("```th\nG = D(4)\nH = subgroup(G, r^2)\ncheck normal(H)\n```\n§", "§") },
  );
  return { from: line.from + 1, options, validFor: /^[\w ]*$/ };
}

// ── drag a chip in → embedded view ─────────────────────────────────────────

export const dropObjects = EditorView.domEventHandlers({
  dragover(e) {
    if (!e.dataTransfer?.types.includes(OBJECT_MIME)) return false;
    e.preventDefault();
    e.dataTransfer.dropEffect = "copy";
    return false; // let the drop cursor follow
  },
  drop(e, view) {
    const raw = e.dataTransfer?.getData(OBJECT_MIME);
    if (!raw) return false;
    e.preventDefault();
    let data: { name: string; kind: string };
    try {
      data = JSON.parse(raw);
    } catch {
      return true;
    }
    let pos = view.posAtCoords({ x: e.clientX, y: e.clientY }, false);
    const blocks = view.state.field(blocksField);
    const inside = [...blocks.cells, ...blocks.directives].find((b) => pos > b.from && pos <= b.to) ?? (blocks.front && pos <= blocks.front.to ? blocks.front : null);
    if (inside) pos = inside.to;
    const doc = view.state.doc;
    const line = doc.lineAt(pos);
    const text = `::: view {of="${data.name}" kind="${data.kind}" height=360}\n:::`;
    const change =
      line.text.trim() === ""
        ? { from: line.from, insert: text + (line.number < doc.lines ? "\n" : "") }
        : { from: line.to, insert: `\n\n${text}` + (line.number < doc.lines && doc.line(line.number + 1).text.trim() !== "" ? "\n" : "") };
    view.dispatch({ changes: change, userEvent: "input.drop", scrollIntoView: true });
    view.focus();
    return true;
  },
});

// ── stale cells ─────────────────────────────────────────────────────────────

const hashCache = new Map<string, string>();

async function hashOf(s: string) {
  let h = hashCache.get(s);
  if (!h) {
    h = await sha256Hex(s);
    if (hashCache.size > 500) hashCache.clear();
    hashCache.set(s, h);
  }
  return h;
}

/** A cell is stale when its source's SHA-256 differs from the last execution's. */
export const staleTracker: Extension = ViewPlugin.fromClass(
  class {
    timer: ReturnType<typeof setTimeout> | null = null;
    gen = 0;
    constructor(readonly view: EditorView) {
      this.schedule(0);
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.startState.field(liveField).cells !== u.state.field(liveField).cells) this.schedule(120);
    }
    schedule(ms: number) {
      if (this.timer) clearTimeout(this.timer);
      this.timer = setTimeout(() => void this.check(), ms);
    }
    async check() {
      const gen = ++this.gen;
      const st = this.view.state;
      const live = st.field(liveField);
      const stale = new Set<string>();
      for (const c of st.field(blocksField).cells) {
        if (!c.runnable || !c.id) continue;
        const cs = live.cells[c.id];
        const want = cs?.execution?.source_hash;
        if (!want || cs.status === "running" || cs.status === "queued") continue;
        const h = await hashOf(st.doc.sliceString(c.sourceFrom, c.sourceTo));
        if (h !== want) stale.add(c.id);
      }
      if (gen !== this.gen) return;
      const prev = this.view.state.field(liveField).stale;
      if (prev.size === stale.size && [...stale].every((x) => prev.has(x))) return;
      this.view.dispatch({ effects: setLive.of({ stale }) });
    }
    destroy() {
      if (this.timer) clearTimeout(this.timer);
    }
  },
);
