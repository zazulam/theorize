// Live-rendered Markdown (product design §6.3): headings, emphasis, lists, links, quotes,
// rules, tables and maths render in place, and their syntax characters appear only on
// the line the cursor is on. Cells get their box, a compact header and their outputs;
// `::: view` blocks become live embedded views.

import { syntaxTree } from "@codemirror/language";
import { StateField, type EditorState, type Range } from "@codemirror/state";
import { Decoration, EditorView, type DecorationSet } from "@codemirror/view";
import { exerciseStatus } from "../engine/lessons";
import type { Badge } from "./lesson";
import { mathLatex } from "./math";
import { AnchorWidget } from "../papers/anchors";
import { codeAnchors, proseAnchors } from "../papers/papers";
import { blocksField, liveField, setLive } from "./state";
import { BulletWidget, CheckWidget, EmptyBlockWidget, ExerciseWidget, FigureWidget, HeaderWidget, InkWidget, LabelWidget, MathPreviewWidget, MathWidget, NoteWidget, OutputsWidget, RuleWidget, TableWidget, ViewWidget } from "./widgets";

const hidden = Decoration.replace({});
const softBreak = new LabelWidget(" ", "md-softbreak");
const line = (cls: string) => Decoration.line({ class: cls });
const mark = (cls: string) => Decoration.mark({ class: cls });

