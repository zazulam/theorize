// The view area (product design §6.4): view tabs (or a grid), parameters, inspector.

import { Grid2x2, X } from "lucide-react";
import { useMemo, useState } from "react";
import { engineSource } from "../engine/query";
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

export function OpenView({ v, height, bare }: { v: ViewTab; height?: number; bare?: boolean }) {
  const doc = useApp((s) => s.open[v.doc]);
  const obj = objectByName(doc, v.name);
  const linked = useApp((s) => (s.selection && obj && s.selection.oid === obj.id ? (s.selection.item ?? null) : null));
  const source = useMemo(() => (obj ? engineSource(obj) : null), [obj?.id, obj?.version]); // eslint-disable-line react-hooks/exhaustive-deps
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
        actions={
          obj && obj.views.filter((k) => viewKind(k)).length > 1 ? (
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
          ) : undefined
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
