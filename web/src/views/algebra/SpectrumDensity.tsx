// The spectrum view's Density mode: a histogram of a matrix's spectrum (covariance
// eigenvalues, symmetric eigenvalues or singular values) against a reference law
// (Marchenko–Pastur or the semicircle) fitted by the engine (`spectrum.density`): the
// law's curve and support, the KS distance in words, the atom at zero, and outliers marked
// and listed. Bins are recomputed here from the values, so changing them is instant; far
// outliers sit beyond an axis break so the bulk keeps its resolution.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { array } from "../../engine/codec";
import { useQuery } from "../../engine/query";
import { ksVerdict, shapeOf, subscript } from "../data/common";
import type { Answer, SelectedItem, ViewProps } from "../types";
import { alpha, FONT, fmt, local, mathText, niceStep, T, useCanvas } from "./common";
import { Frame, LegendRow, Seg, Swatch } from "./ui";
import "../data/data.css";

type Of = "auto" | "covariance" | "eigenvalues" | "singular";
type Law = "auto" | "marchenko-pastur" | "semicircle" | "none";

interface Fit {
  law: string;
  params: Record<string, number>;
  x: number[];
  density: number[];
  atom: number;
  ks: number;
  support: [number, number];
  outliers: number[];
}

interface Density {
  of: Exclude<Of, "auto">;
  values: Float64Array;
  n: number;
  shape: [number, number];
  summary: { min: number; max: number; mean: number };
  bins: number;
  fit: Fit | null;
}

function readDensity(a: Answer): Density {
  const p = a.payload ?? {};
  const values = array(p.values, a.frames).slice(0, Number(p.n ?? Infinity));
  const f = p.fit;
  return {
    of: p.of,
    values,
    n: values.length,
    shape: (p.shape ?? [0, 0]).map(Number) as [number, number],
    summary: p.summary ?? { min: NaN, max: NaN, mean: NaN },
    bins: Array.isArray(p.histogram?.counts) ? p.histogram.counts.length : 30,
    fit: f
      ? {
          law: String(f.law),
          params: f.params ?? {},
          x: (f.x ?? []).map(Number),
          density: (f.density ?? []).map(Number),
          atom: Number(f.atom ?? 0),
          ks: Number(f.ks ?? NaN),
          support: [Number(f.support?.[0]), Number(f.support?.[1])],
          outliers: (f.outliers ?? []).map(Number).sort((x: number, y: number) => y - x),
        }
      : null,
  };
}

/** "Marchenko–Pastur, γ = 0.25" */
export function lawLabel(f: Fit): string {
  if (f.law.startsWith("marchenko")) return `Marchenko–Pastur, γ = ${fmt(f.params.ratio ?? NaN, 3)}`;
  if (f.law.startsWith("semicircle")) return `semicircle, r = ${fmt(f.params.radius ?? NaN, 3)}`;
  return f.law;
}

const OF_TEXT: Record<Exclude<Of, "auto">, string> = {
  covariance: "eigenvalues of XᵀX / n",
  eigenvalues: "eigenvalues",
  singular: "singular values",
};