function build(state: EditorState): DecorationSet {
  const live = state.field(liveField);
  const blocks = state.field(blocksField);
  const src = live.source;
  const doc = state.doc;
  // Unfocused, the page reads as finished: no line shows its syntax.
  const sel = live.focused ? state.selection.ranges : [];
  const out: Range<Decoration>[] = [];

  const active = new Set<number>();
  for (const r of sel) {
    const a = doc.lineAt(r.from).number;
    const b = doc.lineAt(r.to).number;
    for (let n = a; n <= b; n++) active.add(n);
  }
  const touches = (from: number, to: number) => sel.some((r) => r.from <= to && r.to >= from);
  // Lesson blocks open as source only with the cursor inside, not beside: moving past an
  // exercise (or a solution) doesn't unfold it.
  const inside = (from: number, to: number) => sel.some((r) => r.from > from && r.to < to);
  const lineActive = (pos: number) => active.has(doc.lineAt(pos).number);
  const lines = (from: number, to: number, cls: string) => {
    const a = doc.lineAt(from).number;
    const b = doc.lineAt(to).number;
    for (let n = a; n <= b; n++) out.push(line(cls).range(doc.line(n).from));
  };

  // Ranges that aren't prose: front matter, cells, directives.
  const skip: [number, number][] = [];

  // ── front matter ──
  if (blocks.front) {
    const f = blocks.front;
    skip.push([f.from, f.to]);
    if (!src && !touches(f.from, f.to)) out.push(Decoration.replace({ widget: new EmptyBlockWidget(), block: true }).range(f.from, f.to));
    else lines(f.from, f.to, "cm-front");
  }
  // Empty scratchpad: a hint where the writing starts.
  const bodyFrom = blocks.front ? blocks.front.to + 1 : 0;
  // A quiz's header card, or a lesson's Quiz me strip.
  if (live.header && !src && bodyFrom <= doc.length) out.push(Decoration.widget({ widget: new HeaderWidget(live.doc, live.header), block: true, side: -1 }).range(bodyFrom));
  if (!src && bodyFrom <= doc.length && doc.sliceString(bodyFrom).trim() === "" && !touches(bodyFrom, doc.length))
    out.push(Decoration.widget({ widget: new LabelWidget("Start writing, or press / to insert a cell", "cm-empty-hint"), side: 1 }).range(doc.length));

  // ── cells ──
  for (const c of blocks.cells) {
    if (!c.runnable) continue;
    skip.push([c.from, c.to]);
    // An exercise's check with hidden code: just its claims (⌘/ shows the code).
    if (c.checkFor && c.hideCode && c.close !== null && !src) {
      const stale = !!(c.id && live.stale.has(c.id));
      out.push(Decoration.replace({ widget: new CheckWidget(live.doc, c.id, c.checkFor, stale), block: true }).range(c.from, c.to));
      continue;
    }
    const last = c.close ?? doc.lineAt(c.to).number;
    const cs = c.id ? live.cells[c.id] : undefined;
    const stale = !!(c.id && live.stale.has(c.id));
    const st = cs?.status;
    const state = st === "running" || st === "queued" ? "running" : st === "error" ? "error" : stale ? "stale" : "";
    for (let n = c.open; n <= last; n++) {
      let cls = "cm-cell";
      if (n === c.open) cls += " cm-cell-head";
      else if (n === c.close) cls += " cm-cell-foot";
      else cls += " cm-cell-src";
      if (n === last) cls += " cm-cell-last";
      if (n === c.open + 1) cls += " cm-cell-first";
      if (state) cls += ` is-${state}`;
      if (c.answerFor) cls += " cm-answer";
      out.push(line(cls).range(doc.line(n).from));
    }
    const head = doc.line(c.open);
    const langFrom = c.fence.to;
    const langTo = c.attrs ? c.attrs.from : head.to;
    if (!src && !active.has(c.open)) {
      out.push(hidden.range(c.fence.from, c.fence.to));
      if (c.attrs) {
        const label = [c.name, c.by ? `by ${c.by.replace(/^agent:/, "")}` : null].filter(Boolean).join(" · ");
        if (c.answerFor) out.push(Decoration.replace({ widget: new LabelWidget("your answer", "cm-answer-label") }).range(c.attrs.from, c.attrs.to));
        else if (label) out.push(Decoration.replace({ widget: new LabelWidget(`· ${label}`, c.by ? "cm-cell-name cm-cell-agent" : "cm-cell-name") }).range(c.attrs.from, c.attrs.to));
        else out.push(hidden.range(c.attrs.from, c.attrs.to));
      }
    }
    if (langTo > langFrom) out.push(mark("cm-cell-lang").range(langFrom, langTo));
    if (c.close !== null && !src && !active.has(c.close)) {
      const foot = doc.line(c.close);
      if (foot.to > foot.from) out.push(hidden.range(foot.from, foot.to));
    }
    // The failing line, underlined.
    const err = cs?.outputs.find((o) => o.kind === "error");
    if (err && err.kind === "error" && err.error.line && !stale) {
      const n = c.open + err.error.line;
      if (n < (c.close ?? last + 1) && n <= doc.lines) {
        const l = doc.line(n);
        const indent = l.text.length - l.text.trimStart().length;
        if (l.to > l.from + indent) out.push(mark("cm-err-line").range(l.from + indent, l.to));
      }
    }
    // The placeholder the learner replaces.
    if (c.answerFor) {
      const text = doc.sliceString(c.sourceFrom, c.sourceTo);
      for (let i = text.indexOf("???"); i >= 0; i = text.indexOf("???", i + 3)) out.push(mark("cm-answer-hole").range(c.sourceFrom + i, c.sourceFrom + i + 3));
    }
    if (c.id) out.push(Decoration.widget({ widget: new OutputsWidget(live.doc, c.id, stale, false, c.checkFor), block: true, side: 1 }).range(c.to));
    // Anchors after claims: ⌘-click opens the statement in the paper.
    if (c.lang === "th" && c.close !== null) {
      for (let n = c.open + 1; n < c.close; n++) {
        const l = doc.line(n);
        for (const a of codeAnchors(l.text))
          out.push(Decoration.mark({ class: "cm-anchor", attributes: { "data-anchor": a.key, title: "⌘-click (Ctrl-click) to open it in the paper" } }).range(l.from + a.from, l.from + a.to));
      }
    }
  }

  // ── lessons: exercises, hints and solutions ──
  const exercises = new Map<string, { n: number; status: Badge }>();
  const noteCount = new Map<string, number>();
  const noteOf = new Map<number, { exercise: string; n: number }>();
  {
    let last: string | null = null;
    for (const d of blocks.directives) {
      if (d.kind === "exercise") {
        last = d.id ?? `exercise-${exercises.size + 1}`;
        exercises.set(last, { n: exercises.size + 1, status: "todo" });
      } else if (d.kind === "hint" || d.kind === "solution") {
        const x = d.attrs.for ?? last;
        if (!x) continue;
        const k = `${x}:${d.kind}`;
        const n = (noteCount.get(k) ?? 0) + 1;
        noteCount.set(k, n);
        noteOf.set(d.from, { exercise: x, n });
      }
    }
    if (exercises.size) {
      const checks = Object.values(live.checks);
      for (const [x, e] of exercises) {
        const unanswered = blocks.cells.some((c) => c.answerFor === x && doc.sliceString(c.sourceFrom, c.sourceTo).includes("???"));
        const ids = new Set(blocks.cells.filter((c) => c.checkFor === x && c.id).map((c) => c.id));
        const st = exerciseStatus(unanswered, checks.filter((k) => ids.has(k.cell)));
        // A quiz shows no right or wrong until submitted (and not after the answers change).
        const q = live.quiz;
        if (!q) e.status = st;
        else if (q.phase === "marked") e.status = q.marks?.[x] === "done" ? "done" : q.marks?.[x] ? "wrong" : st;
        else e.status = unanswered ? "unanswered" : "answered";
      }
    }
  }

  // ── view and figure blocks ──
  for (const d of blocks.directives) {
    skip.push([d.from, d.to]);
    if (d.kind === "exercise" || d.kind === "hint" || d.kind === "solution") {
      // A quiz's solution stays folded until the quiz is submitted, wherever the cursor is.
      const locked = d.kind === "solution" && !!live.quiz && !live.quiz.submitted;
      if (d.close !== null && !src && (locked || !inside(d.from, d.to))) {
        if (d.kind === "exercise") {
          const name = d.id ?? "";
          const e = exercises.get(name) ?? { n: 0, status: "todo" as const };
          out.push(Decoration.replace({ widget: new ExerciseWidget(live.doc, name, e.n, d.attrs.title ?? null, d.body.trim(), e.status, !!live.quiz), block: true }).range(d.from, d.to));
        } else {
          const note = noteOf.get(d.from) ?? { exercise: "", n: 1 };
          const count = noteCount.get(`${note.exercise}:${d.kind}`) ?? 1;
          out.push(Decoration.replace({ widget: new NoteWidget(live.doc, d.kind, note.exercise, note.n, count, d.body.trim(), locked), block: true }).range(d.from, d.to));
        }
      } else lines(d.from, d.to, "cm-dir-src");
      continue;
    }
    if (d.close !== null && !src && !touches(d.from, d.to)) {
      if (d.kind === "view") {
        const name = d.attrs.of ?? "";
        const kind = d.attrs.kind ?? "auto";
        const height = Number.parseInt(d.attrs.height ?? "", 10) || 360;
        let state = (d.id && live.viewStates[d.id]) || {};
        // Overlays come straight from the text, so they follow it without waiting for the engine.
        const overlay = /^overlay:\s*(.*)$/m.exec(d.body);
        if (overlay) state = { ...state, overlay: parseList(overlay[1]) };
        out.push(Decoration.replace({ widget: new ViewWidget(live.doc, d.id, `${name}|${kind}`, name, kind, height, state), block: true }).range(d.from, d.to));
      } else if (d.kind === "ink") {
        const height = Math.min(4000, Math.max(60, Number.parseInt(d.attrs.height ?? "", 10) || 360));
        if (d.id?.startsWith("ink_")) out.push(Decoration.replace({ widget: new InkWidget(live.doc, d.id, height, d.body.trim()), block: true }).range(d.from, d.to));
        else lines(d.from, d.to, "cm-dir-src");
      } else {
        out.push(Decoration.replace({ widget: new FigureWidget(live.doc, d.attrs.snap ?? null, d.body.trim(), d.attrs.from ?? null), block: true }).range(d.from, d.to));
      }
    } else lines(d.from, d.to, "cm-dir-src");
  }

  skip.sort((a, b) => a[0] - b[0]);
  // A prose node that overlaps a cell or view block is left alone (its ranges would collide).
  const overlaps = (from: number, to: number) => skip.some(([f, t]) => from < t && to > f);

  // ── prose ──
  // Soft line breaks inside paragraphs render as spaces, so text reflows like a page.
  const joins: number[] = [];
  const replaced: [number, number][] = [];
  syntaxTree(state).iterate({
    enter(n) {
      if (n.name === "Document") return;
      if (overlaps(n.from, n.to) || (n.from === n.to && skip.some(([f, t]) => n.from >= f && n.from <= t))) return false;
      const name = n.name;
      if (/^ATXHeading\d$/.test(name)) {
        out.push(line(`md-h md-h${name.slice(-1)}`).range(doc.lineAt(n.from).from));
        return;
      }
      if (/^SetextHeading\d$/.test(name)) {
        out.push(line(`md-h md-h${name.slice(-1)}`).range(doc.lineAt(n.from).from));
        return;
      }
      switch (name) {
        case "Paragraph": {
          if (src || n.node.parent?.name !== "Document") return;
          const a = doc.lineAt(n.from).number;
          const b = doc.lineAt(n.to).number;
          for (let k = a; k < b; k++) {
            const l = doc.line(k);
            if (!/( {2}|\\)$/.test(l.text)) joins.push(l.to);
          }
          return;
        }
        case "HeaderMark": {
          if (src || lineActive(n.from)) return;
          const parent = n.node.parent?.name ?? "";
          if (parent.startsWith("Setext")) {
            out.push(hidden.range(n.from, n.to));
            return;
          }
          let to = n.to;
          if (doc.sliceString(to, to + 1) === " ") to++;
          let from = n.from;
          // closing #s: hide the space before them too
          if (from > doc.lineAt(from).from && doc.sliceString(from - 1, from) === " ") from--;
          out.push(hidden.range(from, to));
          return;
        }
        case "Emphasis":
          out.push(mark("md-em").range(n.from, n.to));
          return;
        case "StrongEmphasis":
          out.push(mark("md-strong").range(n.from, n.to));
          return;
        case "Strikethrough":
          out.push(mark("md-strike").range(n.from, n.to));
          return;
        case "EmphasisMark":
        case "StrikethroughMark":
          if (!src && !lineActive(n.from)) out.push(hidden.range(n.from, n.to));
          return;
        case "InlineCode":
          out.push(mark("md-code").range(n.from, n.to));
          return;
        case "CodeMark":
          if (n.node.parent?.name === "InlineCode" && !src && !lineActive(n.from)) out.push(hidden.range(n.from, n.to));
          return;
        case "FencedCode":
        case "CodeBlock":
          lines(n.from, n.to, "md-codeblock");
          return false;
        case "Link":
          out.push(mark("md-link").range(n.from, n.to));
          return;
        case "LinkMark":
        case "URL":
        case "LinkTitle":
          if (n.node.parent?.name === "Link" && !src && !lineActive(n.from)) out.push(hidden.range(n.from, n.to));
          return;
        case "Image":
          if (!src && !lineActive(n.from)) {
            const t = doc.sliceString(n.from, n.to);
            const alt = /^!\[([^\]]*)\]/.exec(t)?.[1] || "image";
            out.push(Decoration.replace({ widget: new LabelWidget(alt, "md-image") }).range(n.from, n.to));
          }
          return false;
        case "ListMark": {
          const t = doc.sliceString(n.from, n.to);
          if (!src && !lineActive(n.from) && /^[-*+]$/.test(t)) {
            let depth = 0;
            for (let p = n.node.parent; p; p = p.parent) if (p.name === "BulletList") depth++;
            out.push(Decoration.replace({ widget: new BulletWidget(Math.max(0, depth - 1)) }).range(n.from, n.to));
          } else out.push(mark("md-listmark").range(n.from, n.to));
          return;
        }
        case "Blockquote":
          lines(n.from, n.to, "md-quote");
          return;
        case "QuoteMark": {
          if (src || lineActive(n.from)) return;
          const to = doc.sliceString(n.to, n.to + 1) === " " ? n.to + 1 : n.to;
          out.push(hidden.range(n.from, to));
          return;
        }
        case "HorizontalRule":
          if (!src && !lineActive(n.from)) {
            out.push(line("md-hr-line").range(doc.lineAt(n.from).from));
            out.push(Decoration.replace({ widget: new RuleWidget() }).range(n.from, n.to));
          }
          return;
        case "InlineMath":
        case "DisplayMath": {
          const display = name === "DisplayMath";
          const open = display ? 2 : 1;
          const latex = mathLatex(doc.sliceString(n.from + open, n.to - open));
          if (!src && !touches(n.from, n.to)) {
            out.push(Decoration.replace({ widget: new MathWidget(latex, display) }).range(n.from, n.to));
            replaced.push([n.from, n.to]);
          } else if (!src) {
            out.push(mark("md-math-src").range(n.from, n.to));
            if (latex.trim()) out.push(Decoration.widget({ widget: new MathPreviewWidget(latex, display), side: -1 }).range(n.from));
          }
          return false;
        }
        case "Table": {
          const from = doc.lineAt(n.from).from;
          const to = doc.lineAt(n.to).to;
          if (!src && !touches(from, to)) out.push(Decoration.replace({ widget: new TableWidget(doc.sliceString(from, to)), block: true }).range(from, to));
          else lines(from, to, "md-table-src");
          return false;
        }
      }
      return;
    },
  });

  // {@lemma-2.1} in prose: a chip that opens the paper at the statement.
  if (!src) {
    const tree = syntaxTree(state);
    for (const a of proseAnchors(doc.toString())) {
      if (overlaps(a.from, a.to) || touches(a.from, a.to) || replaced.some(([f, t]) => a.from < t && a.to > f)) continue;
      let code = false;
      for (let n: ReturnType<typeof tree.resolveInner> | null = tree.resolveInner(a.from + 1, 1); n; n = n.parent) if (/Code/.test(n.name)) code = true;
      if (code) continue;
      out.push(Decoration.replace({ widget: new AnchorWidget(a.key) }).range(a.from, a.to));
      replaced.push([a.from, a.to]);
    }
  }

  for (const p of joins) {
    if (replaced.some(([f, t]) => p >= f && p < t)) continue;
    out.push(Decoration.replace({ widget: softBreak }).range(p, p + 1));
  }

  // ── diagnostics (parse problems), underlined ──
  for (const d of live.diagnostics) {
    if (d.to > doc.length) continue;
    const to = Math.min(d.to, doc.lineAt(d.from).to);
    if (to > d.from) out.push(Decoration.mark({ class: `cm-diag ${d.severity}`, attributes: { title: d.message } }).range(d.from, to));
  }

  return Decoration.set(out, true);
}

/** A one-line YAML list (`[g, h]`, or one name) as strings. */
function parseList(src: string): string[] {
  return src
    .trim()
    .replace(/^\[|\]$/g, "")
    .split(",")
    .map((x) => x.trim().replace(/^["']|["']$/g, ""))
    .filter(Boolean);
}

export const scratchpadDecorations = StateField.define<DecorationSet>({
  create: build,
  update(deco, tr) {
    if (tr.docChanged || tr.selection || tr.effects.some((e) => e.is(setLive)) || syntaxTree(tr.state) !== syntaxTree(tr.startState)) return build(tr.state);
    return deco;
  },
  provide: (f) => EditorView.decorations.from(f),
});
