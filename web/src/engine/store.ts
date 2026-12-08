// App state mirrored from the engine (data model §8), kept current by engine events.
// Components read it with `useApp(selector)`; actions talk to the engine.

import { create } from "zustand";
import type { CellExecution } from "../schema/generated/ts/CellExecution";
import type { CellOutput } from "../schema/generated/ts/CellOutput";
import type { Check } from "../schema/generated/ts/Check";
import type { Diagnostic } from "../schema/generated/ts/Diagnostic";
import type { DocSummary } from "../schema/generated/ts/DocSummary";
import type { Document } from "../schema/generated/ts/Document";
import type { EngineMsg } from "../schema/generated/ts/EngineMsg";
import type { ExecStatus } from "../schema/generated/ts/ExecStatus";
import type { HostInfo } from "../schema/generated/ts/HostInfo";
import type { ObjectRecord } from "../schema/generated/ts/ObjectRecord";
import type { Param } from "../schema/generated/ts/Param";
import type { ParamValue } from "../schema/generated/ts/ParamValue";
import type { Proposal } from "../schema/generated/ts/Proposal";
import type { Run } from "../schema/generated/ts/Run";
import type { TextEdit } from "../schema/generated/ts/TextEdit";
import { fromBytes } from "../editor/utf8";
import { engine } from "./client";

export type DocId = string;
export type CellId = string;
export type ObjectId = string;

export interface CellState {
  status: ExecStatus;
  /** Outputs of the latest execution (streamed text while running). */
  outputs: CellOutput[];
  execution?: CellExecution;
  /** When it started running (ms since epoch), for elapsed time. */
  started?: number;
}

export interface DocState {
  doc: Document;
  /** The engine's text for `doc.hash`. */
  text: string;
  diagnostics: Diagnostic[];
  cells: Record<CellId, CellState>;
  objects: Record<ObjectId, ObjectRecord>;
  params: Record<string, Param>;
  checks: Record<string, Check>;
  /** Claims that failed at some value tried since the last full run: label → param values. */
  failedAt: Record<string, string>;
  runs: Run[];
  host: HostInfo | null;
}

/** A selected thing: an object, or an item inside one (a fixed point, a subgroup…). */
export interface Selection {
  oid: ObjectId;
  doc: DocId;
  /** Item inside the object: a kind and its data, shown by the inspector. */
  item?: { kind: string; title: string; facts: { label: string; value: string; approx?: boolean }[]; data?: unknown };
}

/** A view open in the view area. */
export interface ViewTab {
  id: string;
  doc: DocId;
  /** Bound object, by name (stable across re-runs; the oid is resolved from it). */
  name: string;
  kind: string;
  state: Record<string, unknown>;
  pinned?: boolean;
}

export interface AppState {
  connected: boolean;
  workspace: { name: string; root?: string } | null;
  docs: DocSummary[];
  open: Record<DocId, DocState>;
  /** Editor tabs, in order, and the active one. */
  tabs: DocId[];
  active: DocId | null;
  views: ViewTab[];
  activeView: string | null;
  selection: Selection | null;
  proposals: Proposal[];
  /** Hover coordinates in the hovered view, for the status bar. */
  cursor: string | null;
  /** Transient messages (errors, notices), optionally with one action. */
  toasts: Toast[];
  /** Whether the view area auto-opened a view for this doc already. */
  autoOpened: Record<DocId, boolean>;
  /** Explore mode over the workspace. */
  exploring: boolean;
  /** A past run open read-only in place of its scratchpad (product design §6.8). */
  viewingRun: RunView | null;
  /** The Export as HTML dialog is open (for the active scratchpad). */
  exportOpen: boolean;
}

export interface Toast {
  id: number;
  text: string;
  kind: "error" | "info";
  action?: { label: string; run(): void };
}

/** A past run shown read-only: its text, outputs and claims as recorded. */
export interface RunView {
  doc: DocId;
  run: Run;
  number: number;
  /** The editor's document key for it (`run:<id>`); outputs widgets read their data by it. */
  key: string;
  /** The run's text, or null for runs recorded before manifests. */
  text: string | null;
  params: { name: string; value: ParamValue }[];
  cells: Record<CellId, CellState>;
  checks: Record<string, Check>;
  /** Pictures kept with the run (figures, agent snapshots). */
  snapshots: SnapshotRecord[];
}

