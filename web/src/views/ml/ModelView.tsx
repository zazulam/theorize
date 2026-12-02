// A model's anatomy and probes: the layer list with each weight matrix's spectrum against
// Marchenko–Pastur ("Layers"), and a random 1-D or 2-D slice of the loss landscape around the
// current weights ("Loss slice"). The sharpness (top Hessian eigenvalue) shows as a chip.

import { useEffect, useMemo, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { SelectedItem, ViewProps } from "../types";
import { useCamera2D, useRedraw } from "../dynamics/hooks";
import { alpha, drawAxes, drawCard, fmt, haloStroke, haloText, prepCanvas, rampGradient, themeColours, type Cam } from "../dynamics/lib";
import { Legend, NumField, ToolStrip, ViewFrame, type LegendItem } from "../dynamics/ui";
import { arr, axis, drawFrame, nearestIndex, niceRange, nums, seriesPath, useXRange, type Rect } from "./chart";
import { drawLandscape, landscapeValue, makeLandscape, type Landscape } from "./landscape";
import { BusyLayer, Choice, Sep, Toggles, useBottom } from "./ui";
import "./ml.css";

interface Layer {
  name: string;
  shape: number[];
  numel: number;
  norm: number;
  kind: "matrix" | "vector";
}

interface LayerSpectrum {
  of: string;
  values: Float64Array;
  n: number;
  shape: [number, number];
  edges: Float64Array;
  density: Float64Array;
  counts: number[];
  fit: {
    law: string;
    params: Record<string, number>;
    x: Float64Array;
    density: Float64Array;
    atom: number;
    ks: number;
    support: [number, number];
    outliers: number[];
  } | null;
  summary: { min: number; max: number; mean: number };
}

interface Slice {
  dims: number;
  values: Float64Array;
  axis: Float64Array;
  center: number;
  span: number;
  method: string;
  land: Landscape | null;
}

interface Sharp {
  lambda_max: number;
  iters: number;
  method: string;
}

export function ModelView(p: ViewProps) {
  const { width: w, state, setState, source, object, select } = p;
  const name = object.name;
  const mode = (state.mode as string) ?? "Layers";
  const hasLoss = object.queries.includes("model.loss_slice");

  const layersQ = useQuery<{ layers: Layer[]; parameters: number }>(source, "model.layers", {}, {}, (a) => ({ layers: a.payload.layers ?? [], parameters: Number(a.payload.parameters ?? 0) }));
  const sharp = useQuery<Sharp>(source, object.queries.includes("model.sharpness") ? "model.sharpness" : null, {}, {}, (a) => a.payload as Sharp);
  const layers = layersQ.data?.layers ?? [];
  const matrices = layers.filter((l) => l.kind === "matrix");
  const defaultLayer = useMemo(() => matrices.reduce<Layer | null>((b, l) => (!b || l.numel > b.numel ? l : b), null)?.name ?? null, [matrices]);
  const layer = typeof state.layer === "string" && matrices.some((l) => l.name === state.layer) ? (state.layer as string) : defaultLayer;

  const listW = mode === "Layers" ? Math.round(Math.max(190, Math.min(290, w * 0.27))) : 0;
  const paneW = Math.max(60, w - listW);
  const maxNorm = Math.max(1e-300, ...layers.map((l) => l.norm));

  const pickLayer = (n: string) => setState({ layer: n });
  const moveLayer = (d: number) => {
    if (!matrices.length) return;
    const i = matrices.findIndex((l) => l.name === layer);
    pickLayer(matrices[Math.max(0, Math.min(matrices.length - 1, (i < 0 ? 0 : i) + d))].name);
  };

  const sharpChip = sharp.data ? (
    <span className="ml-chip" title={`${sharp.data.method}, ${sharp.data.iters} iterations. Gradient descent is stable for η < 2/λ_max.`}>
      sharpness{" "}
      <span className="math">
        λ<sub>max</sub>
      </span>
      <b>≈ {fmt(sharp.data.lambda_max, 4)}</b>
    </span>
  ) : sharp.busy ? (
    <span className="ml-chip busy">sharpness…</span>
  ) : null;

  const summary =
    `Model ${name}: ${layersQ.data ? `${layersQ.data.parameters.toLocaleString()} parameters in ${layers.length} tensors (${matrices.length} weight matrices)` : "loading"}` +
    (sharp.data ? `; sharpness λ_max ≈ ${fmt(sharp.data.lambda_max, 4)}` : "") +
    (mode === "Layers" ? (layer ? `. Showing the spectrum of ${layer}.` : ".") : ". Showing a random slice of the loss landscape.");

  return (
    <ViewFrame
      busy={layersQ.busy}
      error={layersQ.error ?? sharp.error}
      label={summary}
      keys={
        mode === "Layers"
          ? { arrowdown: () => moveLayer(1), arrowup: () => moveLayer(-1), m: () => setState({ law: state.law === false }), "0": () => setState({ xr: null }), escape: () => select(null) }
          : {
              "1": () => setState({ dims: 1 }),
              "2": () => setState({ dims: 2 }),
              c: () => setState({ lines: state.lines === false }),
              "0": () => setState({ camera: null, xr1: null }),
              escape: () => select(null),
            }
      }
    >
      <div className="ml-split">
        {mode === "Layers" && (
          <aside className="ml-layers" style={{ width: listW }} aria-label="Layers">
            <div className="ml-layers-head">
              Layers <span>{layersQ.data ? `${layersQ.data.parameters.toLocaleString()} params` : ""}</span>
            </div>
            {(sharp.data || sharp.busy) && (
              <div className="ml-layers-fact" title={sharp.data ? `${sharp.data.method}, ${sharp.data.iters} iterations. Gradient descent is stable for η < 2/λ_max.` : undefined}>
                sharpness{" "}
                <span className="math">
                  λ<sub>max</sub>
                </span>{" "}
                <b>{sharp.data ? `≈ ${fmt(sharp.data.lambda_max, 4)}` : "…"}</b>
              </div>
            )}
            <div className="ml-layers-list" role="listbox" aria-label="Parameter tensors">
              {layers.map((l) => (
                <button
                  key={l.name}
                  type="button"
                  role="option"
                  aria-selected={l.name === layer}
                  className={"ml-layer" + (l.kind === "vector" ? " vector" : "") + (l.name === layer ? " on" : "")}
                  title={l.kind === "matrix" ? `${l.name}: click to see its spectrum` : `${l.name}: a vector (bias or norm); no spectrum`}
                  onClick={() => l.kind === "matrix" && pickLayer(l.name)}
                >
                  <span className="nm">{l.name}</span>
                  <span className="shape">{l.shape.join(" × ")}</span>
                  <span className="meta">
                    <span>{l.numel.toLocaleString()}</span>
                    <span className="bar" title={`Frobenius norm ${fmt(l.norm, 4)}`}>
                      <i style={{ width: `${Math.max(2, (100 * l.norm) / maxNorm)}%` }} />
                    </span>
                    <span title="Frobenius norm">‖·‖ {fmt(l.norm, 3)}</span>
                  </span>
                </button>
              ))}
            </div>
          </aside>
        )}
        <div className="ml-pane">
          {mode === "Layers" ? (
            layer ? (
              <LayerPane {...p} width={paneW} layer={layer} info={layers.find((l) => l.name === layer) ?? null} />
            ) : (
              <div className="view-empty">{layersQ.data ? "This model has no weight matrices." : "Loading layers…"}</div>
            )
          ) : hasLoss ? (
            <SlicePane {...p} width={paneW} chips={sharpChip} />
          ) : (
            <div className="view-empty">
              <div>
                Loss slices need a loss: <span className="mono">th.Model(net, loss=…, data=(X, y))</span>.
              </div>
            </div>
          )}
        </div>
      </div>
    </ViewFrame>
  );
}

/* ── Layers: one weight matrix's spectrum against Marchenko–Pastur ─── */

const LM = { l: 58, r: 22, t: 88, b: 54 };

function LayerPane(p: ViewProps & { layer: string; info: Layer | null }) {
  const { width: w, height: h, state, setState, source, select, setCursor } = p;
  const t = themeColours();
  const showLaw = state.law !== false;
  const canvas = useRef<HTMLCanvasElement>(null);
  const hit = useRef<HTMLDivElement>(null);
  const hover = useRef<number | null>(null);

  const q = useQuery<LayerSpectrum>(source, "spectrum.layer", { layer: p.layer }, {}, (a) => {
    const d = a.payload;
    const f = d.fit;
    return {
      of: String(d.of),
      values: arr(d.values, a.frames),
      n: Number(d.n ?? 0),
      shape: d.shape ?? [0, 0],
      edges: nums(d.histogram?.edges ?? [], a.frames),
      density: nums(d.histogram?.density ?? [], a.frames),
      counts: d.histogram?.counts ?? [],
      fit: f
        ? { law: String(f.law), params: f.params ?? {}, x: nums(f.x, a.frames), density: nums(f.density, a.frames), atom: Number(f.atom ?? 0), ks: Number(f.ks), support: f.support, outliers: (f.outliers ?? []).map(Number) }
        : null,
      summary: d.summary ?? { min: NaN, max: NaN, mean: NaN },
    };
  });
  const S = q.data;

  const full = useMemo<[number, number]>(() => {
    if (!S) return [0, 1];
    const inc = [S.summary.min, S.summary.max];
    if (S.fit) inc.push(S.fit.support[0], S.fit.support[1], ...S.fit.outliers);
    const r = niceRange([S.edges], 0.04, inc);
    return [Math.min(r[0], 0), r[1]];
  }, [S]);
  // too few eigenvalues (beyond the atom at zero) for a density: draw them as stems
  const stems = useMemo(() => {
    if (!S) return null;
    const vs = Array.from(S.values).filter((v) => !(S.fit && S.fit.atom > 0 && Math.abs(v) < 1e-9));
    return vs.length < 12 ? vs.sort((a, b) => a - b) : null;
  }, [S]);
  const yMax = useMemo(() => {
    if (!S) return 1;
    if (stems) return 1.25;
    let bars = 0,
      law = 0;
    for (const v of S.density) if (v > bars) bars = v;
    if (showLaw && S.fit) for (const v of S.fit.density) if (Number.isFinite(v) && v > law) law = v;
    // the law can have an integrable singularity (at 0 when γ = 1): don't let it flatten the bars
    const m = Math.max(bars, bars > 0 ? Math.min(law, bars * 1.6) : law);
    return (m || 1) * 1.12;
  }, [S, showLaw, stems]);

  const chipsRef = useRef<HTMLDivElement>(null);
  const top = Math.max(LM.t, useBottom(chipsRef, 0) + 14);
  const plot: Rect = { x: LM.l, y: top, w: Math.max(40, w - LM.l - LM.r), h: Math.max(40, h - top - LM.b) };
  const xr = useXRange({
    el: hit,
    full,
    stored: state.xr as [number, number] | null,
    commit: (r) => setState({ xr: r }),
    px: () => [plot.x, plot.x + plot.w],
    redraw: () => redrawRef.current(),
    onHover: (X) => {
      if (!S || X < plot.x || X > plot.x + plot.w) {
        hover.current = null;
        setCursor(null);
      } else {
        hover.current = X;
        const v = xAxis().from(X);
        const b = binAt(v);
        setCursor(`λ ≈ ${fmt(v, 4)}${b >= 0 ? ` · bin ${fmt(S.edges[b], 3)}–${fmt(S.edges[b + 1], 3)}: ${S.counts[b]} eigenvalue${S.counts[b] === 1 ? "" : "s"}` : ""}`);
      }
      redrawRef.current();
    },
    onLeave: () => {
      hover.current = null;
      setCursor(null);
      redrawRef.current();
    },
    onClick: () => select(layerItem()),
  });
  const xAxis = () => {
    const r = xr.range();
    return axis(r[0], r[1], plot.x, plot.x + plot.w);
  };
  const binAt = (v: number): number => {
    if (!S || S.edges.length < 2 || v < S.edges[0] || v > S.edges[S.edges.length - 1]) return -1;
    return Math.max(0, Math.min(S.edges.length - 2, nearestIndex(S.edges, v) - (S.edges[nearestIndex(S.edges, v)] > v ? 1 : 0)));
  };

  const layerItem = (): SelectedItem | null => {
    if (!S || !p.info) return null;
    const facts: SelectedItem["facts"] = [
      { label: "shape", value: p.info.shape.join(" × ") },
      { label: "parameters", value: p.info.numel.toLocaleString() },
      { label: "Frobenius norm", value: fmt(p.info.norm, 5), approx: true },
      { label: "spectrum of", value: S.of === "covariance" ? `WᵀW / ${S.shape[0]} (${S.n} eigenvalues)` : S.of },
      { label: "eigenvalues", value: `${fmt(S.summary.min, 4)} to ${fmt(S.summary.max, 4)}`, approx: true },
    ];
    if (S.fit) {
      facts.push({ label: "law", value: S.fit.law });
      for (const [k, v] of Object.entries(S.fit.params)) facts.push({ label: k === "ratio" ? "ratio γ = p/n" : k, value: fmt(Number(v), 4), approx: k !== "ratio" });
      facts.push({ label: "KS distance", value: fmt(S.fit.ks, 3), approx: true });
      facts.push({ label: "support", value: `[${fmt(S.fit.support[0], 4)}, ${fmt(S.fit.support[1], 4)}]`, approx: true });
      facts.push({ label: "outliers", value: S.fit.outliers.length ? S.fit.outliers.map((v) => fmt(v, 4)).join(", ") : "none" });
      if (S.fit.atom > 0) facts.push({ label: "atom at 0", value: `${fmt(100 * S.fit.atom, 3)}%` });
    }
    return { kind: "layer", title: `Layer ${p.layer}`, facts, data: { layer: p.layer } };
  };
  // the inspector follows a layer the user picked
  useEffect(() => {
    if (S && typeof state.layer === "string") select(layerItem());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [S]);

  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!S) return;
    const xa = xAxis();
    const ya = axis(0, yMax, plot.y + plot.h, plot.y);
    drawFrame(c, plot, xa, ya, { yLabels: !stems, title: (S.of === "covariance" ? `eigenvalues of WᵀW / ${S.shape[0]}` : "eigenvalues") + (stems ? ` · ${stems.length} nonzero` : ""), titleColour: t.ink, xName: "λ" });
    c.save();
    c.beginPath();
    c.rect(plot.x + 1, plot.y - 2, plot.w, plot.h + 2);
    c.clip();
    // MP support
    if (showLaw && S.fit) {
      const a = xa.to(S.fit.support[0]),
        b = xa.to(S.fit.support[1]);
      c.fillStyle = "rgba(140,200,255,0.05)";
      c.fillRect(a, plot.y, b - a, plot.h);
    }
    // bars (or stems)
    const hb = hover.current !== null && !stems ? binAt(xa.from(hover.current)) : -1;
    if (stems)
      for (const v of stems) {
        const X = Math.round(xa.to(v)) + 0.5,
          Y = ya.to(1);
        const out = S.fit ? v > S.fit.support[1] * 1.0001 || v < S.fit.support[0] * 0.9999 : false;
        c.beginPath();
        c.moveTo(X, plot.y + plot.h);
        c.lineTo(X, Y);
        c.lineWidth = 2;
        c.strokeStyle = out ? t.warn : t.s2;
        c.stroke();
        c.beginPath();
        c.arc(X, Y, 4, 0, Math.PI * 2);
        c.fillStyle = out ? t.warn : t.s2;
        c.fill();
        c.font = `11px ${t.fontMono}`;
        c.textAlign = "center";
        c.textBaseline = "bottom";
        haloText(c, fmt(v, 3), X, Y - 7, t.ink);
      }
    else for (let i = 0; i + 1 < S.edges.length; i++) {
      const X0 = xa.to(S.edges[i]),
        X1 = xa.to(S.edges[i + 1]);
      const Y = ya.to(S.density[i]);
      if (!(S.density[i] > 0)) continue;
      const out = S.fit ? S.edges[i] > S.fit.support[1] * 1.0001 || S.edges[i + 1] < S.fit.support[0] * 0.9999 : false;
      c.fillStyle = i === hb ? alpha(t.s2, 0.75) : out && showLaw ? alpha(t.warn, 0.6) : alpha(t.s2, 0.45);
      c.fillRect(X0 + 0.5, Y, Math.max(1, X1 - X0 - 1), plot.y + plot.h - Y);
    }
    // law
    if (showLaw && S.fit && !stems) {
      c.beginPath();
      seriesPath(c, xa, ya, S.fit.x, S.fit.density, [plot.y - 2, plot.y + plot.h + 2]);
      haloStroke(c, t.s1, 2);
    }
    c.restore();
    if (showLaw && S.fit && !stems) {
      // label the law where its curve is: just right of its peak (or at the support's edge)
      let k = 0;
      for (let i = 0; i < S.fit.x.length; i++) if (S.fit.density[i] > (S.fit.density[k] ?? 0) || !Number.isFinite(S.fit.density[k])) k = i;
      const at = Math.min(S.fit.x.length - 1, k + Math.max(1, Math.floor(S.fit.x.length * 0.12)));
      const X = Math.min(plot.x + plot.w - 8, Math.max(plot.x + 8, xa.to(S.fit.x[at])));
      const Y = Math.max(plot.y + 30, Math.min(plot.y + plot.h - 8, ya.to(S.fit.density[at]) - 8));
      c.font = `12px ${t.fontUi}`;
      c.textAlign = X > plot.x + plot.w - 140 ? "right" : "left";
      c.textBaseline = "bottom";
      haloText(c, S.fit.law === "marchenko-pastur" ? "Marchenko–Pastur" : S.fit.law, X + (X > plot.x + plot.w - 140 ? -4 : 6), Y, t.s1);
    }
    // all eigenvalues as a rug when there are few
    if (!stems && S.values.length && S.values.length <= 600) {
      c.beginPath();
      for (const v of S.values) {
        if (S.fit && S.fit.atom > 0 && Math.abs(v) < 1e-9) continue;
        const X = Math.round(xa.to(v)) + 0.5;
        if (X < plot.x || X > plot.x + plot.w) continue;
        c.moveTo(X, plot.y + plot.h + 1);
        c.lineTo(X, plot.y + plot.h - 6);
      }
      c.lineWidth = 1;
      c.strokeStyle = "rgba(236,232,223,0.7)";
      c.stroke();
    }
    // outliers: spikes beyond the law's support
    if (showLaw && S.fit)
      S.fit.outliers.forEach((v, k) => {
        const X = Math.round(xa.to(v)) + 0.5;
        if (X < plot.x - 1 || X > plot.x + plot.w + 1) return;
        c.beginPath();
        c.moveTo(X, plot.y + plot.h);
        c.lineTo(X, plot.y + 30);
        c.setLineDash([4, 3]);
        c.lineWidth = 1.4;
        c.strokeStyle = t.warn;
        c.stroke();
        c.setLineDash([]);
        c.beginPath();
        c.moveTo(X, plot.y + 30);
        c.lineTo(X - 5, plot.y + 22);
        c.lineTo(X + 5, plot.y + 22);
        c.closePath();
        c.fillStyle = t.warn;
        c.fill();
        if (k < 6) {
          c.font = `11px ${t.fontMono}`;
          c.textAlign = X > plot.x + plot.w - 60 ? "right" : "left";
          c.textBaseline = "bottom";
          haloText(c, fmt(v, 3), X + (X > plot.x + plot.w - 60 ? -6 : 6), plot.y + 22 + 12 * (k % 3), t.warn);
        }
      });
    // hover
    if (hover.current !== null && hb >= 0) {
      drawCard(c, hover.current, plot.y + 70, [`${fmt(S.edges[hb], 3)} – ${fmt(S.edges[hb + 1], 3)}`, `${S.counts[hb]} eigenvalue${S.counts[hb] === 1 ? "" : "s"}`], w, h);
    }
  };
  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;

  return (
    <BusyLayer busy={q.busy}>
      <canvas ref={canvas} role="img" aria-label={`Spectrum of layer ${p.layer}`} />
      <div ref={hit} className="dyn-hit" />
      <ToolStrip>
        <span className="dyn-domain mono">{p.layer}</span>
        {S?.fit && (
          <>
            <Sep />
            <Toggles items={[{ id: "law", label: "MP law", key: "m", icon: "law", on: showLaw, set: (v) => setState({ law: v }) }]} />
          </>
        )}
      </ToolStrip>
      <div className="ml-chips" ref={chipsRef}>
        {q.busy && <span className="ml-chip busy">spectrum…</span>}
        {S?.fit && (
          <span className={"ml-chip" + (S.fit.ks > 0.1 ? " warn" : "")} title="Kolmogorov–Smirnov distance between the eigenvalues and the fitted law (0 = identical). Pure noise of a few thousand values: below about 0.03.">
            KS <b>{fmt(S.fit.ks, 3)}</b>
          </span>
        )}
        {S?.fit && S.fit.outliers.length > 0 && (
          <span className="ml-chip warn" title="Eigenvalues beyond the law's support: spikes, i.e. directions the layer has learned (signal), or a heavy tail">
            <i className="ml-swatch" style={{ background: t.warn }} />
            {S.fit.outliers.length} outlier{S.fit.outliers.length === 1 ? "" : "s"}
          </span>
        )}
        {S?.fit && (
          <span className="ml-chip" title="Marchenko–Pastur parameters: aspect ratio γ = p/n and variance σ²">
            MP <span className="math">γ</span> <b>= {fmt(Number(S.fit.params.ratio ?? NaN), 3)}</b> <span className="math">σ²</span> <b>≈ {fmt(Number(S.fit.params.variance ?? NaN), 3)}</b>
          </span>
        )}
        {S?.fit && S.fit.atom > 0 && (
          <span className="ml-chip" title="With more columns than rows, this fraction of the eigenvalues is exactly zero (left out of the bars)">
            atom at 0 <b>{fmt(100 * S.fit.atom, 3)}%</b>
          </span>
        )}
      </div>
      {q.error && <div className="view-error card dyn-error-card"><b className="fail">The spectrum couldn’t be computed.</b> <span className="muted">{q.error}</span></div>}
    </BusyLayer>
  );
}

