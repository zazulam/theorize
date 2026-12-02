// A real function of two variables as a rotatable shaded surface (Canvas2D, painter's
// algorithm), with contours projected on the floor and critical points.

import { useEffect, useMemo, useRef, useState } from "react";
import { array } from "../../engine/codec";
import { useQuery } from "../../engine/query";
import type { ViewProps } from "../types";
import { niceLevels, type Grid2 } from "./ContourView";
import { critGlyph, critNames, critSelection, type CriticalPoint } from "./data";
import { useRedraw } from "./hooks";
import { drawCard, drawGlyph, fmt, haloText, prepCanvas, ramp, rampCss, rampGradient, robustRange, themeColours, tickLabel, tickStep, ticks } from "./lib";
import { Legend, ToolStrip, ViewFrame, type LegendItem } from "./ui";

type Pt = [number, number];

interface Orbit3 {
  yaw: number;
  pitch: number;
  zoom: number;
}
interface Domain {
  cx: number;
  cy: number;
  span: number;
}

const DEFAULT_VIEW: Orbit3 = { yaw: -0.7, pitch: 0.55, zoom: 0.95 };
const DEFAULT_DOMAIN: Domain = { cx: 0, cy: 0, span: 6 };
const N = 56; // grid cells per side
const ZSCALE = 0.62; // height of the box relative to its half-width

function isOrbit(v: unknown): v is Orbit3 {
  const o = v as Orbit3;
  return !!o && Number.isFinite(o.yaw) && Number.isFinite(o.pitch) && o.zoom > 0;
}

