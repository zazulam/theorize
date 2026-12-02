// The optimizer lab (OptimizerRun): loss, sharpness (top Hessian eigenvalue) against the
// 2/η line, and gradient norm on a shared step axis ("Curves"); for runs on functions of two
// variables, the path over the loss landscape ("Path").

import { useMemo, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { SelectedItem, ViewProps } from "../types";
import { useCamera2D, useRedraw } from "../dynamics/hooks";
import { alpha, drawAxes, drawCard, drawHandle, fmt, fmtPoint, haloStroke, haloText, prepCanvas, rampGradient, themeColours, type Cam } from "../dynamics/lib";
import { Legend, ToolStrip, ViewFrame, type LegendItem } from "../dynamics/ui";
import { Toggles } from "./ui";
import { arr, axis, drawFrame, floorIndex, logRange, nearestIndex, niceRange, nums, seriesPath, useXRange, type Axis, type Rect } from "./chart";
import { drawLandscape, landscapeValue, makeLandscape, type Landscape } from "./landscape";
import "./ml.css";

interface History {
  optimizer: string;
  lr: number;
  eos: number;
  hyper: Record<string, unknown>;
  step: Float64Array;
  loss: Float64Array;
  sstep: Float64Array;
  sharp: Float64Array;
  grad: Float64Array;
  diverged: boolean;
}

interface PathData {
  dim: number;
  /** k points × dim, row-major. */
  pts: Float64Array;
  k: number;
  land: Landscape | null;
}

const M = { l: 64, r: 20, t: 52, b: 30, gap: 24 };

/** Short text for a number with its percent of a reference: "19.1 vs 20 (95%)". */
function pct(a: number, b: number): string {
  return `${Math.round((100 * a) / b)}%`;
}

export function OptimizerView(p: ViewProps) {
  const { state, setState, source, object, select, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const mode = (state.mode as string) ?? "Curves";
  const logY = state.log !== false;
  const showGrad = state.grad === true;

  const hist = useQuery<History>(source, "run.history", {}, {}, (a) => {
    const q = a.payload;
    return {
      optimizer: String(q.optimizer ?? "gd"),
      lr: Number(q.lr),
      eos: Number(q.eos ?? 2 / Number(q.lr)),
      hyper: q.hyper ?? {},
      step: nums(q.step, a.frames),
      loss: nums(q.loss, a.frames),
      sstep: nums(q.sharpness_step, a.frames),
      sharp: nums(q.sharpness, a.frames),
      grad: nums(q.grad_norm, a.frames),
      diverged: !!q.diverged,
    };
  });
  const path = useQuery<PathData | null>(source, object.queries.includes("run.path") ? "run.path" : null, { n: 90 }, {}, (a) => {
    const q = a.payload;
    if (!q?.path) return null;
    const pts = arr(q.path, a.frames);
    const dim = Number(q.dim ?? q.path.shape?.[1] ?? 2);
    let land: Landscape | null = null;
    if (q.landscape?.values) {
      const shape = q.landscape.values.shape as number[];
      land = makeLandscape({ nx: shape[1], ny: shape[0], lo: q.landscape.region.lo, hi: q.landscape.region.hi, v: arr(q.landscape.values, a.frames) });
    }
    return { dim, pts, k: Math.floor(pts.length / Math.max(1, dim)), land };
  });

  const H = hist.data;
  const hasSharp = !!H && H.sharp.length > 0;
  const lastStep = H && H.step.length ? H.step[H.step.length - 1] : 1;
  // where divergence set in: after the last step at which the loss was at most its start
  const divStep = useMemo(() => {
    if (!H?.diverged || !H.loss.length) return null;
    const l0 = H.loss[0];
    let last = 0;
    for (let i = 0; i < H.loss.length; i++) if (Number.isFinite(H.loss[i]) && H.loss[i] <= l0) last = i;
    return H.step[Math.min(H.loss.length - 1, last + 1)] ?? lastStep;
  }, [H, lastStep]);
  const lossPositive = !!H && Array.from(H.loss).every((v) => !Number.isFinite(v) || v > 0);
  const useLog = logY && lossPositive;

  // the selected step is shared with the path panel (and other views of the run)
  const linkedStep = p.linked?.kind === "step" ? (p.linked.data as { step?: number } | undefined)?.step : undefined;
  const selStep = typeof state.step === "number" ? (state.step as number) : (linkedStep ?? null);

  const sharpAt = (s: number): number => {
    if (!H || !H.sstep.length) return -1;
    return nearestIndex(H.sstep, s);
  };
  const recAt = (s: number): number => (H ? Math.max(0, Math.min(H.step.length - 1, nearestIndex(H.step, s))) : -1);
  const pathPoint = (s: number): number[] | null => {
    const P = path.data;
    if (!P || !(s >= 0) || s >= P.k) return null;
    return Array.from(P.pts.subarray(s * P.dim, s * P.dim + P.dim));
  };

  const stepItem = (s: number): SelectedItem | null => {
    if (!H) return null;
    const i = recAt(s);
    const st = H.step[i];
    const facts: SelectedItem["facts"] = [
      { label: "step", value: String(st) },
      { label: "loss", value: fmt(H.loss[i], 6), approx: true },
    ];
    const j = sharpAt(st);
    if (j >= 0) {
      const lam = H.sharp[j];
      facts.push({ label: "sharpness λ_max", value: fmt(lam, 5) + (H.sstep[j] !== st ? ` (step ${H.sstep[j]})` : ""), approx: true });
      facts.push({ label: "2/η", value: fmt(H.eos, 5) });
      facts.push({ label: "λ_max / (2/η)", value: pct(lam, H.eos), approx: true });
    }
    if (H.grad.length > i) facts.push({ label: "gradient norm", value: fmt(H.grad[i], 5), approx: true });
    const x = pathPoint(st);
    if (x) facts.push({ label: "x", value: x.length === 2 ? fmtPoint(x[0], x[1], 5) : `(${x.map((v) => fmt(v, 4)).join(", ")})`, approx: true });
    return { kind: "step", title: `Step ${st}`, facts, data: { step: st } };
  };
  const pick = (s: number | null) => {
    if (s === null || !H) {
      setState({ step: null });
      select(null);
      return;
    }
    const st = H.step[recAt(s)];
    setState({ step: st });
    select(stepItem(st));
  };

  return (
    <ViewFrame
      busy={hist.busy || path.busy}
      error={hist.error ?? path.error}
      label={summaryText(name, H, divStep, mode)}
      keys={{
        l: () => setState({ log: !logY }),
        g: () => setState({ grad: !showGrad }),
        "0": () => setState({ xr: null, camera: null }),
        escape: () => pick(null),
        c: () => setState({ lines: state.lines === false }),
        arrowright: (e) => H && pick(selStep === null ? H.step[0] : H.step[Math.min(H.step.length - 1, recAt(selStep) + (e.shiftKey ? 10 : 1))]),
        arrowleft: (e) => H && pick(selStep === null ? lastStep : H.step[Math.max(0, recAt(selStep) - (e.shiftKey ? 10 : 1))]),
        home: () => H && pick(H.step[0]),
        end: () => H && pick(lastStep),
      }}
    >
      {mode === "Path" ? (
        <PathPanel {...p} H={H} path={path.data} pathLoading={path.busy && !path.data} selStep={selStep} pick={pick} divStep={divStep} />
      ) : (
        <CurvesPanel
          {...p}
          H={H}
          useLog={useLog}
          logY={logY}
          lossPositive={lossPositive}
          showGrad={showGrad}
          hasSharp={hasSharp}
          lastStep={lastStep}
          divStep={divStep}
          selStep={selStep}
          pick={pick}
          recAt={recAt}
          sharpAt={sharpAt}
          setCursor={setCursor}
          t={t}
        />
      )}
    </ViewFrame>
  );
}

function summaryText(name: string, H: History | null, divStep: number | null, mode: string): string {
  if (!H) return `Optimizer run ${name}: loading.`;
  const n = H.step.length ? H.step[H.step.length - 1] : 0;
  let s = `Optimizer run ${name}: ${H.optimizer}, η = ${fmt(H.lr)}, ${n} steps; loss from ${fmt(H.loss[0], 4)} to ${fmt(H.loss[H.loss.length - 1], 4)}.`;
  if (divStep !== null) s += ` Diverged at step ${divStep}.`;
  if (H.sharp.length) s += ` Sharpness at end ≈ ${fmt(H.sharp[H.sharp.length - 1], 3)} vs 2/η = ${fmt(H.eos, 4)} (${pct(H.sharp[H.sharp.length - 1], H.eos)}).`;
  if (mode === "Path") s += " Showing the path over the loss landscape.";
  return s;
}

/* ── Curves ────────────────────────────────────────────────────────── */

function CurvesPanel(
  p: ViewProps & {
    H: History | null;
    useLog: boolean;
    logY: boolean;
    lossPositive: boolean;
    showGrad: boolean;
    hasSharp: boolean;
    lastStep: number;
    divStep: number | null;
    selStep: number | null;
    pick(s: number | null): void;
    recAt(s: number): number;
    sharpAt(s: number): number;
    t: ReturnType<typeof themeColours>;
  },
) {
  const { width: w, height: h, state, setState, H, t, setCursor } = p;
  const canvas = useRef<HTMLCanvasElement>(null);
  const hit = useRef<HTMLDivElement>(null);
  const hoverStep = useRef<number | null>(null);

  const full: [number, number] = [H?.step[0] ?? 0, Math.max(p.lastStep, (H?.step[0] ?? 0) + 1)];
  const xr = useXRange({
    el: hit,
    full,
    stored: state.xr as [number, number] | null,
    commit: (r) => setState({ xr: r }),
    px: () => [M.l, w - M.r],
    redraw: () => redrawRef.current(),
    onHover: (X) => {
      const r = xr.range();
      const s = r[0] + ((X - M.l) / Math.max(1, w - M.l - M.r)) * (r[1] - r[0]);
      if (!H || X < M.l - 8 || X > w - M.r + 8) {
        hoverStep.current = null;
        setCursor(null);
      } else {
        const i = p.recAt(s);
        hoverStep.current = H.step[i];
        const j = p.sharpAt(H.step[i]);
        setCursor(`step ${H.step[i]} · loss ≈ ${fmt(H.loss[i], 5)}${j >= 0 ? ` · λ_max ≈ ${fmt(H.sharp[j], 4)}` : ""}`);
      }
      redrawRef.current();
    },
    onLeave: () => {
      hoverStep.current = null;
      setCursor(null);
      redrawRef.current();
    },
    onClick: (X) => {
      const r = xr.range();
      if (X < M.l - 8 || X > w - M.r + 8) return p.pick(null);
      p.pick(r[0] + ((X - M.l) / Math.max(1, w - M.l - M.r)) * (r[1] - r[0]));
    },
  });

  // panels: loss, sharpness (if tracked), gradient norm (if on)
  const panels = useMemo(() => {
    const list: { id: "loss" | "sharp" | "grad"; weight: number }[] = [{ id: "loss", weight: 1.3 }];
    if (p.hasSharp) list.push({ id: "sharp", weight: 1 });
    if (p.showGrad && H?.grad.length) list.push({ id: "grad", weight: 0.7 });
    const total = list.reduce((a, b) => a + b.weight, 0);
    const avail = Math.max(60, h - M.t - M.b - M.gap * (list.length - 1));
    let y = M.t;
    return list.map((q) => {
      const ph = Math.round((avail * q.weight) / total);
      const r: Rect = { x: M.l, y, w: Math.max(40, w - M.l - M.r), h: ph };
      y += ph + M.gap;
      return { ...q, r };
    });
  }, [p.hasSharp, p.showGrad, H, w, h]);

  // y ranges over the whole run (stable while zooming in x)
  const yr = useMemo(() => {
    if (!H) return null;
    const lossR = p.useLog ? logRange([H.loss], 1e-14) : niceRange([H.loss.map((v) => (Math.abs(v) > 1e12 ? NaN : v))]);
    const sharpR = niceRange([H.sharp], 0.1, [H.eos, 0]);
    const gradR = logRange([H.grad], 1e-14);
    return { lossR, sharpR, gradR };
  }, [H, p.useLog]);

  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!H || !yr) return;
    const r = xr.range();
    const xa = axis(r[0], r[1], M.l, w - M.r);
    const hs = hoverStep.current;
    const sel = p.selStep;
    panels.forEach((pn, k) => {
      const R = pn.r;
      const last = k === panels.length - 1;
      let ya: Axis;
      if (pn.id === "loss") ya = axis(yr.lossR[0], yr.lossR[1], R.y + R.h, R.y, p.useLog);
      else if (pn.id === "sharp") ya = axis(yr.sharpR[0], yr.sharpR[1], R.y + R.h, R.y);
      else ya = axis(yr.gradR[0], yr.gradR[1], R.y + R.h, R.y, true);
      const title = pn.id === "loss" ? `loss${p.useLog ? " (log)" : ""}` : pn.id === "sharp" ? "sharpness λ_max" : "gradient norm ‖∇L‖ (log)";
      const col = pn.id === "loss" ? t.s1 : pn.id === "sharp" ? t.s2 : t.cat[3];
      drawFrame(c, R, xa, ya, { xLabels: last, title, titleColour: col, xName: last ? "step" : undefined });
      if (pn.id === "sharp" && H.sharp.length) {
        // the edge-of-stability reading
        c.font = `italic 15px ${t.fontMath}`;
        const tw = c.measureText(title).width;
        const end = H.sharp[H.sharp.length - 1];
        c.font = `12px ${t.fontMono}`;
        c.textAlign = "left";
        c.textBaseline = "top";
        haloText(c, `at end ≈ ${fmt(end, 3)} vs 2/η = ${fmt(H.eos, 4)} (${pct(end, H.eos)})`, R.x + 8 + tw + 12, R.y + 7, t.ink);
      }
      c.save();
      c.beginPath();
      c.rect(R.x + 1, R.y - 2, R.w, R.h + 3);
      c.clip();
      if (pn.id === "sharp") {
        // 2/η, the stability threshold of gradient descent on a quadratic
        const Y = Math.round(ya.to(H.eos)) + 0.5;
        c.beginPath();
        c.moveTo(R.x, Y);
        c.lineTo(R.x + R.w, Y);
        c.setLineDash([6, 4]);
        c.lineWidth = 1.4;
        c.strokeStyle = t.warn;
        c.stroke();
        c.setLineDash([]);
        c.font = `12px ${t.fontMono}`;
        c.textAlign = "right";
        c.textBaseline = "bottom";
        haloText(c, `2/η = ${fmt(H.eos, 4)}`, R.x + R.w - 6, Y - 3, t.warn);
      }
      if (pn.id === "loss") {
        c.beginPath();
        seriesPath(c, xa, ya, H.step, H.loss, [R.y - 4, R.y + R.h + 4]);
        haloStroke(c, t.s1, 1.6);
      } else if (pn.id === "sharp") {
        c.beginPath();
        seriesPath(c, xa, ya, H.sstep, H.sharp);
        haloStroke(c, t.s2, 1.6);
        if ((xa.to(H.sstep[1] ?? 0) - xa.to(H.sstep[0] ?? 0)) > 5 || H.sstep.length < 80)
          for (let i = 0; i < H.sstep.length; i++) {
            const X = xa.to(H.sstep[i]),
              Y = ya.to(H.sharp[i]);
            if (X < R.x - 3 || X > R.x + R.w + 3 || !Number.isFinite(Y)) continue;
            c.beginPath();
            c.arc(X, Y, 2.4, 0, Math.PI * 2);
            c.fillStyle = t.s2;
            c.fill();
          }
      } else {
        c.beginPath();
        seriesPath(c, xa, ya, H.step, H.grad);
        haloStroke(c, t.cat[3], 1.3);
      }
      c.restore();
      // divergence marker
      if (p.divStep !== null) {
        const X = Math.round(xa.to(p.divStep)) + 0.5;
        if (X >= R.x && X <= R.x + R.w) {
          c.beginPath();
          c.moveTo(X, R.y);
          c.lineTo(X, R.y + R.h);
          c.setLineDash([3, 3]);
          c.lineWidth = 1;
          c.strokeStyle = alpha(t.fail, 0.8);
          c.stroke();
          c.setLineDash([]);
          if (k === 0) {
            c.font = `12px ${t.fontUi}`;
            c.textAlign = X > R.x + R.w - 160 ? "right" : "left";
            c.textBaseline = "top";
            haloText(c, `✗ diverged from step ${p.divStep}`, X + (X > R.x + R.w - 160 ? -6 : 6), R.y + 26, t.fail);
          }
        }
      }
      // selected and hovered steps
      for (const [s, kind] of [
        [sel, "sel"],
        [hs, "hover"],
      ] as const) {
        if (s === null || s === undefined) continue;
        const X = Math.round(xa.to(s)) + 0.5;
        if (X < R.x - 1 || X > R.x + R.w + 1) continue;
        c.beginPath();
        c.moveTo(X, R.y);
        c.lineTo(X, R.y + R.h);
        c.lineWidth = kind === "sel" ? 1.5 : 1;
        c.strokeStyle = kind === "sel" ? alpha(t.accent, 0.75) : "rgba(236,232,223,0.22)";
        c.stroke();
        let v = NaN;
        if (pn.id === "loss") v = H.loss[p.recAt(s)];
        else if (pn.id === "grad") v = H.grad[p.recAt(s)];
        else {
          const j = p.sharpAt(s);
          if (j >= 0) {
            v = H.sharp[j];
            const Xs = xa.to(H.sstep[j]);
            if (Math.abs(Xs - X) > 1) {
              // the sample shown is the nearest one
              const Y = ya.to(v);
              c.beginPath();
              c.arc(Xs, Y, 4, 0, Math.PI * 2);
              c.lineWidth = 1.5;
              c.strokeStyle = col;
              c.stroke();
              continue;
            }
          }
        }
        const Y = ya.to(v);
        if (!Number.isFinite(Y) || Y < R.y - 2 || Y > R.y + R.h + 2) continue;
        c.beginPath();
        c.arc(X, Y, 4, 0, Math.PI * 2);
        c.fillStyle = col;
        c.fill();
        c.lineWidth = 2;
        c.strokeStyle = t.deep;
        c.stroke();
      }
    });
    // hover card
    if (hs !== null) {
      const i = p.recAt(hs);
      const lines = [`step ${H.step[i]}`, `loss ≈ ${fmt(H.loss[i], 5)}`];
      const j = p.sharpAt(hs);
      if (j >= 0) lines.push(`λ_max ≈ ${fmt(H.sharp[j], 4)}${H.sstep[j] !== H.step[i] ? ` (step ${H.sstep[j]})` : ""}`);
      if (p.showGrad && H.grad.length > i) lines.push(`‖∇L‖ ≈ ${fmt(H.grad[i], 4)}`);
      const X = xa.to(H.step[i]);
      drawCard(c, X, panels[0].r.y + 36, lines, w, h);
    }
  };
  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;

  const legend: LegendItem[] = [{ swatch: { kind: "line", colour: t.s1 }, label: "loss" }];
  if (p.hasSharp) {
    legend.push({ swatch: { kind: "line", colour: t.s2 }, label: <span>sharpness <span className="math">λ</span>_max</span> });
    legend.push({ swatch: { kind: "line", colour: t.warn, dash: true, width: 1.6 }, label: <span className="math">2/η</span> });
  }
  if (p.showGrad && H?.grad.length) legend.push({ swatch: { kind: "line", colour: t.cat[3] }, label: "gradient norm" });
  return (
    <>
      <canvas ref={canvas} role="img" aria-label="Loss and sharpness against step" />
      <div ref={hit} className="dyn-hit" />
      <ToolStrip>
        <Toggles
          items={[
            { id: "log", label: "Log loss", key: "l", icon: "log", on: p.useLog, set: (v) => setState({ log: v }) },
            ...(H?.grad.length ? [{ id: "grad", label: "Grad norm", key: "g", icon: "grad", on: p.showGrad, set: (v: boolean) => setState({ grad: v }) }] : []),
          ]}
        />
        {p.logY && !p.lossPositive && <span className="dyn-domain">loss ≤ 0 somewhere: linear</span>}
      </ToolStrip>
      <div className="ml-legend-top">
        <Legend items={legend} />
      </div>
    </>
  );
}

