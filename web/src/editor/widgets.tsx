// CodeMirror widgets: maths, bullets, rules, tables, cell outputs and embedded views.
// React-rendered widgets get their own root and tell the editor when their height changes.

import { Text } from "@codemirror/state";
import { WidgetType, type EditorView } from "@codemirror/view";
import { createRoot, type Root } from "react-dom/client";
import type { ReactElement } from "react";
import { canReset, helpWith, lessonOriginal } from "../engine/lessons";
import { toast, useApp, type DocId } from "../engine/store";
import { scanBlocks } from "./blocks";
import { CheckSummary, ExerciseCard, LessonStrip, NoteCard, QuizHeader, type Badge } from "./lesson";
import { InkPad } from "./ink";
import { inlineHtml, katexHtml } from "./math";
import { CellOutputs, EmbeddedView, FigureFrame } from "./outputs";
import { blocksField, type DocHeader } from "./state";

// ── React widgets ───────────────────────────────────────────────────────────

interface Mounted {
  root: Root;
  ro: ResizeObserver;
}
const mounted = new WeakMap<HTMLElement, Mounted>();

abstract class ReactWidget extends WidgetType {
  abstract render(view: EditorView, dom: HTMLElement): ReactElement;
  abstract readonly cls: string;

  toDOM(view: EditorView): HTMLElement {
    const dom = document.createElement("div");
    dom.className = this.cls;
    const root = createRoot(dom);
    root.render(this.render(view, dom));
    let last = -1;
    const ro = new ResizeObserver(() => {
      const h = dom.offsetHeight;
      if (h !== last) {
        last = h;
        view.requestMeasure();
      }
    });
    ro.observe(dom);
    mounted.set(dom, { root, ro });
    return dom;
  }

  updateDOM(dom: HTMLElement, view: EditorView): boolean {
    const m = mounted.get(dom);
    if (!m || dom.className !== this.cls) return false;
    m.root.render(this.render(view, dom));
    return true;
  }

  destroy(dom: HTMLElement) {
    const m = mounted.get(dom);
    if (!m) return;
    mounted.delete(dom);
    m.ro.disconnect();
    // Unmounting synchronously while React may be rendering warns; defer it.
    queueMicrotask(() => m.root.unmount());
  }

  ignoreEvent() {
    return true;
  }
}

export class OutputsWidget extends ReactWidget {
  readonly cls = "cm-outputs";
  constructor(
    readonly doc: DocId,
    readonly cell: string,
    readonly stale: boolean,
    readonly hide: boolean,
    readonly exercise: string | null = null,
  ) {
    super();
  }
  eq(o: OutputsWidget) {
    return o.doc === this.doc && o.cell === this.cell && o.stale === this.stale && o.hide === this.hide && o.exercise === this.exercise;
  }
  render() {
    return <CellOutputs doc={this.doc} cell={this.cell} stale={this.stale} hide={this.hide} exercise={this.exercise} />;
  }
  get estimatedHeight() {
    return 32;
  }
}

/** Where an embedded view's block currently is (it moves as the text changes). */
function blockRange(view: EditorView, dom: HTMLElement): { from: number; to: number } | null {
  try {
    const pos = view.posAtDOM(dom);
    const line = view.state.doc.lineAt(pos);
    if (!line.text.startsWith(":::")) return null;
    for (let n = line.number + 1; n <= view.state.doc.lines; n++) {
      const l = view.state.doc.line(n);
      if (l.text.trimEnd() === ":::") return { from: line.from, to: l.to };
    }
  } catch {
    /* detached */
  }
  return null;
}

