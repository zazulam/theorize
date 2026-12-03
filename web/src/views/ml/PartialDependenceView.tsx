// Partial dependence of an ensemble's prediction on one feature: the mean prediction as the
// feature sweeps a grid (2nd to 98th percentile) with every other feature left as in the data,
// the individual (ICE) curves faint behind it, and a rug of the feature's values.

import { useMemo, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { ViewProps } from "../types";
import { useRedraw } from "../dynamics/hooks";
import { alpha, drawCard, fmt, haloText, prepCanvas, themeColours } from "../dynamics/lib";
import { NumField, ViewFrame } from "../dynamics/ui";
import { axis, drawFrame, nearestIndex, niceRange, nums, seriesPath, type Rect } from "./chart";
import { Chip, intState, useSummary, useTop } from "./ensemble";
import { Sep, Toggles } from "./ui";
import "./ml.css";

interface Pdp {
  feature: string;
  index: number;
  grid: Float64Array;
  mean: Float64Array;
  ice: Float64Array[];
  values: Float64Array;
  output: string;
}

const M = { l: 62, r: 20, b: 30, rug: 22, foot: 24 };

export function PartialDependenceView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, select, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const canvas = useRef<HTMLCanvasElement>(null);
  const hit = useRef<HTMLDivElement>(null);
  const hover = useRef<{ X: number; Y: number; i: number } | null>(null);
  const S = useSummary(source).data;
  const features = S?.features ?? [];

  // the feature: a name or an index in state
  const featRaw = state.feature;
  const featIndex = (() => {
    if (typeof featRaw === "number") return Math.max(0, Math.min(Math.max(0, features.length - 1), Math.round(featRaw)));
    if (typeof featRaw === "string" && featRaw !== "") {
      const k = features.indexOf(featRaw);
      if (k >= 0) return k;
      if (/^\d+$/.test(featRaw)) return Number(featRaw);
    }
    return 0;
  })();
  const featArg: string | number = features[featIndex] ?? featIndex;
  const iceN = Math.max(0, Math.min(200, intState(state.ice, 20)));
  const showIce = iceN > 0;
  const n = Math.max(4, Math.min(200, intState(state.n, 30)));
  const showRug = state.rug !== false;

  const q = useQuery<Pdp>(source, S ? "ensemble.pdp" : null, { feature: featArg, n, ice: Math.max(iceN, 0) }, {}, (a) => {
    const d = a.payload;
    return {
      feature: String(d.feature ?? featArg),
      index: Number(d.index ?? featIndex),
      grid: nums(d.grid, a.frames),
      mean: nums(d.mean, a.frames),
      ice: ((d.ice ?? []) as unknown[]).map((c) => nums(c, a.frames)),
      values: nums(d.values, a.frames),
      output: String(d.output ?? "prediction"),
    };
  });
  const D = q.data;

  const pickFeature = (k: number) => {
    if (!features.length) return;
    const j = ((k % features.length) + features.length) % features.length;
    setState({ feature: features[j] });
  };

  const tools = (
    <>
      <label className="ens-pick" title="The feature to vary (↑ / ↓)">
        feature
        <select className="ens-select" aria-label="Feature" value={featIndex} onChange={(e) => pickFeature(Number(e.target.value))}>
          {features.map((f, i) => (
            <option key={i} value={i}>
              {f}
            </option>
          ))}
        </select>
      </label>
      <Sep />
      <Toggles
        items={[
          { id: "ice", label: "ICE", key: "i", icon: "line", on: showIce, set: (v) => setState({ ice: v ? 20 : 0 }) },
          { id: "rug", label: "Rug", key: "r", icon: "rug", on: showRug, set: (v) => setState({ rug: v }) },
        ]}
      />
      <Sep />
      <NumField label="grid" value={n} width={36} title="Grid points across the feature's range (4–200)" onCommit={(v) => setState({ n: Math.max(4, Math.min(200, Math.round(v))) })} />
    </>
  );
  const effect = useMemo(() => {
    if (!D || !D.mean.length) return null;
    let lo = Infinity,
      hi = -Infinity;
    for (const v of D.mean) {
      if (v < lo) lo = v;
      if (v > hi) hi = v;
    }
    return hi - lo;
  }, [D]);
  const chips = D && (
    <>
      <Chip label="output" value={D.output} />
      {effect !== null && <Chip label="range of the mean" value={fmt(effect, 3)} title="How far the average prediction moves as the feature sweeps its range" />}
      {showIce && <Chip label="ICE curves" value={String(D.ice.length)} title="Individual conditional expectation: one data row each, with only this feature changed" />}
    </>
  );
  const { top, el: topEl } = useTop(tools, chips);
  const plot: Rect = { x: M.l, y: top, w: Math.max(40, w - M.l - M.r), h: Math.max(40, h - top - M.b - M.foot - (showRug ? M.rug : 0)) };
  const rugR: Rect = { x: plot.x, y: plot.y + plot.h + 4, w: plot.w, h: M.rug - 8 };

  const yRange = useMemo<[number, number]>(() => (D ? niceRange([D.mean, ...(showIce ? D.ice : [])], 0.08) : [0, 1]), [D, showIce]);
  const xRange: [number, number] = D && D.grid.length > 1 ? [D.grid[0], D.grid[D.grid.length - 1]] : [0, 1];
  const xAxis = () => axis(xRange[0], xRange[1], plot.x, plot.x + plot.w);
  const yAxis = () => axis(yRange[0], yRange[1], plot.y + plot.h, plot.y);

  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!D || D.grid.length < 2) return;
    const xa = xAxis(),
      ya = yAxis();
    drawFrame(c, plot, xa, ya, { title: `partial dependence on ${D.feature}`, titleColour: t.ink, xName: D.feature, labelGap: showRug ? M.rug + 6 : 6 });
    c.save();
    c.beginPath();
    c.rect(plot.x + 1, plot.y - 2, plot.w, plot.h + 3);
    c.clip();
    if (showIce) {
      c.lineWidth = 1;
      c.strokeStyle = "rgba(236,232,223,0.13)";
      for (const ice of D.ice) {
        c.beginPath();
        seriesPath(c, xa, ya, D.grid, ice);
        c.stroke();
      }
    }
    c.beginPath();
    seriesPath(c, xa, ya, D.grid, D.mean);
    c.lineWidth = 2.4;
    c.lineJoin = "round";
    c.strokeStyle = t.accent;
    c.stroke();
    c.restore();

    if (showRug) {
      c.beginPath();
      c.moveTo(rugR.x, rugR.y + rugR.h + 0.5);
      c.lineTo(rugR.x + rugR.w, rugR.y + rugR.h + 0.5);
      c.strokeStyle = "rgba(255,255,255,0.12)";
      c.lineWidth = 1;
      c.stroke();
      c.beginPath();
      for (const v of D.values) {
        const X = Math.round(xa.to(v)) + 0.5;
        if (X < rugR.x - 0.5 || X > rugR.x + rugR.w + 0.5) continue;
        c.moveTo(X, rugR.y + rugR.h);
        c.lineTo(X, rugR.y + 2);
      }
      c.strokeStyle = "rgba(236,232,223,0.42)";
      c.stroke();
      c.font = `10px ${t.fontUi}`;
      c.textAlign = "right";
      c.textBaseline = "middle";
      c.fillStyle = t.faint;
      c.fillText("data", plot.x - 7, rugR.y + rugR.h / 2);
    }

    const hv = hover.current;
    if (hv && hv.i >= 0) {
      const X = xa.to(D.grid[hv.i]);
      c.beginPath();
      c.moveTo(Math.round(X) + 0.5, plot.y);
      c.lineTo(Math.round(X) + 0.5, plot.y + plot.h);
      c.strokeStyle = "rgba(236,232,223,0.22)";
      c.lineWidth = 1;
      c.stroke();
      c.beginPath();
      c.arc(X, ya.to(D.mean[hv.i]), 4, 0, Math.PI * 2);
      c.fillStyle = t.accent;
      c.fill();
      const lines = [`${D.feature} = ${fmt(D.grid[hv.i], 4)}`, `mean ${D.output} ${fmt(D.mean[hv.i], 4)}`];
      if (showIce && D.ice.length) {
        let lo = Infinity,
          hi = -Infinity;
        for (const ice of D.ice) {
          lo = Math.min(lo, ice[hv.i]);
          hi = Math.max(hi, ice[hv.i]);
        }
        lines.push(`ICE from ${fmt(lo, 3)} to ${fmt(hi, 3)}`);
      }
      drawCard(c, X, hv.Y, lines, w, h);
    } else if (D.mean.length) {
      // label the mean curve at its right end
      const i = D.mean.length - 1;
      c.font = `12px ${t.fontUi}`;
      c.textAlign = "right";
      c.textBaseline = "bottom";
      const Y = ya.to(D.mean[i]);
      haloText(c, "mean", plot.x + plot.w - 4, Math.max(plot.y + 30, Y - 6), alpha(t.accent, 0.95));
    }
  };
  const redraw = useRedraw(draw);

  const idxAt = (X: number): number => {
    if (!D || X < plot.x - 6 || X > plot.x + plot.w + 6) return -1;
    return nearestIndex(D.grid, xAxis().from(X));
  };
  const pos = (e: React.PointerEvent): [number, number] => {
    const r = hit.current!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  const onMove = (e: React.PointerEvent) => {
    const [X, Y] = pos(e);
    const i = Y >= plot.y - 4 && Y <= plot.y + plot.h + 4 ? idxAt(X) : -1;
    hover.current = { X, Y, i };
    if (D && i >= 0) setCursor(`${D.feature} = ${fmt(D.grid[i], 4)} · mean ${D.output} ${fmt(D.mean[i], 4)}`);
    else setCursor(null);
    redraw();
  };
  const onDown = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    hit.current?.closest<HTMLElement>(".dyn-view")?.focus({ preventScroll: true });
    const [X, Y] = pos(e);
    const i = Y >= plot.y - 4 && Y <= plot.y + plot.h + 4 ? idxAt(X) : -1;
    if (!D || i < 0) return select(null);
    select({
      kind: "grid point",
      title: `${D.feature} = ${fmt(D.grid[i], 4)}`,
      facts: [
        { label: D.feature, value: fmt(D.grid[i], 6), approx: true },
        { label: `mean ${D.output}`, value: fmt(D.mean[i], 6), approx: true },
        { label: "change from the grid's start", value: fmt(D.mean[i] - D.mean[0], 4), approx: true },
      ],
      data: { feature: D.feature, x: D.grid[i] },
    });
  };
  const onLeave = () => {
    hover.current = null;
    setCursor(null);
    redraw();
  };

  const label = D
    ? `Partial dependence of ${name} on ${D.feature}: the mean ${D.output} goes from ${fmt(D.mean[0], 3)} to ${fmt(D.mean[D.mean.length - 1], 3)} over ${fmt(D.grid[0], 3)} … ${fmt(D.grid[D.grid.length - 1], 3)}.`
    : `Partial dependence of ${name}: computing.`;
  return (
    <ViewFrame
      busy={q.busy}
      error={q.error}
      label={label}
      keys={{
        arrowdown: () => pickFeature(featIndex + 1),
        arrowup: () => pickFeature(featIndex - 1),
        i: () => setState({ ice: showIce ? 0 : 20 }),
        r: () => setState({ rug: !showRug }),
        escape: () => select(null),
      }}
    >
      <canvas ref={canvas} role="img" aria-label={label} />
      <div ref={hit} className="dyn-hit" onPointerDown={onDown} onPointerMove={onMove} onPointerLeave={onLeave} />
      {topEl}
      {D && <div className="ml-method">mean over {D.ice.length > 0 ? "data rows" : "the data"} with {D.feature} set to each grid value · grid spans its 2nd–98th percentile</div>}
      {!D && !q.error && <div className="view-empty">Computing partial dependence for {name}…</div>}
    </ViewFrame>
  );
}