/* ── Loss slice ────────────────────────────────────────────────────── */

function SlicePane(p: ViewProps & { chips: React.ReactNode }) {
  const { width: w, height: h, state, setState, source, select, setCursor } = p;
  const t = themeColours();
  const dims = state.dims === 1 ? 1 : 2;
  const span = Number(state.span ?? 1) > 0 ? Number(state.span ?? 1) : 1;
  const seed = Math.round(Number(state.seed ?? 0)) || 0;
  const n = dims === 2 ? 41 : 201;
  const showLines = state.lines !== false;

  const q = useQuery<Slice>(source, "model.loss_slice", { dims, n, span, seed }, {}, (a) => {
    const d = a.payload;
    const values = arr(d.values, a.frames);
    const ax = nums(d.axis, a.frames);
    const k = ax.length;
    const lo = ax[0],
      hi = ax[k - 1];
    return {
      dims: Number(d.dims),
      values,
      axis: ax,
      center: Number(d.center),
      span: Number(d.span),
      method: String(d.method ?? ""),
      land: Number(d.dims) === 2 ? makeLandscape({ nx: k, ny: k, lo: [lo, lo], hi: [hi, hi], v: values }) : null,
    };
  });
  const S = q.data;
  const chipsRef = useRef<HTMLDivElement>(null);

  const item = (a: number, b: number | null, v: number): SelectedItem => ({
    kind: "slice point",
    title: b === null ? `Loss at α = ${fmt(a, 3)}` : `Loss at (α, β) = (${fmt(a, 3)}, ${fmt(b, 3)})`,
    facts: [
      { label: "loss", value: fmt(v, 6), approx: true },
      { label: "loss at θ (centre)", value: fmt(S?.center ?? NaN, 6), approx: true },
      { label: "difference", value: fmt(v - (S?.center ?? NaN), 4), approx: true },
      { label: "directions", value: `random, filter-normalised (seed ${seed})` },
    ],
    data: { alpha: a, beta: b },
  });

  const controls = (
    <ToolStrip>
      <Choice
        label="Slice dimension"
        value={String(dims) as "1" | "2"}
        options={[
          { id: "1", label: "1-D", icon: "line", key: "1" },
          { id: "2", label: "2-D", icon: "plane", key: "2" },
        ]}
        set={(v) => setState({ dims: Number(v) })}
      />
      <Sep />
      <NumField label="span" value={span} width={44} title="Half-width of the slice, in units of the (filter-normalised) direction" onCommit={(v) => v > 0 && setState({ span: v })} />
      <NumField label="seed" value={seed} width={34} title="Seed of the random directions" onCommit={(v) => setState({ seed: Math.round(v) })} />
      {dims === 2 && (
        <>
          <Sep />
          <Toggles items={[{ id: "lines", label: "Contours", key: "c", icon: "contours", on: showLines, set: (v) => setState({ lines: v }) }]} />
        </>
      )}
    </ToolStrip>
  );
  const chips = (
    <div className="ml-chips" ref={chipsRef}>
      {q.busy && <span className="ml-chip busy">evaluating {dims === 2 ? `${n} × ${n}` : n} losses…</span>}
      {S && (
        <span className="ml-chip" title="Loss at the current weights θ (the centre of the slice)">
          loss at <span className="math">θ</span> <b>≈ {fmt(S.center, 4)}</b>
        </span>
      )}
      {p.chips}
      {S && (
        <span className="ml-chip method" title="Li et al. (2018): each direction is Gaussian, rescaled per filter (row) to the norm of the weights; biases stay fixed. The picture depends on the directions drawn: try other seeds.">
          {S.method} (Li et al. 2018) · seed {seed}
        </span>
      )}
    </div>
  );
  const method = null;
  return dims === 2 ? (
    <Slice2D {...p} S={S && S.dims === 2 ? S : null} busy={q.busy} error={q.error} span={span} showLines={showLines} item={item} t={t} setCursor={setCursor} select={select} controls={controls} chips={chips} chipsRef={chipsRef} method={method} width={w} height={h} state={state} setState={setState} />
  ) : (
    <Slice1D {...p} S={S && S.dims === 1 ? S : null} busy={q.busy} error={q.error} span={span} item={item} t={t} controls={controls} chips={chips} chipsRef={chipsRef} method={method} />
  );
}

