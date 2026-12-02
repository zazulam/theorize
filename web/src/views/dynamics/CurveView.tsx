// A parametrised plane curve t ↦ (x(t), y(t)) with direction arrows and its t-range.

import { useEffect, useMemo, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { ViewProps } from "../types";
import { useCamera2D, useRedraw } from "./hooks";
import { arrowHead, drawAxes, drawCard, fmt, fmtPi, haloStroke, haloText, parsePi, polyline, prepCanvas, themeColours, type Cam } from "./lib";
import { Legend, NumField, ToolStrip, ViewFrame, type LegendItem } from "./ui";

type Pt = [number, number];
const N = 800;

export function CurveView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const t0 = typeof state.t0 === "number" ? state.t0 : 0;
  const t1 = typeof state.t1 === "number" ? state.t1 : 2 * Math.PI;
  const hit = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const hoverK = useRef<number | null>(null);

  const q = useQuery<Pt[]>(source, "sample.curve", { t0, t1 }, { resolution: [N] }, (a) => ((a.payload.points ?? []) as number[][]).map((r) => [r[0], r[1]] as Pt));
  const pts = useMemo(() => q.data ?? [], [q.data]);
  const tAt = (k: number) => t0 + ((t1 - t0) * k) / Math.max(1, pts.length - 1);

  const fit = useRef<Cam | null>(null);
  useEffect(() => {
    if (state.camera === null) fit.current = null;
  }, [state.camera]);
  if (!fit.current && pts.length) {
    let x0 = Infinity,
      x1 = -Infinity,
      y0 = Infinity,
      y1 = -Infinity;
    for (const [x, y] of pts) {
      if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
      x0 = Math.min(x0, x);
      x1 = Math.max(x1, x);
      y0 = Math.min(y0, y);
      y1 = Math.max(y1, y);
    }
    if (x0 <= x1) {
      // equal aspect: fit the bounding box into the view with a margin
      const bw = Math.max(x1 - x0, 1e-6),
        bh = Math.max(y1 - y0, 1e-6);
      const k = Math.max(bw / Math.max(w - 80, 40), bh / Math.max(h - 90, 40));
      fit.current = { cx: (x0 + x1) / 2, cy: (y0 + y1) / 2, span: k * Math.min(w, h) };
    }
  }
  const fallback = fit.current ?? { cx: 0, cy: 0, span: 3 };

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
      let best = -1,
        bd = 18;
      pts.forEach((q2, k) => {
        const d = Math.hypot(P.X(q2[0]) - X, P.Y(q2[1]) - Y);
        if (d < bd) {
          bd = d;
          best = k;
        }
      });
      hoverK.current = best >= 0 ? best : null;
      setCursor(best >= 0 ? `t ≈ ${fmt(tAt(best), 4)}, (${fmt(pts[best][0], 4)}, ${fmt(pts[best][1], 4)})` : `(${fmt(P.x(X), 3)}, ${fmt(P.y(Y), 3)})`);
      redrawRef.current();
    },
    onLeave: () => {
      hoverK.current = null;
      setCursor(null);
      redrawRef.current();
    },
    cursor: "grab",
  });

  const closed = pts.length > 2 && Math.hypot(pts[0][0] - pts[pts.length - 1][0], pts[0][1] - pts[pts.length - 1][1]) < 1e-6 * (1 + Math.abs(pts[0][0]) + Math.abs(pts[0][1]));

  const draw = () => {
    const P = cam.proj();
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    drawAxes(c, P, { xName: "x", yName: "y" });
    if (!pts.length) return;
    const sx = (q2: ArrayLike<number>): [number, number] => [P.X(q2[0]), P.Y(q2[1])];
    c.beginPath();
    polyline(c, pts, sx);
    haloStroke(c, t.s1, 2);
    // direction arrows at equal arc length (screen)
    const L: number[] = [0];
    for (let k = 1; k < pts.length; k++) {
      const [a, b] = sx(pts[k - 1]),
        [cc, d] = sx(pts[k]);
      const s = Math.hypot(cc - a, d - b);
      L.push(L[k - 1] + (Number.isFinite(s) ? s : 0));
    }
    const total = L[L.length - 1];
    const count = Math.max(2, Math.min(12, Math.floor(total / 110)));
    let k = 1;
    for (let i = 1; i <= count; i++) {
      const target = (total * (i - 0.5)) / count;
      while (k < pts.length - 1 && L[k] < target) k++;
      const [a, b] = sx(pts[k - 1]),
        [cc, d] = sx(pts[k]);
      const s = Math.hypot(cc - a, d - b);
      if (!(s > 0)) continue;
      c.beginPath();
      arrowHead(c, cc, d, (cc - a) / s, (d - b) / s, 7, 0.5);
      haloStroke(c, t.s1, 2);
    }
    // start (filled) and end (hollow) with their t values
    const [SX, SY] = sx(pts[0]);
    const [EX, EY] = sx(pts[pts.length - 1]);
    c.font = `13px ${t.fontMath}`;
    c.textBaseline = "bottom";
    c.textAlign = "left";
    if (!closed) {
      c.beginPath();
      c.arc(EX, EY, 5, 0, Math.PI * 2);
      c.fillStyle = t.deep;
      c.fill();
      c.lineWidth = 2;
      c.strokeStyle = t.ink;
      c.stroke();
      haloText(c, `t = ${fmtPi(t1)}`, EX + 9, EY - 6, t.ink);
    }
    c.beginPath();
    c.arc(SX, SY, 5, 0, Math.PI * 2);
    c.fillStyle = t.ink;
    c.fill();
    c.lineWidth = 2;
    c.strokeStyle = t.deep;
    c.stroke();
    haloText(c, closed ? `t = ${fmtPi(t0)}, ${fmtPi(t1)}` : `t = ${fmtPi(t0)}`, SX + 9, SY - 6, t.ink);
    // hover
    const hk = hoverK.current;
    if (hk !== null && pts[hk]) {
      const [X, Y] = sx(pts[hk]);
      c.beginPath();
      c.arc(X, Y, 5, 0, Math.PI * 2);
      c.lineWidth = 2;
      c.strokeStyle = t.accent;
      c.stroke();
      drawCard(c, X, Y, [`t ≈ ${fmt(tAt(hk), 4)}`, `(${fmt(pts[hk][0], 4)}, ${fmt(pts[hk][1], 4)})`], w, h);
    }
  };
  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;

  const summary = `Curve ${name}(t) for t from ${fmtPi(t0)} to ${fmtPi(t1)}${closed ? ", closed" : ""}.`;
  const legend: LegendItem[] = [
    { swatch: { kind: "arrow", colour: t.s1 }, label: <span className="math">{name}(t), increasing t</span> },
    { swatch: { kind: "glyph", glyph: "stable" }, label: "start" },
  ];
  if (!closed) legend.push({ swatch: { kind: "glyph", glyph: "unstable" }, label: "end" });
  return (
    <ViewFrame busy={q.busy} error={q.error} label={summary} keys={{ "0": () => setState({ camera: null }) }}>
      <canvas ref={canvas} role="img" aria-label={summary} />
      <div ref={hit} className="dyn-hit" />
      <ToolStrip>
        <NumField label={<span className="math">t from</span>} value={t0} format={fmtPi} parse={parsePi} onCommit={(v) => setState({ t0: v })} title="Start of the t-range (numbers or multiples of π, e.g. pi/2)" />
        <NumField label="to" value={t1} format={fmtPi} parse={parsePi} onCommit={(v) => setState({ t1: v })} title="End of the t-range" />
      </ToolStrip>
      <Legend items={legend} />
    </ViewFrame>
  );
}
