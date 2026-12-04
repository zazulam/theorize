// Lessons in the scratchpad (help/lessons): exercise cards with a live status, hints and
// solutions folded behind a button, and hidden-code check cells shown as their claims.

import { highlightCode } from "@lezer/highlight";
import { Lock, MessageCircleQuestion, MoreHorizontal, Sparkles } from "lucide-react";
import { Fragment, memo, type ReactNode } from "react";
import { exerciseKey, nextQuiz, noteKey, quizInfo, quizMe, reviewQuiz, setNoteOpen, STATUS_GLYPH, STATUS_TEXT, submitQuiz, useLessons } from "../engine/lessons";
import { openDoc, toast, useApp, type DocId } from "../engine/store";
import type { ExerciseStatus } from "../schema/generated/ts/ExerciseStatus";
import { codeLanguage, codeStyle } from "./language";
import { escapeHtml, inlineHtml, katexHtml, mathLatex } from "./math";
import { CellOutputs, useMenu } from "./outputs";

// ── Markdown (prompts, hints, solutions) ────────────────────────────────────

type MdNode = { t: "p"; text: string } | { t: "code"; lang: string; text: string } | { t: "math"; text: string } | { t: "list"; ordered: boolean; items: string[] };

function parseMd(src: string): MdNode[] {
  const lines = src.split("\n");
  const out: MdNode[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    const fence = /^\s*(```+|~~~+)\s*([\w+-]*)/.exec(line);
    if (fence) {
      const body: string[] = [];
      i++;
      while (i < lines.length && !lines[i].trimStart().startsWith(fence[1])) body.push(lines[i++]);
      i++;
      out.push({ t: "code", lang: fence[2], text: body.join("\n") });
      continue;
    }
    if (line.trim() === "$$") {
      const body: string[] = [];
      i++;
      while (i < lines.length && lines[i].trim() !== "$$") body.push(lines[i++]);
      i++;
      out.push({ t: "math", text: body.join("\n") });
      continue;
    }
    const li = /^\s*([-*+]|\d+[.)])\s+/.exec(line);
    if (li) {
      const ordered = /\d/.test(li[1]);
      const items: string[] = [];
      while (i < lines.length) {
        const m = /^\s*([-*+]|\d+[.)])\s+(.*)$/.exec(lines[i]);
        if (m) items.push(m[2]);
        else if (lines[i].trim() && /^\s{2,}/.test(lines[i]) && items.length) items[items.length - 1] += " " + lines[i].trim();
        else break;
        i++;
      }
      out.push({ t: "list", ordered, items });
      continue;
    }
    const body: string[] = [];
    while (i < lines.length && lines[i].trim() && !/^\s*(```|~~~|[-*+]\s|\d+[.)]\s|\$\$\s*$)/.test(lines[i])) body.push(lines[i++]);
    if (!body.length) body.push(lines[i++]);
    out.push({ t: "p", text: body.join(" ") });
  }
  return out;
}

function codeHtml(code: string, lang: string): string {
  const language = codeLanguage(lang);
  if (!language) return escapeHtml(code);
  let html = "";
  highlightCode(
    code,
    language.parser.parse(code),
    codeStyle,
    (text, classes) => (html += classes ? `<span class="${classes}">${escapeHtml(text)}</span>` : escapeHtml(text)),
    () => (html += "\n"),
  );
  return html;
}

/** A lesson's Markdown: paragraphs, lists, code and maths (shorthand or LaTeX). */
export const LessonMarkdown = memo(function LessonMarkdown({ text }: { text: string }) {
  return (
    <div className="lesson-md">
      {parseMd(text).map((n, i) => {
        switch (n.t) {
          case "p":
            return <p key={i} dangerouslySetInnerHTML={{ __html: inlineHtml(n.text) }} />;
          case "math":
            return <div key={i} className="lesson-math" dangerouslySetInnerHTML={{ __html: katexHtml(mathLatex(n.text), true) }} />;
          case "code":
            return (
              <pre key={i} className="lesson-code" data-lang={n.lang || undefined}>
                <code dangerouslySetInnerHTML={{ __html: codeHtml(n.text, n.lang) }} />
              </pre>
            );
          case "list": {
            const items = n.items.map((it, j) => <li key={j} dangerouslySetInnerHTML={{ __html: inlineHtml(it) }} />);
            return n.ordered ? <ol key={i}>{items}</ol> : <ul key={i}>{items}</ul>;
          }
        }
        return <Fragment key={i} />;
      })}
    </div>
  );
});

// ── exercise cards ──────────────────────────────────────────────────────────

/** An exercise's badge: its status, or in a quiz before marking just whether it's answered. */
export type Badge = ExerciseStatus | "answered" | "unanswered";

