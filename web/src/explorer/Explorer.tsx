// Explorer (product design §6.7): Scratchpads · Objects · Claims · Runs.

import { ChevronDown, ChevronRight, FilePlus, FileText, Plus, Sparkles, Star } from "lucide-react";
import { openCourses } from "../app/CoursesSheet";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Run } from "../schema/generated/ts/Run";
import { openDoc, openView, select, toast, useApp } from "../engine/store";
import { bestQuiz } from "../editor/lesson";
import { checkedExercise, claimMask, hiddenChecks, quizMe, runResultsHidden, STATUS_GLYPH, useLessons } from "../engine/lessons";
import type { ExerciseStatus } from "../schema/generated/ts/ExerciseStatus";
import type { Lesson } from "../schema/generated/ts/Lesson";
import { newScratchpad } from "../app/Palette";
import { RunsSheet } from "./RunsSheet";
import { labelRun, openRun, runNumber, tally } from "./history";
import { FAMILY_GLYPH } from "./glyphs";
import "./explorer.css";

export function Explorer({ collapsed, onExpand }: { collapsed: boolean; onExpand(): void }) {
  if (collapsed)
    return (
      <nav className="explorer rail" aria-label="Explorer">
        <button className="icon-btn" title="Explorer" onClick={onExpand}>
          <FileText size={16} />
        </button>
      </nav>
    );
  return (
    <nav className="explorer" aria-label="Explorer">
      <Lessons />
      <Files />
      <Objects />
      <Claims />
      <Runs />
    </nav>
  );
}

function Section({
  title,
  extra,
  children,
  defaultOpen = true,
  focus = 0,
}: {
  title: string;
  extra?: ReactNode;
  children: ReactNode;
  defaultOpen?: boolean;
  /** Bumped to open the section and bring it into view. */
  focus?: number;
}) {
  const [open, setOpen] = useState(defaultOpen);
  const ref = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!focus) return;
    setOpen(true);
    ref.current?.scrollIntoView({ block: "nearest" });
  }, [focus]);
  return (
    <section className="ex-section" ref={ref} aria-label={title}>
      <button className="ex-head" onClick={() => setOpen((o) => !o)} aria-expanded={open}>
        {open ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
        <span className="section-label">{title}</span>
        <span className="grow" />
        {extra}
      </button>
      {open && <div className="ex-body">{children}</div>}
    </section>
  );
}

/** A lesson's mark: ✓ every exercise done, ✗ one not right yet, · otherwise. */
function lessonStatus(l: Lesson): ExerciseStatus {
  if (l.exercises.length && l.exercises.every((x) => x.status === "done")) return "done";
  if (l.exercises.some((x) => x.status === "wrong")) return "wrong";
  return "todo";
}

