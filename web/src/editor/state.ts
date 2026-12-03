// Editor state that comes from outside the text: the engine's view of the scratchpad
// (cell states, claims, embedded-view state, diagnostics) and the editor's own modes.

import { StateEffect, StateField } from "@codemirror/state";
import type { CellState, DocId } from "../engine/store";
import type { Check } from "../schema/generated/ts/Check";
import type { ExerciseStatus } from "../schema/generated/ts/ExerciseStatus";
import type { QuizPhase } from "../engine/lessons";
import type { Proposal } from "../schema/generated/ts/Proposal";
import { scanBlocks, type Blocks } from "./blocks";

export interface Diag {
  from: number;
  to: number;
  severity: string;
  message: string;
}

export interface Live {
  doc: DocId;
  cells: Record<string, CellState>;
  checks: Record<string, Check>;
  /** Embedded views' state from the engine's last index, by view ID. */
  viewStates: Record<string, Record<string, unknown>>;
  /** Cells whose source changed since they last ran. */
  stale: ReadonlySet<string>;
  diagnostics: Diag[];
  /** Open (and stale) agent proposals for this document, oldest first. */
  proposals: Proposal[];
  /** Source view (⌘/): every character shown, nothing rendered in place. */
  source: boolean;
  /** Whether the editor has focus (syntax is revealed only around a focused cursor). */
  focused: boolean;
  /** Bumped when the shorthand compiler loads, so maths re-renders. */
  mathEpoch: number;
  header: DocHeader | null;
  quiz: QuizLive | null;
}

/** A card at the top of the document: a quiz's header, or a lesson's Quiz me strip. */
export type DocHeader = { kind: "quiz" } | { kind: "lesson"; path: string; title: string };

/** Quiz mode: what the exercises may show. */
export interface QuizLive {
  phase: QuizPhase;
  /** Submitted at least once (solutions unlock). */
  submitted: boolean;
  /** Each question's mark in the last submission (when `phase` is `marked`). */
  marks: Record<string, ExerciseStatus> | null;
}

export const setLive = StateEffect.define<Partial<Live>>();

export function liveFor(doc: DocId) {
  return liveField.init(() => ({ doc, cells: {}, checks: {}, viewStates: {}, stale: new Set(), diagnostics: [], proposals: [], source: false, focused: false, mathEpoch: 0, header: null, quiz: null }));
}

export const liveField = StateField.define<Live>({
  create: () => ({ doc: "", cells: {}, checks: {}, viewStates: {}, stale: new Set(), diagnostics: [], proposals: [], source: false, focused: false, mathEpoch: 0, header: null, quiz: null }),
  update(v, tr) {
    for (const e of tr.effects) if (e.is(setLive)) v = { ...v, ...e.value };
    if (tr.docChanged && v.diagnostics.length) {
      v = {
        ...v,
        diagnostics: v.diagnostics.map((d) => ({ ...d, from: tr.changes.mapPos(d.from, 1), to: tr.changes.mapPos(d.to, -1) })).filter((d) => d.to >= d.from),
      };
    }
    return v;
  },
});

export const blocksField = StateField.define<Blocks>({
  create: (s) => scanBlocks(s.doc),
  update: (b, tr) => (tr.docChanged ? scanBlocks(tr.state.doc) : b),
});