const BADGE_GLYPH: Record<Badge, string> = { ...STATUS_GLYPH, answered: "●", unanswered: "○" };
const BADGE_TEXT: Record<Badge, string> = { ...STATUS_TEXT, answered: "answered", unanswered: "not answered" };
const QUIZ_TEXT: Partial<Record<Badge, string>> = { done: "right", wrong: "wrong" };

export function StatusBadge({ status, quiz = false }: { status: Badge; quiz?: boolean }) {
  const title = status === "wrong" ? (quiz ? "Wrong in your submission" : "A check fails: not right yet") : status === "answered" ? "Marked when you submit" : undefined;
  return (
    <span className={`ex-status ${status}`} data-status={status} title={title}>
      <span aria-hidden="true">{BADGE_GLYPH[status]}</span> {(quiz && QUIZ_TEXT[status]) || BADGE_TEXT[status]}
    </span>
  );
}

export interface ExerciseProps {
  doc: DocId;
  name: string;
  number: number;
  title: string | null;
  body: string;
  status: Badge;
  /** In a quiz: "Question n", marked right or wrong only once submitted. */
  quiz?: boolean;
  onShowSource(): void;
  /** Put the answer cell back as the lesson had it (null when not available). */
  onReset: (() => void) | null;
  /** Ask the agent to tutor this exercise (null in a quiz). */
  onHelp: (() => void) | null;
}

export function ExerciseCard(p: ExerciseProps) {
  const { menu, setMenu, menuRef } = useMenu();
  return (
    <section className={`exercise ${p.status}`} aria-label={`Exercise ${p.number}`} data-exercise={p.name}>
      <header className="exercise-head">
        <span className="exercise-n">
          {p.quiz ? "Question" : "Exercise"} {p.number}
        </span>
        {p.title && <span className="exercise-title" dangerouslySetInnerHTML={{ __html: inlineHtml(p.title) }} />}
        <span className="grow" />
        {p.onHelp && p.status !== "done" && (
          <button className="btn ghost exercise-help" title="Your agent guides you with questions; it won't give the answer" onClick={p.onHelp}>
            <MessageCircleQuestion size={13} /> Help
          </button>
        )}
        <StatusBadge status={p.status} quiz={p.quiz} />
        <span className="embed-menu-wrap" ref={menuRef}>
          <button className="icon-btn" title="More" aria-label="Exercise menu" aria-expanded={menu} onClick={() => setMenu((m) => !m)}>
            <MoreHorizontal size={15} />
          </button>
          {menu && (
            <div className="embed-menu card" role="menu">
              <button role="menuitem" onClick={() => (setMenu(false), p.onShowSource())}>
                Edit source
              </button>
              {p.onReset && (
                <button role="menuitem" className="danger" onClick={() => (setMenu(false), p.onReset!())}>
                  Reset exercise
                </button>
              )}
            </div>
          )}
        </span>
      </header>
      <LessonMarkdown text={p.body} />
    </section>
  );
}

// ── hints and solutions ─────────────────────────────────────────────────────

export interface NoteProps {
  doc: DocId;
  kind: "hint" | "solution";
  exercise: string;
  /** Which hint of its exercise (1-based); several hints are numbered. */
  n: number;
  count: number;
  body: string;
  /** A quiz's solution before the quiz has been submitted. */
  locked?: boolean;
}

export function NoteCard(p: NoteProps) {
  const key = noteKey(p.doc, p.exercise, p.kind, p.n);
  const open = useLessons((s) => !!s.open[key]);
  const label = p.kind === "hint" ? (p.count > 1 ? `hint ${p.n}` : "hint") : "solution";
  const toggle = () => setNoteOpen(key, !open, p.kind === "solution" ? exerciseKey(p.doc, p.exercise) : undefined);
  if (p.locked)
    return (
      <div className={`lesson-note folded locked ${p.kind}`}>
        <span className="note-locked faint small">
          <Lock size={12} /> The solution unlocks when you submit the quiz
        </span>
      </div>
    );
  if (!open)
    return (
      <div className={`lesson-note folded ${p.kind}`}>
        <button className="btn ghost note-toggle" onClick={toggle}>
          Show {label}
        </button>
      </div>
    );
  return (
    <aside className={`lesson-note ${p.kind}`} aria-label={label[0].toUpperCase() + label.slice(1)}>
      <header className="note-head">
        <span className="note-label">{label[0].toUpperCase() + label.slice(1)}</span>
        <span className="grow" />
        <button className="btn ghost note-toggle" onClick={toggle}>
          Hide
        </button>
      </header>
      <LessonMarkdown text={p.body} />
    </aside>
  );
}

// ── check cells with hidden code ────────────────────────────────────────────