function Lessons() {
  const courses = useLessons((s) => s.courses);
  const focus = useLessons((s) => s.focus);
  const active = useApp((s) => s.active);
  const activePath = useApp((s) => (s.active ? s.open[s.active]?.doc.path : undefined));
  if (!courses.length) return null;
  return (
    <Section
      title="Lessons"
      focus={focus}
      extra={
        <span
          className="icon-btn"
          role="button"
          title="Add courses from GitHub or a folder"
          aria-label="Add courses"
          onClick={(e) => {
            e.stopPropagation();
            openCourses();
          }}
        >
          <Plus size={13} />
        </span>
      }
    >
      {courses.map((c) => {
        const all = c.lessons.flatMap((l) => l.exercises);
        const done = all.filter((x) => x.status === "done").length;
        return (
          <div key={c.path} className="lesson-course">
            <div className="ex-dir lesson-course-head" title={c.summary}>
              <span className="trunc">{c.title}</span>
              <span className="grow" />
              {all.length > 0 && (
                <span className={`small ${done === all.length ? "pass" : "faint"}`} aria-label={`${done} of ${all.length} exercises done`}>
                  {done}/{all.length}
                </span>
              )}
            </div>
            {c.lessons.map((l) => {
              const st = lessonStatus(l);
              const n = l.exercises.filter((x) => x.status === "done").length;
              const on = (l.doc && l.doc === active) || l.path === activePath;
              const best = bestQuiz(l.quizzes);
              return (
                <div key={l.path} className="lesson-item">
                  <div className="lesson-line">
                    <button
                      className={`ex-row indent lesson-row ${on ? "on" : ""}`}
                      data-lesson={l.path}
                      disabled={!l.doc}
                      title={l.doc ? l.exercises.map((x) => `${STATUS_GLYPH[x.status]} ${x.title ?? x.id}`).join("\n") || l.title : `${l.path} is missing`}
                      onClick={() => void openDoc(l.doc ?? { path: l.path }).catch((e: Error) => toast(e.message, "error"))}
                    >
                      <span className={`lesson-mark ${st}`} aria-label={st}>
                        {STATUS_GLYPH[st]}
                      </span>
                      <span className="trunc">{l.title}</span>
                      <span className="grow" />
                      {best && (
                        <span className="small lesson-best" title="Best quiz score" aria-label={`best quiz ${best.best} of ${best.questions}`}>
                          <Sparkles size={9} aria-hidden="true" /> {best.best}/{best.questions}
                        </span>
                      )}
                      {l.exercises.length > 0 && (
                        <span className="faint small lesson-count">
                          {n}/{l.exercises.length}
                        </span>
                      )}
                    </button>
                    {l.doc && (
                      <button className="icon-btn lesson-quiz-me" title={`Quiz me on ${l.title}`} aria-label={`Quiz me on ${l.title}`} onClick={() => quizMe(l.path, l.title)}>
                        <Sparkles size={12} />
                      </button>
                    )}
                  </div>
                  {l.quizzes.map((q, i) => {
                    const qon = q.doc === active || q.path === activePath;
                    return (
                      <button
                        key={q.path}
                        className={`ex-row lesson-quiz ${qon ? "on" : ""}`}
                        data-quiz={q.path}
                        title={`${q.title || q.path}: ${q.questions} question${q.questions === 1 ? "" : "s"}, ${q.attempts} attempt${q.attempts === 1 ? "" : "s"}`}
                        onClick={() => void openDoc(q.doc ?? { path: q.path }).catch((e: Error) => toast(e.message, "error"))}
                      >
                        <span className="trunc">Quiz {i + 1}</span>
                        <span className="grow" />
                        <span className={`small quiz-best ${q.best === null ? "faint" : q.best === q.questions ? "pass" : ""}`}>
                          {q.best === null ? "not taken" : `best ${q.best}/${q.questions}`}
                        </span>
                      </button>
                    );
                  })}
                </div>
              );
            })}
          </div>
        );
      })}
    </Section>
  );
}

function Files() {
  const docs = useApp((s) => s.docs);
  const active = useApp((s) => s.active);
  const open = useApp((s) => s.open);
  const lessons = useLessons();
  const tree = useMemo(() => {
    const dirs = new Map<string, typeof docs>();
    for (const d of docs) {
      const i = d.path.lastIndexOf("/");
      const dir = i < 0 ? "" : d.path.slice(0, i);
      dirs.set(dir, [...(dirs.get(dir) ?? []), d]);
    }
    return [...dirs.entries()].sort();
  }, [docs]);
  return (
    <Section
      title="Scratchpads"
      extra={
        <span
          className="icon-btn"
          role="button"
          title="New scratchpad (⌘N)"
          onClick={(e) => {
            e.stopPropagation();
            void newScratchpad();
          }}
        >
          <FilePlus size={13} />
        </span>
      }
    >
      {tree.map(([dir, list]) => (
        <div key={dir}>
          {dir && <div className="ex-dir faint">▾ {dir}</div>}
          {list.map((d) => {
            const st = open[d.id];
            const hidden = st ? hiddenChecks(st, lessons) : null;
            const failing = st && Object.values(st.checks).some((c) => (c.status === "fail" || c.status === "error") && !hidden!.has(c.id));
            const py = st?.host && st.host.state !== "dead";
            return (
              <button key={d.id} className={`ex-row ${d.id === active ? "on" : ""} ${dir ? "indent" : ""}`} onClick={() => void openDoc(d.id)} title={d.title}>
                <span>{d.path.split("/").pop()}</span>
                <span className="grow" />
                {py && <span className="faint" title="Python running">py</span>}
                {failing && <span className="fail" title="a claim fails">●</span>}
              </button>
            );
          })}
        </div>
      ))}
    </Section>
  );
}

function Objects() {
  const doc = useApp((s) => (s.active ? s.open[s.active] : undefined));
  const objs = doc ? Object.values(doc.objects).filter((o) => !o.names[0].startsWith("_")) : [];
  return (
    <Section title="Objects" extra={doc && <span className="faint small">{doc.doc.path.split("/").pop()}</span>}>
      {objs.length === 0 && <div className="faint small pad">Objects your code creates appear here.</div>}
      {objs.map((o) => (
        <button
          key={o.id}
          className={`ex-row obj ${o.status !== "ok" ? "stale" : ""}`}
          title={o.summary}
          draggable
          onDragStart={(e) => e.dataTransfer.setData("application/x-theorize-object", JSON.stringify({ doc: doc!.doc.id, name: o.names[0], kind: o.views[0] }))}
          onClick={() => {
            select({ oid: o.id, doc: doc!.doc.id });
            if (o.views[0]) openView(doc!.doc.id, o.names[0], o.views[0]);
          }}
        >
          <span className="glyph">{FAMILY_GLYPH(o.type.name)}</span>
          <i className="math">{o.names[0]}</i>
          <span className="faint small trunc">{o.type.name}</span>
        </button>
      ))}
    </Section>
  );
}