/** A stored snapshot (the engine's `snapshot.get` / run manifest record). */
export interface SnapshotRecord {
  id: string;
  doc: DocId;
  object: string | null;
  name: string;
  viewKind: string;
  state: unknown;
  image: string;
  params: Record<string, ParamValue>;
  run: string | null;
  figure?: boolean;
}

/** Cells, objects, params and claims of an open document or of the run being viewed. */
export function docData(s: AppState, doc: string): Pick<DocState, "cells" | "objects" | "params" | "checks"> | undefined {
  const d = s.open[doc];
  if (d) return d;
  const r = s.viewingRun;
  if (r && r.key === doc) return { cells: r.cells, objects: NO_OBJECTS, params: NO_PARAMS, checks: r.checks };
  return undefined;
}
const NO_OBJECTS: Record<ObjectId, ObjectRecord> = {};
const NO_PARAMS: Record<string, Param> = {};

export const useApp = create<AppState>(() => ({
  connected: false,
  workspace: null,
  docs: [],
  open: {},
  tabs: [],
  active: null,
  views: [],
  activeView: null,
  selection: null,
  proposals: [],
  cursor: null,
  toasts: [],
  autoOpened: {},
  exploring: false,
  viewingRun: null,
  exportOpen: false,
}));

const set = useApp.setState;
const get = useApp.getState;

function patchDoc(doc: DocId, f: (d: DocState) => Partial<DocState>) {
  const d = get().open[doc];
  if (!d) return;
  set({ open: { ...get().open, [doc]: { ...d, ...f(d) } } });
}

function docOfObject(oid: ObjectId): DocId | null {
  for (const [id, d] of Object.entries(get().open)) if (d.objects[oid]) return id;
  return null;
}

let toastId = 0;
export function toast(text: string, kind: "error" | "info" = "info", action?: Toast["action"]) {
  const id = ++toastId;
  set({ toasts: [...get().toasts, { id, text, kind, action }] });
  setTimeout(() => dismissToast(id), kind === "error" || action ? 8000 : 4000);
}
export function dismissToast(id: number) {
  set({ toasts: get().toasts.filter((t) => t.id !== id) });
}

/**
 * Apply text edits to a string. Ranges are UTF-8 byte offsets into the original text
 * (the engine's convention), converted to string positions, applied back to front.
 */
export function applyEdits(text: string, edits: TextEdit[]): string {
  const pos = fromBytes(text, edits.flatMap((e) => [e.range.start, e.range.end]));
  const ranged = edits.map((e, i) => ({ start: pos[2 * i], end: pos[2 * i + 1], text: e.text }));
  ranged.sort((a, b) => b.start - a.start);
  let out = text;
  for (const e of ranged) out = out.slice(0, e.start) + e.text + out.slice(e.end);
  return out;
}

// The editor registers how to send its unsent edits, so runs see the latest text.
let flusher: ((doc: DocId) => Promise<void>) | null = null;
let dropper: ((doc: DocId) => void) | null = null;
export function registerEditor(flush: (doc: DocId) => Promise<void>, drop: (doc: DocId) => void) {
  flusher = flush;
  dropper = drop;
}
async function flush(doc: DocId) {
  if (flusher) await flusher(doc);
}
/** Send the editor's unsent edits for `doc` to the engine. */
export const flushDoc = flush;

// ── events ──────────────────────────────────────────────────────────────────

// Agent and proposal events also go to the agents store (engine/agents.ts), which
// registers itself here (it imports this module, so not the other way round).
let agentHook: ((m: EngineMsg) => void) | null = null;
export function setAgentHook(f: (m: EngineMsg) => void) {
  agentHook = f;
}

/** Listeners for text changes made by the engine or others (the editor applies them). */
type TextListener = (doc: DocId, hash: string, edits: TextEdit[] | null) => void;
const textListeners = new Set<TextListener>();
export function onTextChange(l: TextListener) {
  textListeners.add(l);
  return () => textListeners.delete(l);
}

// Streamed output arrives in many small pieces (a print in a loop): apply them once per
// frame rather than re-rendering the scratchpad for each.
let pending: { doc: DocId; cell: CellId; output: CellOutput }[] = [];
let frame: number | null = null;

function queueOutput(doc: DocId, cell: CellId, output: CellOutput) {
  pending.push({ doc, cell, output });
  frame ??= requestAnimationFrame(flushOutputs);
}

