// The cell gutter (product design §6.3): ▶ run on a cell's first line; below it the status
// (✓ / ✗ / spinner / amber "stale" dot) and the duration; ✓ ✗ ⚠ beside each claim's line.

import { RangeSet, StateField, type EditorState, type Range } from "@codemirror/state";
import { GutterMarker, gutter, type EditorView } from "@codemirror/view";
import { liveField, blocksField } from "./state";

type Status = "ok" | "error" | "running" | "stale" | "cancelled" | "skipped" | "none";
type Claim = "pass" | "fail" | "error" | "stale" | "unmet" | null;

const SVG = {
  play: '<svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 3.5v9l7-4.5z"/></svg>',
  stop: '<svg width="11" height="11" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><rect x="4" y="4" width="8" height="8" rx="1"/></svg>',
  check: '<svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 8.5l3 3 7-7"/></svg>',
  cross: '<svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8"/></svg>',
  agent: '<svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" aria-hidden="true"><path d="M8 1.5l1.8 4.7 4.7 1.8-4.7 1.8L8 14.5l-1.8-4.7L1.5 8l4.7-1.8z"/></svg>',
  warn: '<svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2l6.5 11.5h-13z"/><path d="M8 6.5v3M8 11.6v.1"/></svg>',
};

class RunMarker extends GutterMarker {
  constructor(
    readonly running: boolean,
    readonly by: string | null,
  ) {
    super();
  }
  eq(o: RunMarker) {
    return o.running === this.running && o.by === this.by;
  }
  toDOM() {
    const b = this.button();
    if (!this.by) return b;
    const wrap = document.createElement("span");
    wrap.className = "cm-run-wrap";
    const mark = document.createElement("span");
    mark.className = "cm-agent-mark";
    mark.title = `Written by ${this.by.replace(/^agent:/, "")}; the mark goes when you edit the cell`;
    mark.setAttribute("aria-label", mark.title);
    mark.innerHTML = SVG.agent;
    wrap.append(mark, b);
    return wrap;
  }
  button() {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `cm-run-btn ${this.running ? "running" : ""}`;
    b.setAttribute("aria-label", this.running ? "Stop" : "Run cell");
    b.title = this.running ? "Stop (⌘.)" : "Run cell (⇧↵ run and move on · ⌘↵ run)";
    b.innerHTML = this.running ? SVG.stop : SVG.play;
    return b;
  }
}