/** Show a block's source (cursor inside it), or remove it with its line. */
function blockActions(view: EditorView, dom: HTMLElement) {
  return {
    onShowSource() {
      const r = blockRange(view, dom);
      if (r) {
        view.dispatch({ selection: { anchor: r.from + 3 }, scrollIntoView: true });
        view.focus();
      }
    },
    onRemove() {
      const r = blockRange(view, dom);
      if (!r) return;
      const to = r.to < view.state.doc.length ? r.to + 1 : r.to;
      view.dispatch({ changes: { from: r.from, to }, userEvent: "delete" });
    },
    onStateLine(key: string, value: string | null) {
      const r = blockRange(view, dom);
      if (!r) return;
      const lines = view.state.doc.sliceString(r.from, r.to).split("\n");
      const i = lines.findIndex((l, k) => k > 0 && k < lines.length - 1 && l.startsWith(`${key}:`));
      if (i >= 0) {
        if (value === null) lines.splice(i, 1);
        else lines[i] = `${key}: ${value}`;
      } else if (value !== null) lines.splice(lines.length - 1, 0, `${key}: ${value}`);
      else return;
      view.dispatch({ changes: { from: r.from, to: r.to, insert: lines.join("\n") }, userEvent: "input.view" });
    },
  };
}

export class ViewWidget extends ReactWidget {
  readonly cls = "cm-embed";
  constructor(
    readonly doc: DocId,
    readonly viewId: string | null,
    readonly key: string,
    readonly name: string,
    readonly kind: string,
    readonly height: number,
    readonly state: Record<string, unknown>,
  ) {
    super();
  }
  eq(o: ViewWidget) {
    return (
      o.doc === this.doc &&
      o.viewId === this.viewId &&
      o.key === this.key &&
      o.name === this.name &&
      o.kind === this.kind &&
      o.height === this.height &&
      JSON.stringify(o.state.overlay ?? null) === JSON.stringify(this.state.overlay ?? null)
    );
  }
  render(view: EditorView, dom: HTMLElement) {
    return (
      <EmbeddedView key={this.key} doc={this.doc} viewId={this.viewId} name={this.name} kind={this.kind} height={this.height} state={this.state} {...blockActions(view, dom)} />
    );
  }
  get estimatedHeight() {
    return this.height + 16;
  }
}

export class FigureWidget extends ReactWidget {
  readonly cls = "cm-embed cm-figure";
  constructor(
    readonly doc: DocId,
    readonly snapshot: string | null,
    readonly caption: string,
    readonly from: string | null,
  ) {
    super();
  }
  eq(o: FigureWidget) {
    return o.doc === this.doc && o.snapshot === this.snapshot && o.caption === this.caption && o.from === this.from;
  }
  render(view: EditorView, dom: HTMLElement) {
    return <FigureFrame doc={this.doc} snapshot={this.snapshot} caption={this.caption} from={this.from} {...blockActions(view, dom)} />;
  }
  get estimatedHeight() {
    return 360;
  }
}

export class InkWidget extends ReactWidget {
  readonly cls = "cm-embed cm-ink";
  constructor(
    readonly doc: DocId,
    readonly id: string,
    readonly height: number,
    readonly caption: string,
  ) {
    super();
  }
  eq(o: InkWidget) {
    return o.doc === this.doc && o.id === this.id && o.height === this.height && o.caption === this.caption;
  }
  render(view: EditorView, dom: HTMLElement) {
    const { onShowSource } = blockActions(view, dom);
    return <InkPad doc={this.doc} id={this.id} height={this.height} caption={this.caption} onShowSource={onShowSource} />;
  }
  get estimatedHeight() {
    return this.height * 0.7 + 48;
  }
}

// ── lessons ─────────────────────────────────────────────────────────────────

