// Phase plane of a planar vector field: arrows / streamlines / particles, fixed points with
// stability glyphs, limit cycles, nullclines, trajectories from clicked points, a probe.

import { useEffect, useMemo, useRef, useState } from "react";
import { array } from "../../engine/codec";
import { useQuery } from "../../engine/query";
import type { Answer, ViewProps } from "../types";
import { regionOf, useCamera2D, useQueryList, useRedraw, type DragHandler } from "./hooks";
import {
  alpha,
  arrowHead,
  drawAxes,
  drawCard,
  drawGlyph,
  drawHandle,
  fmt,
  fmtEigen,
  fmtMatrix,
  fmtPoint,
  haloStroke,
  haloText,
  polyline,
  prefersReducedMotion,
  prepCanvas,
  projection,
  seriesColour,
  themeColours,
  type Cam,
  type Glyph,
  type Proj,
} from "./lib";
import { Legend, ToolStrip, ViewFrame, type LegendItem, type Tool } from "./ui";

type Pt = [number, number];

interface FixedPoint {
  point: Pt;
  residual: number;
  jacobian: [Pt, Pt];
  classification: {
    trace: number;
    det: number;
    eigenvalues: unknown[];
    kind: string;
    stability: string;
    rotation: number;
    hyperbolic: boolean;
    label: string;
  };
}

interface LimitCycle {
  s: number;
  point: Pt;
  period: number;
  multiplier: number;
  stability: string;
  orbit: Pt[];
}

interface Trajectory {
  t: number[];
  points: Pt[];
  start_index: number;
}

interface Curve {
  points: Pt[];
  closed: boolean;
}

interface Grid {
  nx: number;
  ny: number;
  lo: Pt;
  hi: Pt;
  v: Float64Array;
}

const TOOLS: Tool[] = [
  { id: "pan", label: "Pan", key: "h", icon: "pan" },
  { id: "trajectory", label: "Trajectory", key: "t", icon: "trajectory" },
  { id: "probe", label: "Probe", key: "p", icon: "probe" },
  { id: "erase", label: "Erase", key: "e", icon: "erase" },
];

const DEFAULT_CAM: Cam = { cx: 0, cy: 0, span: 4 };
const ARROW_PX = 30;

function glyphOf(fp: FixedPoint): Glyph {
  const c = fp.classification;
  if (c.kind === "saddle") return "saddle";
  if (c.kind === "centre") return "centre";
  if (c.kind === "degenerate") return "degenerate";
  return c.stability === "stable" ? "stable" : c.stability === "unstable" ? "unstable" : "centre";
}

function gridOf(a: Answer, nx: number, ny: number): Grid {
  const r = a.payload.region as { lo: Pt; hi: Pt };
  return { nx, ny, lo: r.lo, hi: r.hi, v: array(a.payload.values, a.frames) };
}

/** Bilinear field value from a sampled grid (for particles). */
function sampleGrid(g: Grid, x: number, y: number, out: Float64Array): boolean {
  const fx = ((x - g.lo[0]) / (g.hi[0] - g.lo[0])) * (g.nx - 1);
  const fy = ((y - g.lo[1]) / (g.hi[1] - g.lo[1])) * (g.ny - 1);
  if (!(fx >= 0 && fy >= 0 && fx <= g.nx - 1 && fy <= g.ny - 1)) return false;
  const i = Math.min(Math.floor(fx), g.nx - 2),
    j = Math.min(Math.floor(fy), g.ny - 2);
  const s = fx - i,
    t = fy - j;
  for (let k = 0; k < 2; k++) {
    const a = g.v[(j * g.nx + i) * 2 + k],
      b = g.v[(j * g.nx + i + 1) * 2 + k],
      c = g.v[((j + 1) * g.nx + i) * 2 + k],
      d = g.v[((j + 1) * g.nx + i + 1) * 2 + k];
    out[k] = (a * (1 - s) + b * s) * (1 - t) + (c * (1 - s) + d * s) * t;
  }
  return Number.isFinite(out[0]) && Number.isFinite(out[1]);
}

/** 85th-percentile speed of a grid (the reference for arrow and particle shading). */
function refSpeed(v: Float64Array): number {
  const m: number[] = [];
  for (let i = 0; i + 1 < v.length; i += 2) {
    const s = Math.hypot(v[i], v[i + 1]);
    if (Number.isFinite(s)) m.push(s);
  }
  if (!m.length) return 1;
  m.sort((a, b) => a - b);
  return m[Math.floor(0.85 * (m.length - 1))] || 1;
}