export function SurfaceView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, select, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const wire = state.mode === "Wireframe";
  const showContours = state.contours !== false;
  const showCrit = state.critical !== false;
  const dom: Domain = state.domain && Number((state.domain as Domain).span) > 0 ? (state.domain as Domain) : DEFAULT_DOMAIN;
  const committed: Orbit3 = isOrbit(state.camera) ? (state.camera as Orbit3) : DEFAULT_VIEW;
  const live = useRef<Orbit3>(committed);
  const busyDrag = useRef(false);
  if (!busyDrag.current) live.current = committed;

  const hit = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const hover = useRef<{ X: number; Y: number } | null>(null);
  const [sel, setSel] = useState<number | null>(null);

  const region = { lo: [dom.cx - dom.span / 2, dom.cy - dom.span / 2], hi: [dom.cx + dom.span / 2, dom.cy + dom.span / 2] };
  const grid = useQuery<Grid2>(source, "sample.grid2d", {}, { region, resolution: [N + 1, N + 1] }, (a) => ({
    nx: N + 1,
    ny: N + 1,
    lo: a.payload.region.lo,
    hi: a.payload.region.hi,
    v: array(a.payload.values, a.frames).slice(),
  }));
  const zr = useMemo<[number, number]>(() => {
    if (!grid.data) return [0, 1];
    const [a, b] = robustRange(grid.data.v, 0.002);
    return b > a ? [a, b] : [a - 1, a + 1];
  }, [grid.data]);
  const { levels } = useMemo(() => niceLevels(zr[0], zr[1], 10), [zr]);
  const lvList = useMemo(() => (showContours ? levels : []), [levels, showContours]);
  const linesQ = useQuery<{ level: number; curves: { points: Pt[] }[] }[]>(source, lvList.length ? "contour" : null, { levels: lvList }, { region, resolution: [120, 120] }, (a) => (Array.isArray(a.payload) ? a.payload : []) as never);
  const lines = { data: (showContours ? (linesQ.data ?? []) : []).map((l) => l.curves), busy: linesQ.busy, error: linesQ.error };
  const lvArgs = (showContours ? (linesQ.data ?? []) : []).map((l) => ({ level: l.level }));
  const crit = useQuery<CriticalPoint[]>(source, showCrit ? "analysis.criticalPoints" : null, {}, { region }, (a) => (a.payload.result?.points ?? []) as CriticalPoint[]);
  const cps = useMemo(() => (showCrit ? (crit.data ?? []) : []), [crit.data, showCrit]);

  // ── projection: normalised box [-1, 1]² × [-ZSCALE, ZSCALE] → screen (orthographic) ──
  const project = () => {
    const { yaw, pitch, zoom } = live.current;
    const cy = Math.cos(yaw),
      sy = Math.sin(yaw),
      cp = Math.cos(pitch),
      sp = Math.sin(pitch);
    const s = zoom * Math.min(w, h * 1.15) * 0.32;
    const [z0, z1] = zr;
    const nx = (x: number) => (x - dom.cx) / (dom.span / 2);
    const ny = (y: number) => (y - dom.cy) / (dom.span / 2);
    const nz = (z: number) => ((z - z0) / (z1 - z0 || 1)) * 2 * ZSCALE - ZSCALE;
    // normalised → screen + depth (larger depth = farther)
    const S = (X: number, Y: number, Z: number): [number, number, number] => {
      const x1 = X * cy - Y * sy,
        y1 = X * sy + Y * cy;
      return [w / 2 + s * x1, h / 2 - 4 - s * (y1 * sp + Z * cp), y1 * cp - Z * sp];
    };
    return { S, nx, ny, nz, cp, sp, cy, sy };
  };

  // vertex screen positions (for hover picking)
  const verts = useRef<{ X: Float32Array; Y: Float32Array; D: Float32Array } | null>(null);

  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    const g = grid.data;
    const pr = project();
    const { S, nx, ny, nz } = pr;
    const floor = -ZSCALE - 0.08;
    // floor: square, grid, ticks
    const corners: Pt[] = [
      [-1, -1],
      [1, -1],
      [1, 1],
      [-1, 1],
    ];
    c.beginPath();
    corners.forEach(([a, b], i) => {
      const [X, Y] = S(a, b, floor);
      if (i) c.lineTo(X, Y);
      else c.moveTo(X, Y);
    });
    c.closePath();
    c.fillStyle = "rgba(255,255,255,0.025)";
    c.fill();
    c.lineWidth = 1;
    c.strokeStyle = "rgba(255,255,255,0.14)";
    c.stroke();
    const tstep = tickStep(dom.span, 5, 1);
    const tx = ticks(dom.cx - dom.span / 2, dom.cx + dom.span / 2, tstep);
    const ty = ticks(dom.cy - dom.span / 2, dom.cy + dom.span / 2, tstep);
    c.beginPath();
    for (const x of tx) {
      const [a, b] = S(nx(x), -1, floor),
        [cc, d] = S(nx(x), 1, floor);
      c.moveTo(a, b);
      c.lineTo(cc, d);
    }
    for (const y of ty) {
      const [a, b] = S(-1, ny(y), floor),
        [cc, d] = S(1, ny(y), floor);
      c.moveTo(a, b);
      c.lineTo(cc, d);
    }
    c.strokeStyle = "rgba(255,255,255,0.05)";
    c.stroke();
    // floor contours in ramp colours
    if (showContours) {
      lines.data.forEach((curves, k) => {
        const level = lvArgs[k]?.level;
        if (!curves || level === undefined) return;
        c.beginPath();
        for (const cv of curves)
          cv.points.forEach((q, i) => {
            const [X, Y] = S(nx(q[0]), ny(q[1]), floor);
            if (i) c.lineTo(X, Y);
            else c.moveTo(X, Y);
          });
        c.lineWidth = 1.1;
        c.strokeStyle = rampCss((level - zr[0]) / (zr[1] - zr[0]), 0.75);
        c.stroke();
      });
    }
    // axis tick labels along the two front edges
    c.font = `10px ${t.fontMono}`;
    c.textAlign = "center";
    c.textBaseline = "middle";
    const front = (edge: "x" | "y") => {
      // pick the edge nearer the viewer
      const a = edge === "x" ? S(0, -1, floor)[2] : S(-1, 0, floor)[2];
      const b = edge === "x" ? S(0, 1, floor)[2] : S(1, 0, floor)[2];
      return a < b ? -1 : 1;
    };
    const fy = front("x"),
      fx = front("y");
    for (const x of tx) {
      const [X, Y] = S(nx(x), fy * 1.13, floor);
      haloText(c, tickLabel(x, tstep), X, Y, t.faint);
    }
    for (const y of ty) {
      const [X, Y] = S(fx * 1.13, ny(y), floor);
      haloText(c, tickLabel(y, tstep), X, Y, t.faint);
    }
    c.font = `italic 15px ${t.fontMath}`;
    {
      const [X, Y] = S(0, fy * 1.32, floor);
      haloText(c, "x", X, Y, t.muted);
      const [X2, Y2] = S(fx * 1.32, 0, floor);
      haloText(c, "y", X2, Y2, t.muted);
    }
    // vertical axis at the back corner with z ticks
    {
      const bx = -fx,
        by = -fy;
      const [X0, Y0] = S(bx, by, floor),
        [X1, Y1] = S(bx, by, ZSCALE);
      c.beginPath();
      c.moveTo(X0, Y0);
      c.lineTo(X1, Y1);
      c.lineWidth = 1;
      c.strokeStyle = "rgba(255,255,255,0.14)";
      c.stroke();
      const zstep = tickStep(zr[1] - zr[0], 4, 1);
      c.font = `10px ${t.fontMono}`;
      c.textAlign = "right";
      for (const z of ticks(zr[0], zr[1], zstep)) {
        const [X, Y] = S(bx, by, nz(z));
        c.beginPath();
        c.moveTo(X - 3, Y);
        c.lineTo(X + 3, Y);
        c.stroke();
        haloText(c, tickLabel(z, zstep), X - 6, Y, t.faint);
      }
      c.font = `italic 15px ${t.fontMath}`;
      c.textAlign = "center";
      haloText(c, name, X1, Y1 - 12, t.muted);
    }
    if (!g) return;
    // vertices
    const n = g.nx;
    const VX = new Float32Array(n * n),
      VY = new Float32Array(n * n),
      VD = new Float32Array(n * n),
      VZ = new Float32Array(n * n);
    for (let j = 0; j < n; j++)
      for (let i = 0; i < n; i++) {
        const k = j * n + i;
        const X = -1 + (2 * i) / (n - 1),
          Y = -1 + (2 * j) / (n - 1);
        const raw = g.v[k];
        const Z = Number.isFinite(raw) ? Math.max(-ZSCALE * 1.6, Math.min(ZSCALE * 1.6, nz(raw))) : NaN;
        VZ[k] = Z;
        const [sx, sy, d] = S(X, Y, Number.isFinite(Z) ? Z : 0);
        VX[k] = sx;
        VY[k] = sy;
        VD[k] = d;
      }
    verts.current = { X: VX, Y: VY, D: VD };
    // quads back to front
    const m = n - 1;
    const order = new Int32Array(m * m);
    const depth = new Float32Array(m * m);
    for (let j = 0; j < m; j++)
      for (let i = 0; i < m; i++) {
        const q = j * m + i;
        order[q] = q;
        const k = j * n + i;
        depth[q] = VD[k] + VD[k + 1] + VD[k + n] + VD[k + n + 1];
      }
    order.sort((a, b) => depth[b] - depth[a]);
    // critical points join the painter's order at their own depth
    const marks = cps
      .map((cp, i) => {
        const X = nx(cp.x),
          Y = ny(cp.y);
        if (Math.abs(X) > 1 || Math.abs(Y) > 1) return null;
        const [a, b] = S(X, Y, floor),
          [sx, sy, d] = S(X, Y, nz(cp.f));
        return { i, cp, a, b, sx, sy, d: 4 * d - 10 / N };
      })
      .filter((m): m is NonNullable<typeof m> => m !== null)
      .sort((p1, p2) => p2.d - p1.d);
    let mi = 0;
    const drawMark = (m: (typeof marks)[number]) => {
      c.beginPath();
      c.moveTo(m.a, m.b);
      c.lineTo(m.sx, m.sy);
      c.setLineDash([2, 3]);
      c.lineWidth = 1;
      c.strokeStyle = "rgba(236,232,223,0.45)";
      c.stroke();
      c.setLineDash([]);
      c.beginPath();
      c.arc(m.a, m.b, 2, 0, Math.PI * 2);
      c.fillStyle = "rgba(236,232,223,0.6)";
      c.fill();
      drawGlyph(c, m.sx, m.sy, critGlyph(m.cp), { selected: sel === m.i });
    };
    // light from upper left, in normalised space
    const L = [-0.45, 0.35, 0.82];
    const ll = Math.hypot(L[0], L[1], L[2]);
    const cellW = 2 / m;
    c.lineJoin = "round";
    for (let o = 0; o < order.length; o++) {
      const q = order[o];
      while (mi < marks.length && marks[mi].d > depth[q]) drawMark(marks[mi++]);
      const j = Math.floor(q / m),
        i = q % m;
      const k = j * n + i;
      const z00 = VZ[k],
        z10 = VZ[k + 1],
        z01 = VZ[k + n],
        z11 = VZ[k + n + 1];
      if (!(Number.isFinite(z00) && Number.isFinite(z10) && Number.isFinite(z01) && Number.isFinite(z11))) continue;
      c.beginPath();
      c.moveTo(VX[k], VY[k]);
      c.lineTo(VX[k + 1], VY[k + 1]);
      c.lineTo(VX[k + n + 1], VY[k + n + 1]);
      c.lineTo(VX[k + n], VY[k + n]);
      c.closePath();
      if (wire) {
        c.fillStyle = t.deep;
        c.fill();
        const tz = ((z00 + z11) / 2 + ZSCALE) / (2 * ZSCALE);
        c.lineWidth = 0.9;
        c.strokeStyle = rampCss(Math.max(0, Math.min(1, tz)) * 0.75 + 0.25, 0.85);
        c.stroke();
        continue;
      }
      // normal from the two diagonals
      const dzx = (z10 + z11 - z00 - z01) / 2 / cellW,
        dzy = (z01 + z11 - z00 - z10) / 2 / cellW;
      const nl = Math.hypot(dzx, dzy, 1);
      const lam = Math.abs((-dzx * L[0] - dzy * L[1] + L[2]) / (nl * ll));
      const shade = 0.38 + 0.62 * lam;
      const tz = ((z00 + z10 + z01 + z11) / 4 + ZSCALE) / (2 * ZSCALE);
      const [r, gg, b] = ramp(Math.max(0, Math.min(1, tz)));
      const col = `rgb(${Math.round(r * shade)}, ${Math.round(gg * shade)}, ${Math.round(b * shade)})`;
      c.fillStyle = col;
      c.fill();
      c.lineWidth = 0.6;
      c.strokeStyle = (i % 4 === 0 || j % 4 === 0) && m > 24 ? `rgba(${Math.round(r * shade * 0.7)}, ${Math.round(gg * shade * 0.7)}, ${Math.round(b * shade * 0.7)}, 1)` : col;
      c.stroke();
    }
    while (mi < marks.length) drawMark(marks[mi++]);
    // hover readout
    const hv = hover.current;
    if (hv && !busyDrag.current) {
      const k = pick(hv.X, hv.Y);
      if (k >= 0) {
        const i = k % n,
          j = Math.floor(k / n);
        const x = g.lo[0] + ((g.hi[0] - g.lo[0]) * i) / (n - 1),
          y = g.lo[1] + ((g.hi[1] - g.lo[1]) * j) / (n - 1);
        c.beginPath();
        c.arc(VX[k], VY[k], 4, 0, Math.PI * 2);
        c.lineWidth = 2;
        c.strokeStyle = t.ink;
        c.stroke();
        drawCard(c, VX[k], VY[k], [`${name}(${fmt(x, 3)}, ${fmt(y, 3)})`, `≈ ${fmt(g.v[k], 4)}`], w, h);
      }
    }
  };

  /** The front-most grid vertex near a screen point. */
  const pick = (X: number, Y: number): number => {
    const v = verts.current;
    if (!v) return -1;
    let best = -1,
      bd = Infinity;
    const r = Math.max(6, (Math.min(w, h) * 0.34 * live.current.zoom * 2) / N);
    for (let k = 0; k < v.X.length; k++) {
      const dx = v.X[k] - X,
        dy = v.Y[k] - Y;
      if (dx * dx + dy * dy > r * r) continue;
      if (v.D[k] < bd) {
        bd = v.D[k];
        best = k;
      }
    }
    return best;
  };
  const cpAt = (X: number, Y: number): number => {
    const { S, nx, ny, nz } = project();
    let best = -1,
      bd = 11;
    cps.forEach((cp, i) => {
      const [sx, sy] = S(nx(cp.x), ny(cp.y), nz(cp.f));
      const d = Math.hypot(sx - X, sy - Y);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    return best;
  };

  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;
  const latest = useRef({ setState, select, setCursor, cpAt, cps, name, dom });
  latest.current = { setState, select, setCursor, cpAt, cps, name, dom };

  // rotate by drag, zoom by wheel, reset by double-click; click selects critical points
  useEffect(() => {
    const el = hit.current;
    if (!el) return;
    const pos = (e: MouseEvent): [number, number] => {
      const r = el.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    };
    let down: { X: number; Y: number; o: Orbit3; moved: boolean } | null = null;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const commit = () => {
      const o = live.current;
      const r = (v: number) => Number(v.toFixed(4));
      busyDrag.current = false;
      latest.current.setState({ camera: { yaw: r(o.yaw), pitch: r(o.pitch), zoom: r(o.zoom) } });
    };
    const onDown = (e: PointerEvent) => {
      if (e.button !== 0) return;
      const [X, Y] = pos(e);
      down = { X, Y, o: { ...live.current }, moved: false };
      el.setPointerCapture(e.pointerId);
      el.closest<HTMLElement>(".dyn-view")?.focus({ preventScroll: true });
    };
    const onMove = (e: PointerEvent) => {
      const [X, Y] = pos(e);
      if (!down) {
        hover.current = { X, Y };
        el.style.cursor = latest.current.cpAt(X, Y) >= 0 ? "pointer" : "grab";
        redrawRef.current();
        const k = pick(X, Y);
        const v = verts.current;
        if (k >= 0 && v && grid.data) {
          const n = grid.data.nx;
          const g = grid.data;
          const x = g.lo[0] + ((g.hi[0] - g.lo[0]) * (k % n)) / (n - 1),
            y = g.lo[1] + ((g.hi[1] - g.lo[1]) * Math.floor(k / n)) / (n - 1);
          latest.current.setCursor(`(${fmt(x, 3)}, ${fmt(y, 3)}) · ${latest.current.name} ≈ ${fmt(g.v[k], 4)}`);
        } else latest.current.setCursor(null);
        return;
      }
      if (!down.moved && Math.hypot(X - down.X, Y - down.Y) < 4) return;
      down.moved = true;
      busyDrag.current = true;
      el.style.cursor = "grabbing";
      live.current = {
        ...down.o,
        yaw: down.o.yaw - (X - down.X) * 0.008,
        pitch: Math.max(0.02, Math.min(Math.PI / 2 - 0.02, down.o.pitch + (Y - down.Y) * 0.008)),
      };
      redrawRef.current();
    };
    const onUp = (e: PointerEvent) => {
      if (!down) return;
      const d = down;
      down = null;
      el.style.cursor = "grab";
      if (d.moved) commit();
      else {
        const [X, Y] = pos(e);
        const i = latest.current.cpAt(X, Y);
        if (i >= 0) {
          setSel(i);
          latest.current.select(critSelection(latest.current.cps[i], latest.current.name, latest.current.dom.span));
        } else {
          setSel(null);
          latest.current.select(null);
        }
      }
    };
    const onLeave = () => {
      hover.current = null;
      latest.current.setCursor(null);
      redrawRef.current();
    };
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const dy = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY;
      busyDrag.current = true;
      live.current = { ...live.current, zoom: Math.max(0.3, Math.min(6, live.current.zoom * Math.exp(-Math.max(-0.5, Math.min(0.5, dy * 0.0015))))) };
      redrawRef.current();
      if (timer) clearTimeout(timer);
      timer = setTimeout(commit, 220);
    };
    const onDbl = () => {
      busyDrag.current = false;
      latest.current.setState({ camera: null, domain: null });
    };
    el.addEventListener("pointerdown", onDown);
    el.addEventListener("pointermove", onMove);
    el.addEventListener("pointerup", onUp);
    el.addEventListener("pointercancel", onUp);
    el.addEventListener("pointerleave", onLeave);
    el.addEventListener("wheel", onWheel, { passive: false });
    el.addEventListener("dblclick", onDbl);
    return () => {
      el.removeEventListener("pointerdown", onDown);
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("pointerup", onUp);
      el.removeEventListener("pointercancel", onUp);
      el.removeEventListener("pointerleave", onLeave);
      el.removeEventListener("wheel", onWheel);
      el.removeEventListener("dblclick", onDbl);
      if (timer) clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [grid.data, w, h]);

  const rotate = (dy: number, dp: number) => {
    const o = live.current;
    setState({ camera: { ...o, yaw: o.yaw + dy, pitch: Math.max(0.02, Math.min(Math.PI / 2 - 0.02, o.pitch + dp)) } });
  };
  const scaleDomain = (f: number) => setState({ domain: { ...dom, span: Number((dom.span * f).toPrecision(6)) } });

  const glyphs = [...new Set(cps.map(critGlyph))];
  const legend: LegendItem[] = [{ swatch: { kind: "ramp", gradient: rampGradient(), lo: fmt(zr[0], 3), hi: fmt(zr[1], 3) }, label: <span className="math">{name}</span> }];
  glyphs.forEach((g) => legend.push({ swatch: { kind: "glyph", glyph: g }, label: critNames[g] }));
  const summary = `Surface of ${name} over [${fmt(region.lo[0], 3)}, ${fmt(region.hi[0], 3)}] × [${fmt(region.lo[1], 3)}, ${fmt(region.hi[1], 3)}], heights ${fmt(zr[0], 3)} to ${fmt(zr[1], 3)}; ${cps.length} critical point${cps.length === 1 ? "" : "s"}.`;
  return (
    <ViewFrame
      busy={grid.busy || lines.busy || crit.busy}
      error={grid.error ?? lines.error ?? crit.error}
      label={summary}
      keys={{
        c: () => setState({ contours: !showContours }),
        k: () => setState({ critical: !showCrit }),
        arrowleft: () => rotate(0.15, 0),
        arrowright: () => rotate(-0.15, 0),
        arrowup: () => rotate(0, 0.1),
        arrowdown: () => rotate(0, -0.1),
        "+": () => scaleDomain(1.5),
        "=": () => scaleDomain(1.5),
        "-": () => scaleDomain(1 / 1.5),
        "0": () => setState({ camera: null, domain: null }),
        escape: () => {
          setSel(null);
          select(null);
        },
      }}
    >
      <canvas ref={canvas} role="img" aria-label={summary} />
      <div ref={hit} className="dyn-hit" style={{ cursor: "grab" }} />
      <ToolStrip
        toggles={[
          { id: "contours", label: "Contours", key: "c", icon: "contours", on: showContours, set: (v) => setState({ contours: v }) },
          { id: "crit", label: "Critical points", key: "k", icon: "points", on: showCrit, set: (v) => setState({ critical: v }) },
        ]}
      >
        <span className="dyn-sep" />
        <button type="button" className="dyn-tool" title="Smaller domain (−)" onClick={() => scaleDomain(1 / 1.5)}>
          −
        </button>
        <span className="dyn-domain mono">
          [{fmt(region.lo[0], 3)}, {fmt(region.hi[0], 3)}]²
        </span>
        <button type="button" className="dyn-tool" title="Larger domain (+)" onClick={() => scaleDomain(1.5)}>
          +
        </button>
      </ToolStrip>
      <Legend items={legend} />
    </ViewFrame>
  );
}
