// One tree of an ensemble as a top-down node-link diagram: splits read `feature < threshold`
// (the left branch is the condition holding), leaves show their value, box opacity and edge
// width follow the cover (training rows reaching the node). Trees deeper than `depth` are
// collapsed below it (click a collapsed node to open it). With `row`, the path that row takes
// is highlighted. The tree index follows the round scrubbed in the ensemble view.

import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "../../engine/query";
import type { SelectedItem, ViewProps } from "../types";
import { useRedraw } from "../dynamics/hooks";
import { alpha, drawCard, fmt, haloText, prepCanvas, themeColours } from "../dynamics/lib";
import { NumField, ViewFrame } from "../dynamics/ui";
import { Chip, Stepper, fitText, intState, linkedRound, linkedRow, mapContrib, rowSet, signColour, useSummary, useTop, type Contrib, type TreeNode } from "./ensemble";
import { Sep } from "./ui";
import "./ml.css";

interface TreeData {
  index: number;
  count: number;
  nodes: TreeNode[];
  features: string[];
  value: string;
}

interface Placed {
  id: number;
  depth: number;
  x: number;
  y: number;
  /** A split whose children are hidden. */
  collapsed: boolean;
  /** Nodes below it (collapsed only). */
  hidden: number;
  parent: number | null;
  left: boolean;
}

const PAD = { l: 16, r: 16, b: 34 };
const NONE = new Set<number>();

/** The condition of a split node. */
function cond(n: TreeNode, names: string[], sig = 4): [string, string] {
  const f = n.feature !== null ? (names[n.feature] ?? `x${n.feature}`) : "?";
  return [f, `${n.op === "<" ? "<" : "≤"} ${fmt(n.threshold ?? NaN, sig)}`];
}

