// Real function of two variables: heatmap, contour lines at nice levels, critical points.

import { useEffect, useMemo, useRef, useState } from "react";
import { array } from "../../engine/codec";
import { useQuery } from "../../engine/query";
import type { ViewProps } from "../types";
import { critGlyph, critNames, critSelection, type CriticalPoint } from "./data";
import { regionOf, useCamera2D, useRedraw } from "./hooks";
import { drawAxes, drawCard, drawGlyph, fmt, haloText, polyline, prepCanvas, projection, ramp, rampGradient, themeColours, tickStep, ticks, type Cam, type Proj } from "./lib";
import { Legend, ToolStrip, ViewFrame, type LegendItem, type Tool } from "./ui";

type Pt = [number, number];

export interface Grid2 {
  nx: number;
  ny: number;
  lo: Pt;
  hi: Pt;
  v: Float64Array;
}

const TOOLS: Tool[] = [
  { id: "pan", label: "Pan", key: "h", icon: "pan" },
  { id: "probe", label: "Probe", key: "p", icon: "probe" },
];

/** Bilinear value of a scalar grid. */
export function gridValue(g: Grid2, x: number, y: number): number {
  const fx = ((x - g.lo[0]) / (g.hi[0] - g.lo[0])) * (g.nx - 1);
  const fy = ((y - g.lo[1]) / (g.hi[1] - g.lo[1])) * (g.ny - 1);
  if (!(fx >= 0 && fy >= 0 && fx <= g.nx - 1 && fy <= g.ny - 1)) return NaN;
  const i = Math.min(Math.floor(fx), g.nx - 2),
    j = Math.min(Math.floor(fy), g.ny - 2);
  const s = fx - i,
    t = fy - j;
  const a = g.v[j * g.nx + i],
    b = g.v[j * g.nx + i + 1],
    c = g.v[(j + 1) * g.nx + i],
    d = g.v[(j + 1) * g.nx + i + 1];
  return (a * (1 - s) + b * s) * (1 - t) + (c * (1 - s) + d * s) * t;
}

/** Contour levels at a nice step over the range (about `n` of them), and the major step. */
export function niceLevels(lo: number, hi: number, n = 12): { levels: number[]; step: number } {
  if (!(hi > lo)) return { levels: [], step: 1 };
  const step = tickStep(hi - lo, n, 1);
  const lv = ticks(lo, hi, step).filter((v) => v > lo && v < hi);
  return { levels: lv.map((v) => Number(v.toPrecision(10))), step };
}

/**
 * Contour levels at quantiles of the sampled values (rounded to nice numbers), so the levels
 * follow the structure even when the range is dominated by the edges of the view; 0 is
 * always a level when it is in range.
 */
export function quantileLevels(sorted: Float64Array, n = 14): number[] {
  const m = sorted.length;
  if (m < 2) return [];
  const lo = sorted[0],
    hi = sorted[m - 1];
  if (!(hi > lo)) return [];
  const out = new Set<number>();
  for (let k = 1; k < n; k++) {
    const q = sorted[Math.floor((k / n) * (m - 1))];
    // round to 2 significant figures of the local spacing
    const near = sorted[Math.min(m - 1, Math.floor(((k + 0.5) / n) * (m - 1)))] - sorted[Math.floor(((k - 0.5) / n) * (m - 1))];
    const unit = Math.pow(10, Math.floor(Math.log10(Math.max(Math.abs(near), (hi - lo) * 1e-6))));
    const r = Number((Math.round(q / unit) * unit).toPrecision(8));
    if (r > lo && r < hi) out.add(r);
  }
  if (lo < 0 && hi > 0) out.add(0);
  return [...out].sort((a, b) => a - b);
}

/** Sorted finite values (subsampled to at most `cap`) for quantile colouring. */
export function sortedSample(v: Float64Array, cap = 4096): Float64Array {
  const step = Math.max(1, Math.floor(v.length / cap));
  const a: number[] = [];
  for (let i = 0; i < v.length; i += step) if (Number.isFinite(v[i])) a.push(v[i]);
  return Float64Array.from(a).sort();
}

