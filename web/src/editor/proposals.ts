// Agent proposals in the scratchpad (product design §6.13): each open proposal shows as a
// tinted diff: insertions in the agent tint, deletions struck through, a margin card
// with the agent's name, summary, preview claims and Accept · Reject (whole proposal or
// per hunk). The text itself changes only when the engine applies an accepted hunk.

import { StateField, type EditorState, type Range } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, keymap, type DecorationSet } from "@codemirror/view";
import { decideProposal } from "../engine/agents";
import type { DocId } from "../engine/store";
import type { Proposal } from "../schema/generated/ts/Proposal";
import { liveField, setLive } from "./state";
import { flushEditor, syncFor } from "./sync";
import { fromBytes } from "./utf8";

export interface PlacedHunk {
  index: number;
  from: number;
  to: number;
  text: string;
  before: string;
}

export interface PlacedProposal {
  p: Proposal;
  hunks: PlacedHunk[];
  unplaced: { index: number; text: string; before: string }[];
}

/** Find each undecided hunk in the current text: by its range while the hash still
 *  matches, else by `context + before` (the occurrence nearest the original offset). */
function place(state: EditorState): PlacedProposal[] {
  const live = state.field(liveField);
  if (!live.proposals.length) return [];
  const text = state.doc.toString();
  const sync = syncFor(live.doc);
  return live.proposals.map((p) => {
    const hunks: PlacedHunk[] = [];
    const unplaced: PlacedProposal["unplaced"] = [];
    p.hunks.forEach((h, index) => {
      if (h.decided !== null) return;
      let at: [number, number] | null = null;
      if (sync && sync.hash === p.baseHash) {
        const [a, b0] = sync.toEditor([h.edit.range.start, h.edit.range.end]);
        const b = Math.max(a, b0);
        if (text.slice(a, b) === h.before) at = [a, b];
      }
      const needle = h.context + h.before;
      if (!at && needle) {
        const approx = fromBytes(text, [h.edit.range.start])[0];
        let best = -1;
        for (let i = text.indexOf(needle); i >= 0; i = text.indexOf(needle, i + 1)) {
          if (best < 0 || Math.abs(i + h.context.length - approx) < Math.abs(best + h.context.length - approx)) best = i;
        }
        if (best >= 0) at = [best + h.context.length, best + h.context.length + h.before.length];
      }
      if (at) hunks.push({ index, from: at[0], to: at[1], text: h.edit.text, before: h.before });
      else unplaced.push({ index, text: h.edit.text, before: h.before });
    });
    return { p, hunks, unplaced };
  });
}

export const placedField = StateField.define<PlacedProposal[]>({
  create: place,
  update(v, tr) {
    const changed = tr.effects.some((e) => e.is(setLive) && e.value.proposals !== undefined);
    if (changed || (tr.docChanged && tr.state.field(liveField).proposals.length)) return place(tr.state);
    return v;
  },
});

// ── actions ─────────────────────────────────────────────────────────────────

const busy = new Set<string>();

/** Accept or reject a proposal (or some of its hunks), after sending unsent edits. */
export async function decide(doc: DocId, pid: string, decision: "accept" | "reject", hunks?: number[]) {
  const key = `${pid}:${hunks?.join(",") ?? "*"}`;
  if (busy.has(key)) return;
  busy.add(key);
  try {
    await flushEditor(doc);
    await decideProposal(pid, decision, hunks);
  } finally {
    busy.delete(key);
  }
}

function button(label: string, cls: string, title: string, onClick: (() => void) | null): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = `cm-prop-btn ${cls}`;
  b.textContent = label;
  b.title = title;
  if (onClick) {
    b.addEventListener("mousedown", (e) => e.preventDefault());
    b.addEventListener("click", (e) => {
      e.preventDefault();
      onClick();
    });
  } else b.disabled = true;
  return b;
}

const AGENT_SVG =
  '<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" aria-hidden="true"><path d="M8 1.5l1.8 4.7 4.7 1.8-4.7 1.8L8 14.5l-1.8-4.7L1.5 8l4.7-1.8z"/></svg>';