const SHADES = 6;
const shadeOf = (m: number, ref: number) => Math.max(0, Math.min(SHADES - 1, Math.floor(Math.sqrt(m / ref) * (SHADES - 1) + 0.5)));
const shadeAlpha = (k: number) => 0.22 + (0.5 * k) / (SHADES - 1);

function distToPolyline(p: Proj, pts: Pt[], X: number, Y: number): number {
  let best = Infinity;
  for (let i = 1; i < pts.length; i++) {
    const ax = p.X(pts[i - 1][0]),
      ay = p.Y(pts[i - 1][1]),
      bx = p.X(pts[i][0]),
      by = p.Y(pts[i][1]);
    const dx = bx - ax,
      dy = by - ay;
    const l2 = dx * dx + dy * dy;
    const t = l2 > 0 ? Math.max(0, Math.min(1, ((X - ax) * dx + (Y - ay) * dy) / l2)) : 0;
    const d = Math.hypot(X - (ax + t * dx), Y - (ay + t * dy));
    if (d < best) best = d;
  }
  return best;
}

function cycleRadius(lc: LimitCycle, centre: Pt | null): number | null {
  if (!centre || lc.orbit.length < 8) return null;
  const r = lc.orbit.map((q) => Math.hypot(q[0] - centre[0], q[1] - centre[1]));
  const mean = r.reduce((a, b) => a + b, 0) / r.length;
  const sd = Math.sqrt(r.reduce((a, b) => a + (b - mean) ** 2, 0) / r.length);
  return sd < 0.02 * mean ? mean : null;
}

