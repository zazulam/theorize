// The scratchpad editor (product design §6.3): one CodeMirror view showing the active
// scratchpad, live-rendered, kept in step with the engine by `DocSync` (sync.ts).

import { autocompletion, closeBrackets, closeBracketsKeymap, completionKeymap } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, indentOnInput } from "@codemirror/language";
import { highlightSelectionMatches, searchKeymap } from "@codemirror/search";
import { EditorSelection, EditorState, Prec } from "@codemirror/state";
import { drawSelection, dropCursor, EditorView, keymap, rectangularSelection } from "@codemirror/view";
import { useEffect, useRef } from "react";
import { lessonAt, quizInfo, useLessons } from "../engine/lessons";
import { interrupt, registerEditor, useApp, type DocId, type DocState } from "../engine/store";
import { scanBlocks } from "./blocks";
import { thCompletion, thHover } from "./thref";
import { dropObjects, insertMenu, runCellAt, scratchpadKeymap, staleTracker } from "./commands";
import { scratchpadDecorations } from "./decorations";
import { anchorClicks } from "../papers/anchors";
import { placedField } from "./proposals";
import { proposalKeymap, proposals } from "./proposals";
import { cellGutter } from "./gutter";
import { codeHighlight, scratchpadLanguage } from "./language";
import { ensureShorthand } from "./math";
import { blocksField, liveField, liveFor, setLive, type Diag, type DocHeader, type QuizLive } from "./state";
import { dropSync, flushEditor, remote, syncFor } from "./sync";
import "./editor.css";

export { flushEditor } from "./sync";

// Runs and saves started outside the editor send its unsent edits first.
registerEditor(flushEditor, dropSync);

const scrollPos = new Map<DocId, number>();

function createState(doc: DocId, text: string): EditorState {
  const probe = EditorState.create({ doc: text });
  const front = scanBlocks(probe.doc).front;
  const start = front ? Math.min(probe.doc.length, front.to + 1) : 0;
  return EditorState.create({
    doc: text,
    selection: EditorSelection.cursor(start),
    extensions: [
      liveFor(doc),
      blocksField,
      Prec.high(scratchpadKeymap),
      Prec.high(proposalKeymap),
      history(),
      drawSelection(),
      dropCursor(),
      rectangularSelection(),
      indentOnInput(),
      bracketMatching(),
      closeBrackets(),
      highlightSelectionMatches(),
      EditorView.lineWrapping,
      scratchpadLanguage(),
      codeHighlight,
      scratchpadDecorations,
      anchorClicks,
      proposals,
      cellGutter(
        (view, pos) => void runCellAt(view, pos, false),
        (view) => void interrupt(view.state.field(liveField).doc),
      ),
      autocompletion({ override: [insertMenu, thCompletion], icons: false }),
      thHover,
      keymap.of([...closeBracketsKeymap, ...completionKeymap, ...defaultKeymap, ...historyKeymap, ...searchKeymap, indentWithTab]),
      dropObjects,
      staleTracker,
      EditorView.editorAttributes.compute([liveField], (s) => ({ class: s.field(liveField).source ? "cm-source-mode" : "cm-live-mode" })),
      EditorView.focusChangeEffect.of((_s, focusing) => setLive.of({ focused: focusing })),
      EditorView.contentAttributes.of({ "aria-label": "Scratchpad", spellcheck: "true" }),
      // Local edits go to the engine (engine-originated ones are annotated `remote`).
      EditorView.updateListener.of((u) => {
        if (!u.docChanged) return;
        const sync = syncFor(u.state.field(liveField).doc);
        if (!sync) return;
        for (const tr of u.transactions) if (tr.docChanged && !tr.annotation(remote)) sync.local_(tr.changes);
      }),
    ],
  });
}

/** What the editor shows from the store, for one document. */
function pushLive(view: EditorView, d: DocState) {
  const sync = syncFor(d.doc.id);
  const viewStates: Record<string, Record<string, unknown>> = {};
  for (const b of d.doc.blocks) if (b.kind === "view" && b.state && typeof b.state === "object") viewStates[b.id] = b.state as Record<string, unknown>;
  let diagnostics: Diag[] = [];
  if (sync && d.diagnostics.length) {
    const withRange = d.diagnostics.filter((x) => x.range);
    const pos = sync.toEditor(withRange.flatMap((x) => [x.range!.start, x.range!.end]));
    diagnostics = withRange.map((x, i) => ({ from: pos[2 * i], to: pos[2 * i + 1], severity: x.severity, message: x.message }));
  }
  const proposals = useApp
    .getState()
    .proposals.filter((p) => p.doc === d.doc.id && (p.status === "open" || p.status === "stale"))
    .sort((a, b) => a.created.localeCompare(b.created));
  view.dispatch({ effects: setLive.of({ cells: d.cells, checks: d.checks, viewStates, diagnostics, proposals, ...lessonLive(d) }) });
}

