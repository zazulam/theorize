// Orbit of a 1-D map as a time series x₀, x₁, x₂, … (drag the first point to move x₀).

import { useEffect, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { ViewProps } from "../types";
import { useCamera2D, useRedraw, type DragHandler } from "./hooks";
import { alpha, drawAxes, drawCard, drawHandle, fmt, prepCanvas, robustRange, themeColours, type Cam } from "./lib";
import { Legend, NumField, ToolStrip, ViewFrame, type LegendItem } from "./ui";

export function OrbitView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const x0 = typeof state.x0 === "number" ? state.x0 : 0.2;
  const n = typeof state.n === "number" ? Math.max(1, Math.min(100000, Math.round(state.n))) : 100;
  const hit = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const hoverK = useRef<number | null>(null);
  const dragY = useRef<number | null>(null);

  const orbit = useQuery<number[]>(source, "orbit", { x0, n }, {}, (a) => (a.payload.orbit ?? []) as number[]);

  const fit = useRef<{ cam: Cam; n: number } | null>(null);
  useEffect(() => {
    if (state.camera === null) fit.current = null;
  }, [state.camera]);
  if ((!fit.current || fit.current.n !== n) && orbit.data && orbit.data.length) {
    let [a, b] = robustRange(orbit.data.concat([x0]), 0);
    if (!(b - a > 1e-9)) {
      a -= 1;
      b += 1;
    }
    const pad = (b - a) * 0.15;
    fit.current = { n, cam: { cx: n / 2, cy: (a + b) / 2, span: n * 1.08 + 2, yspan: b - a + 2 * pad } };
  }
  const fallback = fit.current?.cam ?? { cx: n / 2, cy: 0.5, span: n * 1.08 + 2, yspan: 1.4 };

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
      const k = Math.round(P.x(X));
      const d = orbit.data ?? [];
      hoverK.current = k >= 0 && k < d.length ? k : null;
      setCursor(hoverK.current !== null ? `n = ${k}, x ≈ ${fmt(d[k], 6)}` : null);
      redrawRef.current();
    },
    onLeave: () => {
      hoverK.current = null;
      setCursor(null);
      redrawRef.current();
    },
    grab: (X, Y) => grab(X, Y),
    cursorAt: (X, Y) => (onHandle(X, Y) ? "ns-resize" : null),
    cursor: "grab",
  });

  const onHandle = (X: number, Y: number) => {
    const P = cam.proj();
    return Math.hypot(P.X(0) - X, P.Y(dragY.current ?? x0) - Y) < 11;
  };
  function grab(X: number, Y: number): DragHandler | null {
    if (!onHandle(X, Y)) return null;
    let last = 0;
    const put = (Y2: number, final: boolean) => {
      const P = cam.proj();
      const step = Math.pow(10, Math.floor(Math.log10(P.ky)));
      const v = Number((Math.round(P.y(Y2) / step) * step).toPrecision(8));
      dragY.current = final ? null : v;
      const now = performance.now();
      if (final || now - last > 40) {
        last = now;
        setState({ x0: v });
      }
      redrawRef.current();
    };
    return { move: (_X, Y2) => put(Y2, false), end: (_X, Y2) => put(Y2, true), cursor: "ns-resize" };
  }

  const draw = () => {
    const P = cam.proj();
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    drawAxes(c, P, { xName: "n", yName: "xₙ", minPx: 56 });
    const d = orbit.data ?? [];
    const pxPer = 1 / P.kx;
    // connecting line
    c.beginPath();
    d.forEach((v, k) => (k ? c.lineTo(P.X(k), P.Y(v)) : c.moveTo(P.X(k), P.Y(v))));
    c.lineWidth = 1;
    c.lineJoin = "round";
    c.strokeStyle = alpha(t.s1, 0.4);
    c.stroke();
    // points (smaller when dense)
    const r = Math.max(1.2, Math.min(3.2, pxPer / 3));
    c.fillStyle = t.s1;
    c.beginPath();
    d.forEach((v, k) => {
      const X = P.X(k),
        Y = P.Y(v);
      if (X < -5 || X > w + 5) return;
      c.moveTo(X + r, Y);
      c.arc(X, Y, r, 0, Math.PI * 2);
    });
    c.fill();
    // x₀ handle
    drawHandle(c, P.X(0), P.Y(dragY.current ?? x0), t.accent, dragY.current !== null);
    const k = hoverK.current;
    if (k !== null && d[k] !== undefined) {
      const X = P.X(k),
        Y = P.Y(d[k]);
      c.beginPath();
      c.moveTo(Math.round(X) + 0.5, 0);
      c.lineTo(Math.round(X) + 0.5, h);
      c.lineWidth = 1;
      c.strokeStyle = "rgba(236,232,223,0.18)";
      c.stroke();
      c.beginPath();
      c.arc(X, Y, 4.5, 0, Math.PI * 2);
      c.lineWidth = 2;
      c.strokeStyle = t.ink;
      c.stroke();
      drawCard(c, X, Y, [`n = ${k}`, `x ≈ ${fmt(d[k], 6)}`], w, h);
    }
  };
  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;

  const d = orbit.data ?? [];
  const summary = `Orbit of ${name} from x₀ = ${fmt(x0, 4)}: ${d.length} values${d.length ? `, last ≈ ${fmt(d[d.length - 1], 4)}` : ""}${d.length && d.length < n + 1 ? " (stopped: not finite)" : ""}.`;
  const legend: LegendItem[] = [
    { swatch: { kind: "line", colour: t.s1 }, label: <span className="math">xₙ₊₁ = {name}(xₙ)</span> },
    { swatch: { kind: "handle", colour: t.accent }, label: "x₀ · drag" },
  ];
  return (
    <ViewFrame
      busy={orbit.busy}
      error={orbit.error}
      label={summary}
      keys={{
        "+": () => setState({ n: n * 2 }),
        "=": () => setState({ n: n * 2 }),
        "-": () => setState({ n: Math.max(1, Math.round(n / 2)) }),
        "0": () => setState({ camera: null }),
      }}
    >
      <canvas ref={canvas} role="img" aria-label={summary} />
      <div ref={hit} className="dyn-hit" />
      <ToolStrip>
        <NumField label="x₀" value={x0} format={(v) => fmt(v, 6).replace("−", "-")} onCommit={(v) => setState({ x0: v })} title="Starting value (or drag the ◇ at n = 0)" />
        <NumField label="steps" value={n} width={56} onCommit={(v) => setState({ n: Math.max(1, Math.min(100000, Math.round(v))) })} title="Iterations (+ doubles, − halves)" />
      </ToolStrip>
      <Legend items={legend} />
    </ViewFrame>
  );
}
