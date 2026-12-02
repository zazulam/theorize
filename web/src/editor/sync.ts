// Keeping the editor and the engine's copy of a scratchpad in step.
//
// The engine owns the text: an edit is a list of byte-range patches against a hash, and it
// is rejected unless that hash is current. After applying an edit the engine may add IDs
// to new cells (`{#c_…}`); it then sends two `doc.changed` events, first our edits, then
// the ID insertions. Other actors (agents, the CLI, a file change) send edits too.
//
// The editor keeps
//   confirmed  the engine's text at `hash`;
//   sent       the batch in flight (against `confirmed`), until the engine echoes it;
//   pending    local changes made since (against confirmed + sent).
// So the editor's text is always pending(sent(confirmed)). A foreign change F (against
// `confirmed`) is rebased the usual way: the editor applies F mapped over our unconfirmed
// changes, and our unconfirmed changes are mapped over F. Batches go out ~250 ms after
// typing stops, one at a time; the engine's text is saved ~1.5 s after the last edit.

import { Annotation, ChangeSet, EditorSelection, Text, Transaction, type EditorState, type TransactionSpec } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { engine, EngineError } from "../engine/client";
import { editDoc, onTextChange, saveDoc, toast, useApp, type DocId } from "../engine/store";
import type { TextEdit } from "../schema/generated/ts/TextEdit";
import { fromBytes, sha256Hex, toBytes } from "./utf8";

/** Marks transactions that come from the engine (not to be sent back, not undoable). */
export const remote = Annotation.define<boolean>();

const SEND_DELAY = 250;
const SAVE_DELAY = 1500;

export class DocSync {
  confirmed: Text;
  hash: string;
  private sent: { changes: ChangeSet; edits: TextEdit[] } | null = null;
  private awaitingReply = false;
  private pending: ChangeSet;
  private sendTimer: ReturnType<typeof setTimeout> | null = null;
  private saveTimer: ReturnType<typeof setTimeout> | null = null;
  private dirty = false;
  private waiters: (() => void)[] = [];
  private retries = 0;
  private resyncing = false;
  private disposed = false;
  /** The editor showing this document, or null (then `state` is kept up to date). */
  view: EditorView | null = null;
  state: EditorState | null = null;
  /** Called after a foreign change was applied (for the status UI). */
  onForeign?: () => void;

  constructor(
    readonly doc: DocId,
    text: string,
    hash: string,
  ) {
    this.confirmed = Text.of(text.split("\n"));
    this.hash = hash;
    this.pending = ChangeSet.empty(this.confirmed.length);
    void this.verify();
  }

  /** The editor's text (confirmed + unconfirmed local changes). */
  get text(): Text {
    return this.view?.state.doc ?? this.state?.doc ?? this.local().apply(this.confirmed);
  }

  /** All unconfirmed local changes, against `confirmed`. */
  private local(): ChangeSet {
    return this.sent ? this.sent.changes.compose(this.pending) : this.pending;
  }

  get idle(): boolean {
    return !this.sent && !this.awaitingReply && this.pending.empty && !this.resyncing;
  }

  // ── local side ──────────────────────────────────────────────────────────