function glyph(status: string) {
  return status === "pass" ? "✓" : status === "fail" ? "✗" : status === "error" ? "⚠" : "○";
}

// ── widgets ─────────────────────────────────────────────────────────────────

class CardWidget extends WidgetType {
  constructor(
    readonly doc: DocId,
    readonly pp: PlacedProposal,
  ) {
    super();
  }
  eq(o: CardWidget) {
    return o.pp.p === this.pp.p && o.pp.unplaced.length === this.pp.unplaced.length && o.pp.hunks.length === this.pp.hunks.length;
  }
  toDOM() {
    const { p, unplaced, hunks } = this.pp;
    const stale = p.status === "stale";
    const wrap = document.createElement("div");
    wrap.className = "cm-prop-wrap";
    const card = document.createElement("div");
    wrap.append(card);
    card.className = `cm-prop-card ${stale ? "stale" : ""}`;
    card.setAttribute("role", "group");
    card.setAttribute("aria-label", `Proposal from ${p.agent}: ${p.summary}`);

    const head = document.createElement("div");
    head.className = "cm-prop-head";
    const icon = document.createElement("span");
    icon.className = "cm-prop-icon";
    icon.innerHTML = AGENT_SVG;
    const title = document.createElement("span");
    title.className = "cm-prop-title";
    const who = document.createElement("strong");
    who.textContent = p.agent;
    title.append(who, ` · proposal: ${p.summary}`);
    head.append(icon, title);
    if (stale) {
      const b = document.createElement("span");
      b.className = "cm-prop-badge";
      b.textContent = "stale";
      b.title = "The text this proposal edits has changed since";
      head.append(b);
    }
    const grow = document.createElement("span");
    grow.className = "cm-prop-grow";
    head.append(grow);
    const n = hunks.length + unplaced.length;
    if (stale) {
      head.append(button("Ask agent to update", "ghost", "Not available yet", null));
    } else {
      // Changes that can't be placed would make the engine mark the proposal stale.
      const placedIdx = hunks.map((h) => h.index);
      head.append(
        unplaced.length
          ? button("Accept placed", "accept", "Accept the changes shown in the text", placedIdx.length ? () => void decide(this.doc, p.id, "accept", placedIdx) : null)
          : button(n > 1 ? "Accept all" : "Accept", "accept", "Accept the proposal (⌘⇧A)", () => void decide(this.doc, p.id, "accept", undecided(p))),
      );
      head.append(sep());
    }
    head.append(button(n > 1 && !stale ? "Reject all" : "Reject", "reject", "Reject the proposal (⌘⇧R)", () => void decide(this.doc, p.id, "reject", stale ? undefined : undecided(p))));
    card.append(head);

    if (p.rationale) {
      const r = document.createElement("div");
      r.className = "cm-prop-rationale";
      r.textContent = p.rationale;
      card.append(r);
    }
    if (p.preview.checks.length || p.preview.errors.length) {
      const list = document.createElement("div");
      list.className = "cm-prop-preview";
      for (const c of p.preview.checks) {
        const row = document.createElement("div");
        row.className = `cm-prop-check ${c.status}`;
        const g = document.createElement("span");
        g.className = "g";
        g.textContent = glyph(c.status);
        const l = document.createElement("span");
        l.textContent = c.label;
        row.append(g, l);
        const detail = c.lhs !== null && c.rhs !== null ? `${c.lhs} ≈ ${c.rhs}` : c.message;
        if (detail) {
          const d = document.createElement("span");
          d.className = "d";
          d.textContent = detail;
          row.append(d);
        }
        list.append(row);
      }
      for (const e of p.preview.errors) {
        const row = document.createElement("div");
        row.className = "cm-prop-check error";
        row.textContent = `⚠ ${e}`;
        list.append(row);
      }
      card.append(list);
    }
    if (unplaced.length) {
      const box = document.createElement("div");
      box.className = "cm-prop-unplaced";
      const t = document.createElement("div");
      t.className = "cm-prop-unplaced-title";
      t.textContent = `Couldn’t place ${unplaced.length === 1 ? "this change" : `${unplaced.length} changes`} in the current text:`;
      box.append(t);
      for (const u of unplaced) {
        if (u.before) {
          const del = document.createElement("pre");
          del.className = "del";
          del.textContent = u.before;
          box.append(del);
        }
        if (u.text) {
          const ins = document.createElement("pre");
          ins.className = "ins";
          ins.textContent = u.text.replace(/^\n+|\n+$/g, "");
          box.append(ins);
        }
      }
      card.append(box);
    }
    return wrap;
  }
  ignoreEvent() {
    return true;
  }
}

