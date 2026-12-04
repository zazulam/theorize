// Lessons (help/lessons): the workspace's courses and progress, which hints and solutions
// are unfolded, and which exercises' solutions have been seen (their checks' values show
// from then on). Progress comes from the engine (`lessons.list`), refreshed after runs.
// Quizzes (help/lessons/quizzes.md): their attempts, whether a quiz's marks are current,
// and the agent prompts behind Quiz me, Review and Next quiz.

import { create } from "zustand";
import type { Course } from "../schema/generated/ts/Course";
import type { ExerciseStatus } from "../schema/generated/ts/ExerciseStatus";
import type { Check } from "../schema/generated/ts/Check";
import type { Lesson } from "../schema/generated/ts/Lesson";
import type { QuizAttempt } from "../schema/generated/ts/QuizAttempt";
import { sendToAgent } from "./agents";
import { engine } from "./client";
import { inTauri } from "./transport";
import { flushDoc, refreshDocList, toast, useApp, type AppState, type DocId, type DocState } from "./store";

const SEEN_KEY = "theorize.lessons.solutions";

interface LessonsState {
  courses: Course[];
  /** Unfolded hints and solutions, by `noteKey`. */
  open: Record<string, boolean>;
  /** Exercises whose solution has been shown (`doc:exercise`); kept across sessions. */
  seen: Record<string, boolean>;
  /** Bumped by "Open Lessons panel". */
  focus: number;
  /** Submissions of each open quiz, oldest first (loaded when the quiz opens). */
  quizzes: Record<DocId, QuizAttempt[]>;
  /** Quizzes being submitted. */
  submitting: Record<DocId, boolean>;
}

function loadSeen(): Record<string, boolean> {
  try {
    return JSON.parse(localStorage.getItem(SEEN_KEY) ?? "{}") as Record<string, boolean>;
  } catch {
    return {};
  }
}

export const useLessons = create<LessonsState>(() => ({ courses: [], open: {}, seen: loadSeen(), focus: 0, quizzes: {}, submitting: {} }));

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
/** Load the courses, and reload them whenever a run or an agent's turn ends (an agent may
 *  have written a quiz). Open quizzes get their attempts loaded. */
