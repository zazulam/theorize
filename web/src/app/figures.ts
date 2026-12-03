// Figures (frozen views with a caption), snapshots' pictures, and HTML export (P7).

import { engine } from "../engine/client";
import { objectByName, toast, useApp, type DocId, type SnapshotRecord } from "../engine/store";
import type { ObjectRecord } from "../schema/generated/ts/ObjectRecord";
import type { Param } from "../schema/generated/ts/Param";
import { inTauri } from "../engine/transport";
import { viewKind } from "../views/registry";
import { capturePng } from "./capture";

// ── pictures ────────────────────────────────────────────────────────────────

const snapshots = new Map<string, Promise<SnapshotRecord | null>>();

/** A request that gives up after a while (a picture that doesn't come shows a note). */
function within<T>(p: Promise<T>, ms = 15000): Promise<T> {
  return Promise.race([p, new Promise<T>((_, reject) => setTimeout(() => reject(new Error("timed out")), ms))]);
}
const images = new Map<string, Promise<string | null>>();

export function getSnapshot(id: string): Promise<SnapshotRecord | null> {
  let p = snapshots.get(id);
  if (!p) {
    p = within(engine().ask({ type: "snapshot.get", snapshot: id as never }, "snapshot"))
      .then((m) => m.snapshot as unknown as SnapshotRecord)
      .catch(() => null);
    snapshots.set(id, p);
    // A failure isn't remembered: the snapshot may arrive with the next sync.
    void p.then((x) => x ?? snapshots.delete(id));
  }
  return p;
}

/** A blob (`blob:sha256:…`) as a data URL. Blobs are immutable, so they're kept. */
export function blobUrl(blob: string): Promise<string | null> {
  let p = images.get(blob);
  if (!p) {
    p = within(engine().ask({ type: "blob.get", blob }, "blob"))
      .then((m) => `data:${m.mime};base64,${m.data}`)
      .catch(() => null);
    images.set(blob, p);
    void p.then((x) => x ?? images.delete(blob));
  }
  return p;
}

const snapImages = new Map<string, string>();

/** A snapshot's picture as a data URL (from this session's cache, or the engine). */
export async function snapshotImage(id: string): Promise<string | null> {
  const local = snapImages.get(id);
  if (local) return local;
  const s = await getSnapshot(id);
  return s ? blobUrl(s.image) : null;
}

// ── freeze, copy ────────────────────────────────────────────────────────────

/** Where a view lives in the page: an embedded view block, or a tab in the view area. */
export interface ViewRef {
  doc: DocId;
  /** The view block's ID (`v_…`), when it's embedded in the scratchpad. */
  view: string | null;
  object: string;
  kind: string;
  state: Record<string, unknown>;
  /** The view's frame (`.view`). */
  el: HTMLElement | null;
  /** Where to insert the figure when the view isn't in the text (UTF-8 byte offset). */
  at?: number | null;
}

/** The editor's cursor in `doc` as a UTF-8 byte offset (after sending unsent edits). */
export async function cursorByte(doc: DocId): Promise<number | null> {
  const { flushEditor, syncFor } = await import("../editor/sync");
  const { toBytes } = await import("../editor/utf8");
  await flushEditor(doc);
  const s = syncFor(doc);
  const st = s?.view?.state ?? s?.state;
  if (!st) return null;
  return toBytes(st.doc.toString(), [st.selection.main.head])[0];
}

export function defaultCaption(kind: string, object: string): string {
  const title = viewKind(kind)?.title ?? kind;
  return `${title} of $${object}$`;
}

/**
 * The parameters an object depends on (through the objects it's made from). Native
 * objects know their dependencies; for others (Python) every parameter may matter.
 */
function paramsOf(doc: DocId, name: string): Param[] {
  const d = useApp.getState().open[doc];
  const o = objectByName(d, name);
  if (!d || !o) return [];
  const all = Object.values(d.params);
  if (o.backend !== "native" && !o.deps.length) return all;
  const ids = new Set<string>();
  const seen = new Set<string>();
  const walk = (x: ObjectRecord) => {
    if (seen.has(x.id)) return;
    seen.add(x.id);
    for (const dep of x.deps) {
      if (dep.kind === "param") ids.add(dep.id);
      else if (d.objects[dep.id]) walk(d.objects[dep.id]);
    }
  };
  walk(o);
  return all.filter((p) => ids.has(p.id));
}

