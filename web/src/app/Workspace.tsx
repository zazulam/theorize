// A workspace window (product design §5.1): title bar; explorer | editor | views
// (+ params + inspector); bottom panel; status bar.

import { InkReview } from "../editor/InkReview";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Editor } from "../editor/Editor";
import { AgentPanel } from "../agents/AgentPanel";
import { setPanelOpen, useAgents } from "../engine/agents";
import { useLessons } from "../engine/lessons";
import { Explorer } from "../explorer/Explorer";
import { RunViewer } from "../explorer/RunViewer";
import { createDoc, dismissToast, runDoc, toast, useApp } from "../engine/store";
import { Explore, scratchpadFor } from "../explore/Explore";
import { connect } from "./connect";
import { BottomPanel } from "./BottomPanel";
import { ExportSheet } from "./ExportSheet";
import { CoursesSheet } from "./CoursesSheet";
import { LibrariesSheet } from "./LibrariesSheet";
import { SettingsSheet } from "./SettingsSheet";
import { PaperPane } from "../papers/PaperPane";
import { PapersSheet } from "../papers/PapersSheet";
import { usePapers } from "../papers/papers";
import { Palette, usePalette } from "./Palette";
import { PythonSetup } from "./PythonSetup";
import { StatusBar } from "./StatusBar";
import { TitleBar } from "./TitleBar";
import { ViewArea } from "./ViewArea";
import { EditorTabs } from "./EditorTabs";
import { useShortcuts } from "./shortcuts";
import "./layout.css";

export function Workspace({ onDisconnect }: { onDisconnect?: () => void }) {
  const connected = useApp((s) => s.connected);
  const [error, setError] = useState<string | null>(null);
  const started = useRef(false);
  useEffect(() => {
    if (started.current) return;
    started.current = true;
    connect()
      .then(async () => {
        // Open the first scratchpad (or the one named in ?doc=).
        const q = new URLSearchParams(location.search).get("doc");
        const docs = useApp.getState().docs;
        const first = docs.find((d) => d.path === q) ?? docs[0];
        if (first) {
          const { openDoc } = await import("../engine/store");
          await openDoc(first.id);
        }
      })
      .catch((e: Error) => setError(e.message));
  }, []);
  if (error)
    return (
      <div className="fatal">
        <h2 className="math">Can’t reach the engine</h2>
        <p className="muted">{error}</p>
        {onDisconnect && (
          <button className="btn" onClick={onDisconnect}>
            Back
          </button>
        )}
      </div>
    );
  if (!connected) return <div className="fatal muted">Connecting…</div>;
  return <ShellOrExplore />;
}

function ShellOrExplore() {
  const exploring = useApp((s) => s.exploring);
  if (!exploring) return <Shell />;
  return (
    <Explore
      onBack={() => useApp.setState({ exploring: false })}
      onOpenAsScratchpad={(x) => {
        const slug = x.title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
        const path = `scratch/${slug}-${Date.now().toString(36).slice(-4)}.md`;
        createDoc(path, scratchpadFor(x))
          .then((id) => {
            useApp.setState({ exploring: false });
            // Native cells only: safe to run at once, so the view is live.
            return runDoc(id);
          })
          .catch((e: Error) => toast(e.message, "error"));
      }}
    />
  );
}