  /** The user changed the text (called for every non-remote transaction). */
  local_(changes: ChangeSet) {
    this.pending = this.pending.compose(changes);
    this.dirty = true;
    this.schedule();
    if (this.saveTimer) clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => void this.save(), SAVE_DELAY);
  }

  private schedule() {
    if (this.sendTimer) clearTimeout(this.sendTimer);
    this.sendTimer = setTimeout(() => {
      this.sendTimer = null;
      this.pump();
    }, SEND_DELAY);
  }

  /** Send now and resolve when the engine has everything (and its ID insertions are in). */
  flush(): Promise<void> {
    if (this.sendTimer) {
      clearTimeout(this.sendTimer);
      this.sendTimer = null;
    }
    const p = new Promise<void>((resolve) => this.waiters.push(resolve));
    this.pump();
    return p;
  }

  /** Flush, then save the file. */
  async save() {
    if (this.saveTimer) {
      clearTimeout(this.saveTimer);
      this.saveTimer = null;
    }
    await this.flush();
    if (!this.dirty || this.disposed) return;
    this.dirty = false;
    try {
      await saveDoc(this.doc);
    } catch (e) {
      this.dirty = true;
      toast(`Couldn’t save: ${(e as Error).message}`, "error");
    }
  }

  private pump() {
    if (this.disposed) return;
    if (this.sent || this.awaitingReply || this.resyncing) return;
    if (this.pending.empty) {
      const w = this.waiters;
      this.waiters = [];
      for (const r of w) r();
      return;
    }
    if (this.sendTimer) return; // still typing; flush() clears the timer
    const changes = this.pending;
    const base = this.confirmed.toString();
    const pos: number[] = [];
    changes.iterChanges((fromA, toA) => pos.push(fromA, toA));
    const bytes = toBytes(base, pos);
    const edits: TextEdit[] = [];
    let k = 0;
    changes.iterChanges((_fa, _ta, _fb, _tb, inserted) => {
      edits.push({ range: { start: bytes[k], end: bytes[k + 1] }, text: inserted.toString() });
      k += 2;
    });
    this.sent = { changes, edits };
    this.pending = ChangeSet.empty(changes.newLength);
    this.awaitingReply = true;
    const baseHash = this.hash;
    editDoc(this.doc, edits, baseHash).then(
      () => {
        this.awaitingReply = false;
        this.retries = 0;
        this.pump();
      },
      (e: unknown) => {
        this.awaitingReply = false;
        const code = e instanceof EngineError ? e.code : "";
        // Rejected: fold the batch back into pending (unless a foreign change already did).
        if (this.sent && this.sent.edits === edits) {
          this.pending = this.sent.changes.compose(this.pending);
          this.sent = null;
        }
        if (code === "stale-edit" && this.retries < 3) {
          // A foreign change is on its way (or arrived); try again shortly.
          this.retries++;
          setTimeout(() => this.pump(), 60 * this.retries);
        } else {
          if (code !== "stale-edit") console.warn("[editor] edit rejected:", e);
          this.retries = 0;
          void this.resync();
        }
      },
    );
  }

  /** Byte offsets in the engine's text → positions in the editor (through unconfirmed local changes). */
  toEditor(bytes: number[]): number[] {
    const pos = fromBytes(this.confirmed.toString(), bytes);
    const local = this.local();
    return pos.map((p, i) => local.mapPos(Math.min(p, this.confirmed.length), i % 2 ? -1 : 1));
  }

  // ── engine side ─────────────────────────────────────────────────────────

  /** A `doc.changed` event. */
  engineChanged(hash: string, edits: TextEdit[] | null) {
    if (this.disposed) return;
    if (edits === null) {
      // Reloaded from disk (or similar): fetch the text and diff.
      void this.resync();
      return;
    }
    if (this.sent && sameEdits(edits, this.sent.edits)) {
      // The echo of our batch.
      this.confirmed = this.sent.changes.apply(this.confirmed);
      this.hash = hash;
      this.sent = null;
      void this.verify();
      this.pump();
      return;
    }
    let f: ChangeSet;
    try {
      f = changesFromEdits(this.confirmed, edits);
    } catch (e) {
      console.warn("[editor] can’t apply engine edits; resyncing", e);
      void this.resync();
      return;
    }
    this.applyForeign(f, hash);
  }

  private applyForeign(f: ChangeSet, hash: string) {
    let local = this.local();
    // If a batch was in flight, the engine will reject it (its base hash is gone): treat it as pending.
    const fInEditor = f.map(local, true);
    local = local.map(f);
    this.sent = null;
    this.pending = local;
    this.confirmed = f.apply(this.confirmed);
    this.hash = hash;
    this.dispatch((st) => ({
      changes: fInEditor,
      selection: st.selection.map(fInEditor, 1),
      annotations: [remote.of(true), Transaction.addToHistory.of(false)],
    }));
    this.onForeign?.();
    void this.verify();
    if (!this.pending.empty) this.schedule();
    else this.pump();
  }

  private dispatch(spec: (st: EditorState) => TransactionSpec) {
    if (this.view) {
      this.view.dispatch(spec(this.view.state));
    } else if (this.state) {
      this.state = this.state.update(spec(this.state)).state;
    }
  }

  /** Re-read the engine's text and fold the difference in as a foreign change. */
  async resync() {
    if (this.resyncing || this.disposed) return;
    this.resyncing = true;
    try {
      const r = await engine().ask({ type: "doc.open", doc: this.doc as never }, "doc.opened");
      const now = r.text;
      // Our in-flight batch (if any) is either in `now` or was rejected; fold it into pending
      // only when the engine doesn't have it.
      const f = diff(this.confirmed, now);
      if (this.sent) {
        const withSent = this.sent.changes.apply(this.confirmed).toString();
        if (withSent === now) {
          this.confirmed = this.sent.changes.apply(this.confirmed);
          this.sent = null;
          this.hash = r.doc.hash;
          this.resyncing = false;
          this.pump();
          return;
        }
      }
      this.resyncing = false;
      this.applyForeign(f, r.doc.hash);
    } catch (e) {
      this.resyncing = false;
      console.warn("[editor] resync failed", e);
    }
  }

  /** Check that our mirror hashes to the engine's hash; resync if not. */
  private async verify() {
    const text = this.confirmed;
    const hash = this.hash;
    const h = await sha256Hex(text.toString());
    if (this.disposed || this.hash !== hash || this.confirmed !== text) return;
    if (h !== hash) {
      console.warn("[editor] text drifted from the engine; resyncing");
      void this.resync();
    }
  }

  dispose() {
    this.disposed = true;
    if (this.sendTimer) clearTimeout(this.sendTimer);
    if (this.saveTimer) clearTimeout(this.saveTimer);
  }
}

