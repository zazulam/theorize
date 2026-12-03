// Lessons (help/lessons): the workspace's courses and progress, which hints and solutions
// are unfolded, and which exercises' solutions have been seen (their checks' values show
// from then on). Progress comes from the engine (`lessons.list`), refreshed after runs.

import { create } from "zustand";
import type { Course } from "../schema/generated/ts/Course";
import type { ExerciseStatus } from "../schema/generated/ts/ExerciseStatus";
import type { Check } from "../schema/generated/ts/Check";
import { engine } from "./client";
import { inTauri } from "./transport";
import { useApp, type DocId } from "./store";

const SEEN_KEY = "theorize.lessons.solutions";

interface LessonsState {
  courses: Course[];
  /** Unfolded hints and solutions, by `noteKey`. */
  open: Record<string, boolean>;
  /** Exercises whose solution has been shown (`doc:exercise`); kept across sessions. */
  seen: Record<string, boolean>;
  /** Bumped by "Open Lessons panel". */
  focus: number;
}

function loadSeen(): Record<string, boolean> {
  try {
    return JSON.parse(localStorage.getItem(SEEN_KEY) ?? "{}") as Record<string, boolean>;
  } catch {
    return {};
  }
}

export const useLessons = create<LessonsState>(() => ({ courses: [], open: {}, seen: loadSeen(), focus: 0 }));

export const exerciseKey = (doc: DocId, exercise: string) => `${doc}:${exercise}`;
export const noteKey = (doc: DocId, exercise: string, kind: "hint" | "solution", n: number) => `${doc}:${exercise}:${kind}:${n}`;

/** Fold or unfold a hint or solution. Showing a solution also shows its checks' values. */
export function setNoteOpen(key: string, open: boolean, solutionOf?: string) {
  const s = useLessons.getState();
  const patch: Partial<LessonsState> = { open: { ...s.open, [key]: open } };
  if (open && solutionOf && !s.seen[solutionOf]) {
    patch.seen = { ...s.seen, [solutionOf]: true };
    try {
      localStorage.setItem(SEEN_KEY, JSON.stringify(patch.seen));
    } catch {
      /* private mode */
    }
  }
  useLessons.setState(patch);
}

export async function loadLessons() {
  try {
    const r = await engine().ask({ type: "lessons.list" }, "lessons");
    useLessons.setState({ courses: r.courses });
  } catch {
    // An engine without lessons support, or no courses: no panel.
    useLessons.setState({ courses: [] });
  }
}

let timer: ReturnType<typeof setTimeout> | undefined;
let watching = false;
/** Load the courses, and reload them whenever a run ends. */
export function watchLessons() {
  void loadLessons();
  if (watching) return;
  watching = true;
  engine().on((m) => {
    if (m.type !== "run.ended") return;
    clearTimeout(timer);
    timer = setTimeout(() => void loadLessons(), 250);
  });
}

export function focusLessonsPanel() {
  useLessons.setState({ focus: useLessons.getState().focus + 1 });
}

/**
 * An exercise's status (the rule of the engine's `exercise_progress`): to do while an
 * answer still holds `???` or no claim has been made; done when every claim passes; to do
 * while one is stale; wrong otherwise.
 */
export function exerciseStatus(unanswered: boolean, claims: Check[]): ExerciseStatus {
  if (unanswered || claims.length === 0) return "todo";
  if (claims.every((c) => c.status === "pass")) return "done";
  if (claims.some((c) => c.status === "stale")) return "todo";
  return "wrong";
}

/** The exercise a cell checks, from the engine's index of the document (null if none). */
export function checkedExercise(doc: DocId, cell: string): string | null {
  const d = useApp.getState().open[doc];
  if (!d) return null;
  for (const b of d.doc.blocks) if (b.kind === "cell" && b.id === cell) return b.check_for;
  return null;
}

/** The original text of a bundled lesson, to reset an exercise (desktop app only). */
export async function lessonOriginal(path: string): Promise<string | null> {
  if (!inTauri()) return null;
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<string | null>("lesson_original", { path });
}

export const canReset = () => inTauri();

export const STATUS_GLYPH: Record<ExerciseStatus, string> = { done: "✓", wrong: "✗", todo: "·" };
export const STATUS_TEXT: Record<ExerciseStatus, string> = { done: "done", wrong: "not yet", todo: "to do" };