/** Put an exercise's answer cell back as the original lesson has it (a bundled course, or a course source's copy). */
async function resetExercise(view: EditorView, doc: DocId, name: string) {
  const path = useApp.getState().open[doc]?.doc.path;
  const text = path ? await lessonOriginal(path).catch(() => null) : null;
  const orig = text ? scanBlocks(Text.of(text.split("\n"))).cells.find((c) => c.answerFor === name) : undefined;
  if (!text || !orig) {
    toast("There's no original of this lesson to reset to: it isn't a bundled course or from a course source.", "error");
    return;
  }
  const cur = view.state.field(blocksField).cells.find((c) => c.answerFor === name);
  if (!cur) {
    toast(`No answer cell for this exercise (answer=${name}).`, "error");
    return;
  }
  const src = Text.of(text.split("\n")).sliceString(orig.sourceFrom, orig.sourceTo);
  if (view.state.doc.sliceString(cur.sourceFrom, cur.sourceTo) === src) return;
  if (!confirm("Reset this exercise? Your answer is replaced by the original placeholder.")) return;
  view.dispatch({ changes: { from: cur.sourceFrom, to: cur.sourceTo, insert: src }, userEvent: "input.reset" });
}

export class ExerciseWidget extends ReactWidget {
  readonly cls = "cm-embed cm-exercise";
  constructor(
    readonly doc: DocId,
    readonly name: string,
    readonly number: number,
    readonly title: string | null,
    readonly body: string,
    readonly status: Badge,
    readonly quiz: boolean,
  ) {
    super();
  }
  eq(o: ExerciseWidget) {
    return o.doc === this.doc && o.name === this.name && o.number === this.number && o.title === this.title && o.body === this.body && o.status === this.status && o.quiz === this.quiz;
  }
  render(view: EditorView, dom: HTMLElement) {
    const { onShowSource } = blockActions(view, dom);
    return (
      <ExerciseCard
        doc={this.doc}
        name={this.name}
        number={this.number}
        title={this.title}
        body={this.body}
        status={this.status}
        quiz={this.quiz}
        onShowSource={onShowSource}
        onReset={canReset() && !this.quiz && !this.doc.startsWith("run:") ? () => void resetExercise(view, this.doc, this.name) : null}
        onHelp={
          !this.quiz && !this.doc.startsWith("run:")
            ? () => {
                const path = useApp.getState().open[this.doc]?.doc.path;
                if (path) helpWith(path, this.name, this.number, this.title);
              }
            : null
        }
      />
    );
  }
  get estimatedHeight() {
    return 120;
  }
}

export class NoteWidget extends ReactWidget {
  readonly cls = "cm-embed cm-note";
  constructor(
    readonly doc: DocId,
    readonly kind: "hint" | "solution",
    readonly exercise: string,
    readonly n: number,
    readonly count: number,
    readonly body: string,
    readonly locked: boolean,
  ) {
    super();
  }
  eq(o: NoteWidget) {
    return o.doc === this.doc && o.kind === this.kind && o.exercise === this.exercise && o.n === this.n && o.count === this.count && o.body === this.body && o.locked === this.locked;
  }
  render() {
    return <NoteCard doc={this.doc} kind={this.kind} exercise={this.exercise} n={this.n} count={this.count} body={this.body} locked={this.locked} />;
  }
  get estimatedHeight() {
    return 36;
  }
}

/** The card at the top of a quiz, or a lesson's Quiz me strip. */
export class HeaderWidget extends ReactWidget {
  readonly cls = "cm-embed cm-doc-header";
  constructor(
    readonly doc: DocId,
    readonly header: DocHeader,
  ) {
    super();
  }
  eq(o: HeaderWidget) {
    return o.doc === this.doc && JSON.stringify(o.header) === JSON.stringify(this.header);
  }
  render() {
    const h = this.header;
    return h.kind === "quiz" ? <QuizHeader doc={this.doc} /> : <LessonStrip path={h.path} title={h.title} />;
  }
  get estimatedHeight() {
    return this.header.kind === "quiz" ? 120 : 32;
  }
}