/** Empirical CDF of `v` in a sorted sample (0..1), interpolated. */
export function cdf(sorted: Float64Array, v: number): number {
  const m = sorted.length;
  if (m < 2 || !Number.isFinite(v)) return 0;
  let a = 0,
    b = m - 1;
  if (v <= sorted[0]) return 0;
  if (v >= sorted[b]) return 1;
  while (b - a > 1) {
    const c = (a + b) >> 1;
    if (sorted[c] <= v) a = c;
    else b = c;
  }
  const f = sorted[b] > sorted[a] ? (v - sorted[a]) / (sorted[b] - sorted[a]) : 0;
  return (a + f) / (m - 1);
}

/** Render a scalar grid as an image (colour = `tone(value)` on the ramp); rows go up in y. */
export function heatImage(g: Grid2, tone: (v: number) => number): HTMLCanvasElement {
  const cv = document.createElement("canvas");
  cv.width = g.nx;
  cv.height = g.ny;
  const ctx = cv.getContext("2d")!;
  const img = ctx.createImageData(g.nx, g.ny);
  for (let j = 0; j < g.ny; j++)
    for (let i = 0; i < g.nx; i++) {
      const v = g.v[j * g.nx + i];
      const o = ((g.ny - 1 - j) * g.nx + i) * 4;
      if (!Number.isFinite(v)) {
        img.data[o + 3] = 0;
        continue;
      }
      const [r, gg, b] = ramp(tone(v));
      img.data[o] = r;
      img.data[o + 1] = gg;
      img.data[o + 2] = b;
      img.data[o + 3] = 255;
    }
  ctx.putImageData(img, 0, 0);
  return cv;
}