function flushOutputs() {
  if (frame !== null) cancelAnimationFrame(frame);
  frame = null;
  if (!pending.length) return;
  const batch = pending;
  pending = [];
  const byDoc = new Map<DocId, Map<CellId, CellOutput[]>>();
  for (const p of batch) {
    const cells = byDoc.get(p.doc) ?? new Map<CellId, CellOutput[]>();
    byDoc.set(p.doc, cells);
    cells.set(p.cell, [...(cells.get(p.cell) ?? []), p.output]);
  }
  for (const [doc, cells] of byDoc)
    patchDoc(doc, (d) => {
      const next = { ...d.cells };
      for (const [cell, outs] of cells) {
        const c = next[cell] ?? { status: "running" as ExecStatus, outputs: [] };
        next[cell] = { ...c, outputs: [...c.outputs, ...outs] };
      }
      return { cells: next };
    });
}

export function handleEvent(m: EngineMsg) {
  agentHook?.(m);
  switch (m.type) {
    case "doc.opened":
      ingestDoc(m.doc, m.text, m.diagnostics);
      break;
    case "doc.changed":
      patchDoc(m.doc, (d) => ({ doc: { ...d.doc, hash: m.hash }, text: m.edits ? applyEdits(d.text, m.edits) : d.text }));
      for (const l of textListeners) l(m.doc, m.hash, m.edits);
      // The block index (cells, views) changes with the text: re-read it, debounced.
      scheduleRefresh(m.doc, m.edits ? 400 : 0);
      break;
    case "diagnostics":
      patchDoc(m.doc, () => ({ diagnostics: m.diagnostics }));
      break;
    case "cell.status":
      flushOutputs();
      patchDoc(m.doc, (d) => ({
        cells: {
          ...d.cells,
          [m.cell]: { ...(d.cells[m.cell] ?? { outputs: [] }), status: m.status, ...(m.status === "running" ? { outputs: [], started: Date.now() } : {}) },
        },
      }));
      break;
    case "cell.output":
      queueOutput(m.doc, m.cell, m.output);
      break;
    case "cell.done":
      flushOutputs();
      patchDoc(m.doc, (d) => ({
        cells: { ...d.cells, [m.execution.cell]: { status: m.execution.status, outputs: m.execution.outputs, execution: m.execution } },
      }));
      break;
    case "object.upsert": {
      const doc = m.object.provenance.doc;
      patchDoc(doc, (d) => ({ objects: { ...d.objects, [m.object.id]: m.object } }));
      maybeAutoOpen(doc, m.object);
      break;
    }
    case "object.remove": {
      const doc = docOfObject(m.oid);
      if (doc)
        patchDoc(doc, (d) => {
          const objects = { ...d.objects };
          delete objects[m.oid];
          return { objects };
        });
      break;
    }
    case "objects.snapshot":
      patchDoc(m.doc, () => ({
        objects: Object.fromEntries(m.objects.map((o) => [o.id, o])),
        params: Object.fromEntries(m.params.map((p) => [p.id, p])),
        checks: Object.fromEntries((m.checks ?? []).map((c) => [c.id, c])),
      }));
      break;
    case "param.upsert":
      patchDoc(m.param.owner.doc, (d) => ({ params: { ...d.params, [m.param.id]: m.param } }));
      break;
    case "check.update":
      patchDoc(m.check.doc, (d) => {
        const failedAt = { ...d.failedAt };
        if (m.check.status === "fail" || m.check.status === "error") {
          failedAt[m.check.id] ??= Object.values(d.params)
            .map((p) => `${p.name} = ${fmtParam(p.value)}`)
            .join(", ");
        }
        return { checks: { ...d.checks, [m.check.id]: m.check }, failedAt };
      });
      break;
    case "run.started":
      patchDoc(m.run.doc, (d) => ({ runs: [m.run, ...d.runs.filter((r) => r.id !== m.run.id)] }));
      break;
    case "run.ended":
      patchDoc(m.run.doc, (d) => ({ runs: [m.run, ...d.runs.filter((r) => r.id !== m.run.id)] }));
      break;
    case "run.update":
      // A label or star changed: in place, the list keeps its order.
      patchDoc(m.run.doc, (d) => ({ runs: d.runs.map((r) => (r.id === m.run.id ? m.run : r)) }));
      if (get().viewingRun?.run.id === m.run.id) set({ viewingRun: { ...get().viewingRun!, run: m.run } });
      break;
    case "host.state":
      if (m.host.doc) patchDoc(m.host.doc, () => ({ host: m.host }));
      break;
    case "proposal.new":
    case "proposal.update":
      set({ proposals: [m.proposal, ...get().proposals.filter((p) => p.id !== m.proposal.id)] });
      break;
  }
}

