// The proof map (product design §14.4): the paper's statements as a graph, each below
// what it depends on, coloured by status. Click a statement to pick it, as in the list.

import { useEffect, useMemo, useRef, useState } from "react";
import type { PaperInfo } from "../schema/generated/ts/PaperInfo";
import { focusStatement, heading, usePapers } from "./papers";
import { edgePath, layout, mainStatus, NODE_H, NODE_W, visible, type MapFilter } from "./mapLayout";

const LEGEND: [string, string][] = [
  ["checked", "checked"],
  ["instantiated", "instantiated"],
  ["relied_on", "relied on"],
  ["read", "read"],
  ["none", "not yet"],
];

export function ProofMap({ paper }: { paper: PaperInfo }) {
  const focus = usePapers((s) => s.focus);
  const [filter, setFilter] = useState<Omit<MapFilter, "ancestorsOf">>({ sections: false, equations: true });
  // Show only what one statement rests on: fixed when ticked, so picking an ancestor to
  // read it doesn't change the view.
  const [rootOf, setRootOf] = useState<string | null>(null);
  const [width, setWidth] = useState(480);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth || 480));
    ro.observe(el);
    setWidth(el.clientWidth || 480);
    return () => ro.disconnect();
  }, []);
  const root = rootOf ? paper.statements.find((s) => s.statement.id === rootOf) : undefined;
  const ancestorsOf = root ? root.statement.id : null;
  const shown = useMemo(() => visible(paper.statements, { ...filter, ancestorsOf }), [paper.statements, filter, ancestorsOf]);
  const map = useMemo(() => layout(shown, width), [shown, width]);
  const at = useMemo(() => new Map(map.nodes.map((n) => [n.id, n])), [map]);
  const info = useMemo(() => new Map(paper.statements.map((s) => [s.statement.id, s])), [paper.statements]);
  const near = useMemo(() => {
    if (!focus) return new Set<string>();
    return new Set(map.edges.filter((e) => e.from === focus || e.to === focus).flatMap((e) => [e.from, e.to]));
  }, [map, focus]);

  useEffect(() => {
    if (!focus) return;
    box.current?.querySelector(`[data-node="${CSS.escape(focus)}"]`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [focus]);

  const edges = map.edges.filter((e) => at.has(e.from) && at.has(e.to));
  return (
    <div className="proof-map">
      <div className="proof-map-tools small">
        <label>
          <input type="checkbox" checked={filter.sections} onChange={(e) => setFilter({ ...filter, sections: e.target.checked })} /> Sections
        </label>
        <label>
          <input type="checkbox" checked={filter.equations} onChange={(e) => setFilter({ ...filter, equations: e.target.checked })} /> Equations
        </label>
        <label title={focus || root ? "Show only a statement and what it rests on" : "Pick a statement first"}>
          <input type="checkbox" checked={!!root} disabled={!focus && !root} onChange={(e) => setRootOf(e.target.checked ? focus : null)} />{" "}
          {root ? `What ${heading(root.statement)} rests on` : "What it rests on"}
        </label>
        <span className="grow" />
        <span className="faint">
          {shown.length} statement{shown.length === 1 ? "" : "s"} · {edges.length} dependenc{edges.length === 1 ? "y" : "ies"}
        </span>
      </div>
      <div className="proof-map-scroll" ref={box}>
        {shown.length === 0 ? (
          <p className="faint small pad">{paper.statements.length ? "Nothing to show with these filters." : "No statements yet."}</p>
        ) : (
          <svg width={map.width} height={map.height} role="img" aria-label={`Proof map: ${shown.length} statements, ${edges.length} dependencies`}>
            <defs>
              <marker id="pm-arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
                <path d="M0,0 L8,4 L0,8 z" className="pm-arrow" />
              </marker>
            </defs>
            {edges.map((e) => (
              <path
                key={`${e.from}>${e.to}`}
                className={`pm-edge ${focus && (e.from === focus || e.to === focus) ? "near" : ""} ${info.get(e.to)?.statement.depends_added.includes(e.from) ? "reader" : ""}`}
                d={edgePath(at.get(e.from)!, at.get(e.to)!)}
                markerEnd="url(#pm-arrow)"
                data-edge={`${e.from}>${e.to}`}
              />
            ))}
            {map.nodes.map((n) => {
              const st = info.get(n.id)!;
              const s = st.statement;
              const status = mainStatus(st.statuses) ?? "none";
              const label = heading(s);
              const short = label.length > 15 ? `${label.slice(0, 14)}…` : label;
              return (
                <g
                  key={n.id}
                  className={`pm-node ${status} ${focus === n.id ? "picked" : ""} ${focus && focus !== n.id && !near.has(n.id) ? "dim" : ""}`}
                  data-node={n.id}
                  transform={`translate(${n.x},${n.y})`}
                  role="button"
                  tabIndex={0}
                  aria-label={`${label}${st.statuses.length ? `: ${st.statuses.join(", ").replace(/_/g, " ")}` : ""}`}
                  onClick={() => focusStatement(focus === n.id ? null : n.id)}
                  onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), focusStatement(n.id))}
                >
                  <title>{[label, s.title, st.statuses.join(", ").replace(/_/g, " ")].filter(Boolean).join(" · ")}</title>
                  <rect width={NODE_W} height={NODE_H} rx={6} />
                  <text x={NODE_W / 2} y={NODE_H / 2 + 4} textAnchor="middle">
                    {short}
                  </text>
                </g>
              );
            })}
          </svg>
        )}
      </div>
      <div className="proof-map-legend small">
        {LEGEND.map(([k, w]) => (
          <span key={k} className={`pm-key ${k}`}>
            <i /> {w}
          </span>
        ))}
        <span className="faint">· arrows point to what depends on a statement</span>
      </div>
    </div>
  );
}