function Claims() {
  const open = useApp((s) => s.open);
  const lessons = useLessons();
  const all = Object.values(open).flatMap((d) =>
    Object.values(d.checks).map((c) => {
      // An exercise's check gives nothing away before its solution is shown, and a quiz's
      // isn't marked before it's submitted.
      const mask = claimMask(useApp.getState(), lessons, d.doc.id, checkedExercise(d.doc.id, c.cell));
      return { c, d, mask };
    }),
  );
  const marked = all.filter(({ mask }) => !mask.status);
  const pass = marked.filter(({ c }) => c.status === "pass").length;
  // Failing or erroring; a claim about something that isn't an example (or not yet run) is neither.
  const bad = marked.filter(({ c }) => c.status === "fail" || c.status === "error").length;
  return (
    <Section
      title="Claims"
      extra={marked.length > 0 && <span className={bad === 0 ? "pass small" : "fail small"}>{bad === 0 ? `${pass} ✓` : `${bad} ✗`}</span>}
    >
      {all.length === 0 && <div className="faint small pad">Write th.check(...) or `check …` to track a claim.</div>}
      {all.map(({ c, d, mask }) => {
        const glyph = mask.status ? "·" : c.status === "pass" ? "✓" : c.status === "fail" ? "✗" : c.status === "error" ? "⚠" : c.status === "unmet" ? "–" : "○";
        const cls = mask.status ? "faint" : c.status === "pass" ? "pass" : c.status === "fail" ? "fail" : c.status === "error" ? "warn" : "faint";
        const failedAt = d.failedAt[c.id];
        const secret = mask.values;
        return (
          <button
            key={c.id}
            className={`ex-row claim ${mask.status ? "masked" : ""}`}
            title={mask.status ? `${c.label} (marked when you submit the quiz)` : secret ? c.label : (c.message ?? c.expr)}
            onClick={() => useApp.setState({ active: d.doc.id })}
          >
            <span className={cls}>{glyph}</span>
            <span className="claim-text">
              <span>{c.label}</span>
              {c.message && !secret && <span className="faint small trunc">{c.message}</span>}
              {failedAt && c.status === "pass" && !mask.status && <span className="warn small">failed at {failedAt}</span>}
            </span>
            <span className="faint small">{d.doc.path.split("/").pop()?.replace(".md", "")}</span>
          </button>
        );
      })}
    </Section>
  );
}