/** Freeze a view as a figure: its picture now, a caption, inserted below it. */
export async function freezeView(v: ViewRef) {
  const png = v.el ? await capturePng(v.el) : null;
  // The parameters it was drawn at, in maths: "Phase plane of $F$ at $mu = 0.4$".
  const params = paramsOf(v.doc, v.object);
  const vals = params.map((p) => `${p.name} = ${typeof p.value === "number" ? Number(p.value.toPrecision(3)) : JSON.stringify(p.value)}`);
  const at = vals.length ? ` at $${vals.join(", ")}$` : "";
  try {
    const r = await engine().ask(
      {
        type: "figure.freeze",
        doc: v.doc,
        view: v.view,
        object: v.object,
        kind: v.kind,
        state: v.state as never,
        png,
        caption: defaultCaption(v.kind, v.object) + at,
        at: v.view ? null : (v.at ?? null),
      },
      "figure.frozen",
    );
    if (png) snapImages.set(r.snapshot, `data:image/png;base64,${png}`);
    toast(
      v.view
        ? "Frozen as a figure below the view. Edit its caption in the text."
        : v.at != null
          ? "Frozen as a figure at the cursor."
          : "Frozen as a figure at the end of the scratchpad.",
    );
  } catch (e) {
    toast(`Can't freeze the view: ${(e as Error).message}`, "error");
  }
}

/** Copy a view's picture to the clipboard (or download it where that isn't allowed). */
export async function copyViewImage(el: HTMLElement | null) {
  const png = el ? await capturePng(el) : null;
  if (!png) {
    toast("This view can't be drawn as a picture here.", "error");
    return;
  }
  const blob = await (await fetch(`data:image/png;base64,${png}`)).blob();
  try {
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
    toast("Snapshot copied to the clipboard.");
  } catch {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = "snapshot.png";
    a.click();
  }
}

// ── export ──────────────────────────────────────────────────────────────────

/** The pictures of the live view blocks currently on the page, by view ID. */
export async function captureMountedViews(): Promise<Record<string, string>> {
  const out: Record<string, string> = {};
  for (const el of document.querySelectorAll<HTMLElement>(".editor-host:not(.run-viewer) [data-view-block]")) {
    const id = el.dataset.viewBlock;
    if (!id || out[id]) continue;
    const png = await capturePng(el);
    if (png) out[id] = png;
  }
  return out;
}

/** Export a scratchpad as one HTML file; a toast says where (with Reveal in the app). */
export async function exportHtml(doc: DocId, opts: { code: boolean; path: string | null }) {
  try {
    const views = useApp.getState().active === doc ? await captureMountedViews() : {};
    const r = await engine().ask({ type: "doc.export", doc, path: opts.path, code: opts.code, views }, "doc.exported");
    const kb = r.bytes < 1e6 ? `${Math.max(1, Math.round(r.bytes / 1024))} KB` : `${(r.bytes / 1e6).toFixed(1)} MB`;
    toast(`Exported ${r.path} (${kb}).`, "info", CAN_REVEAL && inTauri() ? { label: "Reveal", run: () => void reveal(r.path) } : undefined);
    return r;
  } catch (e) {
    toast(`Export failed: ${(e as Error).message}`, "error");
    return null;
  }
}

/**
 * The desktop app has no "reveal in Finder" command yet (a `reveal_path(path)` Tauri
 * command taking a workspace-relative path); until it does, the toast just names the file.
 */
const CAN_REVEAL = false;

/** Show a workspace file in Finder / Explorer (desktop app only). */
async function reveal(path: string) {
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("reveal_path", { path });
  } catch (e) {
    toast(`Can't reveal ${path}: ${String(e)}`, "error");
  }
}
