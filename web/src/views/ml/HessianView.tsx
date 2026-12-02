// The Hessian of a model's loss, by stochastic Lanczos quadrature: the eigenvalue density
// (log or linear), the quadrature nodes as a rug, λ_max, the negative mass and the
// Hutchinson trace.

import { useMemo, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { SelectedItem, ViewProps } from "../types";
import { useRedraw } from "../dynamics/hooks";
import { alpha, drawCard, fmt, haloText, prepCanvas, themeColours } from "../dynamics/lib";
import { NumField, ToolStrip, ViewFrame } from "../dynamics/ui";
import { axis, drawFrame, nearestIndex, nums, useXRange, type Rect } from "./chart";
import { Sep, Toggles, useBottom } from "./ui";
import "./ml.css";

interface Density {
  x: Float64Array;
  density: Float64Array;
  /** [value, weight] */
  nodes: [number, number][];
  lambdaMax: number;
  lambdaMin: number;
  negative: number;
  /** Mass below −10⁻³·|λ_max|: negative curvature that matters at this scale. */
  significant: number;
  sigma: number;
  n: number;
  probes: number;
  steps: number;
  trace: { mean: number; std_error: number } | null;
  method: string;
}

const M = { l: 64, r: 22, t: 88, b: 50, rug: 26 };

export function HessianView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, select, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const log = (state.mode as string) !== "Linear";
  const probes = Math.max(1, Math.min(32, Math.round(Number(state.probes ?? 8))));
  const steps = Math.max(2, Math.min(200, Math.round(Number(state.steps ?? 60))));
  const showRug = state.rug !== false;
  const canvas = useRef<HTMLCanvasElement>(null);
  const hit = useRef<HTMLDivElement>(null);
  const hover = useRef<{ X: number; node: number } | null>(null);

  const q = useQuery<Density>(source, "spectrum.hessian", { probes, steps }, {}, (a) => {
    const d = a.payload;
    return {
      x: nums(d.x, a.frames),
      density: nums(d.density, a.frames),
      nodes: ((d.nodes ?? []) as [number, number][]).map(([v, wt]) => [Number(v), Number(wt)] as [number, number]).sort((u, v) => u[0] - v[0]),
      lambdaMax: Number(d.lambda_max),
      lambdaMin: Number(d.lambda_min),
      negative: Number(d.negative_mass ?? 0),
      significant: Number(d.negative_mass_significant ?? d.negative_mass ?? 0),
      sigma: Number(d.sigma ?? 0),
      n: Number(d.n ?? 0),
      probes: Number(d.probes ?? probes),
      steps: Number(d.steps ?? steps),
      trace: d.trace && Number.isFinite(d.trace.mean) ? { mean: Number(d.trace.mean), std_error: Number(d.trace.std_error ?? 0) } : null,
      method: String(d.method ?? "stochastic Lanczos quadrature"),
    };
  });
  const D = q.data;
  const nodeX = useMemo(() => Float64Array.from((D?.nodes ?? []).map((n) => n[0])), [D]);
  const maxW = useMemo(() => Math.max(1e-300, ...(D?.nodes ?? []).map((n) => n[1])), [D]);

  const chipsRef = useRef<HTMLDivElement>(null);
  const top = Math.max(M.t, useBottom(chipsRef, 0) + 14);
  const plot: Rect = { x: M.l, y: top, w: Math.max(40, w - M.l - M.r), h: Math.max(40, h - top - M.b - (showRug ? M.rug : 0)) };
  const rugR: Rect = { x: plot.x, y: plot.y + plot.h + 4, w: plot.w, h: M.rug - 8 };
  const full: [number, number] = D && D.x.length > 1 ? [D.x[0], D.x[D.x.length - 1]] : [0, 1];

  const yRange = useMemo<[number, number]>(() => {
    if (!D) return [0, 1];
    let mx = 0;
    for (const v of D.density) if (Number.isFinite(v) && v > mx) mx = v;
    if (!(mx > 0)) mx = 1;
    return log ? [mx * 1e-6, mx * 2.2] : [0, mx * 1.08];
  }, [D, log]);

  const xr = useXRange({
    el: hit,
    full,
    stored: state.xr as [number, number] | null,
    commit: (r) => setState({ xr: r }),
    px: () => [plot.x, plot.x + plot.w],
    redraw: () => redrawRef.current(),
    onHover: (X) => {
      if (!D || X < plot.x - 6 || X > plot.x + plot.w + 6) {
        hover.current = null;
        setCursor(null);
      } else {
        const xa = xAxis();
        const lam = xa.from(X);
        const node = nodeAt(X);
        hover.current = { X, node };
        setCursor(node >= 0 ? `node λ ≈ ${fmt(D.nodes[node][0], 5)} · weight ${fmt(D.nodes[node][1], 3)}` : `λ ≈ ${fmt(lam, 4)} · density ≈ ${fmt(densityAt(lam), 3)}`);
      }
      redrawRef.current();
    },
    onLeave: () => {
      hover.current = null;
      setCursor(null);
      redrawRef.current();
    },
    onClick: (X) => {
      if (!D) return;
      const xa = xAxis();
      if (Math.abs(xa.to(D.lambdaMax) - X) < 10) return pick("lmax");
      const node = nodeAt(X);
      pick(node >= 0 ? node : null);
    },
    cursorAt: (X) => (D && (Math.abs(xAxis().to(D.lambdaMax) - X) < 10 || nodeAt(X) >= 0) ? "pointer" : "crosshair"),
  });
  const xAxis = () => {
    const r = xr.range();
    return axis(r[0], r[1], plot.x, plot.x + plot.w);
  };
  const nodeAt = (X: number): number => {
    if (!D || !showRug || !D.nodes.length) return -1;
    const xa = xAxis();
    const i = nearestIndex(nodeX, xa.from(X));
    return i >= 0 && Math.abs(xa.to(nodeX[i]) - X) < 5 ? i : -1;
  };
  const densityAt = (lam: number): number => {
    if (!D || D.x.length < 2) return NaN;
    const i = nearestIndex(D.x, lam);
    return D.density[i];
  };

  const lmaxItem = (): SelectedItem | null =>
    D && {
      kind: "eigenvalue",
      title: "λ_max of the Hessian",
      facts: [
        { label: "λ_max", value: fmt(D.lambdaMax, 5), approx: true },
        { label: "λ_min", value: fmt(D.lambdaMin, 5), approx: true },
        { label: "GD stable for η <", value: `2/λ_max ≈ ${fmt(2 / D.lambdaMax, 4)}`, approx: true },
        { label: "negative mass", value: `${fmt(100 * D.negative, 3)}%`, approx: true },
        { label: "significant negative mass (< −10⁻³ λ_max)", value: `${fmt(100 * D.significant, 3)}%`, approx: true },
        ...(D.trace ? [{ label: "trace (Hutchinson)", value: `${fmt(D.trace.mean, 5)} ± ${fmt(D.trace.std_error, 2)}`, approx: true }] : []),
        { label: "parameters", value: D.n.toLocaleString() },
        { label: "probes × steps", value: `${D.probes} × ${D.steps}` },
      ],
      data: { lambda_max: D.lambdaMax },
    };
  const nodeItem = (i: number): SelectedItem | null =>
    D && {
      kind: "ritz value",
      title: `Quadrature node λ ≈ ${fmt(D.nodes[i][0], 4)}`,
      facts: [
        { label: "Ritz value λ", value: fmt(D.nodes[i][0], 6), approx: true },
        { label: "weight", value: fmt(D.nodes[i][1], 4), approx: true },
        { label: "≈ eigenvalues near it", value: fmt(D.nodes[i][1] * D.n, 3), approx: true },
      ],
      data: { value: D.nodes[i][0] },
    };
  const sel = state.pick as "lmax" | number | null | undefined;
  const pick = (k: "lmax" | number | null) => {
    setState({ pick: k });
    select(k === null ? null : k === "lmax" ? lmaxItem() : nodeItem(k));
  };

  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!D) return;
    const xa = xAxis();
    const ya = axis(yRange[0], yRange[1], plot.y + plot.h, plot.y, log);
    drawFrame(c, plot, xa, ya, { title: `eigenvalue density${log ? " (log)" : ""}`, titleColour: t.s1, labelGap: showRug ? M.rug + 6 : 6, zeroLine: true });
    c.save();
    c.beginPath();
    c.rect(plot.x + 1, plot.y - 2, plot.w, plot.h + 2);
    c.clip();
    // the curve, filled; negative eigenvalues (directions of negative curvature) in sky
    const base = plot.y + plot.h;
    const pts: [number, number][] = [];
    for (let i = 0; i < D.x.length; i++) {
      const v = D.density[i];
      const Y = log ? (v > yRange[0] ? ya.to(v) : base + 2) : ya.to(v);
      pts.push([xa.to(D.x[i]), Math.min(base + 2, Y)]);
    }
    const fill = (from: number, to: number, col: string) => {
      c.beginPath();
      let started = false;
      for (const [X, Y] of pts) {
        if (X < from || X > to) continue;
        if (!started) {
          c.moveTo(X, base);
          started = true;
        }
        c.lineTo(X, Y);
      }
      if (!started) return;
      const lastX = Math.min(to, pts[pts.length - 1][0]);
      c.lineTo(lastX, base);
      c.closePath();
      c.fillStyle = col;
      c.fill();
    };
    const X0 = xa.to(0);
    fill(-1e9, X0, alpha(t.s2, 0.4));
    fill(X0, 1e9, alpha(t.s1, 0.13));
    c.beginPath();
    pts.forEach(([X, Y], i) => (i ? c.lineTo(X, Y) : c.moveTo(X, Y)));
    c.lineJoin = "round";
    c.lineWidth = 1.7;
    c.strokeStyle = t.s1;
    c.stroke();
    c.restore();

    // λ_max
    const Xm = Math.round(xa.to(D.lambdaMax)) + 0.5;
    if (Xm >= plot.x - 1 && Xm <= plot.x + plot.w + 1) {
      const on = sel === "lmax";
      c.beginPath();
      c.moveTo(Xm, plot.y + 22);
      c.lineTo(Xm, plot.y + plot.h);
      c.setLineDash([5, 4]);
      c.lineWidth = on ? 2 : 1.3;
      c.strokeStyle = on ? t.accent : t.ink;
      c.stroke();
      c.setLineDash([]);
      c.font = `12px ${t.fontMono}`;
      c.textBaseline = "top";
      const right = Xm > plot.x + plot.w - 130;
      c.textAlign = right ? "right" : "left";
      haloText(c, `λ_max ≈ ${fmt(D.lambdaMax, 4)}`, Xm + (right ? -6 : 6), plot.y + 24, on ? t.accent : t.ink);
    }

    // the rug: one stem per quadrature node, height by weight
    if (showRug) {
      c.beginPath();
      c.moveTo(rugR.x, rugR.y + rugR.h + 0.5);
      c.lineTo(rugR.x + rugR.w, rugR.y + rugR.h + 0.5);
      c.strokeStyle = "rgba(255,255,255,0.12)";
      c.lineWidth = 1;
      c.stroke();
      D.nodes.forEach(([v, wt], i) => {
        const X = Math.round(xa.to(v)) + 0.5;
        if (X < rugR.x - 1 || X > rugR.x + rugR.w + 1) return;
        const hh = 3 + (rugR.h - 3) * Math.sqrt(wt / maxW);
        const on = sel === i || hover.current?.node === i;
        c.beginPath();
        c.moveTo(X, rugR.y + rugR.h);
        c.lineTo(X, rugR.y + rugR.h - hh);
        c.lineWidth = on ? 2 : 1;
        c.strokeStyle = on ? t.accent : v < 0 ? alpha(t.s2, 0.85) : "rgba(236,232,223,0.6)";
        c.stroke();
      });
      c.font = `10px ${t.fontUi}`;
      c.textAlign = "right";
      c.textBaseline = "middle";
      c.fillStyle = t.faint;
      c.fillText("nodes", plot.x - 7, rugR.y + rugR.h / 2);
    }

    // hover
    const hv = hover.current;
    if (hv) {
      c.beginPath();
      c.moveTo(Math.round(hv.X) + 0.5, plot.y);
      c.lineTo(Math.round(hv.X) + 0.5, plot.y + plot.h);
      c.strokeStyle = "rgba(236,232,223,0.2)";
      c.lineWidth = 1;
      c.stroke();
      const lam = xa.from(hv.X);
      const lines = hv.node >= 0 ? [`node λ ≈ ${fmt(D.nodes[hv.node][0], 5)}`, `weight ${fmt(D.nodes[hv.node][1], 3)}`] : [`λ ≈ ${fmt(lam, 4)}`, `density ≈ ${fmt(densityAt(lam), 3)}`];
      drawCard(c, hv.X, plot.y + 60, lines, w, h);
    }
  };
  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;

  const summary = D
    ? `Hessian spectrum of ${name} (${D.n.toLocaleString()} parameters, ${D.probes} probes × ${D.steps} Lanczos steps): λ_max ≈ ${fmt(D.lambdaMax, 4)}, λ_min ≈ ${fmt(D.lambdaMin, 4)}, negative mass ${fmt(100 * D.negative, 3)}%${D.trace ? `, trace ≈ ${fmt(D.trace.mean, 4)} ± ${fmt(D.trace.std_error, 2)}` : ""}.`
    : `Hessian spectrum of ${name}: computing.`;
  const nodeList = D?.nodes.length ?? 0;
  const cycle = (d: number) => {
    if (!nodeList) return;
    const cur = typeof sel === "number" ? sel : d > 0 ? -1 : nodeList;
    pick(Math.max(0, Math.min(nodeList - 1, cur + d)));
  };
  return (
    <ViewFrame
      busy={q.busy}
      error={q.error}
      label={summary}
      keys={{
        l: () => setState({ mode: log ? "Linear" : "Log" }),
        r: () => setState({ rug: !showRug }),
        m: () => pick("lmax"),
        "0": () => setState({ xr: null }),
        escape: () => pick(null),
        arrowright: () => cycle(1),
        arrowleft: () => cycle(-1),
      }}
    >
      <canvas ref={canvas} role="img" aria-label={summary} />
      <div ref={hit} className="dyn-hit" />
      <ToolStrip>
        <NumField label="probes" value={probes} width={36} title="Random probe vectors (1–32): more probes, a smoother and more reliable density" onCommit={(v) => setState({ probes: Math.max(1, Math.min(32, Math.round(v))) })} />
        <NumField label="steps" value={steps} width={40} title="Lanczos steps per probe (2–200): more steps resolve more of the spectrum" onCommit={(v) => setState({ steps: Math.max(2, Math.min(200, Math.round(v))) })} />
        <Sep />
        <Toggles items={[{ id: "rug", label: "Nodes", key: "r", icon: "rug", on: showRug, set: (v) => setState({ rug: v }) }]} />
      </ToolStrip>
      <div className="ml-chips" ref={chipsRef}>
        {q.busy && <span className="ml-chip busy">computing {probes} × {steps} Hessian–vector products…</span>}
        {D && (
          <>
            <span className="ml-chip" title="Largest eigenvalue (the sharpness); gradient descent is stable for η < 2/λ_max">
              <span className="math">
                λ<sub>max</sub>
              </span>
              <b>≈ {fmt(D.lambdaMax, 4)}</b>
            </span>
            <span className="ml-chip" title="Fraction of the spectrum below zero (directions of negative curvature, shaded), and the most negative eigenvalue for scale">
              <i className="ml-swatch" style={{ background: alpha(t.s2, 0.6) }} />
              negative mass <b>{fmt(100 * D.negative, 3)}%</b>
              <span className="faint" title="below −10⁻³·|λ_max|">({fmt(100 * D.significant, 2)}% significant)</span>
              <span className="math">
                λ<sub>min</sub>
              </span>
              <b>≈ {fmt(D.lambdaMin, 3)}</b>
            </span>
            {D.trace && (
              <span className="ml-chip" title="Hutchinson's estimator: mean of vᵀHv over the Rademacher probes, ± its standard error">
                trace <b>≈ {fmt(D.trace.mean, 4)} ± {fmt(D.trace.std_error, 2)}</b>
              </span>
            )}
          </>
        )}
      </div>
      {D && (
        <div className="ml-method" title={D.method}>
          {D.method} · {D.probes} probes × {D.steps} steps · {D.n.toLocaleString()} parameters{D.sigma ? ` · smoothing σ ≈ ${fmt(D.sigma, 2)}` : ""}
        </div>
      )}
      {!D && !q.error && <div className="view-empty">Running stochastic Lanczos quadrature on the Hessian of {name}…</div>}
    </ViewFrame>
  );
}
