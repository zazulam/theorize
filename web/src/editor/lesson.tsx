// Lessons in the scratchpad (help/lessons): exercise cards with a live status, hints and
// solutions folded behind a button, and hidden-code check cells shown as their claims.

import { highlightCode } from "@lezer/highlight";
import { MoreHorizontal } from "lucide-react";
import { Fragment, memo, type ReactNode } from "react";
import { exerciseKey, noteKey, setNoteOpen, STATUS_GLYPH, STATUS_TEXT, useLessons } from "../engine/lessons";
import type { DocId } from "../engine/store";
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

export function StatusBadge({ status }: { status: ExerciseStatus }) {
  return (
    <span className={`ex-status ${status}`} data-status={status} title={status === "wrong" ? "A check fails: not right yet" : undefined}>
      <span aria-hidden="true">{STATUS_GLYPH[status]}</span> {STATUS_TEXT[status]}
    </span>
  );
}

export interface ExerciseProps {
  doc: DocId;
  name: string;
  number: number;
  title: string | null;
  body: string;
  status: ExerciseStatus;
  onShowSource(): void;
  /** Put the answer cell back as the lesson had it (null when not available). */
  onReset: (() => void) | null;
}

export function ExerciseCard(p: ExerciseProps) {
  const { menu, setMenu, menuRef } = useMenu();
  return (
    <section className={`exercise ${p.status}`} aria-label={`Exercise ${p.number}`} data-exercise={p.name}>
      <header className="exercise-head">
        <span className="exercise-n">Exercise {p.number}</span>
        {p.title && <span className="exercise-title" dangerouslySetInnerHTML={{ __html: inlineHtml(p.title) }} />}
        <span className="grow" />
        <StatusBadge status={p.status} />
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
}

export function NoteCard(p: NoteProps) {
  const key = noteKey(p.doc, p.exercise, p.kind, p.n);
  const open = useLessons((s) => !!s.open[key]);
  const label = p.kind === "hint" ? (p.count > 1 ? `hint ${p.n}` : "hint") : "solution";
  const toggle = () => setNoteOpen(key, !open, p.kind === "solution" ? exerciseKey(p.doc, p.exercise) : undefined);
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
