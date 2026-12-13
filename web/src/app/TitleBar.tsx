import { BookOpen, Camera, Columns2, Compass, PanelBottom, PanelLeft, Play, Square } from "lucide-react";
import { closePaperPane, openPaperPane, usePapers } from "../papers/papers";
import { interrupt, runDoc, useApp } from "../engine/store";
import { snapshotActiveView } from "./snapshot";

export interface Toggles {
  explorerOpen: boolean;
  setExplorerOpen(f: (v: boolean) => boolean): void;
  viewsOpen: boolean;
  setViewsOpen(f: (v: boolean) => boolean): void;
  bottomOpen: boolean;
  setBottomOpen(f: (v: boolean) => boolean): void;
}

export function TitleBar({ onPalette, toggles }: { onPalette(): void; toggles: Toggles }) {
  const ws = useApp((s) => s.workspace);
  const active = useApp((s) => s.active);
  const doc = useApp((s) => (s.active ? s.open[s.active] : undefined));
  const running = !!doc && Object.values(doc.cells).some((c) => c.status === "running");
  const paperPane = usePapers((s) => s.pane);
  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="traffic-space" data-tauri-drag-region />
      <span className="ws-name">{ws?.name ?? "Theorize"}</span>
      <span className="faint">▾</span>
      <span className="doc-path mono" data-tauri-drag-region>
        {doc?.doc.path ?? ""}
      </span>
      <span className="grow" data-tauri-drag-region />
      <button className="icon-btn" title="Explorer" aria-pressed={toggles.explorerOpen} onClick={() => toggles.setExplorerOpen((v) => !v)}>
        <PanelLeft size={15} />
      </button>
      <button className="icon-btn" title="Bottom panel" aria-pressed={toggles.bottomOpen} onClick={() => toggles.setBottomOpen((v) => !v)}>
        <PanelBottom size={15} />
      </button>
      <button className="icon-btn" title="Paper" aria-label="Paper" aria-pressed={paperPane} onClick={() => (paperPane ? closePaperPane() : void openPaperPane())}>
        <BookOpen size={15} />
      </button>
      <button className="icon-btn" title="View area (⌘\)" aria-pressed={toggles.viewsOpen} onClick={() => toggles.setViewsOpen((v) => !v)}>
        <Columns2 size={15} />
      </button>
      {running ? (
        <button className="btn" onClick={() => active && interrupt(active)} title="Stop (⌘.)">
          <Square size={13} /> Stop
        </button>
      ) : (
        <button className="btn primary" disabled={!active} onClick={() => active && runDoc(active)} title="Run the scratchpad (⌘⇧↵)">
          <Play size={13} /> Run
        </button>
      )}
      <button className="btn ghost" onClick={() => useApp.setState({ exploring: true })} title="Explore: the maths modules, no code">
        <Compass size={13} /> Explore
      </button>
      <button className="btn" onClick={() => void snapshotActiveView()} title="Snapshot (⌘⇧S)">
        <Camera size={13} /> Snapshot
      </button>
      <button className="palette-hint" onClick={onPalette}>
        Search or run a command <span className="kbd">⌘K</span>
      </button>
    </header>
  );
}