function sameEdits(a: TextEdit[], b: TextEdit[]): boolean {
  if (a.length !== b.length) return false;
  const key = (e: TextEdit) => `${e.range.start}:${e.range.end}:${e.text}`;
  const sa = a.map(key).sort();
  const sb = b.map(key).sort();
  return sa.every((k, i) => k === sb[i]);
}

/** Engine edits (byte ranges against `base`) as a ChangeSet. */
export function changesFromEdits(base: Text, edits: TextEdit[]): ChangeSet {
  const s = base.toString();
  const pos = fromBytes(
    s,
    edits.flatMap((e) => [e.range.start, e.range.end]),
  );
  const specs = edits.map((e, i) => ({ from: pos[2 * i], to: pos[2 * i + 1], insert: e.text }));
  for (const c of specs) if (c.from > c.to || c.to > s.length) throw new Error(`edit ${c.from}..${c.to} out of range`);
  return ChangeSet.of(specs, base.length);
}

/** One replacement turning `a` into `b` (common prefix and suffix kept). */
export function diff(a: Text, b: string): ChangeSet {
  const s = a.toString();
  let p = 0;
  const max = Math.min(s.length, b.length);
  while (p < max && s.charCodeAt(p) === b.charCodeAt(p)) p++;
  let q = 0;
  while (q < max - p && s.charCodeAt(s.length - 1 - q) === b.charCodeAt(b.length - 1 - q)) q++;
  return ChangeSet.of(p === s.length && p === b.length ? [] : [{ from: p, to: s.length - q, insert: b.slice(p, b.length - q) }], s.length);
}

// ── registry ──────────────────────────────────────────────────────────────

const syncs = new Map<DocId, DocSync>();
if (import.meta.env.DEV) (window as unknown as { __syncs?: unknown }).__syncs = syncs;
let listening = false;

/** The sync for an open document (created from the store's text on first use). */
export function syncFor(doc: DocId): DocSync | null {
  let s = syncs.get(doc);
  if (s) return s;
  const d = useApp.getState().open[doc];
  if (!d) return null;
  if (!listening) {
    listening = true;
    onTextChange((id, hash, edits) => syncs.get(id)?.engineChanged(hash, edits));
  }
  s = new DocSync(doc, d.text, d.doc.hash);
  syncs.set(doc, s);
  return s;
}

/** Send any unsent edits for `doc` and wait until the engine has them (for Run, Save…). */
export function flushEditor(doc: DocId): Promise<void> {
  return syncs.get(doc)?.flush() ?? Promise.resolve();
}

export function dropSync(doc: DocId) {
  syncs.get(doc)?.dispose();
  syncs.delete(doc);
}

// Selection helper for consumers that rebuild state.
export function clampSelection(sel: EditorSelection, len: number): EditorSelection {
  return EditorSelection.create(sel.ranges.map((r) => EditorSelection.range(Math.min(r.anchor, len), Math.min(r.head, len))), sel.mainIndex);
}