function sep() {
  const s = document.createElement("span");
  s.className = "cm-prop-sep";
  s.textContent = "·";
  return s;
}

function undecided(p: Proposal): number[] {
  return p.hunks.flatMap((h, i) => (h.decided === null ? [i] : []));
}

function hunkButtons(doc: DocId, p: Proposal, index: number, compact: boolean): HTMLElement {
  const wrap = document.createElement("span");
  wrap.className = "cm-prop-hunk-btns";
  if (p.status === "stale") return wrap;
  const many = p.hunks.filter((h) => h.decided === null).length > 1;
  if (!many && compact) return wrap; // the card's buttons do the same
  wrap.append(
    button(compact ? "✓" : "Accept", "accept", "Accept this change", () => void decide(doc, p.id, "accept", [index])),
    ...(compact ? [] : [sep()]),
    button(compact ? "✗" : "Reject", "reject", "Reject this change", () => void decide(doc, p.id, "reject", [index])),
  );
  return wrap;
}

class InsertWidget extends WidgetType {
  constructor(
    readonly doc: DocId,
    readonly p: Proposal,
    readonly index: number,
    readonly text: string,
    readonly block: boolean,
  ) {
    super();
  }
  eq(o: InsertWidget) {
    return o.p === this.p && o.index === this.index && o.text === this.text && o.block === this.block;
  }
  toDOM() {
    if (this.block) {
      const el = document.createElement("div");
      el.className = "cm-prop-ins block";
      const many = this.p.hunks.filter((h) => h.decided === null).length > 1;
      if (many && this.p.status !== "stale") {
        const bar = document.createElement("div");
        bar.className = "cm-prop-hunkbar";
        const lines = this.text.split("\n").length;
        bar.append(`+ ${lines} line${lines === 1 ? "" : "s"}`, hunkButtons(this.doc, this.p, this.index, false));
        el.append(bar);
      }
      const pre = document.createElement("pre");
      pre.textContent = this.text;
      el.append(pre);
      return el;
    }
    const span = document.createElement("span");
    span.className = "cm-prop-ins inline";
    // Text after a line break starts new lines, so it doesn't take this line's style (a heading's, say).
    const nl = this.text.indexOf("\n");
    const head = nl < 0 ? this.text : this.text.slice(0, nl);
    if (head) {
      const t = document.createElement("span");
      t.className = "cm-prop-ins-text";
      t.textContent = head;
      span.append(t);
    }
    if (nl >= 0) {
      const rest = document.createElement("span");
      rest.className = "cm-prop-ins-text rest";
      rest.textContent = this.text.slice(nl + 1).replace(/^\n+/, "");
      span.append(document.createElement("br"), rest);
    }
    span.append(hunkButtons(this.doc, this.p, this.index, true));
    return span;
  }
  ignoreEvent() {
    return true;
  }
}

class ControlsWidget extends WidgetType {
  constructor(
    readonly doc: DocId,
    readonly p: Proposal,
    readonly index: number,
  ) {
    super();
  }
  eq(o: ControlsWidget) {
    return o.p === this.p && o.index === this.index;
  }
  toDOM() {
    return hunkButtons(this.doc, this.p, this.index, true);
  }
}

// ── decorations ─────────────────────────────────────────────────────────────

