// One past run, open in place of its scratchpad (product design §6.8): the text as it was,
// read-only, with that run's recorded outputs and claims, under a banner to restore its
// code or go back to the current scratchpad.

import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { History, Star } from "lucide-react";
import { useEffect, useRef } from "react";
import { runResultsHidden, useLessons } from "../engine/lessons";
import { fmtParam, useApp, type RunView } from "../engine/store";
import { scratchpadDecorations } from "../editor/decorations";
import { codeHighlight, scratchpadLanguage } from "../editor/language";
import { mathName } from "../editor/outputs";
import { blocksField, liveFor, setLive } from "../editor/state";
import type { Run } from "../schema/generated/ts/Run";
import { closeRunView, labelRun, restoreRun, tally } from "./history";

export function RunViewer() {
  const rv = useApp((s) => (s.viewingRun && s.viewingRun.doc === s.active ? s.viewingRun : null));
  useEffect(() => {
    if (!rv) return;
    const h = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !document.querySelector(".sheet-backdrop, .palette-backdrop")) closeRunView();
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [rv]);
  if (!rv) return null;
  return (
    <div className="run-viewer-wrap">
      <Banner rv={rv} />
      {rv.text !== null ? <RunText rv={rv} /> : <NoManifest rv={rv} />}
    </div>
  );
}

function Banner({ rv }: { rv: RunView }) {
  const r = rv.run;
  // A quiz not yet submitted: its runs don't tell how many answers are right.
  useLessons((s) => s.quizzes[rv.doc]);
  const t = runResultsHidden(rv.doc) ? null : tally(r);
  return (
    <div className="run-banner" role="region" aria-label={`Viewing run ${rv.number}`}>
      <div className="run-banner-line">
        <History size={14} className="accent" />
        <b>Viewing run {rv.number}</b>
        <button
          className={`icon-btn star ${r.pinned ? "on" : ""}`}
          title={r.pinned ? "Unstar" : "Star (kept when old runs are pruned)"}
          aria-label={r.pinned ? "Unstar" : "Star"}
          aria-pressed={r.pinned}
          onClick={() => void labelRun(r, { pinned: !r.pinned })}
        >
          <Star size={13} fill={r.pinned ? "currentColor" : "none"} />
        </button>
        {r.label && <span className="run-banner-label trunc">“{r.label}”</span>}
        {t && (
          <span className="small">
            <span className="pass">{t.passed}✓</span> {t.failed > 0 && <span className="fail">{t.failed}✗</span>}
          </span>
        )}
        {r.status === "error" && <span className="fail small">errored</span>}
        <span className="grow" />
        <span className="run-banner-actions">
          <button
            className="btn"
            disabled={rv.text === null}
            title={rv.text === null ? "This run's text wasn't recorded" : "Replace the scratchpad's text with this run's (undo brings it back)"}
            onClick={() => void restoreRun(rv.doc, r, rv.number)}
          >
            Restore this code
          </button>
          <button className="btn primary" onClick={closeRunView} title="Back to the scratchpad (Esc)">
            Back to current
          </button>
        </span>
      </div>
      <div className="run-banner-meta small">
        <span className="faint">
          {new Date(r.started).toLocaleString([], { dateStyle: "medium", timeStyle: "short" })} · by {actor(r)} · read-only
        </span>
        {rv.params.map((p) => (
          <span key={p.name} className="mono">
            <span className="math">{mathName(p.name)}</span> = {fmtParam(p.value)}
          </span>
        ))}
      </div>
    </div>
  );
}

function RunText({ rv }: { rv: RunView }) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  useEffect(() => {
    if (!host.current) return;
    const v = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: rv.text ?? "",
        extensions: [
          liveFor(rv.key),
          blocksField,
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          EditorView.lineWrapping,
          scratchpadLanguage(),
          codeHighlight,
          scratchpadDecorations,
          EditorView.contentAttributes.of({ "aria-label": `Run ${rv.number} (read-only)` }),
        ],
      }),
    });
    view.current = v;
    return () => {
      v.destroy();
      view.current = null;
    };
  }, [rv.key, rv.text]); // eslint-disable-line react-hooks/exhaustive-deps
  const isQuiz = useApp((s) => !!s.open[rv.doc]?.doc.quiz);
  const hidden = useLessons(() => runResultsHidden(rv.doc));
  useEffect(() => {
    // In a quiz's past run, exercises show right or wrong only once it has been submitted.
    const quiz = isQuiz ? { phase: hidden ? ("open" as const) : ("marked" as const), submitted: !hidden, marks: null } : null;
    view.current?.dispatch({ effects: setLive.of({ cells: rv.cells, checks: rv.checks, quiz }) });
  }, [rv.key, rv.text, rv.cells, rv.checks, isQuiz, hidden]);
  return <div className="editor-host run-viewer" ref={host} />;
}

/** Runs from before manifests: what was recorded is the cells' outputs, not the text. */
function NoManifest({ rv }: { rv: RunView }) {
  const blocks = useApp((s) => s.open[rv.doc]?.doc.blocks ?? []);
  const cellName = (id: string) => {
    const i = blocks.filter((b) => b.kind === "cell").findIndex((b) => (b as { id: string }).id === id);
    return i >= 0 ? `cell ${i + 1}` : id.slice(0, 10);
  };
  const execs = Object.values(rv.cells)
    .map((c) => c.execution!)
    .filter(Boolean)
    .sort((a, b) => a.seq - b.seq);
  return (
    <div className="run-viewer run-nomanifest">
      <p className="muted">This run was recorded before Theorize kept the state of each run, so its text, parameters and objects weren’t recorded. Its cells’ outputs were:</p>
      {execs.length === 0 && <p className="faint">No cell outputs were recorded.</p>}
      {execs.map((x) => (
        <div key={x.seq} className="run-exec">
          <span className={x.status === "ok" ? "pass" : x.status === "error" ? "fail" : "faint"}>{x.status === "ok" ? "✓" : x.status === "error" ? "✗" : "–"}</span>{" "}
          {cellName(x.cell)} <span className="faint mono">{x.duration_ms.toFixed(1)} ms</span>
          {x.outputs.map((o, i) =>
            o.kind === "text" ? (
              <pre key={i} className="run-out">
                {o.text}
              </pre>
            ) : o.kind === "error" ? (
              <pre key={i} className="run-out fail">
                {o.error.name}: {o.error.message}
              </pre>
            ) : o.kind === "value" ? (
              <pre key={i} className="run-out">
                = {o.repr}
              </pre>
            ) : null,
          )}
        </div>
      ))}
    </div>
  );
}

export function actor(r: Run): string {
  const a = r.provenance.actor as unknown as { kind: string; name?: string } | string;
  if (typeof a === "string") return a === "user" ? "you" : a;
  return a.kind === "agent" ? `${a.name ?? "agent"} (agent)` : "you";
}