export function TreeView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, select, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const canvas = useRef<HTMLCanvasElement>(null);
  const hit = useRef<HTMLDivElement>(null);
  const S = useSummary(source).data;

  // the tree: stepped here, or following the round scrubbed in the ensemble view
  const lr = linkedRound(p.linked);
  const [follow, setFollow] = useState<number | null>(null);
  const lastLr = useRef(lr);
  useEffect(() => {
    if (lr !== null && lr !== lastLr.current) setFollow(lr - 1);
    lastLr.current = lr;
  }, [lr]);
  const stIndex = state.index === undefined || state.index === null ? null : intState(state.index, 0);
  const wanted = follow ?? stIndex ?? (lr !== null ? lr - 1 : 0);
  const cls = Math.max(0, intState(state.class, 0));
  const depthLimit = Math.max(1, Math.min(30, intState(state.depth, 4)));
  const lrow = linkedRow(p.linked);
  const stRow = state.row === undefined || state.row === null || state.row === "" ? null : intState(state.row, 0);
  const row = stRow ?? lrow;

  const q = useQuery<TreeData>(source, "ensemble.tree", { index: Math.max(0, wanted), class: cls }, {}, (a) => {
    const d = a.payload;
    return {
      index: Number(d.index ?? 0),
      count: Number(d.count ?? 0),
      nodes: (d.nodes ?? []) as TreeNode[],
      features: ((d.features ?? []) as unknown[]).map(String),
      value: String(d.value ?? "value"),
    };
  });
  const canPath = object.queries.includes("ensemble.contrib");
  const rowQ = useQuery<Contrib>(source, row !== null && canPath ? "ensemble.contrib" : null, { row: row ?? 0 }, {}, (a) => mapContrib(a.payload));
  const T = q.data;
  const index = T?.index ?? Math.max(0, wanted);
  const count = T?.count ?? S?.trees ?? 0;

  // nodes opened (or closed) by clicking, per tree
  const [toggled, setToggled] = useState<{ tree: number; ids: Set<number> }>({ tree: -1, ids: new Set() });
  const flips = useMemo(() => (toggled.tree === index ? toggled.ids : NONE), [toggled, index]);
  const flip = (id: number) =>
    setToggled(() => {
      const ids = new Set(flips);
      if (ids.has(id)) ids.delete(id);
      else ids.add(id);
      return { tree: index, ids };
    });

  // the row's path through the tree
  const path = useMemo(() => {
    const out = new Set<number>();
    const x = rowQ.data?.x;
    if (!T || !T.nodes.length || row === null || !x) return out;
    let n: TreeNode | undefined = T.nodes[0];
    for (let guard = 0; n && guard < 1000; guard++) {
      out.add(n.id);
      if (n.feature === null || n.left === null || n.right === null) break;
      const v: number = x[n.feature];
      const goLeft: boolean = n.op === "<" ? v < (n.threshold ?? 0) : v <= (n.threshold ?? 0);
      n = T.nodes[goLeft ? n.left : n.right];
    }
    return out;
  }, [T, rowQ.data, row]);
  const pathLeaf = useMemo(() => {
    if (!T || !path.size) return null;
    for (const id of path) {
      const n = T.nodes[id];
      if (n && n.feature === null) return n;
    }
    return null;
  }, [T, path]);

  // layout: a tidy tree (leaves in order, parents centred over their children)
  const layout = useMemo(() => {
    const placed: Placed[] = [];
    if (!T || !T.nodes.length) return { placed, slots: 0, levels: 0, total: 0, leaves: 0, depth: 0 };
    const nodes = T.nodes;
    const size = (id: number): number => {
      const n = nodes[id];
      if (!n || n.feature === null || n.left === null || n.right === null) return 1;
      return 1 + size(n.left) + size(n.right);
    };
    let slot = 0,
      levels = 0,
      leaves = 0,
      depth = 0;
    const walk = (id: number, d: number, parent: number | null, left: boolean): number => {
      const n = nodes[id];
      const split = !!n && n.feature !== null && n.left !== null && n.right !== null;
      const open = split && ((d < depthLimit) !== flips.has(id) || path.has(nodes[n.left!]?.id ?? -1) || path.has(nodes[n.right!]?.id ?? -1));
      levels = Math.max(levels, d);
      const me: Placed = { id, depth: d, x: 0, y: d, collapsed: split && !open, hidden: split && !open ? size(id) - 1 : 0, parent, left };
      placed.push(me);
      if (open) {
        const a = walk(n.left!, d + 1, id, true);
        const b = walk(n.right!, d + 1, id, false);
        me.x = (a + b) / 2;
      } else {
        me.x = slot++;
      }
      return me.x;
    };
    walk(0, 0, null, true);
    const deep = (id: number, d: number): void => {
      const n = nodes[id];
      if (!n) return;
      depth = Math.max(depth, d);
      if (n.feature === null || n.left === null || n.right === null) {
        leaves++;
        return;
      }
      deep(n.left, d + 1);
      deep(n.right, d + 1);
    };
    deep(0, 0);
    return { placed, slots: slot, levels, total: nodes.length, leaves, depth };
  }, [T, depthLimit, flips, path]);

  // geometry: slot width from the labels; pan when the tree is wider (or taller) than the view
  const tools = (
    <>
      <Stepper label="tree" onPrev={() => step(index - 1)} onNext={() => step(index + 1)} prevDisabled={index <= 0} nextDisabled={count > 0 && index >= count - 1}>
        <NumField label="tree" value={index} width={44} title={`Tree index (0–${Math.max(0, count - 1)})`} onCommit={(v) => step(v)} />
      </Stepper>
      <span className="ens-of">of {count.toLocaleString()}</span>
      <Sep />
      <NumField label="depth" value={depthLimit} width={30} title="Show the tree to this depth; deeper parts are collapsed (click a collapsed node to open it)" onCommit={(v) => setState({ depth: Math.max(1, Math.min(30, Math.round(v))) })} />
      {canPath && (
        <>
          <Sep />
          <NumField
            label="row"
            value={row ?? NaN}
            format={(v) => (Number.isFinite(v) ? String(v) : "")}
            parse={(s) => (s.trim() === "" ? -1 : Number(s))}
            width={44}
            title={`A ${rowSet(S)} row whose path to highlight (empty for none)`}
            onCommit={(v) => setRowState(v < 0 ? null : Math.round(v))}
          />
          {row !== null && (
            <button type="button" className="dyn-tool ens-clear" title="Clear the row" aria-label="Clear the row" onClick={() => setRowState(null)}>
              ×
            </button>
          )}
        </>
      )}
      {S && S.classes > 2 && (
        <>
          <Sep />
          <NumField label="class" value={cls} width={30} title={`Class (0–${S.classes - 1}): boosting grows one tree per class per round`} onCommit={(v) => setState({ class: Math.max(0, Math.min(S.classes - 1, Math.round(v))) })} />
        </>
      )}
    </>
  );
  const boosting = S?.kind === "gradient boosting" || S?.kind === "boosting";
  const chips = T && (
    <>
      {boosting && <Chip label="round" value={String(index + 1)} title="Gradient boosting adds one tree per round" />}
      <span className="ml-chip" title={`Leaf values: ${T.value}`}>
        <b>{layout.total}</b> nodes · <b>{layout.leaves}</b> leaves · depth <b>{layout.depth}</b>
      </span>
      {row !== null && pathLeaf && (
        <span className="ml-chip ens-path" title={`The path of ${rowSet(S)} row ${row}`}>
          <i className="ml-swatch" style={{ background: t.warn }} />
          row {row} → <b>{fmt(pathLeaf.value, 4)}</b>
        </span>
      )}
    </>
  );
  const { top, el: topEl } = useTop(tools, chips);

  const [pan, setPan] = useState<{ tree: number; x: number; y: number }>({ tree: -1, x: 0, y: 0 });
  const plotW = Math.max(40, w - PAD.l - PAD.r);
  const plotH = Math.max(40, h - top - PAD.b - 4);
  const geom = useMemo(() => {
    const c = document.createElement("canvas").getContext("2d")!;
    const names = T?.features ?? [];
    c.font = `12px ${t.fontMono}`;
    let one = 60,
      two = 40;
    for (const pl of layout.placed) {
      const n = T!.nodes[pl.id];
      if (!n) continue;
      if (n.feature !== null && n.left !== null) {
        const [f, cnd] = cond(n, names);
        one = Math.max(one, c.measureText(`${f} ${cnd}`).width + 16);
        two = Math.max(two, Math.min(130, c.measureText(f).width + 14), c.measureText(cnd).width + 14);
      } else two = Math.max(two, c.measureText(fmt(n.value, 3)).width + 14);
    }
    const slots = Math.max(1, layout.slots);
    const avail = plotW / slots;
    // one line when there is room, two lines, then two small lines; else pan
    const mode: "wide" | "compact" | "tiny" = avail >= one + 10 ? "wide" : avail >= Math.min(two, 130) + 10 || avail < 50 ? "compact" : "tiny";
    const boxW = mode === "wide" ? one : mode === "compact" ? Math.min(two, 130) : Math.max(44, avail - 6);
    const slotW = Math.max(avail, boxW + 6);
    const boxH = mode === "wide" ? 24 : mode === "compact" ? 34 : 30;
    const levelH = Math.max(boxH + 14, Math.min(92, (plotH - boxH) / Math.max(1, layout.levels) + 0.001));
    const width = slotW * slots;
    const height = levelH * layout.levels + boxH + 16;
    return { mode, boxW, boxH, slotW, levelH, width, height };
  }, [T, layout, plotW, plotH, t.fontMono]);
  const maxPan = { x: Math.max(0, geom.width - plotW), y: Math.max(0, geom.height - plotH) };
  // when the tree is wider than the view, start centred on the row's leaf (or the root)
  const focus = useMemo(() => {
    let best: Placed | null = null;
    for (const pl of layout.placed) if (path.has(pl.id) && (!best || pl.depth > best.depth)) best = pl;
    return best ?? layout.placed[0] ?? null;
  }, [layout, path]);
  const home = { x: focus ? (focus.x + 0.5) * geom.slotW - plotW / 2 : 0, y: 0 };
  const raw = pan.tree === index ? pan : home;
  const off = { x: Math.max(0, Math.min(maxPan.x, raw.x)), y: Math.max(0, Math.min(maxPan.y, raw.y)) };
  const ox = PAD.l + (geom.width < plotW ? (plotW - geom.width) / 2 : -off.x);
  const oy = top + 4 + (geom.height < plotH ? 0 : -off.y);
  const at = (pl: Placed): [number, number] => [ox + (pl.x + 0.5) * geom.slotW, oy + pl.y * geom.levelH + geom.boxH / 2];

  const rootCover = (T?.nodes[0]?.cover ?? 0) || 1;
  const leafMax = useMemo(() => {
    let m = 0;
    for (const n of T?.nodes ?? []) if (n.feature === null) m = Math.max(m, Math.abs(n.value));
    return m || 1;
  }, [T]);
  const hover = useRef<number>(-1);
  const sel = typeof state.node === "number" ? (state.node as number) : -1;

  const nodeAt = (X: number, Y: number): Placed | null => {
    for (const pl of layout.placed) {
      const [cx, cy] = at(pl);
      if (Math.abs(X - cx) <= geom.boxW / 2 + 2 && Math.abs(Y - cy) <= geom.boxH / 2 + 2) return pl;
    }
    return null;
  };

  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!T || !layout.placed.length) return;
    const names = T.features;
    const byId = new Map(layout.placed.map((pl) => [pl.id, pl]));
    c.save();
    c.beginPath();
    c.rect(0, top - 2, w, h - top - PAD.b + 6);
    c.clip();
    // edges (width by cover), path edges on top
    const edges = (onPath: boolean) => {
      for (const pl of layout.placed) {
        if (pl.parent === null) continue;
        const par = byId.get(pl.parent)!;
        const on = path.has(pl.id) && path.has(pl.parent);
        if (on !== onPath) continue;
        const [x0, y0] = at(par),
          [x1, y1] = at(pl);
        const cov = T.nodes[pl.id]?.cover ?? null;
        const wd = cov !== null ? 1 + 6 * Math.sqrt(Math.max(0, cov) / rootCover) : 1.5;
        c.beginPath();
        c.moveTo(x0, y0 + geom.boxH / 2);
        const my = (y0 + geom.boxH / 2 + y1 - geom.boxH / 2) / 2;
        c.bezierCurveTo(x0, my, x1, my, x1, y1 - geom.boxH / 2);
        c.lineWidth = on ? Math.max(2.5, wd) : wd;
        c.strokeStyle = on ? t.warn : "rgba(236,232,223,0.22)";
        c.stroke();
      }
    };
    edges(false);
    edges(true);
    // yes / no on the root's branches
    const root = byId.get(0);
    if (root && !root.collapsed) {
      c.font = `11px ${t.fontUi}`;
      c.textBaseline = "middle";
      for (const pl of layout.placed)
        if (pl.parent === 0) {
          const [x0, y0] = at(root),
            [x1, y1] = at(pl);
          const mx = (x0 + x1) / 2,
            my = (y0 + y1) / 2 + 2;
          c.textAlign = pl.left ? "right" : "left";
          haloText(c, pl.left ? "yes" : "no", mx + (pl.left ? -6 : 6), my, t.faint);
        }
    }
    // nodes
    for (const pl of layout.placed) {
      const n = T.nodes[pl.id];
      if (!n) continue;
      const [cx, cy] = at(pl);
      if (cx < -geom.boxW || cx > w + geom.boxW || cy < top - geom.boxH || cy > h + geom.boxH) continue;
      const leaf = n.feature === null;
      const cov = n.cover !== null ? Math.sqrt(Math.max(0, n.cover) / rootCover) : 1;
      const op = 0.35 + 0.65 * cov;
      const on = path.has(n.id);
      const x = cx - geom.boxW / 2,
        y = cy - geom.boxH / 2;
      c.beginPath();
      c.roundRect(x, y, geom.boxW, geom.boxH, 5);
      if (leaf) {
        const k = Math.min(1, Math.abs(n.value) / leafMax);
        c.fillStyle = t.deep;
        c.fill();
        c.fillStyle = alpha(signColour(n.value), (0.12 + 0.5 * k) * op);
      } else c.fillStyle = `rgba(37,40,47,${0.55 + 0.45 * op})`;
      c.fill();
      c.lineWidth = on || sel === n.id || hover.current === n.id ? 2 : 1;
      c.strokeStyle = on ? t.warn : sel === n.id ? t.accent : hover.current === n.id ? t.ink : `rgba(236,232,223,${0.18 + 0.4 * op})`;
      if (pl.collapsed) c.setLineDash([3, 3]);
      c.stroke();
      c.setLineDash([]);
      c.fillStyle = alpha(t.ink, 0.5 + 0.5 * op);
      c.textAlign = "center";
      c.textBaseline = "middle";
      const inner = geom.boxW - (geom.mode === "tiny" ? 4 : 10);
      if (leaf) {
        c.font = `${geom.mode === "tiny" ? 10 : 12}px ${t.fontMono}`;
        c.fillStyle = t.ink;
        c.fillText(fitText(c, fmt(n.value, 3), inner), cx, cy);
      } else {
        const [f, cnd] = cond(n, names, geom.mode === "tiny" ? 3 : 4);
        if (geom.mode !== "wide") {
          const dy = geom.mode === "tiny" ? 7 : 8;
          c.font = `${geom.mode === "tiny" ? 10 : 12}px ${t.fontMono}`;
          c.fillText(fitText(c, f, inner), cx, cy - dy);
          c.fillStyle = alpha(t.muted, 0.6 + 0.4 * op);
          c.fillText(fitText(c, cnd, inner), cx, cy + dy);
        } else {
          c.font = `12px ${t.fontMono}`;
          c.fillText(fitText(c, `${f} ${cnd}`, inner), cx, cy);
        }
      }
      if (pl.collapsed) {
        c.font = `11px ${t.fontUi}`;
        c.textBaseline = "top";
        haloText(c, `+${pl.hidden}`, cx, y + geom.boxH + 3, t.faint);
      }
    }
    c.restore();
    // what the encodings mean
    c.font = `11px ${t.fontUi}`;
    c.textAlign = "left";
    c.textBaseline = "middle";
    c.fillStyle = t.faint;
    const legend = `leaves: ${T.value} · left branch: condition holds · width and opacity: cover${maxPan.x || maxPan.y ? " · drag to pan" : ""}`;
    c.fillText(fitText(c, legend, w - 24), 12, h - 14);

    const hv = hover.current;
    if (hv >= 0) {
      const pl = byId.get(hv);
      const n = T.nodes[hv];
      if (pl && n) {
        const [cx, cy] = at(pl);
        drawCard(c, cx, cy, nodeLines(n, pl), w, h);
      }
    }
  };
  const nodeLines = (n: TreeNode, pl: Placed): string[] => {
    const names = T?.features ?? [];
    const lines: string[] = [];
    if (n.feature !== null) {
      const [f, cnd] = cond(n, names);
      lines.push(`${f} ${cnd}`);
    } else lines.push(`leaf value ${fmt(n.value, 5)}`);
    if (n.cover !== null) lines.push(`cover ${fmt(n.cover, 4)} (${fmt((100 * n.cover) / rootCover, 3)}%)`);
    if (n.gain !== null) lines.push(`gain ${fmt(n.gain, 4)}`);
    if (n.feature !== null) lines.push(`value here ${fmt(n.value, 4)}`);
    if (pl.collapsed) lines.push(`${pl.hidden} nodes below: click to open`);
    return lines;
  };
  const redraw = useRedraw(draw);

  const step = (i: number) => {
    const v = Math.max(0, Math.min(Math.max(0, count - 1), Math.round(i)));
    setFollow(null);
    setState({ index: v, node: null });
  };
  const setRowState = (r: number | null) => {
    setState({ row: r });
  };
  const nodeItem = (n: TreeNode, pl: Placed): SelectedItem => {
    const names = T?.features ?? [];
    const facts: SelectedItem["facts"] = [];
    if (n.feature !== null) {
      const [f, cnd] = cond(n, names);
      facts.push({ label: "split", value: `${f} ${cnd}` });
      if (n.gain !== null) facts.push({ label: "gain", value: fmt(n.gain, 5), approx: true });
    }
    facts.push({ label: n.feature === null ? "leaf value" : "value", value: fmt(n.value, 6), approx: true });
    if (n.cover !== null) facts.push({ label: "cover", value: `${fmt(n.cover, 5)} (${fmt((100 * n.cover) / rootCover, 3)}% of the root)`, approx: true });
    facts.push({ label: "depth", value: String(pl.depth) });
    return { kind: "tree node", title: `Node ${n.id} of tree ${index}`, facts, data: { tree: index, node: n.id } };
  };

  const drag = useRef<{ X: number; Y: number; ox: number; oy: number; moved: boolean } | null>(null);
  const pos = (e: React.PointerEvent): [number, number] => {
    const r = hit.current!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  const onDown = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    const [X, Y] = pos(e);
    hit.current?.closest<HTMLElement>(".dyn-view")?.focus({ preventScroll: true });
    drag.current = { X, Y, ox: off.x, oy: off.y, moved: false };
    hit.current?.setPointerCapture(e.pointerId);
  };
  const onMove = (e: React.PointerEvent) => {
    const [X, Y] = pos(e);
    const d = drag.current;
    if (d) {
      if (!d.moved && Math.hypot(X - d.X, Y - d.Y) < 4) return;
      d.moved = true;
      if (maxPan.x || maxPan.y) setPan({ tree: index, x: d.ox - (X - d.X), y: d.oy - (Y - d.Y) });
      return;
    }
    const pl = nodeAt(X, Y);
    const id = pl ? pl.id : -1;
    if (hit.current) hit.current.style.cursor = pl ? "pointer" : maxPan.x || maxPan.y ? "grab" : "default";
    if (id !== hover.current) {
      hover.current = id;
      const n = pl && T?.nodes[pl.id];
      setCursor(n && pl ? nodeLines(n, pl).join(" · ") : null);
      redraw();
    }
  };
  const onUp = (e: React.PointerEvent) => {
    const d = drag.current;
    drag.current = null;
    if (hit.current?.hasPointerCapture(e.pointerId)) hit.current.releasePointerCapture(e.pointerId);
    if (!d || d.moved) return;
    const [X, Y] = pos(e);
    const pl = nodeAt(X, Y);
    if (!pl || !T) {
      setState({ node: null });
      select(null);
      return;
    }
    const n = T.nodes[pl.id];
    if (pl.collapsed || flips.has(pl.id)) flip(pl.id);
    setState({ node: pl.id });
    select(nodeItem(n, pl));
  };
  const onLeave = () => {
    if (drag.current) return;
    hover.current = -1;
    setCursor(null);
    redraw();
  };
  const onWheel = (e: React.WheelEvent) => {
    if (!maxPan.x && !maxPan.y) return;
    const dx = e.shiftKey ? e.deltaY : e.deltaX;
    const dy = e.shiftKey ? 0 : e.deltaY;
    setPan({ tree: index, x: off.x + dx, y: off.y + dy });
  };

  const label = T
    ? `Tree ${index} of ${count} in ${name}: ${layout.total} nodes, ${layout.leaves} leaves, depth ${layout.depth}${row !== null && pathLeaf ? `; row ${row} ends in a leaf of value ${fmt(pathLeaf.value, 4)}` : ""}.`
    : `Tree of ${name}: loading.`;
  return (
    <ViewFrame
      busy={q.busy || rowQ.busy}
      error={q.error ?? rowQ.error}
      label={label}
      keys={{
        arrowright: (e) => step(index + (e.shiftKey ? 10 : 1)),
        arrowleft: (e) => step(index - (e.shiftKey ? 10 : 1)),
        home: () => step(0),
        end: () => step(count - 1),
        "+": () => setState({ depth: Math.min(30, depthLimit + 1) }),
        "=": () => setState({ depth: Math.min(30, depthLimit + 1) }),
        "-": () => setState({ depth: Math.max(1, depthLimit - 1) }),
        "0": () => setPan({ tree: -1, x: 0, y: 0 }),
        escape: () => (setState({ node: null }), select(null)),
      }}
    >
      <canvas ref={canvas} role="img" aria-label={label} />
      <div
        ref={hit}
        className="dyn-hit ens-hit"
        onPointerDown={onDown}
        onPointerMove={onMove}
        onPointerUp={onUp}
        onPointerCancel={onUp}
        onPointerLeave={onLeave}
        onWheel={onWheel}
        onDoubleClick={() => setPan({ tree: -1, x: 0, y: 0 })}
      />
      {topEl}
      {!T && !q.error && <div className="view-empty">Reading tree {Math.max(0, wanted)} of {name}…</div>}
    </ViewFrame>
  );
}