/** Quiz mode and the header card, for a quiz or a lesson. */
export function lessonLive(d: DocState): { header: DocHeader | null; quiz: QuizLive | null } {
  const info = quizInfo(d, useLessons.getState().quizzes[d.doc.id]);
  if (info) {
    const marks = info.phase === "marked" && info.last ? Object.fromEntries(info.last.questions.map((q) => [q.id, q.status])) : null;
    return { header: { kind: "quiz" }, quiz: { phase: info.phase, submitted: info.attempts.length > 0, marks } };
  }
  const l = lessonAt(d.doc.path);
  return { header: l ? { kind: "lesson", path: l.path, title: l.title } : null, quiz: null };
}

export function Editor() {
  const active = useApp((s) => s.active);
  const has = useApp((s) => !!(s.active && s.open[s.active]));
  // A past run open in its place (explorer/RunViewer): the editor stays, hidden.
  const hidden = useApp((s) => !!s.viewingRun && s.viewingRun.doc === s.active);
  const host = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);

  useEffect(() => {
    ensureShorthand(() => {
      const v = viewRef.current;
      if (v) v.dispatch({ effects: setLive.of({ mathEpoch: Date.now() }) });
    });
    return () => {
      viewRef.current?.destroy();
      viewRef.current = null;
    };
  }, []);

  useEffect(() => {
    if (!active || !has || !host.current) return;
    const sync = syncFor(active);
    if (!sync) return;
    const state = sync.state ?? createState(active, sync.text.toString());
    let view = viewRef.current;
    if (!view) {
      view = new EditorView({ state, parent: host.current });
      viewRef.current = view;
    } else {
      if (view.dom.parentElement !== host.current) host.current.appendChild(view.dom);
      view.setState(state);
    }
    sync.view = view;
    sync.state = null;
    if (import.meta.env.DEV) (window as unknown as { __editor?: EditorView }).__editor = view;
    const v = view;
    pushLive(v, useApp.getState().open[active]);
    const top = scrollPos.get(active);
    if (top !== undefined) requestAnimationFrame(() => (v.scrollDOM.scrollTop = top));
    let prev = useApp.getState().open[active];
    let prevProposals = useApp.getState().proposals;
    const unsub = useApp.subscribe((s) => {
      const d = s.open[active];
      if (!d || (d === prev && s.proposals === prevProposals)) return;
      const changed =
        s.proposals !== prevProposals || d.cells !== prev?.cells || d.checks !== prev?.checks || d.doc.blocks !== prev?.doc.blocks || d.diagnostics !== prev?.diagnostics;
      prev = d;
      prevProposals = s.proposals;
      if (changed && sync.view === v) pushLive(v, d);
    });
    // Quiz attempts and the courses list decide quiz mode and the header card.
    const unsubLessons = useLessons.subscribe((s, p) => {
      const d = useApp.getState().open[active];
      if (d && (s.courses !== p.courses || s.quizzes !== p.quizzes) && sync.view === v) pushLive(v, d);
    });
    return () => {
      unsub();
      unsubLessons();
      scrollPos.set(active, v.scrollDOM.scrollTop);
      if (sync.view === v) {
        sync.state = v.state;
        sync.view = null;
      }
    };
  }, [active, has]);

  // "Review ›" on a proposal card: scroll to the proposal's first change.
  useEffect(() => {
    const onReveal = (ev: Event) => {
      const { proposal } = (ev as CustomEvent<{ proposal: string; doc: string }>).detail;
      let tries = 0;
      const attempt = () => {
        const v = viewRef.current;
        const pp = v?.state.field(placedField, false)?.find((x) => x.p.id === proposal);
        const at = pp?.hunks[0]?.from;
        if (v && at !== undefined) {
          v.dispatch({ selection: { anchor: at }, effects: EditorView.scrollIntoView(at, { y: "center" }) });
          v.focus();
        } else if (++tries < 20) setTimeout(attempt, 100);
      };
      attempt();
    };
    window.addEventListener("theorize:reveal-proposal", onReveal);
    return () => window.removeEventListener("theorize:reveal-proposal", onReveal);
  }, []);

  // A citation picked in the paper pane: scroll to it (a byte offset in the scratchpad).
  useEffect(() => {
    const onReveal = (ev: Event) => {
      const { doc, at } = (ev as CustomEvent<{ doc: string; at: number }>).detail;
      let tries = 0;
      const attempt = () => {
        const v = viewRef.current;
        const sync = syncFor(doc);
        if (v && sync && v.state.field(liveField).doc === doc) {
          const pos = Math.min(v.state.doc.length, sync.toEditor([at])[0]);
          v.dispatch({ selection: { anchor: pos }, effects: EditorView.scrollIntoView(pos, { y: "center" }) });
          v.focus();
        } else if (++tries < 30) setTimeout(attempt, 100);
      };
      attempt();
    };
    window.addEventListener("theorize:reveal-at", onReveal);
    return () => window.removeEventListener("theorize:reveal-at", onReveal);
  }, []);

  if (!active || !has) return <div className="editor-empty muted">Open a scratchpad from the explorer, or press ⌘N.</div>;
  return <div className="editor-host" ref={host} style={hidden ? { display: "none" } : undefined} />;
}