/** A `hide=code` check cell: just its claims (or what it's waiting for). */
export function CheckSummary({ doc, cell, exercise, stale }: { doc: DocId; cell: string | null; exercise: string; stale: boolean }): ReactNode {
  return (
    <div className="check-cell" aria-label="Check" data-check={exercise}>
      <span className="check-tag">check</span>
      <div className="check-body">
        {cell ? <CellOutputs doc={doc} cell={cell} stale={stale} exercise={exercise} empty={<Waiting />} /> : <Waiting />}
      </div>
    </div>
  );
}

function Waiting() {
  return <div className="out-text faint small">runs when you answer</div>;
}

// ── quizzes ─────────────────────────────────────────────────────────────────

function openPath(path: string) {
  void openDoc({ path }).catch((e: Error) => toast(e.message, "error"));
}

/** The card at the top of a quiz: what it tests, attempts, Submit, then the score. */
export function QuizHeader({ doc }: { doc: DocId }) {
  const d = useApp((s) => s.open[doc]);
  const attempts = useLessons((s) => s.quizzes[doc]);
  const submitting = useLessons((s) => !!s.submitting[doc]);
  const courses = useLessons((s) => s.courses);
  const info = quizInfo(d, attempts);
  if (!d || !info) return null;
  const lesson = courses.flatMap((c) => c.lessons).find((l) => l.path === info.lesson);
  const n = d.doc.blocks.filter((b) => b.kind === "exercise").length;
  const { last, best, phase } = info;
  const tries = attempts === undefined ? "…" : attempts.length === 0 ? "not submitted yet" : `${attempts.length} attempt${attempts.length > 1 ? "s" : ""}`;
  return (
    <section className={`quiz-card ${phase}`} aria-label="Quiz" data-phase={phase}>
      <div className="quiz-main">
        <div className="quiz-title">
          Quiz on{" "}
          <button className="quiz-lesson" title={`Open the lesson (${info.lesson})`} onClick={() => openPath(info.lesson)}>
            {lesson?.title ?? info.lesson}
          </button>
        </div>
        <div className="quiz-meta">
          {n} question{n === 1 ? "" : "s"} · {tries}
          {best && attempts && attempts.length > 1 && (
            <>
              {" "}
              · best {best.score}/{best.total}
            </>
          )}
        </div>
        {phase === "open" && <div className="quiz-hint">Nothing is marked while you work: answer every question, then press Submit.</div>}
        {phase === "changed" && <div className="quiz-hint warn">Your answers changed since you submitted — submit again to mark them.</div>}
      </div>
      {last && (
        <div className={`quiz-score ${phase}`} aria-label="Score" title={phase === "changed" ? "Your last submission's score" : undefined}>
          <span className="quiz-score-n">
            {last.score} / {last.total}
          </span>
          <span className="quiz-score-label">{phase === "changed" ? "last submission" : last.score === last.total ? "all right" : "right"}</span>
        </div>
      )}
      <div className="quiz-actions">
        <button className="btn primary" disabled={submitting} onClick={() => void submitQuiz(doc)}>
          {submitting ? "Marking…" : phase === "open" ? "Submit" : "Submit again"}
        </button>
        {last && (
          <>
            <button className="btn" onClick={() => reviewQuiz(d.doc.path, info.lesson)} title="The agent goes through your answers with you">
              <Sparkles size={13} /> Review with the agent
            </button>
            <button className="btn" onClick={() => nextQuiz(d.doc.path, info.lesson)} title="The agent reviews this quiz with you, then writes the next one">
              Next quiz
            </button>
          </>
        )}
      </div>
    </section>
  );
}

/** A lesson's strip above its title: its best quiz score, and Quiz me. */
export function LessonStrip({ path, title }: { path: string; title: string }) {
  const lesson = useLessons((s) => s.courses.flatMap((c) => c.lessons).find((l) => l.path === path));
  const best = lesson ? bestQuiz(lesson.quizzes) : null;
  return (
    <section className="lesson-strip" aria-label="Lesson">
      <span className="lesson-strip-tag">Lesson</span>
      <span className="grow" />
      {best && (
        <span className="small faint" title={`Best quiz score (${lesson!.quizzes.length} quiz${lesson!.quizzes.length > 1 ? "zes" : ""})`}>
          best quiz {best.best}/{best.questions}
        </span>
      )}
      <button className="btn small" title="Your agent writes a quiz on this lesson" onClick={() => quizMe(path, title)}>
        <Sparkles size={12} /> Quiz me
      </button>
    </section>
  );
}

/** The quiz with the best score (as a fraction), if any has been attempted. */
export function bestQuiz<Q extends { best: number | null; questions: number }>(qs: Q[]): Q | null {
  let out: Q | null = null;
  for (const q of qs) if (q.best !== null && (!out || q.best / Math.max(1, q.questions) > out.best! / Math.max(1, out.questions))) out = q;
  return out;
}
