// Cobweb diagram of a 1-D map: the graph, the line y = x, and the cobweb from a draggable x₀.

import { useEffect, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { ViewProps } from "../types";
import { useSamples1D } from "./data";
import { useCamera2D, useRedraw, type DragHandler } from "./hooks";
import { alpha, drawAxes, drawHandle, fmt, haloStroke, isCam, prepCanvas, projection, robustRange, themeColours, tickStep, type Cam } from "./lib";
import { curvePath } from "./PlotView";
import { Legend, NumField, ToolStrip, ViewFrame, type LegendItem } from "./ui";

type Pt = [number, number];

export function CobwebView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const x0 = typeof state.x0 === "number" ? state.x0 : 0.2;
  const n = typeof state.n === "number" ? Math.max(1, Math.min(5000, Math.round(state.n))) : 40;
  const hit = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const dragX = useRef<number | null>(null);

  const cob = useQuery<Pt[]>(source, "cobweb", { x0, n }, {}, (a) => (a.payload.cobweb ?? []) as Pt[]);

  // Fit the camera to the first cobweb (and again after a reset), not on every x₀ move.
  const fit = useRef<Cam | null>(null);
  useEffect(() => {
    if (state.camera === null) fit.current = null;
  }, [state.camera]);
  if (!fit.current && cob.data && cob.data.length) {
    const vs = cob.data.flat().concat([x0, 0]);
    let [a, b] = robustRange(vs, 0);
    if (!(b - a > 1e-9)) {
      a -= 1;
      b += 1;
    }
    fit.current = { cx: (a + b) / 2, cy: (a + b) / 2, span: (b - a) * 1.3 };
  }
  const fallback = fit.current ?? { cx: 0.5, cy: 0.5, span: 1.4 };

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
      setCursor(`(${fmt(P.x(X), 3)}, ${fmt(P.y(Y), 3)})`);
    },
    onLeave: () => setCursor(null),
    grab: (X, Y) => grab(X, Y),
    cursorAt: (X, Y) => (onHandle(X, Y) ? "ew-resize" : null),
    cursor: "grab",
  });

  const P0 = projection(isCam(state.camera) ? (state.camera as Cam) : fallback, w, h);
  const span = P0.hi[0] - P0.lo[0];
  const graph = useSamples1D(source, object, P0.lo[0] - 0.25 * span, P0.hi[0] + 0.25 * span, Math.min(1200, Math.max(120, w)));

  const onHandle = (X: number, Y: number) => {
    const P = cam.proj();
    return Math.hypot(P.X(dragX.current ?? x0) - X, P.Y(0) - Y) < 11;
  };
  function grab(X: number, Y: number): DragHandler | null {
    if (!onHandle(X, Y)) return null;
    let last = 0;
    const put = (X2: number, final: boolean) => {
      const P = cam.proj();
      const step = Math.pow(10, Math.floor(Math.log10(P.kx)));
      const v = Number((Math.round(P.x(X2) / step) * step).toPrecision(8));
      dragX.current = final ? null : v;
      const now = performance.now();
      if (final || now - last > 40) {
        last = now;
        setState({ x0: v });
      }
      redrawRef.current();
    };
    return { move: (X2) => put(X2, false), end: (X2) => put(X2, true), cursor: "ew-resize" };
  }

  const draw = () => {
    const P = cam.proj();
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    drawAxes(c, P, { xName: "x", yName: "y" });
    // y = x
    const a = Math.min(P.lo[0], P.lo[1]),
      b = Math.max(P.hi[0], P.hi[1]);
    c.beginPath();
    c.moveTo(P.X(a), P.Y(a));
    c.lineTo(P.X(b), P.Y(b));
    c.setLineDash([5, 5]);
    c.lineWidth = 1.2;
    c.strokeStyle = "rgba(236,232,223,0.4)";
    c.stroke();
    c.setLineDash([]);
    // graph
    if (graph.data) {
      c.beginPath();
      curvePath(c, P, graph.data.x, graph.data.y);
      haloStroke(c, t.s1, 2);
    }
    // cobweb, later steps brighter
    const path = cob.data ?? [];
    const m = path.length;
    c.lineCap = "round";
    for (let i = 1; i < m; i++) {
      const f = i / Math.max(1, m - 1);
      c.beginPath();
      c.moveTo(P.X(path[i - 1][0]), P.Y(path[i - 1][1]));
      c.lineTo(P.X(path[i][0]), P.Y(path[i][1]));
      c.lineWidth = 1.3;
      c.strokeStyle = alpha(t.accent, 0.25 + 0.7 * f);
      c.stroke();
    }
    // iterates on the diagonal
    for (let i = 2; i < m; i += 2) {
      const f = i / Math.max(1, m - 1);
      c.beginPath();
      c.arc(P.X(path[i][0]), P.Y(path[i][1]), 2.2, 0, Math.PI * 2);
      c.fillStyle = alpha(t.ink, 0.3 + 0.7 * f);
      c.fill();
    }
    // x₀ handle
    const hx = dragX.current ?? x0;
    drawHandle(c, P.X(hx), P.Y(0), t.accent, dragX.current !== null);
    c.textBaseline = "top";
    c.textAlign = "right";
    c.fillStyle = t.accent;
    c.font = `italic 15px ${t.fontMath}`;
    c.fillText("x", P.X(hx) + 1, P.Y(0) + 9);
    c.textAlign = "left";
    c.font = `10px ${t.fontMath}`;
    c.fillText("0", P.X(hx) + 1, P.Y(0) + 17);
  };
  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;

  const last = cob.data && cob.data.length ? cob.data[cob.data.length - 1][1] : null;
  const summary = `Cobweb of ${name} from x₀ = ${fmt(x0, 4)}, ${n} iterations${last !== null ? `; x_${n} ≈ ${fmt(last, 4)}` : ""}.`;
  const legend: LegendItem[] = [
    { swatch: { kind: "line", colour: t.s1 }, label: <span className="math">y = {name}(x)</span> },
    { swatch: { kind: "line", colour: "rgba(236,232,223,0.6)", dash: true, width: 1.4 }, label: <span className="math">y = x</span> },
    { swatch: { kind: "line", colour: t.accent, width: 1.4 }, label: "cobweb" },
    { swatch: { kind: "handle", colour: t.accent }, label: "x₀ · drag" },
  ];
  const nudge = (d: number) => {
    const P = cam.proj();
    const inc = tickStep(P.hi[0] - P.lo[0], 200, 1);
    setState({ x0: Number((Math.round(x0 / inc + d) * inc).toPrecision(8)) });
  };
  return (
    <ViewFrame
      busy={cob.busy || graph.busy}
      error={cob.error ?? graph.error}
      label={summary}
      keys={{
        arrowleft: () => nudge(-1),
        arrowright: () => nudge(1),
        "+": () => setState({ n: n + 10 }),
        "=": () => setState({ n: n + 10 }),
        "-": () => setState({ n: Math.max(1, n - 10) }),
        "0": () => setState({ camera: null }),
      }}
    >
      <canvas ref={canvas} role="img" aria-label={summary} />
      <div ref={hit} className="dyn-hit" />
      <ToolStrip>
        <NumField label="x₀" value={x0} format={(v) => fmt(v, 6).replace("−", "-")} onCommit={(v) => setState({ x0: v })} title="Starting value (drag the ◇ on the x-axis, or ← →)" />
        <NumField label="steps" value={n} width={48} onCommit={(v) => setState({ n: Math.max(1, Math.min(5000, Math.round(v))) })} title="Iterations (+ / −)" />
      </ToolStrip>
      <Legend items={legend} />
    </ViewFrame>
  );
}
