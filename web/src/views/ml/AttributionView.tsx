// Attribution of one prediction: a waterfall from the bias (the average raw score) through
// each feature's contribution, largest first (positive coral, negative sky), to the
// prediction. TreeSHAP for XGBoost and LightGBM, tree paths (Saabas) otherwise; classifiers in
// log-odds, with the probability.

import { useMemo, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { SelectedItem, ViewProps } from "../types";
import { useRedraw } from "../dynamics/hooks";
import { alpha, drawCard, fmt, haloText, prepCanvas, themeColours } from "../dynamics/lib";
import { NumField, ViewFrame } from "../dynamics/ui";
import { axis, axisTicks, niceRange } from "./chart";
import { Chip, Stepper, fitText, intState, mapContrib, rowSet, signColour, useSummary, useTop, type Contrib } from "./ensemble";
import { Sep } from "./ui";
import "./ml.css";

interface Step {
  kind: "bias" | "feature" | "rest" | "prediction";
  label: string;
  value: string | null;
  /** Contribution (bias / prediction: the level). */
  c: number;
  from: number;
  to: number;
  feature?: number;
  count?: number;
}

const M = { r: 16, b: 30, foot: 24 };

export function AttributionView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, select, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const canvas = useRef<HTMLCanvasElement>(null);
  const hit = useRef<HTMLDivElement>(null);
  const hover = useRef<{ X: number; Y: number; k: number } | null>(null);
  const S = useSummary(source).data;

  const xs = Array.isArray(state.x) ? (state.x as unknown[]).map(Number) : null;
  const row = Math.max(0, intState(state.row, 0));
  const maxShown = Math.max(1, Math.min(60, intState(state.max, 10)));
  const q = useQuery<Contrib>(source, "ensemble.contrib", xs ? { x: xs } : { row }, {}, (a) => mapContrib(a.payload));
  const D = q.data;
  const clf = D?.space === "log-odds";


  const setRow = (r: number) => {
    const v = Math.max(0, Math.round(r));
    setState({ row: v, x: null });
    select({ kind: "row", title: `${rowSet(S)[0].toUpperCase()}${rowSet(S).slice(1)} row ${v} of ${name}`, facts: [{ label: "row", value: String(v) }], data: { row: v } });
  };
  const tools = (
    <>
      <Stepper label="row" onPrev={() => setRow(row - 1)} onNext={() => setRow(row + 1)} prevDisabled={!xs && row <= 0}>
        <NumField label="row" value={row} width={44} title={`A row of the ${rowSet(S)} data (wraps around past the end)`} onCommit={(v) => setRow(v)} />
      </Stepper>
      <Sep />
      <NumField label="show" value={maxShown} width={30} title="Features shown; the rest are summed into one bar" onCommit={(v) => setState({ max: Math.max(1, Math.min(60, Math.round(v))) })} />
    </>
  );
  const chips = D && (
    <>
      <Chip label="method" value={D.method} title="TreeSHAP gives Shapley values exactly for trees; tree paths (Saabas) credit each split's change in the node value to its feature" />
      <Chip label="space" value={D.space} title={clf ? "Contributions add up in log-odds (raw score); the probability is σ(raw)" : "Contributions add up to the prediction"} />
      <Chip label={clf ? "log-odds" : "prediction"} value={fmt(D.raw, 4)} />
      {D.probability !== undefined && <Chip label="probability" value={fmt(D.probability, 4)} title="σ(log-odds)" />}
      <Chip label={xs ? "input" : `${rowSet(S)} row`} value={xs ? "x" : String(row)} />
    </>
  );
  const { top, el: topEl } = useTop(tools, chips);
  // as many feature rows as fit (at least 16 px each, with the bias and prediction rows)
  const fitShown = Math.max(1, Math.min(maxShown, Math.floor(Math.max(40, h - top - 4 - M.b - M.foot) / 16) - 2));
  const steps = useMemo<Step[]>(() => {
    if (!D) return [];
    const order = D.contributions.map((c, i) => ({ c, i })).sort((a, b) => Math.abs(b.c) - Math.abs(a.c));
    const shown = order.length > fitShown ? order.slice(0, fitShown - 1) : order;
    const rest = order.slice(shown.length);
    const out: Step[] = [{ kind: "bias", label: "bias", value: null, c: D.bias, from: D.bias, to: D.bias }];
    let cum = D.bias;
    for (const { c, i } of shown) {
      out.push({ kind: "feature", label: D.features[i] ?? `x${i}`, value: Number.isFinite(D.x[i]) ? fmt(D.x[i], 4) : String(D.x[i]), c, from: cum, to: cum + c, feature: i });
      cum += c;
    }
    if (rest.length) {
      const c = rest.reduce((s, r) => s + r.c, 0);
      out.push({ kind: "rest", label: `${rest.length} other features`, value: null, c, from: cum, to: cum + c, count: rest.length });
      cum += c;
    }
    out.push({ kind: "prediction", label: clf ? "prediction (log-odds)" : "prediction", value: null, c: D.raw, from: D.raw, to: D.raw });
    return out;
  }, [D, fitShown, clf]);

  // geometry: a label column, then the value axis
  const ctxMeasure = useMemo(() => document.createElement("canvas").getContext("2d")!, []);
  ctxMeasure.font = `12px ${t.fontMono}`;
  const labelW = useMemo(() => {
    let m = 60;
    for (const s of steps) m = Math.max(m, ctxMeasure.measureText(s.label + (s.value !== null ? ` = ${s.value}` : "")).width + 12);
    return Math.min(Math.round(w * 0.42), m);
  }, [steps, w, ctxMeasure]);
  const plot = { x: 12 + labelW + 8, y: top + 4, w: Math.max(60, w - 12 - labelW - 8 - M.r), h: Math.max(40, h - top - 4 - M.b - M.foot) };
  const rowH = steps.length ? Math.max(12, Math.min(30, plot.h / steps.length)) : 20;
  const range = useMemo<[number, number]>(() => {
    if (!steps.length) return [0, 1];
    const v: number[] = [];
    for (const s of steps) v.push(s.from, s.to);
    return niceRange([Float64Array.from(v)], 0.14);
  }, [steps]);
  const xa = axis(range[0], range[1], plot.x, plot.x + plot.w);

  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!D || !steps.length) return;
    const bodyH = rowH * steps.length;
    // grid and axis
    const ticks = axisTicks(xa, plot.w, 70);
    c.lineWidth = 1;
    c.beginPath();
    for (const k of ticks) {
      const X = Math.round(xa.to(k.v)) + 0.5;
      c.moveTo(X, plot.y);
      c.lineTo(X, plot.y + bodyH);
    }
    c.strokeStyle = "rgba(255,255,255,0.05)";
    c.stroke();
    c.beginPath();
    c.moveTo(plot.x, plot.y + bodyH + 0.5);
    c.lineTo(plot.x + plot.w, plot.y + bodyH + 0.5);
    c.strokeStyle = "rgba(255,255,255,0.2)";
    c.stroke();
    c.font = `11px ${t.fontMono}`;
    c.fillStyle = t.muted;
    c.textAlign = "center";
    c.textBaseline = "top";
    for (const k of ticks) if (k.label) c.fillText(k.label, Math.max(plot.x + 10, Math.min(plot.x + plot.w - 12, xa.to(k.v))), plot.y + bodyH + 6);
    // the bias level, dashed through every row
    const Xb = Math.round(xa.to(D.bias)) + 0.5;
    c.beginPath();
    c.moveTo(Xb, plot.y);
    c.lineTo(Xb, plot.y + bodyH);
    c.setLineDash([3, 4]);
    c.strokeStyle = "rgba(236,232,223,0.25)";
    c.stroke();
    c.setLineDash([]);

    const hk = hover.current?.k ?? -1;
    steps.forEach((s, k) => {
      const y = plot.y + k * rowH;
      const mid = y + rowH / 2;
      const on = hk === k;
      // label: name = value
      c.font = `12px ${t.fontMono}`;
      c.textAlign = "right";
      c.textBaseline = "middle";
      const nameS = s.label;
      const valS = s.value !== null ? ` = ${s.value}` : "";
      const right = 12 + labelW;
      const total = fitText(c, nameS + valS, labelW - 4);
      if (total === nameS + valS && valS) {
        const vw = c.measureText(valS).width;
        c.fillStyle = on ? t.ink : t.faint;
        c.fillText(valS, right, mid);
        c.fillStyle = on ? t.ink : t.ink;
        c.fillText(nameS, right - vw, mid);
      } else {
        c.fillStyle = s.kind === "feature" ? t.ink : t.muted;
        c.fillText(total, right, mid);
      }
      if (s.kind === "bias" || s.kind === "prediction") {
        const X = xa.to(s.c);
        const pred = s.kind === "prediction";
        c.beginPath();
        c.moveTo(Math.round(X) + 0.5, y + 3);
        c.lineTo(Math.round(X) + 0.5, y + rowH - 3);
        c.lineWidth = pred ? 3 : 2;
        c.strokeStyle = pred ? t.ink : t.muted;
        c.stroke();
        c.lineWidth = 1;
        const txt = pred ? `${fmt(s.c, 4)}${D.probability !== undefined ? `  (p = ${fmt(D.probability, 3)})` : ""}` : fmt(s.c, 4);
        c.font = `12px ${t.fontMono}`;
        c.textBaseline = "middle";
        const tw = c.measureText(txt).width;
        const toRight = X + 8 + tw <= plot.x + plot.w || X - 8 - tw < plot.x;
        c.textAlign = toRight ? "left" : "right";
        haloText(c, txt, toRight ? X + 8 : X - 8, mid, pred ? t.ink : t.muted);
        return;
      }
      const X0 = xa.to(s.from),
        X1 = xa.to(s.to);
      const bh = Math.max(6, rowH - 8);
      const col = s.kind === "rest" ? "rgba(236,232,223,0.4)" : signColour(s.c);
      c.fillStyle = on ? col : alpha(col.startsWith("#") ? col : "#ece8df", s.kind === "rest" ? 0.35 : 0.78);
      const bx = Math.min(X0, X1),
        bw = Math.max(1.5, Math.abs(X1 - X0));
      c.fillRect(bx, mid - bh / 2, bw, bh);
      // arrow tip in the direction of the contribution
      if (bw > 8) {
        c.beginPath();
        const tip = X1,
          dir = Math.sign(X1 - X0) || 1;
        c.moveTo(tip, mid - bh / 2);
        c.lineTo(tip + dir * Math.min(5, bh / 2), mid);
        c.lineTo(tip, mid + bh / 2);
        c.closePath();
        c.fill();
      }
      // connector to the next row
      c.beginPath();
      c.moveTo(Math.round(X1) + 0.5, mid + bh / 2);
      c.lineTo(Math.round(X1) + 0.5, mid + rowH - bh / 2);
      c.strokeStyle = "rgba(236,232,223,0.3)";
      c.stroke();
      // the contribution's value at the bar's leading end (or the other side if no room)
      c.font = `11px ${t.fontMono}`;
      c.textBaseline = "middle";
      const txt = (s.c >= 0 ? "+" : "") + fmt(s.c, 3);
      const tw = c.measureText(txt).width;
      const ahead = s.c >= 0 ? X1 + 8 + tw <= plot.x + plot.w : X1 - 8 - tw >= plot.x;
      const atRight = s.c >= 0 ? ahead : !ahead;
      const Xt = s.c >= 0 ? (ahead ? X1 + 8 : Math.min(X0, X1) - 6) : ahead ? X1 - 8 : Math.max(X0, X1) + 6;
      c.textAlign = atRight ? "left" : "right";
      haloText(c, txt.replace("-", "−"), Xt, mid, on ? t.ink : s.kind === "rest" ? t.muted : signColour(s.c));
    });

    const hv = hover.current;
    if (hv && hv.k >= 0) {
      const s = steps[hv.k];
      const lines =
        s.kind === "feature"
          ? [`${s.label} = ${s.value}`, `contribution ${(s.c >= 0 ? "+" : "") + fmt(s.c, 5)}`, `running total ${fmt(s.to, 5)}`]
          : s.kind === "rest"
            ? [`${s.count} smaller features`, `together ${(s.c >= 0 ? "+" : "") + fmt(s.c, 5)}`]
            : s.kind === "bias"
              ? ["bias (expected raw score)", fmt(s.c, 5)]
              : [`prediction ${fmt(s.c, 5)}`, ...(D.probability !== undefined ? [`probability ${fmt(D.probability, 4)}`] : [])];
      drawCard(c, hv.X, hv.Y, lines, w, h);
    }
  };
  const redraw = useRedraw(draw);

  const stepAt = (Y: number): number => {
    const k = Math.floor((Y - plot.y) / rowH);
    return k >= 0 && k < steps.length ? k : -1;
  };
  const pos = (e: React.PointerEvent): [number, number] => {
    const r = hit.current!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  const onMove = (e: React.PointerEvent) => {
    const [X, Y] = pos(e);
    const k = stepAt(Y);
    hover.current = { X, Y, k };
    if (k >= 0) {
      const s = steps[k];
      setCursor(s.kind === "feature" ? `${s.label} = ${s.value} · contribution ${fmt(s.c, 4)}` : `${s.label} ${fmt(s.kind === "rest" ? s.c : s.c, 4)}`);
    } else setCursor(null);
    redraw();
  };
  const onDown = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    hit.current?.closest<HTMLElement>(".dyn-view")?.focus({ preventScroll: true });
    const [, Y] = pos(e);
    const k = stepAt(Y);
    const s = k >= 0 ? steps[k] : null;
    if (!s || s.kind !== "feature" || !D) return;
    const item: SelectedItem = {
      kind: "contribution",
      title: `${s.label} in ${rowSet(S)} row ${row}`,
      facts: [
        { label: "value", value: s.value ?? "" },
        { label: `contribution (${D.space})`, value: fmt(s.c, 6), approx: true },
        { label: "share of |contributions|", value: `${fmt((100 * Math.abs(s.c)) / Math.max(1e-300, D.contributions.reduce((a, b) => a + Math.abs(b), 0)), 3)}%`, approx: true },
        { label: "method", value: D.method },
      ],
      data: { row, feature: s.label },
    };
    select(item);
  };
  const onLeave = () => {
    hover.current = null;
    setCursor(null);
    redraw();
  };

  const top3 = steps.filter((s) => s.kind === "feature").slice(0, 3);
  const label = D
    ? `Attribution of ${name}'s prediction for ${xs ? "an input" : `${rowSet(S)} row ${row}`}: bias ${fmt(D.bias, 4)}, prediction ${fmt(D.raw, 4)}${D.probability !== undefined ? ` (probability ${fmt(D.probability, 3)})` : ""}; largest: ${top3.map((s) => `${s.label} ${fmt(s.c, 3)}`).join(", ")}. ${D.method}, in ${D.space}.`
    : `Attribution for ${name}: computing.`;
  return (
    <ViewFrame
      busy={q.busy}
      error={q.error}
      label={label}
      keys={{
        arrowright: () => setRow(row + 1),
        arrowleft: () => setRow(row - 1),
        escape: () => select(null),
      }}
    >
      <canvas ref={canvas} role="img" aria-label={label} />
      <div ref={hit} className="dyn-hit ens-hit" onPointerDown={onDown} onPointerMove={onMove} onPointerLeave={onLeave} />
      {topEl}
      {D && (
        <div className="ml-method">
          bias {fmt(D.bias, 4)} + contributions {fmt(D.raw - D.bias, 4)} = {fmt(D.raw, 4)} ({D.space}) · {D.method}
        </div>
      )}
      {!D && !q.error && <div className="view-empty">Computing the contributions for {name}…</div>}
    </ViewFrame>
  );
}