/** A check cell with `hide=code`, collapsed to its claims. */
export class CheckWidget extends ReactWidget {
  readonly cls = "cm-check";
  constructor(
    readonly doc: DocId,
    readonly cell: string | null,
    readonly exercise: string,
    readonly stale: boolean,
  ) {
    super();
  }
  eq(o: CheckWidget) {
    return o.doc === this.doc && o.cell === this.cell && o.exercise === this.exercise && o.stale === this.stale;
  }
  render() {
    return <CheckSummary doc={this.doc} cell={this.cell} exercise={this.exercise} stale={this.stale} />;
  }
  get estimatedHeight() {
    return 34;
  }
}

// ── plain DOM widgets ───────────────────────────────────────────────────────

export class MathWidget extends WidgetType {
  constructor(
    readonly latex: string,
    readonly display: boolean,
  ) {
    super();
  }
  eq(o: MathWidget) {
    return o.latex === this.latex && o.display === this.display;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = this.display ? "md-math md-math-display" : "md-math";
    el.innerHTML = katexHtml(this.latex, this.display);
    return el;
  }
  ignoreEvent(e: Event) {
    // Let clicks through so the cursor lands in the source (and reveals it).
    return e.type !== "mousedown";
  }
}

/** The live preview above maths being edited. */
export class MathPreviewWidget extends WidgetType {
  constructor(
    readonly latex: string,
    readonly display: boolean,
  ) {
    super();
  }
  eq(o: MathPreviewWidget) {
    return o.latex === this.latex && o.display === this.display;
  }
  toDOM() {
    const a = document.createElement("span");
    a.className = "md-math-anchor";
    a.setAttribute("aria-hidden", "true");
    const p = document.createElement("span");
    p.className = "md-math-preview";
    p.innerHTML = katexHtml(this.latex, this.display);
    a.appendChild(p);
    return a;
  }
}

export class BulletWidget extends WidgetType {
  constructor(readonly depth: number) {
    super();
  }
  eq(o: BulletWidget) {
    return o.depth === this.depth;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = "md-bullet";
    el.textContent = ["•", "◦", "▪"][this.depth % 3];
    return el;
  }
}

export class RuleWidget extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = "md-hr";
    return el;
  }
}

export class EmptyBlockWidget extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    const el = document.createElement("div");
    el.className = "cm-hidden-block";
    return el;
  }
  get estimatedHeight() {
    return 0;
  }
}

export class LabelWidget extends WidgetType {
  constructor(
    readonly text: string,
    readonly cls: string,
  ) {
    super();
  }
  eq(o: LabelWidget) {
    return o.text === this.text && o.cls === this.cls;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = this.cls;
    el.textContent = this.text;
    return el;
  }
}

export class TableWidget extends WidgetType {
  constructor(readonly src: string) {
    super();
  }
  eq(o: TableWidget) {
    return o.src === this.src;
  }
  toDOM() {
    const wrap = document.createElement("div");
    wrap.className = "md-table";
    const rows = this.src.split("\n").filter((l) => l.trim());
    const cells = (l: string) => {
      const t = l.trim().replace(/^\|/, "").replace(/\|$/, "");
      return t.split(/(?<!\\)\|/).map((c) => c.trim());
    };
    const align = rows[1] ? cells(rows[1]).map((c) => (c.startsWith(":") && c.endsWith(":") ? "center" : c.endsWith(":") ? "right" : "left")) : [];
    let html = "<table><thead><tr>";
    cells(rows[0] ?? "").forEach((c, i) => (html += `<th style="text-align:${align[i] ?? "left"}">${inlineHtml(c)}</th>`));
    html += "</tr></thead><tbody>";
    for (const r of rows.slice(2)) {
      html += "<tr>";
      cells(r).forEach((c, i) => (html += `<td style="text-align:${align[i] ?? "left"}">${inlineHtml(c)}</td>`));
      html += "</tr>";
    }
    html += "</tbody></table>";
    wrap.innerHTML = html;
    return wrap;
  }
  ignoreEvent(e: Event) {
    return e.type !== "mousedown";
  }
}