function fmtDuration(ms: number): string {
  if (ms < 1) return "<1 ms";
  if (ms < 1000) return `${Math.round(ms)} ms`;
  if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 1 : 0)} s`;
  return `${Math.floor(ms / 60_000)} m ${Math.round((ms % 60_000) / 1000)} s`;
}

class StatusMarker extends GutterMarker {
  constructor(
    readonly status: Status,
    readonly ms: number | null,
    readonly started: number | null,
    readonly claim: Claim,
  ) {
    super();
  }
  eq(o: StatusMarker) {
    return o.status === this.status && o.ms === this.ms && o.started === this.started && o.claim === this.claim;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = `cm-cell-status s-${this.status}`;
    const glyph = document.createElement("span");
    glyph.className = "st-glyph";
    const time = document.createElement("span");
    time.className = "st-time";
    if (this.status === "running") {
      glyph.innerHTML = '<span class="cm-spinner" aria-label="running"></span>';
      const started = this.started ?? Date.now();
      const tick = () => {
        const dt = Date.now() - started;
        time.textContent = dt >= 1000 ? fmtDuration(dt) : "";
      };
      tick();
      const iv = setInterval(() => (el.isConnected ? tick() : clearInterval(iv)), 250);
    } else {
      if (this.claim) glyph.innerHTML = claimSvg(this.claim);
      else if (this.status === "ok") glyph.innerHTML = SVG.check;
      else if (this.status === "error") glyph.innerHTML = SVG.cross;
      else if (this.status === "stale") glyph.innerHTML = '<span class="cm-stale-dot" title="Changed since it last ran"></span>';
      else if (this.status === "cancelled") glyph.textContent = "–";
      if (this.claim) glyph.className += ` claim-${this.claim}`;
      if (this.ms !== null && this.status !== "stale") time.textContent = fmtDuration(this.ms);
    }
    el.append(glyph, time);
    return el;
  }
}

function claimSvg(c: Exclude<Claim, null>) {
  return c === "pass" ? SVG.check : c === "fail" ? SVG.cross : c === "error" ? SVG.warn : c === "unmet" ? "–" : "○";
}

class ClaimMarker extends GutterMarker {
  constructor(
    readonly status: Exclude<Claim, null>,
    readonly label: string,
  ) {
    super();
  }
  eq(o: ClaimMarker) {
    return o.status === this.status && o.label === this.label;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = `cm-claim-mark claim-${this.status}`;
    el.title = `${this.label}: ${this.status === "unmet" ? "not an example" : this.status}`;
    el.innerHTML = claimSvg(this.status);
    return el;
  }
}

function markers(state: EditorState): RangeSet<GutterMarker> {
  const live = state.field(liveField);
  const blocks = state.field(blocksField);
  const doc = state.doc;
  const out: Range<GutterMarker>[] = [];
  const checks = Object.values(live.checks);
  for (const c of blocks.cells) {
    if (!c.runnable) continue;
    // An exercise's check with hidden code shows as its claims, without a gutter.
    if (c.checkFor && c.hideCode && c.close !== null && !live.source) continue;
    const cs = c.id ? live.cells[c.id] : undefined;
    const running = cs?.status === "running" || cs?.status === "queued";
    out.push(new RunMarker(running, c.by).range(doc.line(c.open).from));
    const firstSrc = c.open + 1;
    const hasSrc = firstSrc <= doc.lines && (c.close === null || firstSrc < c.close);
    // Claims: find each claim's line in the source.
    const claimLines = new Map<number, { status: Exclude<Claim, null>; label: string }>();
    // A quiz doesn't mark its checks before it's submitted.
    const masked = !!c.checkFor && !!live.quiz && live.quiz.phase !== "marked";
    if (c.id && !masked) {
      const source = doc.sliceString(c.sourceFrom, c.sourceTo);
      for (const k of checks) {
        if (k.cell !== c.id) continue;
        let i = source.indexOf(k.expr.split("\n")[0]);
        if (i < 0 && k.label) i = source.indexOf(`"${k.label}"`);
        if (i < 0) continue;
        const n = doc.lineAt(c.sourceFrom + i).number;
        const status = live.stale.has(c.id) ? "stale" : (k.status as Exclude<Claim, null>);
        const prev = claimLines.get(n);
        // Several claims on a line: the worst wins.
        const rank = { fail: 4, error: 3, stale: 2, unmet: 1, pass: 0 } as const;
        if (!prev || rank[status] > rank[prev.status]) claimLines.set(n, { status, label: k.label || k.expr });
      }
    }
    if (hasSrc) {
      let status: Status = "none";
      if (running) status = "running";
      else if (c.id && live.stale.has(c.id)) status = "stale";
      else if (cs?.status === "ok") status = "ok";
      else if (cs?.status === "error") status = "error";
      else if (cs?.status === "cancelled") status = "cancelled";
      else if (cs?.status === "skipped") status = "skipped";
      const ms = cs?.execution && !running ? cs.execution.duration_ms : null;
      const claim = claimLines.get(firstSrc)?.status ?? null;
      if (status !== "none" || claim) out.push(new StatusMarker(status, ms, running ? (cs?.started ?? null) : null, status === "ok" ? claim : null).range(doc.line(firstSrc).from));
    }
    for (const [n, k] of claimLines) {
      if (n === firstSrc) continue;
      if (c.close !== null && n >= c.close) continue;
      out.push(new ClaimMarker(k.status, k.label).range(doc.line(n).from));
    }
  }
  return RangeSet.of(out, true);
}

const markerField = StateField.define<RangeSet<GutterMarker>>({
  create: markers,
  update(m, tr) {
    if (tr.docChanged || tr.startState.field(liveField) !== tr.state.field(liveField)) return markers(tr.state);
    return m;
  },
});

export function cellGutter(onRun: (view: EditorView, pos: number) => void, onStop: (view: EditorView) => void) {
  return [
    markerField,
    gutter({
      class: "cm-cell-gutter",
      markers: (v) => v.state.field(markerField),
      domEventHandlers: {
        mousedown(view, line, event) {
          const t = event.target as HTMLElement;
          const btn = t.closest(".cm-run-btn");
          if (!btn) return false;
          event.preventDefault();
          if (btn.classList.contains("running")) onStop(view);
          else onRun(view, line.from);
          return true;
        },
      },
    }),
  ];
}