export function fmtParam(v: ParamValue): string {
  if (typeof v === "number") return Number.isInteger(v) ? String(v) : v.toPrecision(4).replace(/\.?0+$/, "");
  return JSON.stringify(v);
}

function ingestDoc(doc: Document, text: string, diagnostics: Diagnostic[]) {
  const prev = get().open[doc.id];
  const st: DocState = prev
    ? { ...prev, doc, text, diagnostics }
    : { doc, text, diagnostics, cells: {}, objects: {}, params: {}, checks: {}, failedAt: {}, runs: [], host: null };
  set({ open: { ...get().open, [doc.id]: st } });
}

/** Auto-open: the first object of a scratchpad opens its default view (product design §6.4). */
function maybeAutoOpen(doc: DocId, o: ObjectRecord) {
  const s = get();
  if (s.autoOpened[doc] || !o.views.length) return;
  if (s.views.some((v) => v.doc === doc)) return;
  set({ autoOpened: { ...s.autoOpened, [doc]: true } });
  openView(doc, o.names[0], o.views[0]);
}

// ── actions ─────────────────────────────────────────────────────────────────

export async function loadWorkspace() {
  const e = engine();
  const w = await e.ask({ type: "hello", protocol: 1, client: "theorize-app", token: null }, "welcome").catch(() => null);
  const list = await e.ask({ type: "doc.list" }, "doc.list");
  set({ connected: true, workspace: { name: w?.name ?? "workspace" }, docs: list.docs });
}

export async function refreshDocList() {
  const list = await engine().ask({ type: "doc.list" }, "doc.list");
  set({ docs: list.docs });
}

/** Open a document in the editor (by path or id) and load its state. */
export async function openDoc(ref: { path: string } | string): Promise<DocId> {
  const e = engine();
  const r = await e.ask({ type: "doc.open", doc: ref as never }, "doc.opened");
  ingestDoc(r.doc, r.text, r.diagnostics);
  const id = r.doc.id;
  const snap = await e.ask({ type: "objects.subscribe", doc: id }, "objects.snapshot");
  handleEvent(snap);
  const runs = await e.ask({ type: "runs.list", doc: id, limit: 200 }, "runs.list");
  patchDoc(id, () => ({ runs: runs.runs }));
  const host = await e.ask({ type: "host.info", doc: id }, "host.info");
  patchDoc(id, () => ({ host: host.host }));
  // Last recorded outputs, so a scratchpad shows them before anything runs.
  if (runs.runs[0]) await loadRunOutputs(id, runs.runs.map((r) => r.id));
  const tabs = get().tabs.includes(id) ? get().tabs : [...get().tabs, id];
  set({ tabs, active: id });
  return id;
}

/** Fill cell outputs from recorded runs (newest execution per cell). */
async function loadRunOutputs(doc: DocId, runs: string[]) {
  const seen = new Set<string>();
  const cells: Record<CellId, CellState> = {};
  for (const run of runs.slice(0, 10)) {
    const d = await engine().ask({ type: "run.get", run: run as never }, "run.detail");
    for (const x of d.executions) {
      if (seen.has(x.cell)) continue;
      seen.add(x.cell);
      cells[x.cell] = { status: x.status, outputs: x.outputs, execution: x };
    }
  }
  patchDoc(doc, (d) => ({ cells: { ...cells, ...d.cells } }));
}

const refreshTimers = new Map<DocId, ReturnType<typeof setTimeout>>();
function scheduleRefresh(doc: DocId, ms: number) {
  clearTimeout(refreshTimers.get(doc));
  refreshTimers.set(doc, setTimeout(() => void refreshDoc(doc), ms));
}

async function refreshDoc(doc: DocId) {
  const r = await engine().ask({ type: "doc.open", doc: doc as never }, "doc.opened");
  ingestDoc(r.doc, r.text, r.diagnostics);
}

export function closeDoc(doc: DocId) {
  void flush(doc).finally(() => dropper?.(doc));
  const tabs = get().tabs.filter((t) => t !== doc);
  set({ tabs, active: get().active === doc ? (tabs[tabs.length - 1] ?? null) : get().active });
}

export async function createDoc(path: string, text?: string): Promise<DocId> {
  const r = await engine().ask({ type: "doc.create", path, text: text ?? null }, "doc.opened");
  await refreshDocList();
  return openDoc(r.doc.id);
}