function Runs() {
  const doc = useApp((s) => (s.active ? s.open[s.active] : undefined));
  const viewing = useApp((s) => s.viewingRun);
  // A quiz never submitted: its runs don't tell how many answers are right.
  const hideTally = useLessons(() => !!doc && runResultsHidden(doc.doc.id));
  const [picked, setPicked] = useState<string[]>([]);
  const [sheet, setSheet] = useState(false);
  const [editing, setEditing] = useState<string | null>(null);
  const [all, setAll] = useState(false);
  const renameTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const runs = doc?.runs ?? [];
  const n = runs.length;
  const pickedRuns = picked.map((id) => runs.find((r) => r.id === id)).filter((r): r is Run => !!r);
  const shown = all ? runs : runs.slice(0, 30);
  return (
    <Section title="Runs" extra={doc && n > 0 && <span className="faint small">{n}</span>}>
      {runs.length === 0 && <div className="faint small pad">Runs are recorded when you run cells.</div>}
      <div role="listbox" aria-label="Runs" aria-multiselectable="true">
        {shown.map((r, i) => {
          const on = picked.includes(r.id);
          const num = n - i;
          const t = hideTally ? null : tally(r);
          return (
            <div
              key={r.id}
              role="option"
              aria-selected={on}
              tabIndex={0}
              className={`ex-row run ${on ? "on" : ""} ${viewing?.run.id === r.id ? "viewing" : ""}`}
              data-run={num}
              onClick={(e) => {
                const multi = e.shiftKey || e.metaKey || e.ctrlKey;
                setPicked(multi ? (on ? picked.filter((p) => p !== r.id) : [...picked, r.id].slice(-2)) : on && picked.length === 1 ? [] : [r.id]);
              }}
              onDoubleClick={() => {
                clearTimeout(renameTimer.current);
                setPicked([r.id]);
                if (doc) void openRun(doc.doc.id, r);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && doc && editing !== r.id) void openRun(doc.doc.id, r);
              }}
              title={`Run ${num}: click to select, ⇧-click a second to compare, double-click to open${r.status === "error" ? " (a cell errored)" : ""}`}
            >
              <button
                className={`icon-btn star ${r.pinned ? "on" : ""}`}
                aria-label={r.pinned ? `Unstar run ${num}` : `Star run ${num}`}
                aria-pressed={r.pinned}
                title={r.pinned ? "Unstar" : "Star (kept when old runs are pruned)"}
                onClick={(e) => {
                  e.stopPropagation();
                  void labelRun(r, { pinned: !r.pinned });
                }}
                onDoubleClick={(e) => e.stopPropagation()}
              >
                <Star size={11} fill={r.pinned ? "currentColor" : "none"} />
              </button>
              <span className="run-n mono">{num}</span>
              {editing === r.id ? (
                <LabelInput
                  initial={r.label ?? ""}
                  onDone={(label) => {
                    setEditing(null);
                    if (label !== null && label !== (r.label ?? "")) void labelRun(r, { label });
                  }}
                />
              ) : (
                <span
                  className={`run-label trunc ${r.label ? "" : "empty"}`}
                  title={on && picked.length === 1 ? "Click to rename" : (r.label ?? undefined)}
                  onClick={(e) => {
                    // Like renaming a file: click the label of the selected run.
                    // (after a pause, so the second click of a double-click doesn't).
                    if (on && picked.length === 1 && e.detail === 1) {
                      e.stopPropagation();
                      clearTimeout(renameTimer.current);
                      renameTimer.current = setTimeout(() => setEditing(r.id), 400);
                    }
                  }}
                >
                  {r.label ?? ""}
                </span>
              )}
              <span className="grow" />
              {r.status === "running" ? (
                <span className="faint small">running…</span>
              ) : t ? (
                <span className="small run-tally">
                  {t.passed > 0 && <span className="pass">{t.passed}✓</span>}
                  {t.failed > 0 && <span className="fail">{t.failed}✗</span>}
                </span>
              ) : r.status === "error" ? (
                <span className="fail small">error</span>
              ) : null}
              <span className="faint small mono run-time">{when(r.started)}</span>
            </div>
          );
        })}
      </div>
      {n > 30 && (
        <button className="ex-row faint small" onClick={() => setAll((x) => !x)}>
          {all ? "Show the latest 30" : `Show all ${n} runs`}
        </button>
      )}
      {pickedRuns.length > 0 && doc && (
        <div className="runs-actions">
          {pickedRuns.length === 2 ? (
            <button className="btn" onClick={() => setSheet(true)}>
              Compare
            </button>
          ) : (
            <>
              <button className="btn" onClick={() => void openRun(doc.doc.id, pickedRuns[0])}>
                Open run
              </button>
              <button className="btn ghost" onClick={() => setEditing(pickedRuns[0].id)}>
                Label…
              </button>
            </>
          )}
        </div>
      )}
      {sheet && doc && pickedRuns.length === 2 && (
        <RunsSheet doc={doc.doc.id} runs={pickedRuns} numberOf={(id) => runNumber(runs, id)} onClose={() => setSheet(false)} />
      )}
    </Section>
  );
}

function LabelInput({ initial, onDone }: { initial: string; onDone(label: string | null): void }) {
  const [v, setV] = useState(initial);
  const done = useRef(false);
  const finish = (x: string | null) => {
    if (done.current) return;
    done.current = true;
    onDone(x);
  };
  return (
    <input
      className="field run-label-input"
      autoFocus
      aria-label="Run label"
      placeholder="Label this run"
      value={v}
      onChange={(e) => setV(e.target.value)}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") finish(v);
        else if (e.key === "Escape") finish(null);
      }}
      onBlur={() => finish(v)}
    />
  );
}

/** "14:02" today, "yesterday 18:30", else "3 Dec 18:30". */
function when(iso: string): string {
  const d = new Date(iso);
  const hm = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
  const day = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diff = Math.round((day(new Date()) - day(d)) / 86_400_000);
  if (diff === 0) return hm;
  if (diff === 1) return `yesterday ${hm}`;
  return `${d.toLocaleDateString([], { day: "numeric", month: "short" })} ${hm}`;
}