export function PhaseView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, select, setCursor } = p;
  const t = themeColours();
  const reduced = useMemo(prefersReducedMotion, []);
  const rawMode = (state.mode as string) ?? "Arrows";
  const mode = rawMode === "Particles" && reduced ? "Streamlines" : rawMode;
  const [tool, setTool] = useState<string>((state.tool as string) ?? "trajectory");
  const showNull = state.nullclines === true;
  const starts = useMemo(() => ((Array.isArray(state.trajectories) ? state.trajectories : []) as Pt[]).filter((q) => Array.isArray(q) && q.length === 2), [state.trajectories]);

  const hit = useRef<HTMLDivElement>(null);
  const base = useRef<HTMLCanvasElement>(null);
  const trails = useRef<HTMLCanvasElement>(null);
  const over = useRef<HTMLCanvasElement>(null);
  const [selKey, setSelKey] = useState<string | null>(null);
  const hoverFp = useRef<number>(-1);
  const drag = useRef<{ i: number; at: Pt } | null>(null);
  const probe = useRef<{ at: Pt; v: Pt | null } | null>(null);

  const redrawRef = useRef<() => void>(() => {});
  const cam = useCamera2D({
    el: hit,
    state,
    setState,
    fallback: DEFAULT_CAM,
    width: w,
    height: h,
    redraw: () => redrawRef.current(),
    onClick: (X, Y) => onClick(X, Y),
    onHover: (X, Y) => onHover(X, Y),
    onLeave: () => {
      setCursor(null);
      probe.current = null;
      hoverFp.current = -1;
      redrawRef.current();
    },
    grab: (X, Y) => grab(X, Y),
    cursorAt: (X, Y) => (startAt(X, Y) >= 0 ? "move" : fpAt(X, Y) >= 0 ? "pointer" : tool === "pan" ? "grab" : tool === "erase" ? "not-allowed" : "crosshair"),
  });

  // ── queries (on the committed camera) ──
  const P0 = projection(cam.committed, w, h);
  const region = regionOf(P0, 0.02);
  const fps = useQuery<FixedPoint[]>(source, "analysis.fixedPoints", {}, { region }, (a) => (a.payload.items ?? []) as FixedPoint[]);

  const lattice = useMemo(() => {
    const g = ARROW_PX * P0.kx;
    const i0 = Math.ceil(P0.lo[0] / g),
      i1 = Math.max(Math.floor(P0.hi[0] / g), i0 + 1);
    const j0 = Math.ceil(P0.lo[1] / g),
      j1 = Math.max(Math.floor(P0.hi[1] / g), j0 + 1);
    const r = (v: number) => Number(v.toPrecision(10));
    return { region: { lo: [r(i0 * g), r(j0 * g)], hi: [r(i1 * g), r(j1 * g)] }, resolution: [i1 - i0 + 1, j1 - j0 + 1] };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [JSON.stringify(cam.committed), w, h]);
  const arrows = useQuery<Grid>(source, mode === "Arrows" ? "sample.grid2d" : null, {}, lattice, (a) => gridOf(a, lattice.resolution[0], lattice.resolution[1]));

  const dsep = Number(((P0.hi[0] - P0.lo[0] + P0.hi[1] - P0.lo[1]) / 2 / 30).toPrecision(3));
  const streams = useQuery<{ points: Pt[]; speeds: number[] }[]>(source, mode === "Streamlines" ? "streamlines" : null, { dsep }, { region: regionOf(P0, 0) }, (a) => a.payload as never);

  const pres = [Math.min(200, Math.max(24, Math.round(w / 6))), Math.min(200, Math.max(24, Math.round(h / 6)))];
  const pRegion = regionOf(P0, 0.1);
  const pgrid = useQuery<Grid>(source, mode === "Particles" ? "sample.grid2d" : null, {}, { region: pRegion, resolution: pres }, (a) => gridOf(a, pres[0], pres[1]));

  const trajArgs = useMemo(() => starts.map((s) => ({ start: s, t: 40, tBack: 6 })), [starts]);
  const trajs = useQueryList<Trajectory>(source, "trajectory", trajArgs, {}, (a) => a.payload as Trajectory);

  const fpList = fps.data ?? [];
  const cycleArgs = useMemo(
    () =>
      fpList
        .filter((f) => f.classification.kind !== "saddle" && f.classification.kind !== "degenerate")
        .slice(0, 4)
        .map((f) => ({ origin: f.point.map((v) => Number(v.toPrecision(8)) + 0) as Pt, direction: [1, 0] })),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [JSON.stringify(fpList.map((f) => f.point.map((v) => Number(v.toPrecision(8)))))],
  );
  const cyclesQ = useQueryList<LimitCycle[]>(source, "analysis.limitCycles", cycleArgs, {}, (a) => (a.payload.items ?? []) as LimitCycle[]);
  const cycles = useMemo(() => {
    const out: { lc: LimitCycle; centre: Pt }[] = [];
    cyclesQ.data.forEach((list, k) =>
      (list ?? []).forEach((lc) => {
        if (lc.orbit.length < 3) return;
        const dup = out.some((o) => Math.abs(o.lc.period - lc.period) < 1e-3 * lc.period && distToPolyline(projection(cam.committed, w, h), o.lc.orbit, P0.X(lc.point[0]), P0.Y(lc.point[1])) < 2);
        if (!dup) out.push({ lc, centre: cycleArgs[k]?.origin ?? [0, 0] });
      }),
    );
    return out;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cyclesQ.data]);

  const nulls = useQuery<{ x: Curve[]; y: Curve[] }>(source, showNull ? "nullclines" : null, {}, { region: regionOf(P0, 0.05), resolution: [160, 160] }, (a) => a.payload as never);

  const busy = fps.busy || arrows.busy || streams.busy || pgrid.busy || trajs.busy || cyclesQ.busy || nulls.busy;
  const error = fps.error ?? arrows.error ?? streams.error ?? pgrid.error ?? trajs.error ?? nulls.error ?? null;

  // ── hit tests ──
  const fpAt = (X: number, Y: number): number => {
    const P = cam.proj();
    let best = -1,
      bd = 11;
    fpList.forEach((f, i) => {
      const d = Math.hypot(P.X(f.point[0]) - X, P.Y(f.point[1]) - Y);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    return best;
  };
  const startAt = (X: number, Y: number): number => {
    const P = cam.proj();
    let best = -1,
      bd = 10;
    starts.forEach((s, i) => {
      const d = Math.hypot(P.X(s[0]) - X, P.Y(s[1]) - Y);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    return best;
  };
  // a fixed point selected in another view of this object (shared selection)
  const linkedPt = p.linked?.kind === "fixed point" ? ((p.linked.data as FixedPoint | undefined)?.point ?? null) : null;
  const isLinked = (q: Pt) => !!linkedPt && Math.hypot(q[0] - linkedPt[0], q[1] - linkedPt[1]) < 1e-6 * (1 + Math.abs(q[0]) + Math.abs(q[1]));
  const fpKey = (f: FixedPoint) => f.point.map((v) => v.toFixed(6)).join(",");

  const selectFp = (i: number) => {
    const f = fpList[i];
    if (!f) return;
    const c = f.classification;
    const scale = Math.max(1e-300, ...f.jacobian.flat().map(Math.abs));
    const facts = [
      { label: "type", value: c.label },
      { label: "λ", value: fmtEigen(c.eigenvalues), approx: true },
      { label: "J", value: fmtMatrix(f.jacobian), approx: true },
      { label: "tr, det", value: `${fmt(c.trace, 4, scale)}, ${fmt(c.det, 4, scale * scale)}`, approx: true },
      { label: "hyperbolic", value: (c.hyperbolic ? "yes" : "no") + (c.rotation ? ` · turns ${c.rotation > 0 ? "anticlockwise" : "clockwise"}` : "") },
    ];
    setSelKey(fpKey(f));
    select({ kind: "fixed point", title: `Fixed point ${fmtPoint(f.point[0], f.point[1], 4, P0.hi[0] - P0.lo[0])}`, facts, data: f });
  };
  const selectCycle = (k: number) => {
    const { lc, centre } = cycles[k];
    const r = cycleRadius(lc, centre);
    const facts = [
      { label: "period", value: fmt(lc.period, 5), approx: true },
      { label: "stability", value: lc.stability },
      { label: "multiplier", value: fmt(lc.multiplier, 4), approx: true },
      { label: "through", value: fmtPoint(lc.point[0], lc.point[1], 4), approx: true },
    ];
    if (r !== null) facts.splice(1, 0, { label: "radius", value: fmt(r, 4), approx: true });
    setSelKey(`lc${k}`);
    select({ kind: "limit cycle", title: `Limit cycle, T ≈ ${fmt(lc.period, 4)}`, facts, data: lc });
  };

  function onClick(X: number, Y: number) {
    const P = cam.proj();
    if (tool === "erase") {
      let i = startAt(X, Y);
      if (i < 0) i = trajs.data.findIndex((tr) => tr && distToPolyline(P, tr.points, X, Y) < 6);
      if (i >= 0) setState({ trajectories: starts.filter((_, k) => k !== i) });
      return;
    }
    const f = fpAt(X, Y);
    if (f >= 0) return selectFp(f);
    if (tool === "trajectory") {
      const r = (v: number) => Number(v.toPrecision(5));
      setState({ trajectories: [...starts, [r(P.x(X)), r(P.y(Y))]] });
      return;
    }
    const k = cycles.findIndex((c) => distToPolyline(P, c.lc.orbit, X, Y) < 5);
    if (k >= 0) return selectCycle(k);
    setSelKey(null);
    select(null);
  }

  const probeBusy = useRef(false);
  const runProbe = () => {
    if (probeBusy.current || !probe.current || !source) return;
    const at = probe.current.at;
    probeBusy.current = true;
    source
      .query("sample.points", { points: [at] })
      .then((a) => {
        const v = array(a.payload.values, a.frames);
        if (probe.current && probe.current.at === at) probe.current.v = [v[0], v[1]];
        else if (probe.current) probe.current.v = probe.current.v ?? [v[0], v[1]];
      })
      .catch(() => {})
      .finally(() => {
        probeBusy.current = false;
        redrawRef.current();
        if (probe.current && probe.current.at !== at) runProbe();
      });
  };

  function onHover(X: number, Y: number) {
    const P = cam.proj();
    const x = P.x(X),
      y = P.y(Y);
    const scale = Math.max(P.kx, P.ky);
    const d = Math.max(0, -Math.floor(Math.log10(scale)));
    setCursor(`(${x.toFixed(Math.min(d, 8))}, ${y.toFixed(Math.min(d, 8))})`.replace(/-/g, "−"));
    const f = fpAt(X, Y);
    if (f !== hoverFp.current) hoverFp.current = f;
    if (tool === "probe") {
      probe.current = { at: [x, y], v: probe.current?.v ?? null };
      runProbe();
    } else probe.current = null;
    redrawRef.current();
  }

  function grab(X: number, Y: number): DragHandler | null {
    const i = startAt(X, Y);
    if (i < 0 || tool === "erase") return null;
    let last = 0;
    const r = (v: number) => Number(v.toPrecision(5));
    const put = (X2: number, Y2: number, final: boolean) => {
      const P = cam.proj();
      const at: Pt = [r(P.x(X2)), r(P.y(Y2))];
      drag.current = { i, at };
      const now = performance.now();
      if (final || now - last > 70) {
        last = now;
        setState({ trajectories: starts.map((s, k) => (k === i ? at : s)) });
      }
      redrawRef.current();
      if (final) drag.current = null;
    };
    return { move: (X2, Y2) => put(X2, Y2, false), end: (X2, Y2) => put(X2, Y2, true), cursor: "move" };
  }

  // ── drawing ──
  const draw = () => {
    const P = cam.proj();
    const c = prepCanvas(base.current, w, h);
    if (c) {
      c.fillStyle = t.deep;
      c.fillRect(0, 0, w, h);
      drawAxes(c, P, { xName: "x", yName: "y" });
      if (mode === "Arrows" && arrows.data) drawArrows(c, P, arrows.data);
      if (mode === "Streamlines" && streams.data) drawStreams(c, P, streams.data);
    }
    const o = prepCanvas(over.current, w, h);
    if (o) drawOverlay(o, P);
  };
  const redraw = useRedraw(draw);
  redrawRef.current = redraw;

  function drawArrows(c: CanvasRenderingContext2D, P: Proj, g: Grid) {
    const ref = refSpeed(g.v);
    const paths = Array.from({ length: SHADES }, () => new Path2D());
    const L = 0.24 * ARROW_PX;
    for (let j = 0; j < g.ny; j++)
      for (let i = 0; i < g.nx; i++) {
        const x = g.lo[0] + ((g.hi[0] - g.lo[0]) * i) / (g.nx - 1);
        const y = g.lo[1] + ((g.hi[1] - g.lo[1]) * j) / (g.ny - 1);
        const u = g.v[(j * g.nx + i) * 2],
          v = -g.v[(j * g.nx + i) * 2 + 1];
        const m = Math.hypot(u, v);
        if (!Number.isFinite(m)) continue;
        const X = P.X(x),
          Y = P.Y(y);
        if (X < -20 || Y < -20 || X > w + 20 || Y > h + 20) continue;
        const pth = paths[shadeOf(m, ref)];
        if (m < 1e-12 * ref) {
          pth.moveTo(X + 1.2, Y);
          pth.arc(X, Y, 1.2, 0, Math.PI * 2);
          continue;
        }
        const dx = u / m,
          dy = v / m;
        pth.moveTo(X - dx * L, Y - dy * L);
        pth.lineTo(X + dx * L, Y + dy * L);
        arrowHead(pth, X + dx * L, Y + dy * L, dx, dy, 4.5);
      }
    c.lineWidth = 1.2;
    c.lineCap = "round";
    c.lineJoin = "round";
    paths.forEach((pth, k) => {
      c.strokeStyle = alpha(t.accent, shadeAlpha(k));
      c.stroke(pth);
    });
  }

  function drawStreams(c: CanvasRenderingContext2D, P: Proj, lines: { points: Pt[]; speeds: number[] }[]) {
    const all = lines.flatMap((l) => l.speeds).filter(Number.isFinite).sort((a, b) => a - b);
    const ref = all[Math.floor(0.85 * (all.length - 1))] || 1;
    const paths = Array.from({ length: SHADES }, () => new Path2D());
    for (const l of lines) {
      let cb = -1,
        px = 0,
        py = 0;
      const n = l.points.length;
      for (let k = 0; k < n; k++) {
        const X = P.X(l.points[k][0]),
          Y = P.Y(l.points[k][1]);
        if (k) {
          const b = shadeOf(l.speeds[k] ?? 0, ref);
          if (b !== cb) {
            paths[b].moveTo(px, py);
            cb = b;
          }
          paths[b].lineTo(X, Y);
        }
        px = X;
        py = Y;
      }
      if (n > 12) {
        const m = n >> 1;
        const X = P.X(l.points[m][0]),
          Y = P.Y(l.points[m][1]);
        const X0 = P.X(l.points[m - 2][0]),
          Y0 = P.Y(l.points[m - 2][1]);
        const d = Math.hypot(X - X0, Y - Y0);
        if (d > 0) arrowHead(paths[shadeOf(l.speeds[m] ?? 0, ref)], X, Y, (X - X0) / d, (Y - Y0) / d, 4.5, 0.5);
      }
    }
    c.lineWidth = 1.2;
    c.lineCap = "round";
    c.lineJoin = "round";
    paths.forEach((pth, k) => {
      c.strokeStyle = alpha(t.accent, shadeAlpha(k) + 0.05);
      c.stroke(pth);
    });
  }

  function drawOverlay(c: CanvasRenderingContext2D, P: Proj) {
    const sx = (q: ArrayLike<number>): [number, number] => [P.X(q[0]), P.Y(q[1])];
    // nullclines: ẋ = 0 coral solid, ẏ = 0 sky dashed
    if (showNull && nulls.data) {
      for (const [list, col, dash] of [
        [nulls.data.x, t.s1, false],
        [nulls.data.y, t.s2, true],
      ] as const) {
        c.setLineDash(dash ? [6, 4] : []);
        for (const cv of list) {
          c.beginPath();
          polyline(c, cv.points, sx);
          c.lineWidth = 1.6;
          c.strokeStyle = alpha(col, 0.85);
          c.stroke();
        }
      }
      c.setLineDash([]);
    }
    // trajectories
    const placed: [number, number][] = [];
    trajs.data.forEach((tr, i) => {
      if (!tr || !tr.points.length) return;
      const col = seriesColour(i);
      const dragging = drag.current?.i === i;
      const si = Math.min(tr.start_index, tr.points.length - 1);
      c.globalAlpha = dragging ? 0.35 : 1;
      if (si > 0) {
        c.beginPath();
        polyline(c, tr.points, sx, 0, si + 1);
        c.lineWidth = 1.4;
        c.strokeStyle = alpha(col, 0.38);
        c.lineCap = "round";
        c.stroke();
      }
      c.beginPath();
      polyline(c, tr.points, sx, si);
      haloStroke(c, col, 2);
      // direction arrows every ~140 px along the forward part
      let acc = 70;
      for (let k = si + 1; k < tr.points.length; k++) {
        const [X0, Y0] = sx(tr.points[k - 1]);
        const [X1, Y1] = sx(tr.points[k]);
        const d = Math.hypot(X1 - X0, Y1 - Y0);
        if (!Number.isFinite(d)) break;
        acc += d;
        if (acc > 140 && d > 0.5 && X1 > 0 && X1 < w && Y1 > 0 && Y1 < h) {
          acc = 0;
          if (placed.some(([a, b]) => Math.hypot(a - X1, b - Y1) < 36)) continue;
          placed.push([X1, Y1]);
          c.beginPath();
          arrowHead(c, X1, Y1, (X1 - X0) / d, (Y1 - Y0) / d, 6, 0.5);
          haloStroke(c, col, 2);
        }
      }
      c.globalAlpha = 1;
    });
    // limit cycles (dashed amber)
    cycles.forEach(({ lc, centre }, k) => {
      c.beginPath();
      polyline(c, lc.orbit, sx);
      c.closePath();
      c.setLineDash([]);
      c.lineWidth = 4.5;
      c.strokeStyle = "rgba(8,9,11,0.6)";
      c.stroke();
      c.setLineDash([6, 5]);
      c.lineWidth = selKey === `lc${k}` ? 3 : 2.2;
      c.strokeStyle = lc.stability === "unstable" ? alpha(t.warn, 0.6) : t.warn;
      c.stroke();
      c.setLineDash([]);
      // label at the top-right of the cycle
      let bi = 0,
        bs = -Infinity;
      lc.orbit.forEach((q, i) => {
        const s = P.X(q[0]) - P.Y(q[1]);
        if (s > bs) {
          bs = s;
          bi = i;
        }
      });
      const r = cycleRadius(lc, centre);
      const label = `${lc.stability === "unstable" ? "unstable " : ""}limit cycle ${r !== null ? `r ≈ ${fmt(r, 3)}` : `T ≈ ${fmt(lc.period, 3)}`}`;
      c.font = `12px ${t.fontUi}`;
      const [LX, LY] = sx(lc.orbit[bi]);
      const tw = c.measureText(label).width;
      const lx = Math.min(Math.max(LX + 10, 8), w - tw - 8);
      const ly = Math.min(Math.max(LY - 10, 70), h - 50);
      c.textAlign = "left";
      c.textBaseline = "bottom";
      haloText(c, label, lx, ly, t.warn);
    });
    // start handles
    starts.forEach((s, i) => {
      const at = drag.current?.i === i ? drag.current.at : s;
      drawHandle(c, P.X(at[0]), P.Y(at[1]), t.accent, drag.current?.i === i);
    });
    // fixed points
    fpList.forEach((f, i) => {
      drawGlyph(c, P.X(f.point[0]), P.Y(f.point[1]), glyphOf(f), { selected: selKey === fpKey(f) || isLinked(f.point), hover: hoverFp.current === i });
    });
    // probe
    const pr = probe.current;
    if (tool === "probe" && pr) {
      const X = P.X(pr.at[0]),
        Y = P.Y(pr.at[1]);
      c.beginPath();
      c.arc(X, Y, 3, 0, Math.PI * 2);
      c.fillStyle = t.ink;
      c.fill();
      if (pr.v) {
        const [u, v] = pr.v;
        const m = Math.hypot(u, v);
        if (m > 0 && Number.isFinite(m)) {
          const dx = u / m,
            dy = -v / m,
            L = 34;
          c.beginPath();
          c.moveTo(X, Y);
          c.lineTo(X + dx * L, Y + dy * L);
          arrowHead(c, X + dx * L, Y + dy * L, dx, dy, 7, 0.45);
          haloStroke(c, t.ink, 2);
        }
        const sc = P.hi[0] - P.lo[0];
        drawCard(c, X, Y, [`F${fmtPoint(pr.at[0], pr.at[1], 3, sc)}`, `= ${fmtPoint(u, v, 4, m)}`, `|F| = ${fmt(m, 4)}`], w, h);
      }
    }
  }

  // ── particles (own animation loop on the trails canvas; no React renders) ──
  const pgridRef = useRef<Grid | null>(null);
  pgridRef.current = pgrid.data;
  useEffect(() => {
    if (mode !== "Particles") {
      prepCanvas(trails.current, w, h);
      return;
    }
    let raf = 0;
    const n = Math.round(Math.min(3500, Math.max(600, (w * h) / 220)));
    const px = new Float64Array(n),
      py = new Float64Array(n),
      age = new Float32Array(n),
      life = new Float32Array(n);
    const K = new Float64Array(2);
    let lastCam = "";
    let ctx: CanvasRenderingContext2D | null = null;
    const respawn = (i: number, P: Proj, init: boolean) => {
      px[i] = P.lo[0] + Math.random() * (P.hi[0] - P.lo[0]);
      py[i] = P.lo[1] + Math.random() * (P.hi[1] - P.lo[1]);
      life[i] = 50 + Math.random() * 130;
      age[i] = init ? Math.random() * life[i] : 0;
    };
    let ref = 1;
    let lastGrid: Grid | null = null;
    const frame = () => {
      raf = requestAnimationFrame(frame);
      if (document.hidden) return;
      const g = pgridRef.current;
      const P = cam.proj();
      const ck = JSON.stringify(cam.cam());
      if (!ctx || ck !== lastCam) {
        ctx = prepCanvas(trails.current, w, h);
        if (!ctx) return;
        for (let i = 0; i < n; i++) respawn(i, P, true);
        lastCam = ck;
      }
      if (!g) return;
      if (g !== lastGrid) {
        ref = refSpeed(g.v);
        lastGrid = g;
      }
      const c = ctx;
      c.globalCompositeOperation = "destination-out";
      c.fillStyle = "rgba(0,0,0,0.08)";
      c.fillRect(0, 0, w, h);
      c.globalCompositeOperation = "source-over";
      const paths = Array.from({ length: SHADES }, () => new Path2D());
      const dt0 = (2.2 * P.kx) / ref;
      for (let i = 0; i < n; i++) {
        const x = px[i],
          y = py[i];
        if (age[i] > life[i] || !sampleGrid(g, x, y, K)) {
          respawn(i, P, false);
          continue;
        }
        const m = Math.hypot(K[0], K[1]);
        if (!(m > 1e-9 * ref)) {
          respawn(i, P, false);
          continue;
        }
        let dt = dt0;
        if ((m * dt) / P.kx > 6) dt = (6 * P.kx) / m;
        const mx = x + 0.5 * dt * K[0],
          my = y + 0.5 * dt * K[1];
        if (!sampleGrid(g, mx, my, K)) {
          respawn(i, P, false);
          continue;
        }
        const xn = x + dt * K[0],
          yn = y + dt * K[1];
        const X1 = P.X(x),
          Y1 = P.Y(y),
          X2 = P.X(xn),
          Y2 = P.Y(yn);
        if (X2 < -5 || Y2 < -5 || X2 > w + 5 || Y2 > h + 5) {
          respawn(i, P, false);
          continue;
        }
        const pth = paths[shadeOf(m, ref)];
        pth.moveTo(X1, Y1);
        pth.lineTo(X2, Y2);
        px[i] = xn;
        py[i] = yn;
        age[i]++;
      }
      c.lineWidth = 1.3;
      c.lineCap = "round";
      paths.forEach((pth, k) => {
        c.strokeStyle = alpha(t.accent, Math.min(1, shadeAlpha(k) + 0.25));
        c.stroke(pth);
      });
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, w, h]);

  // keep the selection highlight when a param moves (match by position)
  useEffect(() => {
    if (!selKey || selKey.startsWith("lc") || !fps.data) return;
    if (!fps.data.some((f) => fpKey(f) === selKey)) {
      const [sx, sy] = selKey.split(",").map(Number);
      const near = fps.data.findIndex((f) => Math.hypot(f.point[0] - sx, f.point[1] - sy) < 0.05 * (P0.hi[0] - P0.lo[0]));
      if (near >= 0) selectFp(near);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fps.data]);

  const setToolP = (id: string) => {
    setTool(id);
    probe.current = null;
    redraw();
  };
  const cycleSel = (d: number) => {
    if (!fpList.length) return;
    const cur = fpList.findIndex((f) => fpKey(f) === selKey);
    selectFp((cur + d + fpList.length) % fpList.length);
  };
  const keys: Record<string, () => void> = {
    h: () => setToolP("pan"),
    t: () => setToolP("trajectory"),
    p: () => setToolP("probe"),
    e: () => setToolP("erase"),
    n: () => setState({ nullclines: !showNull }),
    "0": () => setState({ camera: null }),
    escape: () => {
      setSelKey(null);
      select(null);
    },
    arrowright: () => cycleSel(1),
    arrowdown: () => cycleSel(1),
    arrowleft: () => cycleSel(-1),
    arrowup: () => cycleSel(-1),
    enter: () => cycleSel(0),
  };

  // ── legend & summary ──
  const glyphs = [...new Set(fpList.map(glyphOf))];
  const names: Record<string, string> = { stable: "stable", unstable: "unstable", saddle: "saddle", centre: "centre", degenerate: "degenerate" };
  const legend: LegendItem[] = glyphs.map((g) => ({ swatch: { kind: "glyph", glyph: g }, label: names[g] }));
  if (cycles.length) legend.push({ swatch: { kind: "line", colour: t.warn, dash: true }, label: "limit cycle" });
  if (showNull) {
    legend.push({ swatch: { kind: "line", colour: t.s1 }, label: <span className="math">ẋ = 0</span> });
    legend.push({ swatch: { kind: "line", colour: t.s2, dash: true }, label: <span className="math">ẏ = 0</span> });
  }
  if (starts.length || tool === "trajectory") legend.push({ swatch: { kind: "handle", colour: t.accent }, label: "start · drag" });

  const summary = useMemo(() => {
    const fp = fpList.map((f) => `${f.classification.label} at ${fmtPoint(f.point[0], f.point[1], 3, 10)}`);
    const parts = [`Phase plane of ${p.object.name}: ${fp.length} fixed point${fp.length === 1 ? "" : "s"}${fp.length ? ` (${fp.join("; ")})` : ""}`];
    if (cycles.length) parts.push(`${cycles.length} limit cycle${cycles.length > 1 ? "s" : ""} (${cycles.map((c) => `${c.lc.stability}, period about ${fmt(c.lc.period, 3)}`).join("; ")})`);
    if (starts.length) parts.push(`${starts.length} trajector${starts.length > 1 ? "ies" : "y"}`);
    return parts.join("; ") + ".";
  }, [fpList, cycles, starts.length, p.object.name]);

  return (
    <ViewFrame busy={busy} error={error} keys={keys} label={summary}>
      <canvas ref={base} role="img" aria-label={summary} />
      <canvas ref={trails} aria-hidden="true" />
      <canvas ref={over} aria-hidden="true" />
      <div ref={hit} className="dyn-hit" />
      <ToolStrip
        tools={TOOLS}
        active={tool}
        onTool={setToolP}
        toggles={[{ id: "nullclines", label: "Nullclines", key: "n", icon: "nullclines", on: showNull, set: (v) => setState({ nullclines: v }) }]}
      />
      {rawMode === "Particles" && reduced && <div className="dyn-note">Reduced motion: showing streamlines</div>}
      <Legend items={legend} />
    </ViewFrame>
  );
}
