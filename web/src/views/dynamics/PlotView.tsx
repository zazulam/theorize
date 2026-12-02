// Plot of a real function of one variable (also 1-D maps, with the line y = x).

import { useMemo, useRef } from "react";
import type { ViewProps } from "../types";
import { isMap, useSamples1D } from "./data";
import { useCamera2D, useRedraw } from "./hooks";
import { drawAxes, drawCard, fmt, haloStroke, prepCanvas, projection, robustRange, themeColours, type Cam, type Proj } from "./lib";
import { Legend, ToolStrip, ViewFrame, type LegendItem } from "./ui";

export function PlotView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const map = isMap(object);
  const diag = (state.diagonal as boolean | undefined) ?? map;
  const hit = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const hoverX = useRef<number | null>(null);

  // x range of the committed camera decides the query; y auto-fits until the user moves it
  const base: Cam = map ? { cx: 0.5, cy: 0.5, span: 1.4, yspan: 1.4 } : { cx: 0, cy: 0, span: 10, yspan: 4 };
  const stored = state.camera as Cam | null | undefined;
  const xCam = stored && stored.yspan !== undefined ? stored : base;
  const P0 = projection(xCam, w, h);
  const span = P0.hi[0] - P0.lo[0];
  const lo = P0.lo[0] - span * 0.5,
    hi = P0.hi[0] + span * 0.5;
  const n = Math.min(8192, Math.max(64, Math.round(w * 2)));
  const q = useSamples1D(source, object, lo, hi, n);

  const fallback = useMemo<Cam>(() => {
    if (!q.data) return base;
    const ys: number[] = [];
    q.data.x.forEach((x, i) => {
      if (x >= P0.lo[0] && x <= P0.hi[0]) ys.push(q.data!.y[i]);
    });
    let [a, b] = robustRange(ys, 0.01);
    if (map) {
      a = Math.min(a, P0.lo[0]);
      b = Math.max(b, P0.hi[0]);
    }
    if (!(b > a)) {
      a -= 1;
      b += 1;
    }
    const pad = (b - a) * 0.12;
    return { cx: base.cx, cy: (a + b) / 2, span: base.span, yspan: b - a + 2 * pad };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [q.data]);

  const cam = useCamera2D({
    el: hit,
    state,
    setState,
    fallback,
    width: w,
    height: h,
    redraw: () => redrawRef.current(),
    onHover: (X) => {
      const P = cam.proj();
      hoverX.current = P.x(X);
      redrawRef.current();
    },
    onLeave: () => {
      hoverX.current = null;
      setCursor(null);
      redrawRef.current();
    },
    cursor: "crosshair",
  });

  const draw = () => {
    const P = cam.proj();
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    drawAxes(c, P, { xName: "x", yName: "y", minPx: 56 });
    if (diag) {
      c.beginPath();
      const a = Math.min(P.lo[0], P.lo[1]),
        b = Math.max(P.hi[0], P.hi[1]);
      c.moveTo(P.X(a), P.Y(a));
      c.lineTo(P.X(b), P.Y(b));
      c.setLineDash([5, 5]);
      c.lineWidth = 1.2;
      c.strokeStyle = "rgba(236,232,223,0.45)";
      c.stroke();
      c.setLineDash([]);
    }
    const d = q.data;
    if (!d) return;
    c.beginPath();
    curvePath(c, P, d.x, d.y);
    haloStroke(c, t.s1, 2);
    const hx = hoverX.current;
    if (hx !== null && d.x.length > 1) {
      // nearest sample
      let k = Math.round(((hx - d.x[0]) / (d.x[d.x.length - 1] - d.x[0])) * (d.x.length - 1));
      k = Math.max(0, Math.min(d.x.length - 1, k));
      const x = d.x[k],
        y = d.y[k];
      const X = P.X(x),
        Y = P.Y(y);
      c.beginPath();
      c.moveTo(Math.round(X) + 0.5, 0);
      c.lineTo(Math.round(X) + 0.5, h);
      c.lineWidth = 1;
      c.strokeStyle = "rgba(236,232,223,0.18)";
      c.stroke();
      const digits = Math.max(2, 1 - Math.floor(Math.log10(P.kx)));
      const xs = x.toFixed(Math.min(digits, 8)).replace("-", "−");
      if (Number.isFinite(y)) {
        c.beginPath();
        c.arc(X, Y, 4, 0, Math.PI * 2);
        c.fillStyle = t.s1;
        c.fill();
        c.lineWidth = 2;
        c.strokeStyle = t.deep;
        c.stroke();
        drawCard(c, X, Math.min(Math.max(Y, 20), h - 20), [`${name}(${xs}) ≈ ${fmt(y, 5)}`], w, h);
      }
      setCursor(`x = ${xs}, ${name}(x) ≈ ${fmt(y, 5)}`);
    }
  };
  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;

  const legend: LegendItem[] = [{ swatch: { kind: "line", colour: t.s1 }, label: <span className="math">y = {name}(x)</span> }];
  if (diag) legend.push({ swatch: { kind: "line", colour: "rgba(236,232,223,0.6)", dash: true, width: 1.4 }, label: <span className="math">y = x</span> });

  const summary = `Plot of ${name} on x from ${fmt(P0.lo[0], 3)} to ${fmt(P0.hi[0], 3)}${map ? " (a map; the line y = x marks fixed points)" : ""}.`;
  return (
    <ViewFrame
      busy={q.busy}
      error={q.error}
      label={summary}
      keys={{
        d: () => setState({ diagonal: !diag }),
        "0": () => setState({ camera: null }),
      }}
    >
      <canvas ref={canvas} role="img" aria-label={summary} />
      <div ref={hit} className="dyn-hit" />
      {map && <ToolStrip toggles={[{ id: "diag", label: "y = x", key: "d", icon: "diagonal", on: diag, set: (v) => setState({ diagonal: v }) }]} />}
      <Legend items={legend} />
    </ViewFrame>
  );
}

/** Path of y = f(x) samples, breaking at non-finite values and at jumps (poles). */
export function curvePath(c: CanvasRenderingContext2D, P: Proj, xs: ArrayLike<number>, ys: ArrayLike<number>) {
  let pen = false,
    lY = 0;
  for (let i = 0; i < xs.length; i++) {
    const X = P.X(xs[i]),
      Y = P.Y(ys[i]);
    if (!Number.isFinite(Y) || Math.abs(Y) > 1e5) {
      pen = false;
      continue;
    }
    if (pen && Math.abs(Y - lY) > P.h * 1.5) pen = false;
    if (pen) c.lineTo(X, Y);
    else c.moveTo(X, Y);
    pen = true;
    lY = Y;
  }
}