function build(state: EditorState): DecorationSet {
  const placed = state.field(placedField);
  const live = state.field(liveField);
  if (!placed.length || live.source) return Decoration.none;
  const doc = state.doc;
  const out: Range<Decoration>[] = [];
  const front = /^---\n[\s\S]*?\n---(\n|$)/.exec(doc.sliceString(0, Math.min(doc.length, 4096)));
  const top = front ? Math.min(doc.length, front[0].length) : 0;
  for (const pp of placed) {
    const { p } = pp;
    const first = pp.hunks.reduce((m, h) => Math.min(m, h.from), Infinity);
    const anchor = Number.isFinite(first) ? doc.lineAt(first).from : doc.lineAt(top).from;
    out.push(Decoration.widget({ widget: new CardWidget(live.doc, pp), block: true, side: -2 }).range(anchor));
    for (const h of pp.hunks) {
      if (h.to > h.from) {
        out.push(Decoration.mark({ class: "cm-prop-del", attributes: { title: `${p.agent} would remove this` } }).range(h.from, h.to));
        const a = doc.lineAt(h.from).number;
        const b = doc.lineAt(h.to).number;
        for (let n = a; n <= b; n++) out.push(Decoration.line({ class: "cm-prop-line" }).range(doc.line(n).from));
      }
      if (h.text) {
        const line = doc.lineAt(h.to);
        const multi = h.text.includes("\n");
        if (multi && h.to === line.to) {
          const shown = h.text.replace(/^\n/, "").replace(/\n$/, "");
          out.push(Decoration.widget({ widget: new InsertWidget(live.doc, p, h.index, shown, true), block: true, side: 1 }).range(line.to));
        } else if (multi && h.to === line.from) {
          const shown = h.text.replace(/\n$/, "");
          out.push(Decoration.widget({ widget: new InsertWidget(live.doc, p, h.index, shown, true), block: true, side: -1 }).range(line.from));
        } else {
          out.push(Decoration.widget({ widget: new InsertWidget(live.doc, p, h.index, h.text, false), side: 1 }).range(h.to));
          out.push(Decoration.line({ class: "cm-prop-line" }).range(line.from));
        }
      } else {
        out.push(Decoration.widget({ widget: new ControlsWidget(live.doc, p, h.index), side: 1 }).range(h.to));
      }
    }
  }
  return Decoration.set(out, true);
}

export const proposalDecorations = StateField.define<DecorationSet>({
  create: build,
  update(d, tr) {
    if (tr.docChanged || tr.startState.field(placedField) !== tr.state.field(placedField) || tr.effects.some((e) => e.is(setLive) && e.value.source !== undefined))
      return build(tr.state);
    return d;
  },
  provide: (f) => EditorView.decorations.from(f),
});

/** The proposal nearest the cursor (a hunk within 3 lines), or the only one. */
function proposalAtCursor(view: EditorView): PlacedProposal | null {
  const placed = view.state.field(placedField);
  if (!placed.length) return null;
  const doc = view.state.doc;
  const cur = doc.lineAt(view.state.selection.main.head).number;
  let best: PlacedProposal | null = null;
  let dist = Infinity;
  for (const pp of placed)
    for (const h of pp.hunks) {
      const a = doc.lineAt(h.from).number;
      const b = doc.lineAt(h.to).number + h.text.split("\n").length;
      const d = cur < a ? a - cur : cur > b ? cur - b : 0;
      if (d < dist) {
        dist = d;
        best = pp;
      }
    }
  if (best && dist <= 3) return best;
  return placed.length === 1 ? placed[0] : null;
}

export const proposalKeymap = keymap.of([
  {
    key: "Mod-Shift-a",
    run: (v) => {
      const pp = proposalAtCursor(v);
      if (!pp || pp.p.status === "stale") return false;
      void decide(v.state.field(liveField).doc, pp.p.id, "accept", undecided(pp.p));
      return true;
    },
    stopPropagation: true,
  },
  {
    key: "Mod-Shift-r",
    run: (v) => {
      const pp = proposalAtCursor(v);
      if (!pp) return false;
      void decide(v.state.field(liveField).doc, pp.p.id, "reject", pp.p.status === "stale" ? undefined : undecided(pp.p));
      return true;
    },
    stopPropagation: true,
  },
]);

export const proposals = [placedField, proposalDecorations];