interface SliceProps extends ViewProps {
  S: Slice | null;
  busy: boolean;
  error: string | null;
  span: number;
  item(a: number, b: number | null, v: number): SelectedItem;
  t: ReturnType<typeof themeColours>;
  controls: React.ReactNode;
  chips: React.ReactNode;
  chipsRef: React.RefObject<HTMLDivElement | null>;
  method: React.ReactNode;
}

function Slice2D(p: SliceProps & { showLines: boolean }) {
  const { width: w, height: h, state, setState, S, t, setCursor, select } = p;
  const canvas = useRef<HTMLCanvasElement>(null);
  const hit = useRef<HTMLDivElement>(null);
  const hover = useRef<[number, number] | null>(null);
  const picked = useRef<[number, number] | null>(null);
  const fallback: Cam = { cx: 0, cy: 0, span: 2 * p.span * 1.12 };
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
      const v = S?.land ? landscapeValue(S.land.grid, P.x(X), P.y(Y)) : NaN;
      setCursor(`(α, β) = (${fmt(P.x(X), 3)}, ${fmt(P.y(Y), 3)})${Number.isFinite(v) ? ` · loss ≈ ${fmt(v, 4)}` : ""}`);
      redrawRef.current();
    },
    onLeave: () => {
      hover.current = null;
      setCursor(null);
      redrawRef.current();
    },
    onClick: (X, Y) => {
      const P = cam.proj();
      const a = P.x(X),
        b = P.y(Y);
      const v = S?.land ? landscapeValue(S.land.grid, a, b) : NaN;
      if (!Number.isFinite(v)) {
        picked.current = null;
        select(null);
      } else {
        picked.current = [a, b];
        select(p.item(a, b, v));
      }
      redrawRef.current();
    },
    cursorAt: () => "crosshair",
  });
  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    const P = cam.proj();
    if (S?.land) drawLandscape(c, P, S.land, { lines: p.showLines });
    drawAxes(c, P, { xName: "α", yName: "β", minPx: 70 });
    // the current weights θ at the centre
    const X = P.X(0),
      Y = P.Y(0);
    c.beginPath();
    c.arc(X, Y, 6, 0, Math.PI * 2);
    c.fillStyle = t.ink;
    c.fill();
    c.lineWidth = 2;
    c.strokeStyle = t.deep;
    c.stroke();
    c.font = `italic 16px ${t.fontMath}`;
    c.textAlign = "left";
    c.textBaseline = "bottom";
    haloText(c, "θ", X + 9, Y - 5, t.ink);
    const pk = picked.current;
    if (pk) {
      c.beginPath();
      c.arc(P.X(pk[0]), P.Y(pk[1]), 7, 0, Math.PI * 2);
      c.lineWidth = 2;
      c.strokeStyle = t.accent;
      c.stroke();
    }
    const hv = hover.current;
    if (hv && S?.land) {
      const v = landscapeValue(S.land.grid, hv[0], hv[1]);
      if (Number.isFinite(v)) drawCard(c, P.X(hv[0]), P.Y(hv[1]), [`(α, β) = (${fmt(hv[0], 3)}, ${fmt(hv[1], 3)})`, `loss ≈ ${fmt(v, 5)}`], w, h);
    }
  };
  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;
  const range = S?.land ? [S.land.sorted[0], S.land.sorted[S.land.sorted.length - 1]] : null;
  const legend: LegendItem[] = [];
  if (range) legend.push({ swatch: { kind: "ramp", gradient: rampGradient(), lo: fmt(range[0], 3), hi: fmt(range[1], 3) }, label: <span title="Colours follow the rank of the loss in the slice (equalised)">loss (ranked)</span> });
  legend.push({ swatch: { kind: "glyph", glyph: "stable" }, label: <span><span className="math">θ</span> current weights</span> });
  return (
    <BusyLayer busy={p.busy}>
      <canvas ref={canvas} role="img" aria-label="Loss over a random 2-D slice through the current weights" />
      <div ref={hit} className="dyn-hit" />
      {p.controls}
      {p.chips}
      {p.method}
      {p.error && <div className="view-error card dyn-error-card"><b className="fail">The slice couldn’t be computed.</b> <span className="muted">{p.error}</span></div>}
      {!S && !p.error && <div className="view-empty">Evaluating the loss on a 41 × 41 grid…</div>}
      <Legend items={legend} />
    </BusyLayer>
  );
}

