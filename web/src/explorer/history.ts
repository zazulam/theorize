// Run history (product design §6.8): the shapes of run manifests and comparisons, and the
// actions on runs (open one read-only, restore its code, label and star it).

import type { Check } from "../schema/generated/ts/Check";
import type { ParamValue } from "../schema/generated/ts/ParamValue";
import type { Run } from "../schema/generated/ts/Run";
import { engine } from "../engine/client";
import { toast, useApp, type CellState, type DocId, type SnapshotRecord } from "../engine/store";

export interface ManifestCheck {
  id: string;
  label: string;
  expr: string;
  status: Check["status"];
  lhs: string | null;
  rhs: string | null;
  err: number | null;
  tol: number | null;
  message: string | null;
}

export interface ManifestFact {
  key: string;
  label: string;
  value: string;
}

export interface ManifestObject {
  name: string;
  type: unknown;
  summary: string;
  status: string;
  facts: ManifestFact[];
}

/** What a run left behind (null for runs recorded before manifests). */
export interface Manifest {
  text: string;
  params: { name: string; value: ParamValue }[];
  objects: ManifestObject[];
  checks: ManifestCheck[];
}

export type DiffLine = { op: " " | "+" | "-"; text: string } | { op: "…" };

export interface RunDiff {
  a: Run;
  b: Run;
  code: { cell: string; lang: string; change: "added" | "removed" | "changed"; diff: DiffLine[] }[];
  prose_changed: boolean;
  text: DiffLine[];
  params: { name: string; a: ParamValue | null; b: ParamValue | null; changed: boolean }[];
  claims: { label: string; a: ManifestCheck | null; b: ManifestCheck | null; changed: boolean }[];
  objects: {
    name: string;
    type: unknown;
    change: "added" | "removed" | "changed" | "same";
    a: string | null;
    b: string | null;
    facts: { key: string; label: string; a: string | null; b: string | null }[];
  }[];
  snapshots: { a: SnapshotRecord[]; b: SnapshotRecord[] };
}

/** The run's position in the document's history, 1 = first (the list is newest first). */
export function runNumber(runs: Run[], id: string): number {
  const i = runs.findIndex((r) => r.id === id);
  return i < 0 ? 0 : runs.length - i;
}

/** "2✓ 1✗", from the run's claim tallies (empty when it recorded none). */
export function tally(r: Run): { passed: number; failed: number } | null {
  if (r.passed == null && r.failed == null) return null;
  const passed = r.passed ?? 0;
  const failed = r.failed ?? 0;
  return passed + failed > 0 ? { passed, failed } : null;
}

export function typeName(t: unknown): string {
  if (typeof t === "string") return t;
  if (t && typeof t === "object" && "name" in t) {
    const o = t as { name: string; params?: Record<string, unknown> };
    if (o.name === "PythonObject" && typeof o.params?.class === "string") return o.params.class;
    return o.name;
  }
  return "";
}

/** Open a run read-only in place of its scratchpad. */
export async function openRun(doc: DocId, run: Run) {
  try {
    const m = await engine().ask({ type: "run.manifest", run: run.id }, "run.manifest");
    const manifest = m.manifest as Manifest | null;
    const cells: Record<string, CellState> = {};
    for (const x of m.executions) cells[x.cell] = { status: x.status, outputs: x.outputs, execution: x };
    // A run records the cells it executed (a param move re-runs only some); the others
    // showed what they last printed before it, so take those from the runs before.
    const runs = useApp.getState().open[doc]?.runs ?? [];
    const want = new Set([...(manifest?.text.matchAll(/\{#(c_[A-Za-z0-9]+)/g) ?? [])].map((x) => x[1]));
    const older = runs.slice(runs.findIndex((r) => r.id === run.id) + 1);
    for (const r of older.slice(0, 10)) {
      if ([...want].every((c) => cells[c])) break;
      const d = await engine().ask({ type: "run.get", run: r.id }, "run.detail");
      for (const x of d.executions) if (want.has(x.cell) && !cells[x.cell]) cells[x.cell] = { status: x.status, outputs: x.outputs, execution: x };
    }
    const checks: Record<string, Check> = {};
    for (const c of manifest?.checks ?? []) checks[c.id] = { ...(c as unknown as Check), doc };
    useApp.setState({
      viewingRun: {
        doc,
        run: m.run,
        number: runNumber(runs, run.id),
        key: `run:${run.id}`,
        text: manifest?.text ?? null,
        params: manifest?.params ?? [],
        cells,
        checks,
        snapshots: m.snapshots as unknown as SnapshotRecord[],
      },
      active: doc,
    });
  } catch (e) {
    toast(`Can't open the run: ${(e as Error).message}`, "error");
  }
}

export function closeRunView() {
  useApp.setState({ viewingRun: null });
}

/** Put the run's code back into the scratchpad (one edit; undo restores the current text). */
export async function restoreRun(doc: DocId, run: Run, number: number) {
  try {
    const { flushEditor } = await import("../editor/sync");
    await flushEditor(doc);
    await engine().request({ type: "run.restore", doc, run: run.id });
    closeRunView();
    toast(`Restored the code of run ${number}. Run the scratchpad to see its results.`);
  } catch (e) {
    toast(`Can't restore: ${(e as Error).message}`, "error");
  }
}

export async function labelRun(run: Run, patch: { label?: string | null; pinned?: boolean }) {
  try {
    const label = patch.label !== undefined ? patch.label?.trim() || null : run.label;
    await engine().ask({ type: "run.label", run: run.id, label, pinned: patch.pinned ?? run.pinned }, "run.update");
  } catch (e) {
    toast(`Can't update the run: ${(e as Error).message}`, "error");
  }
}

export async function compareRuns(a: Run, b: Run): Promise<RunDiff> {
  const r = await engine().ask({ type: "runs.compare", a: a.id, b: b.id }, "runs.compare");
  return r.diff as unknown as RunDiff;
}