export function watchLessons() {
  void loadLessons();
  if (watching) return;
  watching = true;
  engine().on((m) => {
    const turnEnd = m.type === "agent.update" && (m.update as { sessionUpdate?: string })?.sessionUpdate === "turn_end";
    if (m.type !== "run.ended" && !turnEnd) return;
    clearTimeout(timer);
    timer = setTimeout(() => {
      void loadLessons();
      if (turnEnd) void refreshDocList().catch(() => {});
    }, 250);
  });
  const loading = new Set<DocId>();
  const check = (s: AppState) => {
    for (const [id, d] of Object.entries(s.open)) {
      if (!d.doc.quiz || useLessons.getState().quizzes[id] || loading.has(id)) continue;
      loading.add(id);
      void loadQuizAttempts(id).finally(() => loading.delete(id));
    }
  };
  useApp.subscribe(check);
  check(useApp.getState());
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

/** The original text of a lesson, to reset an exercise: from its course source's pristine
 *  copy (the engine), else from the courses bundled with the desktop app. */
export async function lessonOriginal(path: string): Promise<string | null> {
  try {
    const r = await engine().ask({ type: "lesson.original", path }, "lesson.original");
    if (r.text !== null) return r.text;
  } catch {
    /* an engine without course sources */
  }
  if (!inTauri()) return null;
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<string | null>("lesson_original", { path });
}

export const canReset = () => true;

export const STATUS_GLYPH: Record<ExerciseStatus, string> = { done: "✓", wrong: "✗", todo: "·" };
export const STATUS_TEXT: Record<ExerciseStatus, string> = { done: "done", wrong: "not yet", todo: "to do" };

// ── quizzes ─────────────────────────────────────────────────────────────────

/** The lesson at `path`, from the courses list. */
export function lessonAt(path: string): Lesson | undefined {
  for (const c of useLessons.getState().courses) for (const l of c.lessons) if (l.path === path) return l;
  return undefined;
}

export async function loadQuizAttempts(doc: DocId) {
  try {
    const r = await engine().ask({ type: "quiz.attempts", doc: doc as never }, "quiz.attempts");
    const attempts = [...r.attempts].sort((a, b) => a.at.localeCompare(b.at));
    useLessons.setState({ quizzes: { ...useLessons.getState().quizzes, [doc]: attempts } });
  } catch {
    useLessons.setState({ quizzes: { ...useLessons.getState().quizzes, [doc]: [] } });
  }
}

/** Submit a quiz: the engine runs it, scores it and records the attempt. */
export async function submitQuiz(doc: DocId): Promise<QuizAttempt | null> {
  const st = useLessons.getState();
  if (st.submitting[doc]) return null;
  useLessons.setState({ submitting: { ...st.submitting, [doc]: true } });
  try {
    await flushDoc(doc);
    const r = await engine().ask({ type: "quiz.submit", doc: doc as never }, "quiz.result");
    const s = useLessons.getState();
    useLessons.setState({ quizzes: { ...s.quizzes, [doc]: [...(s.quizzes[doc] ?? []), r.attempt] } });
    void loadLessons();
    return r.attempt;
  } catch (e) {
    toast((e as Error).message, "error");
    return null;
  } finally {
    const s = useLessons.getState();
    useLessons.setState({ submitting: { ...s.submitting, [doc]: false } });
  }
}

/**
 * Where a quiz stands: `open` (not submitted), `marked` (the last submission's marks are
 * current) or `changed` (answers changed since it).
 */
export type QuizPhase = "open" | "marked" | "changed";

export interface QuizInfo {
  lesson: string;
  attempts: QuizAttempt[];
  last: QuizAttempt | null;
  best: QuizAttempt | null;
  phase: QuizPhase;
}

/** The learner's answers, by exercise, as the engine last indexed the text. */
export function quizAnswers(d: DocState): Record<string, string> {
  const out: Record<string, string> = {};
  for (const b of d.doc.blocks) if (b.kind === "cell" && b.answer_for) out[b.answer_for] = b.source.trim();
  return out;
}

export function quizInfo(d: DocState | undefined, attempts: QuizAttempt[] | undefined): QuizInfo | null {
  if (!d?.doc.quiz) return null;
  const list = attempts ?? [];
  const last = list[list.length - 1] ?? null;
  const best = list.reduce<QuizAttempt | null>((b, a) => (!b || a.score > b.score ? a : b), null);
  let phase: QuizPhase = "open";
  if (last) {
    const now = quizAnswers(d);
    const same = last.questions.every((q) => (now[q.id] ?? "") === q.answer) && Object.keys(now).every((k) => last.questions.some((q) => q.id === k));
    phase = same ? "marked" : "changed";
  }
  return { lesson: d.doc.quiz, attempts: list, last, best, phase };
}

/** The open document behind an editor key (a past run's `run:<id>` maps to its scratchpad). */
function realDoc(app: AppState, doc: DocId): { doc: DocId; run: boolean } {
  if (doc.startsWith("run:")) return { doc: app.viewingRun?.key === doc ? app.viewingRun.doc : doc, run: true };
  return { doc, run: false };
}

/** What an exercise's claims may show: `status` hidden in a quiz until its marks are
 *  current (in a past run: until it has been submitted), `values` hidden until the
 *  exercise's solution has been shown. */
export interface ClaimMask {
  status: boolean;
  values: boolean;
}
const OPEN: ClaimMask = { status: false, values: false };

export function claimMask(app: AppState, ls: LessonsState, key: DocId, exercise: string | null | undefined): ClaimMask {
  if (!exercise) return OPEN;
  const { doc, run } = realDoc(app, key);
  const d = app.open[doc];
  let status = false;
  if (d?.doc.quiz) status = run ? !ls.quizzes[doc]?.length : quizInfo(d, ls.quizzes[doc])?.phase !== "marked";
  return { status, values: status || !ls.seen[exerciseKey(doc, exercise)] };
}

/** `claimMask` for a component (re-renders when any of its inputs change). */
export function useClaimMask(key: DocId, exercise: string | null | undefined): ClaimMask {
  // Subscribe to what the mask depends on; compute it from the current state.
  const doc = useApp((s) => realDoc(s, key).doc);
  useApp((s) => s.open[doc]);
  useLessons((s) => s.quizzes[doc]);
  useLessons((s) => (exercise ? s.seen[exerciseKey(doc, exercise)] : undefined));
  return claimMask(useApp.getState(), useLessons.getState(), key, exercise);
}

/** Checks of an open document whose status a quiz still hides. */
export function hiddenChecks(d: DocState, ls: LessonsState = useLessons.getState()): Set<string> {
  const out = new Set<string>();
  if (!d.doc.quiz || quizInfo(d, ls.quizzes[d.doc.id])?.phase === "marked") return out;
  const cells = new Set<string>();
  for (const b of d.doc.blocks) if (b.kind === "cell" && b.check_for) cells.add(b.id);
  for (const c of Object.values(d.checks)) if (cells.has(c.cell)) out.add(c.id);
  return out;
}

/** Whether a past run's claim results of `doc` are hidden (a quiz never submitted). */
export function runResultsHidden(doc: DocId): boolean {
  const d = useApp.getState().open[doc];
  return !!d?.doc.quiz && !useLessons.getState().quizzes[doc]?.length;
}

// ── asking the agent ────────────────────────────────────────────────────────

/** Quiz me: ask the agent (with the quiz skill's instructions) to quiz on a lesson. */
/** Ask the agent to tutor an exercise: questions and nudges, never the answer (the
 *  `tutor` skill goes along once per session). */
export function helpWith(lessonPath: string, exercise: string, number: number, title: string | null) {
  const what = title ? `exercise ${number}, “${title}”` : `exercise ${number}`;
  sendToAgent({
    text: `Help me with ${what} (#${exercise}) in ${lessonPath}. Guide me with questions; don't give me the answer.`,
    skill: { name: "tutor", lesson: lessonPath, once: true },
  });
}

export function quizMe(lessonPath: string, title?: string) {
  const t = title ?? lessonAt(lessonPath)?.title ?? lessonPath;
  sendToAgent({ text: `Quiz me on ${t} (${lessonPath})`, skill: { name: "quiz", lesson: lessonPath } });
}

/** After a submission: go through it, then write the next quiz (the skill goes along if
 *  the session doesn't have it yet). */
export function nextQuiz(quizPath: string, lessonPath: string) {
  sendToAgent({ text: `I submitted ${quizPath}; review it with me and then write the next quiz.`, skill: { name: "quiz", lesson: lessonPath, once: true } });
}

/** After a submission: go through what was missed, like an oral exam. */
export function reviewQuiz(quizPath: string, lessonPath: string) {
  sendToAgent({
    text: `I submitted ${quizPath}. Review it with me: go through what I got wrong, ask how I thought about it, and explain.`,
    skill: { name: "quiz", lesson: lessonPath, once: true },
  });
}