/* ── Path ──────────────────────────────────────────────────────────── */

function PathPanel(p: ViewProps & { H: History | null; path: PathData | null; pathLoading: boolean; selStep: number | null; pick(s: number | null): void; divStep: number | null }) {
  const { width: w, height: h, state, setState, H, setCursor } = p;
  const t = themeColours();
  const P = p.path;
  const canvas = useRef<HTMLCanvasElement>(null);
  const hit = useRef<HTMLDivElement>(null);
  const hoverI = useRef(-1);
  const showLines = state.lines !== false;

  const fallback = useMemo<Cam>(() => {
    let lo: number[], hi: number[];
    if (P?.land) {
      lo = P.land.grid.lo;
      hi = P.land.grid.hi;
    } else if (P && P.k) {
      lo = [Infinity, Infinity];
      hi = [-Infinity, -Infinity];
      for (let i = 0; i < P.k; i++)
        for (let d = 0; d < 2; d++) {
          const v = P.pts[i * P.dim + d];
          if (!Number.isFinite(v)) continue;
          lo[d] = Math.min(lo[d], v);
          hi[d] = Math.max(hi[d], v);
        }
      if (!Number.isFinite(lo[0])) return { cx: 0, cy: 0, span: 4 };
    } else return { cx: 0, cy: 0, span: 4 };
    const dx = Math.max(hi[0] - lo[0], 1e-12),
      dy = Math.max(hi[1] - lo[1], 1e-12);
    const cx = (lo[0] + hi[0]) / 2,
      cy = (lo[1] + hi[1]) / 2;
    // equal aspect shows the conditioning truthfully; very elongated regions get free axes
    if (dx / dy > 8 || dy / dx > 8) return { cx, cy, span: dx * 1.04, yspan: dy * 1.04 };
    const m = Math.min(w, h);
    return { cx, cy, span: Math.max((dx * m) / w, (dy * m) / h) * 1.04 };
  }, [P, w, h]);

  const lossAt = (i: number): number => {
    if (!H || !P) return NaN;
    const j = floorIndex(H.step, i);
    if (j >= 0 && H.step[j] === i) return H.loss[j];
    return P.land ? landscapeValue(P.land.grid, P.pts[i * P.dim], P.pts[i * P.dim + 1]) : NaN;
  };
  const nearest = (X: number, Y: number): number => {
    if (!P) return -1;
    const Pr = cam.proj();
    let best = -1,
      bd = 12;
    for (let i = 0; i < P.k; i++) {
      const d = Math.hypot(Pr.X(P.pts[i * P.dim]) - X, Pr.Y(P.pts[i * P.dim + 1]) - Y);
      if (d < bd) {
        bd = d;
        best = i;
      }
    }
    return best;
  };

  const cam = useCamera2D({
    el: hit,
    state,
    setState,
    fallback,
    width: w,
    height: h,
    redraw: () => redrawRef.current(),
    onHover: (X, Y) => {
      const Pr = cam.proj();
      hoverI.current = nearest(X, Y);
      const i = hoverI.current;
      if (i >= 0 && P) setCursor(`step ${i} · ${fmtPoint(P.pts[i * P.dim], P.pts[i * P.dim + 1], 4)} · loss ≈ ${fmt(lossAt(i), 5)}`);
      else {
        const v = P?.land ? landscapeValue(P.land.grid, Pr.x(X), Pr.y(Y)) : NaN;
        setCursor(`${fmtPoint(Pr.x(X), Pr.y(Y), 3)}${Number.isFinite(v) ? ` · loss ≈ ${fmt(v, 4)}` : ""}`);
      }
      redrawRef.current();
    },
    onLeave: () => {
      hoverI.current = -1;
      setCursor(null);
      redrawRef.current();
    },
    onClick: (X, Y) => {
      const i = nearest(X, Y);
      p.pick(i >= 0 ? i : null);
    },
    cursorAt: (X, Y) => (nearest(X, Y) >= 0 ? "pointer" : "grab"),
  });

  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    const Pr = cam.proj();
    if (P?.land) drawLandscape(c, Pr, P.land, { lines: showLines });
    drawAxes(c, Pr, { xName: P && P.dim > 2 ? "x₁" : "x", yName: P && P.dim > 2 ? "x₂" : "y", minPx: 70 });
    if (!P || !P.k) return;
    const sx = (i: number): [number, number] => [Pr.X(P.pts[i * P.dim]), Pr.Y(P.pts[i * P.dim + 1])];
    // the path
    c.beginPath();
    let pen = false;
    for (let i = 0; i < P.k; i++) {
      const [X, Y] = sx(i);
      if (!Number.isFinite(X) || !Number.isFinite(Y) || Math.abs(X) > 1e6 || Math.abs(Y) > 1e6) {
        pen = false;
        continue;
      }
      if (pen) c.lineTo(X, Y);
      else c.moveTo(X, Y);
      pen = true;
    }
    haloStroke(c, t.ink, 1.4);
    // step dots (when they are far enough apart to read)
    let lx = -1e9,
      ly = -1e9;
    for (let i = 1; i < P.k - 1; i++) {
      const [X, Y] = sx(i);
      if (Math.hypot(X - lx, Y - ly) < 5 || X < -10 || Y < -10 || X > w + 10 || Y > h + 10) continue;
      lx = X;
      ly = Y;
      c.beginPath();
      c.arc(X, Y, 2.3, 0, Math.PI * 2);
      c.fillStyle = t.ink;
      c.fill();
      c.lineWidth = 1;
      c.strokeStyle = "rgba(8,9,11,0.8)";
      c.stroke();
    }
    // start (diamond) and end (filled circle, or a cross when the run diverged)
    const [sX, sY] = sx(0);
    drawHandle(c, sX, sY, t.ink, true);
    const [eX, eY] = sx(P.k - 1);
    if (Number.isFinite(eX) && Math.abs(eX) < 1e6 && Math.abs(eY) < 1e6) {
      if (p.divStep !== null) {
        c.beginPath();
        c.moveTo(eX - 6, eY - 6);
        c.lineTo(eX + 6, eY + 6);
        c.moveTo(eX + 6, eY - 6);
        c.lineTo(eX - 6, eY + 6);
        haloStroke(c, t.fail, 2.4);
      } else {
        c.beginPath();
        c.arc(eX, eY, 6, 0, Math.PI * 2);
        c.fillStyle = t.s1;
        c.fill();
        c.lineWidth = 2;
        c.strokeStyle = t.deep;
        c.stroke();
      }
    }
    c.font = `12px ${t.fontUi}`;
    c.textBaseline = "middle";
    c.textAlign = "left";
    haloText(c, "start", sX + 10, sY - 1, t.ink);
    if (Number.isFinite(eX) && Math.abs(eX - sX) + Math.abs(eY - sY) > 40) haloText(c, p.divStep !== null ? "diverged" : "end", eX + 10, eY - 1, p.divStep !== null ? t.fail : t.ink);
    // selection and hover
    const sel = p.selStep;
    if (sel !== null && sel >= 0 && sel < P.k) {
      const [X, Y] = sx(sel);
      c.beginPath();
      c.arc(X, Y, 8, 0, Math.PI * 2);
      c.lineWidth = 2;
      c.strokeStyle = t.accent;
      c.stroke();
    }
    const i = hoverI.current;
    if (i >= 0) {
      const [X, Y] = sx(i);
      c.beginPath();
      c.arc(X, Y, 4.5, 0, Math.PI * 2);
      c.fillStyle = t.accent;
      c.fill();
      drawCard(c, X, Y, [`step ${i}`, `loss ≈ ${fmt(lossAt(i), 5)}`, fmtPoint(P.pts[i * P.dim], P.pts[i * P.dim + 1], 4)], w, h);
    }
  };
  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;

  if (!P) {
    return (
      <div className="view-empty">
        {p.pathLoading ? (
          <div>Loading the path…</div>
        ) : (
          <div>
            This run has no path to draw. Paths are recorded for runs on functions,
            <br />
            e.g. <span className="mono">th.optimize(f, x0=(1, 1), lr=0.1)</span>; a model run lives in its full parameter space.
            <br />
            The <b>Curves</b> mode shows its loss and sharpness.
          </div>
        )}
      </div>
    );
  }
  const range = P.land ? [P.land.sorted[0], P.land.sorted[P.land.sorted.length - 1]] : null;
  const legend: LegendItem[] = [];
  if (range) legend.push({ swatch: { kind: "ramp", gradient: rampGradient(), lo: fmt(range[0], 3), hi: fmt(range[1], 3) }, label: <span title="Colours follow the rank of the loss in the region (equalised)">loss (ranked)</span> });
  legend.push({ swatch: { kind: "handle", colour: t.ink }, label: "start" });
  legend.push({ swatch: { kind: "line", colour: t.ink, width: 1.6 }, label: `path, ${P.k - 1} steps` });
  return (
    <>
      <canvas ref={canvas} role="img" aria-label="Optimizer path over the loss landscape" />
      <div ref={hit} className="dyn-hit" />
      {P.land && (
        <ToolStrip>
          <Toggles items={[{ id: "lines", label: "Contours", key: "c", icon: "contours", on: showLines, set: (v) => setState({ lines: v }) }]} />
        </ToolStrip>
      )}
      {P.dim > 2 && <div className="dyn-note">Showing the first two of {P.dim} coordinates</div>}
      {p.divStep !== null && !(P.dim > 2) && <div className="dyn-note ml-diverged-note">✗ diverged: the loss grows from step {p.divStep} on</div>}
      <Legend items={legend} />
    </>
  );
}
