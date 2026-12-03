// The view area (product design §6.4): view tabs (or a grid), parameters, inspector.

import { Grid2x2, MoreHorizontal, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { copyViewImage, cursorByte, freezeView } from "./figures";
import { engineSource, siblingsOf } from "../engine/query";
import { OverlayMenuItems } from "../views/dynamics/overlays";
import type { Sibling } from "../views/types";
import { closeView, objectByName, runDoc, select, setViewKind, setViewState, useApp, type ViewTab } from "../engine/store";
import { viewKind } from "../views/registry";
import { Inspector } from "../inspector/Inspector";
import { Params } from "../params/Params";
import { viewTitle } from "../views/registry";
import { ViewHost } from "../views/ViewHost";
import { Splitter } from "./Workspace";

export function ViewArea() {
  const views = useApp((s) => s.views);
  const activeView = useApp((s) => s.activeView);
  const [grid, setGrid] = useState(false);
  const [paneH, setPaneH] = useState(0.58);
  const shown = grid ? views : views.filter((v) => v.id === activeView);
  return (
    <section className="view-area" aria-label="Views">
      <div className="tabs view-tabs" role="tablist">
        {views.map((v) => (
          <div key={v.id} role="tab" aria-selected={v.id === activeView} className={`tab ${v.id === activeView ? "on" : ""}`} onClick={() => useApp.setState({ activeView: v.id })}>
            <span className="math">{viewTitle(v.kind, v.name)}</span>
            <button
              className="tab-x"
              aria-label="Close view"
              onClick={(e) => {
                e.stopPropagation();
                closeView(v.id);
              }}
            >
              <X size={12} />
            </button>
          </div>
        ))}
        <span className="grow" />
        <button className={`icon-btn ${grid ? "active" : ""}`} title="Grid" onClick={() => setGrid((g) => !g)}>
          <Grid2x2 size={15} />
        </button>
      </div>
      <div className="view-pane" style={{ height: `${paneH * 100}%` }}>
        {views.length === 0 ? (
          <div className="view-placeholder muted">
            Views of your objects appear here. Run a cell, or click an object chip.
          </div>
        ) : (
          <div className={grid ? "view-grid" : "view-single"}>
            {shown.map((v) => (
              <OpenView key={v.id} v={v} />
            ))}
          </div>
        )}
      </div>
      <Splitter axis="y" onDrag={(dy) => setPaneH((h) => Math.max(0.25, Math.min(0.85, h + dy / window.innerHeight)))} />
      <div className="side-panels">
        <Params />
        <Inspector />
      </div>
    </section>
  );
}

/** ⋯ on a view in the view area: Freeze as figure (at the cursor), Copy as snapshot. */
function ViewMenu({ v, ready, others }: { v: ViewTab; ready: boolean; others: Sibling[] | undefined }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!open) return;
    const h = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener("mousedown", h);
    return () => window.removeEventListener("mousedown", h);
  }, [open]);
  const el = () => ref.current?.closest<HTMLElement>(".view") ?? null;
  return (
    <span className="embed-menu-wrap" ref={ref}>
      <button className="icon-btn" title="More" aria-label="More" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        <MoreHorizontal size={15} />
      </button>
      {open && (
        <div className="embed-menu card" role="menu">
          <button
            role="menuitem"
            disabled={!ready}
            title="Keep this picture in the scratchpad, at the cursor, with a caption"
            onClick={async () => {
              setOpen(false);
              const at = await cursorByte(v.doc);
              await freezeView({ doc: v.doc, view: null, object: v.name, kind: v.kind, state: v.state, el: el(), at });
            }}
          >
            Freeze as figure
          </button>
          <button role="menuitem" disabled={!ready} onClick={() => (setOpen(false), void copyViewImage(el()))}>
            Copy as snapshot
          </button>
          {v.kind === "plot" && <OverlayMenuItems others={others} name={v.name} state={v.state} onChange={(overlay) => setViewState(v.id, { overlay })} />}
        </div>
      )}
    </span>
  );
}

export function OpenView({ v, height, bare }: { v: ViewTab; height?: number; bare?: boolean }) {
  const doc = useApp((s) => s.open[v.doc]);
  const obj = objectByName(doc, v.name);
  const linked = useApp((s) => (s.selection && obj && s.selection.oid === obj.id ? (s.selection.item ?? null) : null));
  const source = useMemo(() => (obj ? engineSource(obj) : null), [obj?.id, obj?.version]); // eslint-disable-line react-hooks/exhaustive-deps
  const others = useMemo(() => (doc ? siblingsOf(doc.objects) : undefined), [doc?.objects]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className="open-view" data-view-id={v.id} onMouseDown={() => useApp.setState({ activeView: v.id })}>
      <ViewHost
        kind={v.kind}
        name={v.name}
        object={obj ? { name: v.name, type: obj.type, summary: obj.summary, latex: obj.latex, facts: obj.facts, views: obj.views, queries: obj.queries } : undefined}
        source={source}
        state={v.state}
        setState={(p) => setViewState(v.id, p)}
        select={(item) => (obj ? select(item ? { oid: obj.id, doc: v.doc, item } : { oid: obj.id, doc: v.doc }) : undefined)}
        setCursor={(c) => useApp.setState({ cursor: c })}
        height={height}
        bare={bare}
        linked={linked}
        others={others}
        actions={
          <>
            {obj && obj.views.filter((k) => viewKind(k)).length > 1 ? (
              <select
                className="field show-as"
                aria-label="Show as"
                title="Show as…"
                value={v.kind}
                onChange={(e) => setViewKind(v.id, e.target.value)}
              >
                {obj.views
                  .filter((k) => viewKind(k))
                  .map((k) => (
                    <option key={k} value={k}>
                      {viewKind(k)?.title ?? k}
                    </option>
                  ))}
              </select>
            ) : null}
            {!bare && <ViewMenu v={v} ready={!!obj && !!viewKind(v.kind)} others={others} />}
          </>
        }
        emptyAction={
          <button className="btn" onClick={() => runDoc(v.doc)}>
            Run the scratchpad
          </button>
        }
      />
    </div>
  );
}