const SM = { l: 64, r: 22, t: 88, b: 54 };

function Slice1D(p: SliceProps) {
  const { width: w, height: h, state, setState, S, t, setCursor, select } = p;
  const canvas = useRef<HTMLCanvasElement>(null);
  const hit = useRef<HTMLDivElement>(null);
  const hover = useRef<number | null>(null);
  const picked = useRef<number | null>(null);
  const top = Math.max(SM.t, useBottom(p.chipsRef, 0) + 14);
  const plot: Rect = { x: SM.l, y: top, w: Math.max(40, w - SM.l - SM.r), h: Math.max(40, h - top - SM.b) };
  const full: [number, number] = S ? [S.axis[0], S.axis[S.axis.length - 1]] : [-p.span, p.span];
  const yr = useMemo(() => (S ? niceRange([S.values], 0.08) : ([0, 1] as [number, number])), [S]);
  const valueAt = (a: number): number => (S ? S.values[nearestIndex(S.axis, a)] : NaN);
  const xr = useXRange({
    el: hit,
    full,
    stored: state.xr1 as [number, number] | null,
    commit: (r) => setState({ xr1: r }),
    px: () => [plot.x, plot.x + plot.w],
    redraw: () => redrawRef.current(),
    onHover: (X) => {
      if (!S || X < plot.x || X > plot.x + plot.w) {
        hover.current = null;
        setCursor(null);
      } else {
        const r = xr.range();
        const a = axis(r[0], r[1], plot.x, plot.x + plot.w).from(X);
        hover.current = S.axis[nearestIndex(S.axis, a)];
        setCursor(`α = ${fmt(hover.current, 3)} · loss ≈ ${fmt(valueAt(hover.current), 5)}`);
      }
      redrawRef.current();
    },
    onLeave: () => {
      hover.current = null;
      setCursor(null);
      redrawRef.current();
    },
    onClick: (X) => {
      if (!S || X < plot.x || X > plot.x + plot.w) {
        picked.current = null;
        select(null);
      } else {
        const r = xr.range();
        const a = S.axis[nearestIndex(S.axis, axis(r[0], r[1], plot.x, plot.x + plot.w).from(X))];
        picked.current = a;
        select(p.item(a, null, valueAt(a)));
      }
      redrawRef.current();
    },
  });
  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!S) return;
    const r = xr.range();
    const xa = axis(r[0], r[1], plot.x, plot.x + plot.w);
    const ya = axis(yr[0], yr[1], plot.y + plot.h, plot.y);
    drawFrame(c, plot, xa, ya, { title: "loss", titleColour: t.s1, xName: "α" });
    // θ at α = 0
    const X0 = Math.round(xa.to(0)) + 0.5;
    c.beginPath();
    c.moveTo(X0, plot.y);
    c.lineTo(X0, plot.y + plot.h);
    c.setLineDash([4, 4]);
    c.strokeStyle = "rgba(236,232,223,0.4)";
    c.lineWidth = 1;
    c.stroke();
    c.setLineDash([]);
    c.save();
    c.beginPath();
    c.rect(plot.x + 1, plot.y - 4, plot.w, plot.h + 6);
    c.clip();
    c.beginPath();
    seriesPath(c, xa, ya, S.axis, S.values);
    haloStroke(c, t.s1, 2);
    c.restore();
    const Yc = ya.to(S.center);
    c.beginPath();
    c.arc(X0, Yc, 5.5, 0, Math.PI * 2);
    c.fillStyle = t.ink;
    c.fill();
    c.lineWidth = 2;
    c.strokeStyle = t.deep;
    c.stroke();
    c.font = `italic 16px ${t.fontMath}`;
    c.textAlign = "left";
    c.textBaseline = "bottom";
    haloText(c, "θ", X0 + 8, Yc - 6, t.ink);
    for (const [a, col] of [
      [picked.current, t.accent],
      [hover.current, t.s1],
    ] as const) {
      if (a === null) continue;
      const X = xa.to(a),
        Y = ya.to(valueAt(a));
      c.beginPath();
      c.arc(X, Y, 4.5, 0, Math.PI * 2);
      c.fillStyle = col;
      c.fill();
      c.lineWidth = 2;
      c.strokeStyle = t.deep;
      c.stroke();
    }
    const hv = hover.current;
    if (hv !== null) drawCard(c, xa.to(hv), ya.to(valueAt(hv)), [`α = ${fmt(hv, 3)}`, `loss ≈ ${fmt(valueAt(hv), 5)}`], w, h);
  };
  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;
  return (
    <BusyLayer busy={p.busy}>
      <canvas ref={canvas} role="img" aria-label="Loss along a random direction through the current weights" />
      <div ref={hit} className="dyn-hit" />
      {p.controls}
      {p.chips}
      {p.method}
      {p.error && <div className="view-error card dyn-error-card"><b className="fail">The slice couldn’t be computed.</b> <span className="muted">{p.error}</span></div>}
      {!S && !p.error && <div className="view-empty">Evaluating the loss along a random direction…</div>}
      <Legend items={[{ swatch: { kind: "line", colour: t.s1 }, label: <span>loss(<span className="math">θ + α d</span>)</span> }]} />
    </BusyLayer>
  );
}