export function DensityView(p: ViewProps & { modeSwitch: ReactNode }) {
  const { width: w, height: h } = p;
  const name = p.object.name;
  const [rows, cols] = shapeOf(p.object);
  const ofArg = ((p.state.densOf as Of | undefined) ?? "auto") as Of;
  const lawArg = ((p.state.densLaw as Law | undefined) ?? "auto") as Law;
  const binsArg = typeof p.state.bins === "number" ? (p.state.bins as number) : null;
  const q = useQuery<Density>(p.source, "spectrum.density", { of: ofArg, law: lawArg }, {}, readDensity);
  const d = q.data;
  const fit = d?.fit ?? null;
  const t = T();

  // ── binning ───────────────────────────────────────────────────────────────
  const model = useMemo(() => {
    if (!d || !d.n) return null;
    const atom = fit?.atom ?? 0;
    const [a, b] = fit ? fit.support : [NaN, NaN];
    const sw = Number.isFinite(b - a) ? b - a : 0;
    const isFar = (v: number) => !!fit && sw > 0 && (v > b + 0.6 * sw || v < a - 0.6 * sw);
    const far = (fit?.outliers ?? []).filter(isFar);
    const bulk: number[] = [];
    for (const v of d.values) if (!(atom > 0 && Math.abs(v) <= 1e-9) && !isFar(v)) bulk.push(v);
    if (!bulk.length) for (const v of d.values) bulk.push(v);
    let lo = Infinity,
      hi = -Infinity;
    for (const v of bulk) {
      if (v < lo) lo = v;
      if (v > hi) hi = v;
    }
    const nb = Math.max(4, Math.min(400, binsArg ?? d.bins));
    const bw = hi > lo ? (hi - lo) / nb : 1;
    const counts = new Array(nb).fill(0);
    for (const v of bulk) counts[Math.min(nb - 1, Math.max(0, Math.floor((v - lo) / bw)))]++;
    const dens = counts.map((c) => c / (d.n * bw));
    // the x range: bulk, the law's support, zero for an atom
    let x0 = lo,
      x1 = hi > lo ? hi : lo + 1;
    if (fit && sw > 0) {
      x0 = Math.min(x0, a);
      x1 = Math.max(x1, b);
    }
    if (atom > 0) x0 = Math.min(x0, 0);
    for (const v of fit?.outliers ?? []) if (!isFar(v)) x1 = Math.max(x1, v);
    const pad = (x1 - x0) * 0.04 || 0.5;
    const barMax = Math.max(1e-300, ...dens);
    let curveMax = 0;
    if (fit) for (const y of fit.density) if (Number.isFinite(y)) curveMax = Math.max(curveMax, y);
    const ymax = Math.max(barMax, Math.min(curveMax, barMax * 2.5)) * 1.14;
    return { lo, bw, nb, counts, dens, x0: x0 - pad, x1: x1 + pad, ymax, far, atom, bulkN: bulk.length };
  }, [d, fit, binsArg]);

  // ── layout ────────────────────────────────────────────────────────────────
  // wide: the fit card in a column on the right; narrow: a wrapping line under the tools
  const side = w >= 660 ? 232 : 0;
  const toolsRef = useRef<HTMLDivElement>(null);
  const infoRef = useRef<HTMLDivElement>(null);
  const [hd, setHd] = useState({ tools: 32, info: 0 });
  useLayoutEffect(() => {
    const measure = () => setHd((o) => {
      const n = { tools: toolsRef.current?.offsetHeight ?? 32, info: side ? 0 : (infoRef.current?.offsetHeight ?? 0) };
      return n.tools === o.tools && n.info === o.info ? o : n;
    });
    measure();
    const ro = new ResizeObserver(measure);
    if (toolsRef.current) ro.observe(toolsRef.current);
    if (infoRef.current) ro.observe(infoRef.current);
    return () => ro.disconnect();
  });
  const farW = model?.far.length ? 74 : 0;
  const L = 52;
  const infoTop = 8 + hd.tools + 6;
  const top = (side ? 8 + hd.tools : infoTop + hd.info) + 30;
  const R = w - side - 18 - farW;
  const B = h - 44;
  const sx = (x: number) => (model ? L + ((x - model.x0) / (model.x1 - model.x0)) * (R - L) : 0);
  const wx = (px: number) => (model ? model.x0 + ((px - L) / (R - L)) * (model.x1 - model.x0) : 0);
  const sy = (y: number) => (model ? B - (y / model.ymax) * (B - top) : 0);
  const farX = (i: number) => R + 20 + ((i + 0.5) * (farW - 26)) / Math.max(1, model?.far.length ?? 1);
  const outX = (v: number) => {
    const fi = model?.far.indexOf(v) ?? -1;
    return fi >= 0 ? farX(fi) : sx(v);
  };

  const sel = p.state.selection as { outlier?: number; bin?: number } | undefined;
  const selOut = typeof sel?.outlier === "number" ? sel.outlier : -1;
  const selBin = typeof sel?.bin === "number" ? sel.bin : -1;
  const hover = useRef<{ bin: number; out: number }>({ bin: -1, out: -1 });

  const canvas = useCanvas(w, h, (c) => {
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!d || !model) return;
    const M = model;
    // y grid and ticks
    const ys = niceStep(M.ymax, Math.max(2, (B - top) / 60));
    c.font = `11px ${FONT.mono}`;
    c.textAlign = "right";
    c.lineWidth = 1;
    for (let y = 0; y <= M.ymax + 1e-12; y += ys) {
      const py = Math.round(sy(y)) + 0.5;
      c.strokeStyle = alpha(t.rule, 0.7);
      c.beginPath();
      c.moveTo(L, py);
      c.lineTo(R, py);
      c.stroke();
      c.fillStyle = t.faint;
      c.fillText(tick(y, ys), L - 6, py + 4);
    }
    // x ticks
    const xs = niceStep(M.x1 - M.x0, Math.max(2, (R - L) / 80));
    c.textAlign = "center";
    for (let x = Math.ceil(M.x0 / xs) * xs; x <= M.x1; x += xs) {
      const px = Math.round(sx(x)) + 0.5;
      c.strokeStyle = alpha(t.rule, 0.45);
      c.beginPath();
      c.moveTo(px, top);
      c.lineTo(px, B);
      c.stroke();
      c.fillStyle = t.faint;
      c.fillText(tick(x, xs), px, B + 16);
    }
    // support band
    if (fit && Number.isFinite(fit.support[0])) {
      const [a, b] = fit.support;
      c.fillStyle = alpha(t.ink, 0.035);
      c.fillRect(sx(a), top, sx(b) - sx(a), B - top);
    }
    // bars
    const gap = (R - L) / M.nb > 5 ? 1 : 0;
    for (let i = 0; i < M.nb; i++) {
      if (!M.counts[i]) continue;
      const x0 = sx(M.lo + i * M.bw);
      const x1 = sx(M.lo + (i + 1) * M.bw);
      const y = sy(Math.min(M.dens[i], M.ymax));
      const on = i === selBin || i === hover.current.bin;
      c.fillStyle = i === selBin ? alpha(t.accent, 0.85) : on ? alpha(t.s2, 0.7) : alpha(t.s2, 0.42);
      c.fillRect(x0 + gap / 2, y, Math.max(1, x1 - x0 - gap), B - y);
      c.fillStyle = alpha(t.s2, 0.9);
      c.fillRect(x0 + gap / 2, y, Math.max(1, x1 - x0 - gap), 1);
    }
    // rug of the values (small samples)
    if (d.n <= 4000) {
      c.fillStyle = alpha(t.ink, 0.28);
      for (const v of d.values) {
        if (M.far.includes(v)) continue;
        const px = sx(v);
        if (px >= L && px <= R) c.fillRect(Math.round(px), B + 2, 1, 4);
      }
    }
    // baseline
    c.fillStyle = "#3a3f48";
    c.fillRect(L, Math.round(B), R - L, 1);
    // support edges
    if (fit && Number.isFinite(fit.support[0])) {
      c.save();
      c.setLineDash([4, 4]);
      c.strokeStyle = alpha(t.ink, 0.5);
      for (const e of fit.support) {
        const px = Math.round(sx(e)) + 0.5;
        c.beginPath();
        c.moveTo(px, top - 6);
        c.lineTo(px, B);
        c.stroke();
      }
      c.restore();
      c.font = `11px ${FONT.mono}`;
      c.fillStyle = t.muted;
      c.textAlign = "right";
      c.fillText(fmt(fit.support[0], 3), sx(fit.support[0]) - 4, top + 4);
      c.textAlign = "left";
      c.fillText(fmt(fit.support[1], 3), sx(fit.support[1]) + 4, top + 4);
    }
    // the law
    if (fit && fit.x.length > 1) {
      c.save();
      c.beginPath();
      c.rect(L, top - 2, R - L, B - top + 2);
      c.clip();
      c.strokeStyle = t.s1;
      c.lineWidth = 2;
      c.lineJoin = "round";
      c.beginPath();
      let started = false;
      let peak = { x: 0, y: -1 };
      fit.x.forEach((x, i) => {
        const y = fit.density[i];
        if (!Number.isFinite(y)) {
          started = false;
          return;
        }
        if (y > peak.y && y <= M.ymax) peak = { x, y };
        const px = sx(x);
        const py = sy(Math.min(y, M.ymax * 1.05));
        if (!started) c.moveTo(px, py);
        else c.lineTo(px, py);
        started = true;
      });
      c.stroke();
      c.restore();
      // its name, beside the peak
      if (peak.y > 0) {
        c.fillStyle = t.s1;
        const lab = lawLabel(fit);
        const tw = mathText(c, lab, 0, 0, 14, { measure: true });
        const px = sx(peak.x);
        const right = px + 14 + tw < R;
        mathText(c, lab, right ? px + 14 : px - 14, Math.max(top + 18, sy(peak.y) - 4), 14, { align: right ? "left" : "right", halo: t.deep });
      }
    }
    // atom at zero: an arrow (its mass is off the density scale), labelled above the plot
    if (M.atom > 0) {
      const px = Math.round(sx(0)) + 0.5;
      c.strokeStyle = t.s1;
      c.fillStyle = t.s1;
      c.lineWidth = 2;
      c.beginPath();
      c.moveTo(px, B);
      c.lineTo(px, top + 6);
      c.stroke();
      c.beginPath();
      c.moveTo(px, top - 4);
      c.lineTo(px - 5, top + 7);
      c.lineTo(px + 5, top + 7);
      c.closePath();
      c.fill();
      c.font = `12px ${FONT.mono}`;
      c.textAlign = "left";
      c.fillText(`atom ${(100 * M.atom).toFixed(1)}% at 0`, Math.max(4, px - 6), top - 12);
    }
    // far-outlier strip after an axis break
    if (M.far.length) {
      c.strokeStyle = t.faint;
      c.lineWidth = 1.2;
      for (const dx of [R + 4, R + 9]) {
        c.beginPath();
        c.moveTo(dx - 3, B + 5);
        c.lineTo(dx + 3, B - 5);
        c.stroke();
      }
      c.fillStyle = "#3a3f48";
      c.fillRect(R + 14, Math.round(B), farW - 18, 1);
    }
    // outliers
    (fit?.outliers ?? []).forEach((v, i) => {
      const px = outX(v);
      const on = i === selOut || i === hover.current.out;
      c.strokeStyle = alpha(t.warn, on ? 0.95 : 0.55);
      c.lineWidth = on ? 1.5 : 1;
      c.setLineDash([2, 3]);
      c.beginPath();
      c.moveTo(px, B - 2);
      c.lineTo(px, B - 34);
      c.stroke();
      c.setLineDash([]);
      c.fillStyle = on ? t.accent : t.warn;
      c.beginPath();
      c.moveTo(px, B - 2);
      c.lineTo(px - 6, B + 9);
      c.lineTo(px + 6, B + 9);
      c.closePath();
      c.fill();
      c.lineWidth = 1.5;
      c.strokeStyle = t.deep;
      c.stroke();
      if (i < 6 || on) {
        c.font = `11px ${FONT.mono}`;
        c.textAlign = "center";
        c.fillStyle = on ? t.ink : t.warn;
        c.strokeStyle = t.deep;
        c.lineWidth = 3;
        const s = fmt(v, 3);
        c.strokeText(s, px, B - 38 - (i % 2) * 12);
        c.fillText(s, px, B - 38 - (i % 2) * 12);
      }
    });
    // axis name
    c.font = `500 12px ${FONT.mono}`;
    c.textAlign = "right";
    c.fillStyle = t.muted;
    c.fillText(d.of === "singular" ? "σ" : "λ", R, B + 32);
    c.save();
    c.translate(13, (top + B) / 2);
    c.rotate(-Math.PI / 2);
    c.textAlign = "center";
    c.fillText("density", 0, 0);
    c.restore();
  });

  // ── hit-testing and selection ──────────────────────────────────────────────
  const hitOut = (x: number, y: number) => {
    if (!fit || y < B - 50 || y > B + 14) return -1;
    let best = -1,
      bd = 9;
    fit.outliers.forEach((v, i) => {
      const dd = Math.abs(outX(v) - x);
      if (dd < bd) {
        bd = dd;
        best = i;
      }
    });
    return best;
  };
  const hitBin = (x: number, y: number) => {
    if (!model || x < L || x > R || y < top || y > B) return -1;
    const i = Math.floor((wx(x) - model.lo) / model.bw);
    return i >= 0 && i < model.nb ? i : -1;
  };
  const lawAt = (x: number) => {
    if (!fit || fit.x.length < 2) return null;
    const xs = fit.x;
    if (x < xs[0] || x > xs[xs.length - 1]) return 0;
    let lo = 0,
      hi = xs.length - 1;
    while (hi - lo > 1) {
      const m = (lo + hi) >> 1;
      if (xs[m] <= x) lo = m;
      else hi = m;
    }
    const f = (x - xs[lo]) / (xs[hi] - xs[lo] || 1);
    return fit.density[lo] * (1 - f) + fit.density[hi] * f;
  };

  const outItem = (i: number): SelectedItem => {
    const v = fit!.outliers[i];
    const [a, b] = fit!.support;
    const above = v > b;
    const edge = above ? b : a;
    const sym = d!.of === "singular" ? "σ" : "λ";
    const facts: SelectedItem["facts"] = [
      { label: sym, value: fmt(v, 6), approx: true },
      { label: "rank", value: `${above ? fit!.outliers.filter((x) => x > b).indexOf(v) + 1 : i + 1} of ${fit!.outliers.length} outliers` },
      { label: above ? "upper edge" : "lower edge", value: fmt(edge, 5), approx: true },
      { label: above ? "above the edge by" : "below the edge by", value: fmt(Math.abs(v - edge), 5), approx: true },
    ];
    if (above && edge > 0) facts.push({ label: `${sym} / edge`, value: fmt(v / edge, 4), approx: true });
    if (d!.summary.mean) facts.push({ label: `share of Σ${sym}`, value: `${fmt((100 * v) / (d!.summary.mean * d!.n), 3)}%`, approx: true });
    return { kind: "outlier", title: `Outlier ${sym}${subscript(i + 1)}`, facts, data: { outlier: i, value: v } };
  };
  const binItem = (i: number): SelectedItem => {
    const M = model!;
    const a = M.lo + i * M.bw;
    const b = a + M.bw;
    const law = lawAt((a + b) / 2);
    const facts: SelectedItem["facts"] = [
      { label: "range", value: `[${fmt(a, 4)}, ${fmt(b, 4)})`, approx: true },
      { label: "count", value: String(M.counts[i]) },
      { label: "density", value: fmt(M.dens[i], 4), approx: true },
    ];
    if (law !== null) facts.push({ label: "law density", value: fmt(law, 4), approx: true });
    return { kind: "bin", title: `Bin [${fmt(a, 3)}, ${fmt(b, 3)})`, facts, data: { bin: i, range: [a, b] } };
  };

  const live = useRef({ p, hitOut, hitBin, outItem, binItem, lawAt, model, fit, d });
  live.current = { p, hitOut, hitBin, outItem, binItem, lawAt, model, fit, d };

  const chooseOut = (i: number) => {
    const Lv = live.current;
    if (i < 0 || !Lv.fit || i >= Lv.fit.outliers.length) return;
    Lv.p.setState({ selection: { outlier: i } });
    Lv.p.select(Lv.outItem(i));
  };

  useEffect(() => {
    const el = canvas.ref.current;
    if (!el) return;
    const move = (e: PointerEvent) => {
      const [x, y] = local(e, el);
      const Lv = live.current;
      const out = Lv.hitOut(x, y);
      const bin = out >= 0 ? -1 : Lv.hitBin(x, y);
      const M = Lv.model;
      if (out >= 0 && Lv.fit) Lv.p.setCursor(`outlier ${fmt(Lv.fit.outliers[out], 6)}`);
      else if (bin >= 0 && M) {
        const a = M.lo + bin * M.bw;
        const law = Lv.lawAt(a + M.bw / 2);
        Lv.p.setCursor(`[${fmt(a, 3)}, ${fmt(a + M.bw, 3)}): ${M.counts[bin]} values, density ${fmt(M.dens[bin], 3)}${law !== null ? ` · law ${fmt(law, 3)}` : ""}`);
      } else Lv.p.setCursor(null);
      if (out !== hover.current.out || bin !== hover.current.bin) {
        hover.current = { out, bin };
        el.style.cursor = out >= 0 || bin >= 0 ? "pointer" : "";
        canvas.redraw();
      }
    };
    const leave = () => {
      hover.current = { out: -1, bin: -1 };
      live.current.p.setCursor(null);
      canvas.redraw();
    };
    const click = (e: MouseEvent) => {
      const Lv = live.current;
      const [x, y] = local(e, el);
      const out = Lv.hitOut(x, y);
      if (out >= 0) return chooseOut(out);
      const bin = Lv.hitBin(x, y);
      if (bin >= 0 && Lv.model?.counts[bin]) {
        Lv.p.setState({ selection: { bin } });
        Lv.p.select(Lv.binItem(bin));
      }
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerleave", leave);
    el.addEventListener("click", click);
    return () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerleave", leave);
      el.removeEventListener("click", click);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [canvas.redraw, canvas.ref]);

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      p.setState({ selection: undefined });
      p.select(null);
      return;
    }
    const n = fit?.outliers.length ?? 0;
    if (!n) return;
    // outliers are listed largest first; ← moves to smaller values
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      e.preventDefault();
      const cur = selOut;
      const next = cur < 0 ? 0 : (cur + (e.key === "ArrowLeft" ? 1 : n - 1)) % n;
      chooseOut(next);
    } else if ((e.key === "Enter" || e.key === " ") && selOut >= 0) {
      e.preventDefault();
      chooseOut(selOut);
    }
  };

  // ── controls, card, summary ────────────────────────────────────────────────
  const resolvedOf = d?.of;
  const square = rows === cols;
  const verdict = fit && Number.isFinite(fit.ks) ? ksVerdict(fit.ks) : null;
  const ofText = resolvedOf ? OF_TEXT[resolvedOf] : "spectrum";
  const summary = d
    ? `Spectrum density of ${name}: ${d.n} ${ofText}, from ${fmt(d.summary.min, 4)} to ${fmt(d.summary.max, 4)} (mean ${fmt(d.summary.mean, 4)})` +
      (fit
        ? `; compared with the ${lawLabel(fit)} law on [${fmt(fit.support[0], 4)}, ${fmt(fit.support[1], 4)}], KS distance ${fmt(fit.ks, 3)} (${verdict?.word})` +
          (fit.atom > 0 ? `, an atom of ${(100 * fit.atom).toFixed(1)}% at zero` : "") +
          (fit.outliers.length ? `; ${fit.outliers.length} outlier${fit.outliers.length > 1 ? "s" : ""}: ${fit.outliers.slice(0, 8).map((v) => fmt(v, 4)).join(", ")}` : "; no outliers") +
          "."
        : "; no reference law.")
    : "Spectrum density (loading).";

  const setOf = (v: Of) => p.setState({ densOf: v, selection: undefined, ...(v !== "covariance" && lawArg === "marchenko-pastur" ? { densLaw: "auto" } : {}) });
  const nb = model?.nb ?? 0;
  const shown = fit?.outliers ?? [];

  return (
    <Frame busy={q.busy} error={q.error} summary={summary} empty={d && !d.n ? "The matrix has no values." : null}>
      <canvas ref={canvas.ref} className="alg-canvas" tabIndex={0} onKeyDown={onKey} role="img" aria-label={summary} />
      <div ref={toolsRef} className="view-tools data-tools" style={{ maxWidth: w - side - 16 }}>
        {p.modeSwitch}
        {p.modeSwitch && <span className="alg-sep" />}
        <span className="data-label">of</span>
        <Seg<Of>
          label="Spectrum of"
          value={ofArg === "auto" ? (resolvedOf ?? "auto") : ofArg}
          options={[
            { v: "covariance", label: "covariance", title: "Eigenvalues of the sample covariance XᵀX / n (rows are samples)" },
            ...(square ? [{ v: "eigenvalues" as Of, label: "eigenvalues", title: "Eigenvalues of a symmetric matrix" }] : []),
            { v: "singular", label: "singular", title: "Singular values" },
          ]}
          onChange={setOf}
        />
        <span className="alg-sep" />
        <span className="data-label">law</span>
        <Seg<Law>
          label="Reference law"
          value={lawArg}
          options={[
            { v: "auto", label: "auto", title: "Marchenko–Pastur for covariance spectra, the semicircle for symmetric eigenvalues" },
            ...(resolvedOf === "covariance" ? [{ v: "marchenko-pastur" as Law, label: "MP", title: "Marchenko–Pastur" }] : []),
            { v: "semicircle", label: "semicircle", title: "Wigner semicircle" },
            { v: "none", label: "none", title: "No reference law" },
          ]}
          onChange={(v) => p.setState({ densLaw: v, selection: undefined })}
        />
        <span className="alg-sep" />
        <span className="data-label">bins</span>
        <button className="alg-tool" title="Fewer bins" aria-label="Fewer bins" onClick={() => p.setState({ bins: Math.max(4, Math.round(nb / 1.4)) })}>
          −
        </button>
        <span className="alg-readout" style={{ minWidth: 26, justifyContent: "center" }}>
          {nb || "–"}
        </span>
        <button className="alg-tool" title="More bins" aria-label="More bins" onClick={() => p.setState({ bins: Math.min(400, Math.round(nb * 1.4)) })}>
          +
        </button>
        <button className={`alg-tool${binsArg === null ? " on" : ""}`} title="Bin count chosen from the number of values" onClick={() => p.setState({ bins: undefined })}>
          auto
        </button>
      </div>
      {d && (
        <div ref={infoRef} className={`view-legend data-fit${side ? "" : " narrow"}`} style={side ? { right: 8, width: side - 18 } : { left: 8, right: 8, top: infoTop }}>
          <div className="data-cardhead">
            {resolvedOf === "covariance" ? "covariance" : resolvedOf} <span className="mono">{`${d.n} values`}</span>
          </div>
          {fit ? (
            <>
              <div className="law">{fit.law.startsWith("marchenko") ? "Marchenko–Pastur" : fit.law.startsWith("semicircle") ? "Semicircle" : fit.law}</div>
              {fit.law.startsWith("marchenko") ? (
                <>
                  <Row k="γ = p / n" v={fmt(fit.params.ratio ?? NaN, 4)} />
                  <Row k="variance σ²" v={fmt(fit.params.variance ?? NaN, 4)} />
                </>
              ) : (
                <>
                  <Row k="centre" v={fmt(fit.params.center ?? NaN, 4)} />
                  <Row k="radius" v={fmt(fit.params.radius ?? NaN, 4)} />
                </>
              )}
              <Row k="support" v={`[${fmt(fit.support[0], 3)}, ${fmt(fit.support[1], 3)}]`} />
              <div className="row">
                <span title="Kolmogorov–Smirnov distance: the largest gap between the empirical and the law's distribution functions (0 = identical)">KS</span>
                <span className={`verdict ${verdict?.tone ?? ""}`}>
                  {fmt(fit.ks, 2)}: {verdict?.word}
                </span>
              </div>
              {fit.atom > 0 && <Row k="atom at 0" v={`${(100 * fit.atom).toFixed(1)}%`} />}
              <div className="row">
                <span>outliers</span>
                <span>{shown.length || "none"}</span>
              </div>
              {shown.length > 0 && (
                <div className="data-outliers">
                  {shown.slice(0, 12).map((v, i) => (
                    <button key={i} className={i === selOut ? "on" : ""} onClick={() => chooseOut(i)} title="Inspect this outlier">
                      {fmt(v, 4)}
                    </button>
                  ))}
                  {shown.length > 12 && <span className="faint">+{shown.length - 12}</span>}
                </div>
              )}
            </>
          ) : (
            <>
              <div className="note">No reference law.</div>
              <Row k="min" v={fmt(d.summary.min, 4)} />
              <Row k="max" v={fmt(d.summary.max, 4)} />
              <Row k="mean" v={fmt(d.summary.mean, 4)} />
            </>
          )}
        </div>
      )}
      {d && side > 0 && (
        <div className="view-legend alg-legend" style={{ width: side - 18, right: 8 }}>
          <LegendRow>
            <Swatch kind="box" colour={alpha(t.s2, 0.9)} fill={alpha(t.s2, 0.42)} /> {ofText}
          </LegendRow>
          {fit && (
            <LegendRow>
              <Swatch kind="line" colour={t.s1} /> law density
            </LegendRow>
          )}
          {fit && (
            <LegendRow>
              <Swatch kind="dashed" colour={alpha(t.ink, 0.6)} /> support edge
            </LegendRow>
          )}
          {shown.length > 0 && (
            <LegendRow>
              <svg width="18" height="12" viewBox="0 0 18 12" aria-hidden>
                <path d="M9 1L15 11H3Z" fill={t.warn} />
              </svg>{" "}
              outlier
            </LegendRow>
          )}
        </div>
      )}
      {rows > 0 && !d && !q.error && <div className="alg-note">Computing the spectrum of a {rows} × {cols} matrix…</div>}
    </Frame>
  );
}

function Row({ k, v }: { k: string; v: string }) {
  return (
    <div className="row">
      <span>{k}</span>
      <span>{v}</span>
    </div>
  );
}

function tick(v: number, step: number): string {
  const dg = Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
  return v.toFixed(dg).replace("-", "−");
}