function Shell() {
  const palette = usePalette();
  useShortcuts(palette.open);
  const [explorerW, setExplorerW] = usePersisted("layout.explorer", 240);
  const [viewW, setViewW] = usePersisted("layout.views", 0.42);
  const [agentW, setAgentW] = usePersisted("layout.agent", 360);
  const agentOpen = useAgents((s) => s.panelOpen);
  const [bottomOpen, setBottomOpen] = useState(false);
  const [explorerOpen, setExplorerOpen] = useState(true);
  const [viewsOpen, setViewsOpen] = useState(true);
  const toggles = { explorerOpen, setExplorerOpen, viewsOpen, setViewsOpen, bottomOpen, setBottomOpen };
  // The paper pane takes the view column; opening it (from an anchor, say) shows the column.
  const paperPane = usePapers((s) => s.pane);
  useEffect(() => {
    if (paperPane) setViewsOpen(true);
  }, [paperPane]);
  // "Open Lessons panel" expands the explorer (the Lessons section opens itself).
  const lessonsFocus = useLessons((s) => s.focus);
  useEffect(() => {
    if (lessonsFocus) setExplorerOpen(true);
  }, [lessonsFocus]);
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === "\\") {
        e.preventDefault();
        setViewsOpen((v) => !v);
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "i") {
        e.preventDefault();
        setPanelOpen(!useAgents.getState().panelOpen);
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);
  return (
    <div className="shell">
      <TitleBar onPalette={palette.open} toggles={toggles} />
      <div
        className="main"
        style={{
          // The editor and views share what's left after the fixed columns, in the
          // remembered ratio, so the agent panel never pushes the window wider.
          gridTemplateColumns: `${explorerOpen ? explorerW : 44}px 1px minmax(360px, 1fr) ${viewsOpen ? `1px minmax(0, ${(viewW / (1 - viewW)).toFixed(3)}fr)` : "0 0"} 1px ${agentOpen ? agentW : 40}px`,
        }}
      >
        <Explorer collapsed={!explorerOpen} onExpand={() => setExplorerOpen(true)} />
        <Splitter axis="x" onDrag={(dx) => setExplorerW((w) => Math.max(180, Math.min(420, w + dx)))} />
        <section className="editor-col" aria-label="Editor">
          <EditorTabs />
          <InkReview />
          <Editor />
          <RunViewer />
        </section>
        {viewsOpen && (
          <>
            <Splitter axis="x" onDrag={(dx) => setViewW((w) => Math.max(0.25, Math.min(0.65, w - dx / window.innerWidth)))} />
            {paperPane ? <PaperPane /> : <ViewArea />}
          </>
        )}
        {!viewsOpen && (
          <>
            <span />
            <span />
          </>
        )}
        {agentOpen ? <Splitter axis="x" onDrag={(dx) => setAgentW((w) => Math.max(280, Math.min(600, w - dx)))} /> : <span className="splitter" />}
        <AgentPanel />
      </div>
      <BottomPanel open={bottomOpen} setOpen={setBottomOpen} />
      <StatusBar />
      <Palette {...palette} />
      <ExportSheet />
      <CoursesSheet />
      <LibrariesSheet />
      <PapersSheet />
      <SettingsSheet />
      <PythonSetup />
      <Toasts />
    </div>
  );
}

function Toasts() {
  const toasts = useApp((s) => s.toasts);
  return (
    <div className="toasts" role="status">
      {toasts.map((t) => (
        <div key={t.id} className={`toast card ${t.kind}`}>
          <span>{t.text}</span>
          {t.action && (
            <button
              className="btn ghost toast-action"
              onClick={() => {
                t.action!.run();
                dismissToast(t.id);
              }}
            >
              {t.action.label}
            </button>
          )}
        </div>
      ))}
    </div>
  );
}

export function Splitter({ axis, onDrag }: { axis: "x" | "y"; onDrag(d: number): void }): ReactNode {
  return (
    <div
      className={`splitter splitter-${axis}`}
      role="separator"
      aria-orientation={axis === "x" ? "vertical" : "horizontal"}
      onPointerDown={(e) => {
        const el = e.currentTarget;
        el.setPointerCapture(e.pointerId);
        let last = axis === "x" ? e.clientX : e.clientY;
        const move = (ev: PointerEvent) => {
          const p = axis === "x" ? ev.clientX : ev.clientY;
          onDrag(p - last);
          last = p;
        };
        const up = () => {
          el.removeEventListener("pointermove", move);
          el.removeEventListener("pointerup", up);
        };
        el.addEventListener("pointermove", move);
        el.addEventListener("pointerup", up);
      }}
    />
  );
}

function usePersisted<T>(key: string, init: T): [T, (f: (v: T) => T) => void] {
  const [v, setV] = useState<T>(() => {
    try {
      const s = localStorage.getItem(key);
      return s ? (JSON.parse(s) as T) : init;
    } catch {
      return init;
    }
  });
  return [
    v,
    (f) =>
      setV((old) => {
        const n = f(old);
        localStorage.setItem(key, JSON.stringify(n));
        return n;
      }),
  ];
}
