// CodeMirror widgets: maths, bullets, rules, tables, cell outputs and embedded views.
// React-rendered widgets get their own root and tell the editor when their height changes.

import { WidgetType, type EditorView } from "@codemirror/view";
import { createRoot, type Root } from "react-dom/client";
import type { ReactElement } from "react";
import type { DocId } from "../engine/store";
import { inlineHtml, katexHtml } from "./math";
import { CellOutputs, EmbeddedView, FigureFrame } from "./outputs";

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
  ) {
    super();
  }
  eq(o: OutputsWidget) {
    return o.doc === this.doc && o.cell === this.cell && o.stale === this.stale && o.hide === this.hide;
  }
  render() {
    return <CellOutputs doc={this.doc} cell={this.cell} stale={this.stale} hide={this.hide} />;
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
    return o.doc === this.doc && o.viewId === this.viewId && o.key === this.key && o.name === this.name && o.kind === this.kind && o.height === this.height;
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