export function ContourView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, select, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const [tool, setTool] = useState("pan");
  const showLines = state.lines !== false;
  const showCrit = state.critical !== false;
  const hit = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const over = useRef<HTMLCanvasElement>(null);
  const hover = useRef<Pt | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  const hoverCp = useRef(-1);

  const fallback: Cam = { cx: 0, cy: 0, span: 4 };
  const cam = useCamera2D({
    el: hit,
    state,
    setState,
    fallback,
    width: w,
    height: h,
    redraw: () => redrawRef.current(),
    onHover: (X, Y) => {
      const P = cam.proj();
      hover.current = [P.x(X), P.y(Y)];
      hoverCp.current = cpAt(X, Y);
      const v = grid.data ? gridValue(grid.data, P.x(X), P.y(Y)) : NaN;
      setCursor(`(${fmt(P.x(X), 3)}, ${fmt(P.y(Y), 3)})${Number.isFinite(v) ? ` · ${name} ≈ ${fmt(v, 4)}` : ""}`);
      redrawRef.current();
    },
    onLeave: () => {
      hover.current = null;
      hoverCp.current = -1;
      setCursor(null);
      redrawRef.current();
    },
    onClick: (X, Y) => {
      const i = cpAt(X, Y);
      if (i >= 0) {
        selAt.current = [cps[i].x, cps[i].y];
        setSel(i);
        select(critSelection(cps[i], name, P0.hi[0] - P0.lo[0]));
      } else {
        setSel(null);
        select(null);
      }
    },
    cursorAt: (X, Y) => (cpAt(X, Y) >= 0 ? "pointer" : tool === "pan" ? "grab" : "crosshair"),
  });

  const P0 = projection(cam.committed, w, h);
  const region = regionOf(P0, 0.1);
  const res = [Math.min(260, Math.max(32, Math.round(w / 3))), Math.min(260, Math.max(32, Math.round(h / 3)))];
  const grid = useQuery<Grid2>(source, "sample.grid2d", {}, { region, resolution: res }, (a) => ({
    nx: res[0],
    ny: res[1],
    lo: a.payload.region.lo,
    hi: a.payload.region.hi,
    v: array(a.payload.values, a.frames).slice(),
  }));
  const sorted = useMemo(() => (grid.data ? sortedSample(grid.data.v) : new Float64Array(0)), [grid.data]);
  const range: [number, number] = sorted.length ? [sorted[0], sorted[sorted.length - 1]] : [0, 1];
  const img = useMemo(() => (grid.data ? heatImage(grid.data, (v) => cdf(sorted, v)) : null), [grid.data, sorted]);
  const levels = useMemo(() => quantileLevels(sorted, 14), [sorted]);
  const lvList = useMemo(() => (showLines ? levels : []), [levels, showLines]);
  const linesQ = useQuery<{ level: number; curves: { points: Pt[]; closed: boolean }[] }[]>(source, lvList.length ? "contour" : null, { levels: lvList }, { region, resolution: [Math.min(220, res[0]), Math.min(220, res[1])] }, (a) => (Array.isArray(a.payload) ? a.payload : []) as never);
  const lines = { data: (showLines ? (linesQ.data ?? []) : []).map((l) => l.curves), busy: linesQ.busy, error: linesQ.error };
  const lvArgs = (showLines ? (linesQ.data ?? []) : []).map((l) => ({ level: l.level }));
  const crit = useQuery<CriticalPoint[]>(source, showCrit ? "analysis.criticalPoints" : null, {}, { region: regionOf(P0, 0) }, (a) => (a.payload.result?.points ?? []) as CriticalPoint[]);
  const cps = useMemo(() => (showCrit ? (crit.data ?? []) : []), [crit.data, showCrit]);

  // keep the selection on the same critical point when a param moves it a little
  const selAt = useRef<Pt | null>(null);
  useEffect(() => {
    const at = selAt.current;
    if (sel === null || !at) return;
    const tol = 0.05 * (P0.hi[0] - P0.lo[0]);
    let best = -1,
      bd = tol;
    cps.forEach((c, i) => {
      const d = Math.hypot(c.x - at[0], c.y - at[1]);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    if (best < 0) {
      setSel(null);
      return;
    }
    if (best !== sel || bd > 0) {
      selAt.current = [cps[best].x, cps[best].y];
      setSel(best);
      select(critSelection(cps[best], name, P0.hi[0] - P0.lo[0]));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [crit.data]);

  const cpAt = (X: number, Y: number) => {
    const P = cam.proj();
    let best = -1,
      bd = 11;
    cps.forEach((c, i) => {
      const d = Math.hypot(P.X(c.x) - X, P.Y(c.y) - Y);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    return best;
  };

  const draw = () => {
    const P = cam.proj();
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    const g = grid.data;
    if (g && img) {
      // grid nodes sit on pixel centres of the image: extend by half a cell
      const hx = (g.hi[0] - g.lo[0]) / (g.nx - 1) / 2,
        hy = (g.hi[1] - g.lo[1]) / (g.ny - 1) / 2;
      c.imageSmoothingEnabled = true;
      c.imageSmoothingQuality = "high";
      c.globalAlpha = 0.92;
      c.drawImage(img, P.X(g.lo[0] - hx), P.Y(g.hi[1] + hy), (g.hi[0] - g.lo[0] + 2 * hx) / P.kx, (g.hi[1] - g.lo[1] + 2 * hy) / P.ky);
      c.globalAlpha = 1;
    }
    drawAxes(c, P, { xName: "x", yName: "y" });
    if (showLines) drawLines(c, P);
    const o = prepCanvas(over.current, w, h);
    if (!o) return;
    const lk = p.linked?.kind === "critical point" ? (p.linked.data as CriticalPoint | undefined) : undefined;
    cps.forEach((cp, i) => drawGlyph(o, P.X(cp.x), P.Y(cp.y), critGlyph(cp), { selected: sel === i || (!!lk && Math.hypot(cp.x - lk.x, cp.y - lk.y) < 1e-6 * (1 + Math.abs(cp.x) + Math.abs(cp.y))), hover: hoverCp.current === i }));
    const hv = hover.current;
    if (tool === "probe" && hv && g) {
      const v = gridValue(g, hv[0], hv[1]);
      const X = P.X(hv[0]),
        Y = P.Y(hv[1]);
      o.beginPath();
      o.arc(X, Y, 3, 0, Math.PI * 2);
      o.fillStyle = t.ink;
      o.fill();
      drawCard(o, X, Y, [`${name}(${fmt(hv[0], 3)}, ${fmt(hv[1], 3)})`, `≈ ${fmt(v, 5)}`], w, h);
    }
  };

  function drawLines(c: CanvasRenderingContext2D, P: Proj) {
    const sx = (q: ArrayLike<number>): [number, number] => [P.X(q[0]), P.Y(q[1])];
    const labels: Pt[] = [];
    lines.data.forEach((curves, k) => {
      const level = lvArgs[k]?.level;
      if (!curves || level === undefined) return;
      const zero = level === 0;
      const major = !zero && k % 2 === 0;
      c.beginPath();
      for (const cv of curves) polyline(c, cv.points, sx);
      c.lineWidth = zero ? 1.6 : major ? 1.3 : 0.9;
      c.strokeStyle = zero ? "rgba(236,232,223,0.85)" : major ? "rgba(236,232,223,0.6)" : "rgba(236,232,223,0.32)";
      c.lineJoin = "round";
      c.stroke();
      // label the longest piece of every other level
      if (k % 2) return;
      let best: { points: Pt[] } | null = null,
        bl = 0;
      for (const cv of curves) {
        if (cv.points.length > bl) {
          bl = cv.points.length;
          best = cv;
        }
      }
      if (!best || bl < 24) return;
      const q = best.points[Math.floor(bl / 2)];
      const [X, Y] = sx(q);
      if (X < 40 || X > w - 40 || Y < 60 || Y > h - 50) return;
      if (labels.some(([a, b]) => Math.hypot(a - X, b - Y) < 70)) return;
      if (Math.abs(X - P.X(0)) < 22 || Math.abs(Y - P.Y(0)) < 16) return;
      labels.push([X, Y]);
      c.font = `10px ${t.fontMono}`;
      c.textAlign = "center";
      c.textBaseline = "middle";
      haloText(c, fmt(level, 3), X, Y, t.ink);
    });
  }

  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;

  const glyphs = [...new Set(cps.map(critGlyph))];
  const legend: LegendItem[] = [{ swatch: { kind: "ramp", gradient: rampGradient(), lo: fmt(range[0], 3), hi: fmt(range[1], 3) }, label: <span title="Colours follow the rank of the value in view (equalised), so detail shows at every scale"><span className="math">{name}</span> (ranked)</span> }];
  glyphs.forEach((g) => legend.push({ swatch: { kind: "glyph", glyph: g }, label: critNames[g] }));
  const summary = `Contour map of ${name}: values from ${fmt(range[0], 3)} to ${fmt(range[1], 3)} in view; ${cps.length} critical point${cps.length === 1 ? "" : "s"}${cps.length ? ` (${glyphs.map((g) => `${cps.filter((c) => critGlyph(c) === g).length} ${critNames[g]}`).join(", ")})` : ""}.`;
  const cycle = (d: number) => {
    if (!cps.length) return;
    const i = ((sel ?? -d) + d + cps.length) % cps.length;
    selAt.current = [cps[i].x, cps[i].y];
    setSel(i);
    select(critSelection(cps[i], name, P0.hi[0] - P0.lo[0]));
  };
  return (
    <ViewFrame
      busy={grid.busy || lines.busy || crit.busy}
      error={grid.error ?? lines.error ?? crit.error}
      label={summary}
      keys={{
        h: () => setTool("pan"),
        p: () => setTool("probe"),
        c: () => setState({ lines: !showLines }),
        k: () => setState({ critical: !showCrit }),
        "0": () => setState({ camera: null }),
        escape: () => {
          setSel(null);
          select(null);
        },
        arrowright: () => cycle(1),
        arrowleft: () => cycle(-1),
      }}
    >
      <canvas ref={canvas} role="img" aria-label={summary} />
      <canvas ref={over} aria-hidden="true" />
      <div ref={hit} className="dyn-hit" />
      <ToolStrip
        tools={TOOLS}
        active={tool}
        onTool={(id) => {
          setTool(id);
          redraw();
        }}
        toggles={[
          { id: "lines", label: "Contours", key: "c", icon: "contours", on: showLines, set: (v) => setState({ lines: v }) },
          { id: "crit", label: "Critical points", key: "k", icon: "points", on: showCrit, set: (v) => setState({ critical: v }) },
        ]}
      />
      <Legend items={legend} />
    </ViewFrame>
  );
}