/**
 * Send the editor's edits (against `baseHash`). Native cells re-run at once; Python
 * cells wait for an explicit run. Resolves with the new hash.
 */
export async function editDoc(doc: DocId, edits: TextEdit[], baseHash: string): Promise<void> {
  await engine().request({ type: "doc.edit", doc: doc as never, edits, baseHash, autorun: "native" });
}

export async function saveDoc(doc: DocId) {
  await flush(doc);
  await engine().request({ type: "doc.save", doc: doc as never });
}

export async function runDoc(doc: DocId) {
  try {
    await flush(doc);
    await engine().request({ type: "doc.run", doc: doc as never });
    clearFailedAt(doc);
  } catch (e) {
    toast(String((e as Error).message), "error");
  }
}

export async function runCell(doc: DocId, cell: CellId) {
  try {
    await flush(doc);
    await engine().request({ type: "cell.run", doc: doc as never, cell: cell as never });
  } catch (e) {
    toast(String((e as Error).message), "error");
  }
}

export function interrupt(doc: DocId) {
  return engine().interrupt(doc);
}

export async function restartHost(doc: DocId) {
  await engine().request({ type: "host.restart", doc: doc as never });
}

function clearFailedAt(doc: DocId) {
  patchDoc(doc, () => ({ failedAt: {} }));
}

// Param moves are coalesced: at most one in flight, the latest value wins.
const paramQueue = new Map<string, { value: ParamValue; busy: boolean; next?: ParamValue }>();

export function setParam(pid: string, value: ParamValue) {
  // Optimistic: sliders move at once.
  for (const [doc, d] of Object.entries(get().open))
    if (d.params[pid]) patchDoc(doc, (x) => ({ params: { ...x.params, [pid]: { ...x.params[pid], value } } }));
  const q = paramQueue.get(pid);
  if (q?.busy) {
    q.next = value;
    return;
  }
  const entry = { value, busy: true } as { value: ParamValue; busy: boolean; next?: ParamValue };
  paramQueue.set(pid, entry);
  const send = async (v: ParamValue) => {
    try {
      await engine().request({ type: "param.set", pid: pid as never, value: v });
    } catch (e) {
      toast(String((e as Error).message), "error");
    }
    if (entry.next !== undefined) {
      const n = entry.next;
      entry.next = undefined;
      await send(n);
    } else entry.busy = false;
  };
  void send(value);
}

// ── views and selection ─────────────────────────────────────────────────────

let viewSeq = 0;
export function openView(doc: DocId, name: string, kind: string, state: Record<string, unknown> = {}) {
  const existing = get().views.find((v) => v.doc === doc && v.name === name && v.kind === kind);
  if (existing) {
    set({ activeView: existing.id });
    return existing.id;
  }
  const id = `v${++viewSeq}`;
  set({ views: [...get().views, { id, doc, name, kind, state }], activeView: id });
  return id;
}

export function closeView(id: string) {
  const views = get().views.filter((v) => v.id !== id);
  set({ views, activeView: get().activeView === id ? (views[views.length - 1]?.id ?? null) : get().activeView });
}

/** Show a view as another kind ("Show as…"); its state starts fresh. */
export function setViewKind(id: string, kind: string) {
  set({ views: get().views.map((v) => (v.id === id ? { ...v, kind, state: {} } : v)) });
}

export function setViewState(id: string, patch: Record<string, unknown>) {
  const me = get().views.find((v) => v.id === id);
  // A selection is shared by every view of the same object (§8.1 linking).
  const shared = "selection" in patch ? { selection: patch.selection } : null;
  set({
    views: get().views.map((v) =>
      v.id === id ? { ...v, state: { ...v.state, ...patch } } : shared && me && v.doc === me.doc && v.name === me.name ? { ...v, state: { ...v.state, ...shared } } : v,
    ),
  });
}

export function select(sel: Selection | null) {
  set({ selection: sel });
}

/** The object called `name` in `doc`, if defined. */
export function objectByName(d: DocState | undefined, name: string): ObjectRecord | undefined {
  if (!d) return undefined;
  return Object.values(d.objects).find((o) => o.names.includes(name));
}

export async function loadRuns(doc: DocId) {
  const runs = await engine().ask({ type: "runs.list", doc: doc as never, limit: 200 }, "runs.list");
  patchDoc(doc, () => ({ runs: runs.runs }));
}
