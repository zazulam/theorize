// An equivariance report (`eq.report`, `eq.example`): the relative error
// ‖f(g·x) − g·f(x)‖ / ‖f(x)‖ per group element as bars (log scale, tolerance line, pass /
// fail), the verdict, and for the picked element and sample the commutative diagram as
// images: x → g·x → f(g·x) above, x → f(x) → g·f(x) below, and their difference. For
// invariant reports with vector outputs, f(g·x) and f(x) as paired bars.

import { useMemo, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { Answer, SelectedItem, ViewProps } from "../types";
import { useRedraw } from "../dynamics/hooks";
import { alpha, drawCard, fmt, haloText, prepCanvas, themeColours } from "../dynamics/lib";
import { ToolStrip, ViewFrame } from "../dynamics/ui";
import { axis, axisTicks, niceRange, type Rect } from "../ml/chart";
import { Sep, Toggles, useBottom } from "../ml/ui";
import { mix } from "./common";
import "../ml/ml.css";
import "./symmetry.css";

interface Row {
  name: string;
  error: number;
  max: number;
}
interface Report {
  rows: Row[];
  tol: number;
  output: string;
  equivariant: boolean;
  maxError: number;
  samples: number;
}
interface Img {
  w: number;
  h: number;
  data: Float64Array;
}
interface Example {
  element: string;
  sample: number;
  x: Img | null;
  gx: Img | null;
  fx: Img | null;
  fgx: Img | null;
  gfx: Img | null;
  diff: Img | null;
  error: number;
  vector: { fgx: number[]; gfx: number[]; fx: number[] | null } | null;
}

/** A 2-D buffer reference (`{buffer | frame, shape, dtype}` or a bare frame index) as an image. */
function readImg(ref: unknown, frames: ArrayBuffer[]): Img | null {
  if (ref === null || ref === undefined) return null;
  const r = (typeof ref === "number" ? { buffer: ref } : ref) as { buffer?: number; frame?: number; shape?: number[]; dtype?: string; byteOffset?: number };
  const buf = frames[r.buffer ?? r.frame ?? -1];
  if (!buf) return null;
  const f32 = r.dtype === "f32" || r.dtype === "float32";
  const all = f32 ? new Float32Array(buf, r.byteOffset ?? 0) : new Float64Array(buf, r.byteOffset ?? 0);
  const shape = r.shape ?? [1, all.length];
  const h = shape.length >= 2 ? shape[shape.length - 2] : 1;
  const w = shape[shape.length - 1];
  if (!(w > 0 && h > 0) || all.length < w * h) return null;
  return { w, h, data: Float64Array.from(all.subarray(0, w * h)) };
}

const nums = (v: unknown): number[] => (Array.isArray(v) ? v.map((x) => Number(x)) : []);

function parseExample(a: Answer): Example {
  const d = a.payload ?? {};
  const v = d.vector;
  return {
    element: String(d.element ?? ""),
    sample: Number(d.sample ?? 0),
    x: readImg(d.x, a.frames),
    gx: readImg(d.gx, a.frames),
    fx: readImg(d.fx, a.frames),
    fgx: readImg(d.f_gx, a.frames),
    gfx: readImg(d.g_fx, a.frames),
    diff: readImg(d.diff, a.frames),
    error: Number(d.error ?? NaN),
    vector: v ? { fgx: nums(v.f_gx), gfx: nums(v.g_fx), fx: v.fx ? nums(v.fx) : null } : null,
  };
}

/** A name for the acting group from its element labels (C₄, D₄, ℤₙ), or null. */
export function groupName(labels: string[]): string | null {
  const j = labels.join(",");
  if (j === "e,r,r²,r³") return "C₄";
  if (j === "e,r,r²,r³,s,sr,sr²,sr³") return "D₄";
  if (labels.length > 1 && labels.every((l, i) => l === String(i))) return "ℤ" + String(labels.length).replace(/\d/g, (c) => "₀₁₂₃₄₅₆₇₈₉"[Number(c)]);
  return null;
}

const SUPS = "⁰¹²³⁴⁵⁶⁷⁸⁹";
/** Display names: ℤₙ's shifts as powers of the unit shift t (0 → e, 3 → t³); others as given. */
export function displayNames(labels: string[]): string[] {
  if (!(labels.length > 1 && labels.every((l, i) => l === String(i)))) return labels;
  return labels.map((_, k) => (k === 0 ? "e" : k === 1 ? "t" : "t" + String(k).replace(/\d/g, (c) => SUPS[Number(c)])));
}

/** Errors in scientific form when small ("7.1e-8"), else three digits. */
export function fmtErr(x: number): string {
  if (!Number.isFinite(x)) return "–";
  if (x === 0) return "0";
  if (Math.abs(x) < 1e-3) return x.toExponential(1).replace("e-", "e−");
  return fmt(x, 3);
}

/* ── diverging colours for images ────────────────────────────────── */

let LUT: Uint8ClampedArray | null = null;
function lut(): Uint8ClampedArray {
  if (LUT) return LUT;
  const t = themeColours();
  const hex = (s: string) => [1, 3, 5].map((i) => parseInt(s.slice(i, i + 2), 16));
  const out = new Uint8ClampedArray(256 * 3);
  for (let i = 0; i < 256; i++) {
    const u = (i / 255) * 2 - 1;
    const c = hex(mix(t.panel, u >= 0 ? t.s1 : t.s2, Math.pow(Math.abs(u), 0.85) * 0.95));
    out.set(c, i * 3);
  }
  LUT = out;
  return out;
}
/** An image as a small canvas on a symmetric scale ±m. */
function render(img: Img, m: number): HTMLCanvasElement {
  const cv = document.createElement("canvas");
  cv.width = img.w;
  cv.height = img.h;
  const c = cv.getContext("2d")!;
  const id = c.createImageData(img.w, img.h);
  const L = lut();
  const k = m > 0 ? 1 / m : 0;
  for (let i = 0; i < img.w * img.h; i++) {
    const v = img.data[i];
    const u = Number.isFinite(v) ? Math.max(-1, Math.min(1, v * k)) : 0;
    const j = Math.round((u + 1) * 127.5) * 3;
    id.data[i * 4] = L[j];
    id.data[i * 4 + 1] = L[j + 1];
    id.data[i * 4 + 2] = L[j + 2];
    id.data[i * 4 + 3] = 255;
  }
  c.putImageData(id, 0, 0);
  return cv;
}

const absMax = (...imgs: (Img | null)[]) => {
  let m = 0;
  for (const im of imgs) if (im) for (const v of im.data) if (Number.isFinite(v) && Math.abs(v) > m) m = Math.abs(v);
  return m;
};

const M = { l: 64, r: 24 };

export function EquivarianceView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, select, setCursor } = p;
  const t = themeColours();
  const log = state.log !== false;
  const amp = state.amp === true;
  const canvas = useRef<HTMLCanvasElement>(null);
  const hover = useRef<number | null>(null);
  const chipsRef = useRef<HTMLDivElement>(null);

  const rq = useQuery<Report>(source, "eq.report", {}, {}, (a) => {
    const d = a.payload ?? {};
    const rows: Row[] = ((d.elements as Record<string, unknown>[]) ?? []).map((r) => ({ name: String(r.element ?? "?"), error: Number(r.error ?? NaN), max: Number(r.max ?? r.error ?? NaN) }));
    return {
      rows,
      tol: Number(d.tol ?? 1e-5),
      output: String(d.output ?? "same"),
      equivariant: !!d.equivariant,
      maxError: Number(d.max_error ?? Math.max(0, ...rows.map((r) => r.max))),
      samples: Math.max(1, Number(d.samples ?? 1)),
    };
  });
  const R = rq.data;
  const n = R?.rows.length ?? 0;
  const worst = useMemo(() => (R ? R.rows.reduce((b, r, i) => (r.max > R.rows[b].max ? i : b), 0) : 0), [R]);
  const el = typeof state.element === "number" && state.element >= 0 && state.element < n ? state.element : worst;
  const smp = typeof state.sample === "number" && R ? ((state.sample % R.samples) + R.samples) % R.samples : 0;
  const xq = useQuery<Example>(source, R && n ? "eq.example" : null, { element: el, sample: smp }, {}, parseExample);
  const X = xq.data;

  const invariant = R?.output === "invariant";
  const word = invariant ? "invariant" : "equivariant";
  const G = R ? groupName(R.rows.map((r) => r.name)) : null;
  const names = useMemo(() => (R ? displayNames(R.rows.map((r) => r.name)) : []), [R]);

  // colour scales: inputs (x, g·x), outputs (f(x), f(g·x), g·f(x)), the difference
  const scales = useMemo(() => {
    if (!X) return null;
    const mIn = absMax(X.x, X.gx);
    const mOut = absMax(X.fx, X.fgx, X.gfx);
    const mDiff = absMax(X.diff);
    return { mIn, mOut, mDiff };
  }, [X]);
  const pics = useMemo(() => {
    if (!X || !scales) return null;
    const dm = amp ? scales.mDiff : scales.mOut;
    const r = (im: Img | null, m: number) => (im ? render(im, m) : null);
    return { x: r(X.x, scales.mIn), gx: r(X.gx, scales.mIn), fx: r(X.fx, scales.mOut), fgx: r(X.fgx, scales.mOut), gfx: r(X.gfx, scales.mOut), diff: r(X.diff, dm) };
  }, [X, scales, amp]);

  const top = Math.max(88, useBottom(chipsRef, 0) + 16);
  const chartH = Math.max(80, Math.min(230, (h - top) * 0.28));
  const plot: Rect = { x: M.l, y: top, w: Math.max(60, w - M.l - M.r), h: chartH };
  const diagTop = plot.y + plot.h + 52;
  const diagBottom = h - 40;

  const yRange = useMemo<[number, number]>(() => {
    if (!R) return [1e-10, 1];
    const pos = R.rows.flatMap((r) => [r.error, r.max]).filter((v) => v > 0 && Number.isFinite(v));
    const hi = Math.max(R.tol, ...pos);
    if (!log) return [0, hi * 1.15];
    const lo = Math.min(R.tol, ...pos);
    return [Math.max(1e-18, lo / 20), hi * 8];
  }, [R, log]);

  const band = n ? plot.w / n : plot.w;
  const barAt = (Xp: number, Yp: number): number => {
    if (!n || Xp < plot.x || Xp > plot.x + plot.w || Yp < plot.y - 6 || Yp > plot.y + plot.h + 26) return -1;
    return Math.min(n - 1, Math.floor((Xp - plot.x) / band));
  };

  const item = (i: number): SelectedItem | null => {
    if (!R) return null;
    const r = R.rows[i];
    const ok = r.max <= R.tol;
    return {
      kind: "group element",
      title: `Element ${names[i]}${G ? ` of ${G}` : ""}`,
      facts: [
        { label: `mean relative error ‖f(g·x) − ${invariant ? "f(x)" : "g·f(x)"}‖ / ‖f(x)‖`, value: fmtErr(r.error), approx: true },
        { label: "largest over the inputs", value: fmtErr(r.max), approx: true },
        { label: "tolerance", value: fmtErr(R.tol) },
        { label: "verdict", value: ok ? `${word} (within tol)` : `not ${word}` },
        ...(X && X.element === r.name ? [{ label: `error on sample ${X.sample}`, value: fmtErr(X.error), approx: true }] : []),
      ],
      data: { element: i, label: r.name },

    };
  };
  const pick = (i: number | null, sel = true) => {
    if (i === null) {
      select(null);
      return;
    }
    setState({ element: i });
    if (sel) select(item(i));
  };

  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!R || !n) return;
    // ── error bars ──
    const ya = axis(yRange[0], yRange[1], plot.y + plot.h, plot.y, log);
    c.save();
    c.font = `11px ${t.fontMono}`;
    c.textAlign = "right";
    c.textBaseline = "middle";
    for (const k of axisTicks(ya, plot.h, 30)) {
      const Y = Math.round(ya.to(k.v)) + 0.5;
      if (Y < plot.y - 1 || Y > plot.y + plot.h + 1) continue;
      c.beginPath();
      c.moveTo(plot.x, Y);
      c.lineTo(plot.x + plot.w, Y);
      c.strokeStyle = k.major ? "rgba(255,255,255,0.06)" : "rgba(255,255,255,0.03)";
      c.lineWidth = 1;
      c.stroke();
      if (k.label) {
        c.fillStyle = t.muted;
        c.fillText(k.label, plot.x - 7, Y);
      }
    }
    c.beginPath();
    c.moveTo(plot.x + 0.5, plot.y);
    c.lineTo(plot.x + 0.5, plot.y + plot.h + 0.5);
    c.lineTo(plot.x + plot.w, plot.y + plot.h + 0.5);
    c.strokeStyle = "rgba(255,255,255,0.2)";
    c.stroke();
    c.font = `italic 14px ${t.fontMath}`;
    c.textAlign = "left";
    c.textBaseline = "top";
    {
      const suffix = log ? " (log)" : "";
      c.font = `11px ${t.fontMono}`;
      const room = plot.w - c.measureText(`tol ${fmtErr(R.tol)}`).width - 28;
      c.font = `italic 14px ${t.fontMath}`;
      const title = [`relative error per element${suffix}`, `relative error${suffix}`, `error${suffix}`].find((s) => c.measureText(s).width <= room) ?? `error${suffix}`;
      haloText(c, title, plot.x + 8, plot.y + 4, t.ink);
    }

    const base = plot.y + plot.h;
    const bw = Math.max(3, Math.min(46, band * 0.62));
    R.rows.forEach((r, i) => {
      const cx = plot.x + band * (i + 0.5);
      const ok = r.max <= R.tol;
      const col = ok ? t.pass : t.fail;
      const on = i === el;
      const hv = hover.current === i;
      if (on || hv) {
        c.fillStyle = on ? "rgba(140,200,255,0.08)" : "rgba(255,255,255,0.04)";
        c.fillRect(cx - band / 2 + 1, plot.y, band - 2, plot.h);
      }
      if (r.error > 0 && Number.isFinite(r.error)) {
        const Y = Math.max(plot.y, Math.min(base, ya.to(r.error)));
        c.fillStyle = alpha(col, on ? 0.9 : hv ? 0.75 : 0.55);
        c.fillRect(cx - bw / 2, Y, bw, base - Y);
        if (on) {
          c.strokeStyle = t.accent;
          c.lineWidth = 2;
          c.strokeRect(cx - bw / 2 - 1, Y - 1, bw + 2, base - Y + 1);
        }
        // the largest error over the inputs, as a tick
        if (r.max > r.error * 1.001 && R.samples > 1) {
          const Ym = Math.max(plot.y, ya.to(r.max));
          c.beginPath();
          c.moveTo(cx - bw / 2, Ym + 0.5);
          c.lineTo(cx + bw / 2, Ym + 0.5);
          c.moveTo(cx, Ym);
          c.lineTo(cx, Y);
          c.strokeStyle = alpha(col, 0.9);
          c.lineWidth = 1.2;
          c.stroke();
        }
      } else {
        // exactly zero (the identity): a stub on the axis
        c.fillStyle = alpha(t.pass, 0.5);
        c.fillRect(cx - bw / 2, base - 3, bw, 3);
        if (bw > 14) {
          c.font = `10px ${t.fontMono}`;
          c.textAlign = "center";
          c.textBaseline = "bottom";
          c.fillStyle = t.faint;
          c.fillText("0", cx, base - 5);
        }
      }
    });
    // tolerance
    const Yt = Math.round(ya.to(R.tol)) + 0.5;
    if (Yt >= plot.y && Yt <= base) {
      c.beginPath();
      c.moveTo(plot.x, Yt);
      c.lineTo(plot.x + plot.w, Yt);
      c.setLineDash([6, 4]);
      c.strokeStyle = alpha(t.ink, 0.75);
      c.lineWidth = 1.2;
      c.stroke();
      c.setLineDash([]);
      c.font = `11px ${t.fontMono}`;
      c.textAlign = "right";
      c.textBaseline = "bottom";
      haloText(c, `tol ${fmtErr(R.tol)}`, plot.x + plot.w - 4, Yt - 3, t.ink);
    }
    // element labels
    const every = Math.max(1, Math.ceil(30 / band));
    c.font = `${band > 34 ? 15 : 12}px ${t.fontMath}`;
    c.textAlign = "center";
    c.textBaseline = "top";
    R.rows.forEach((_, i) => {
      if (i % every && i !== el) return;
      c.fillStyle = i === el ? t.accent : t.muted;
      c.fillText(names[i], plot.x + band * (i + 0.5), base + 6);
    });

    // ── the diagram ──
    if (X && pics) drawDiagram(c);
    else if (xq.busy) {
      c.font = `13px ${t.fontUi}`;
      c.fillStyle = t.faint;
      c.textAlign = "center";
      c.fillText("computing the example…", w / 2, (diagTop + diagBottom) / 2);
    }

    const hv = hover.current;
    if (hv !== null && hv >= 0 && R.rows[hv]) {
      const r = R.rows[hv];
      const ok = r.max <= R.tol;
      drawCard(c, plot.x + band * (hv + 0.5), plot.y + 30, [names[hv] + (names[hv] !== r.name ? ` (shift by ${r.name})` : ""), `mean error ${fmtErr(r.error)}`, ...(R.samples > 1 ? [`max ${fmtErr(r.max)}`] : []), ok ? `✓ within tol ${fmtErr(R.tol)}` : `✗ above tol ${fmtErr(R.tol)}`], w, h);
    }
  };

  /** The colour scales, one line at the bottom: inputs, outputs, difference. */
  const drawScales = (c: CanvasRenderingContext2D) => {
    if (!scales) return;
    const items: [string, number][] = [["inputs", scales.mIn]];
    if (!X?.vector) {
      items.push([amp ? "outputs" : "outputs and difference", scales.mOut]);
      if (amp) items.push(["difference", scales.mDiff]);
    }
    c.font = `11px ${t.fontMono}`;
    const layout = (rw: number, short: boolean, sep: number) => {
      const parts = items.map(([label, m]) => {
        const lo = `−${fmtErr(m)}`;
        const hi = `${fmtErr(m)} ${short ? label.split(" ")[0].replace("outputs", "out").replace("inputs", "in").replace("difference", "diff") : label}`;
        return { lo, hi, wl: c.measureText(lo).width, wh: c.measureText(hi).width };
      });
      return { parts, rw, sep, total: parts.reduce((a, q) => a + q.wl + q.wh + rw + 12 + sep, -sep) };
    };
    let L0 = layout(64, false, 28);
    if (L0.total > w - 24) L0 = layout(40, true, 16);
    const { parts, rw, sep, total } = L0;
    let x = Math.max(12, (w - total) / 2);
    const y = h - 16;
    c.textBaseline = "middle";
    for (const q of parts) {
      c.fillStyle = t.muted;
      c.textAlign = "left";
      c.fillText(q.lo, x, y);
      x += q.wl + 6;
      const grd = c.createLinearGradient(x, 0, x + rw, 0);
      const L = lut();
      for (const f of [0, 0.25, 0.5, 0.75, 1]) {
        const j = Math.round(f * 255) * 3;
        grd.addColorStop(f, `rgb(${L[j]},${L[j + 1]},${L[j + 2]})`);
      }
      c.fillStyle = grd;
      c.fillRect(x, y - 4, rw, 8);
      x += rw + 6;
      c.fillStyle = t.muted;
      c.fillText(q.hi, x, y);
      x += q.wh + sep;
    }
  };

  const drawDiagram = (c: CanvasRenderingContext2D) => {
    if (!X || !pics || !scales) return;
    drawScales(c);
    const g = names[el] ?? X.element;
    const avW = w - 48;
    const avH = diagBottom - diagTop;
    const cap = 22;
    const arrowLabel = (x0: number, y0: number, x1: number, y1: number, label: string, below = false) => {
      const ang = Math.atan2(y1 - y0, x1 - x0);
      c.beginPath();
      c.moveTo(x0, y0);
      c.lineTo(x1, y1);
      c.strokeStyle = alpha(t.ink, 0.55);
      c.lineWidth = 1.3;
      c.stroke();
      c.beginPath();
      c.moveTo(x1, y1);
      c.lineTo(x1 - 8 * Math.cos(ang - 0.4), y1 - 8 * Math.sin(ang - 0.4));
      c.lineTo(x1 - 8 * Math.cos(ang + 0.4), y1 - 8 * Math.sin(ang + 0.4));
      c.closePath();
      c.fillStyle = alpha(t.ink, 0.7);
      c.fill();
      if (label) {
        c.font = `italic 15px ${t.fontMath}`;
        c.textAlign = "center";
        c.textBaseline = below ? "top" : "bottom";
        haloText(c, label, (x0 + x1) / 2, (y0 + y1) / 2 + (below ? 5 : -5), t.ink);
      }
    };
    const pic = (cv: HTMLCanvasElement | null, x: number, y: number, s: number, caption: string, hi = false) => {
      c.save();
      c.imageSmoothingEnabled = false;
      if (cv) {
        const asp = cv.width / cv.height;
        const dw = asp >= 1 ? s : s * asp;
        const dh = asp >= 1 ? s / asp : s;
        c.drawImage(cv, x + (s - dw) / 2, y + (s - dh) / 2, dw, dh);
      } else {
        c.fillStyle = t.panel;
        c.fillRect(x, y, s, s);
      }
      c.restore();
      c.strokeStyle = hi ? t.accent : "rgba(255,255,255,0.16)";
      c.lineWidth = 1;
      c.strokeRect(x - 0.5, y - 0.5, s + 1, s + 1);
      c.font = `italic 15px ${t.fontMath}`;
      c.textAlign = "center";
      c.textBaseline = "top";
      c.fillStyle = hi ? t.accent : t.ink;
      c.fillText(caption, x + s / 2, y + s + 5);
    };

    if (!X.vector) {
      // two rows, four columns: x | g·x, f(x) | f(g·x), g·f(x) | difference
      const gap = Math.max(46, Math.min(96, avW * 0.07));
      const rowGap = 20;
      const s = Math.max(24, Math.min(200, (avW - 3 * gap) / 4, (avH - 2 * cap - rowGap) / 2));
      const totalW = 4 * s + 3 * gap;
      const x0 = (w - totalW) / 2;
      const y1 = diagTop + Math.max(0, (avH - (2 * s + 2 * cap + rowGap)) / 2);
      const y2 = y1 + s + cap + rowGap;
      const ym = (y1 + y2) / 2;
      const cols = [x0, x0 + s + gap, x0 + 2 * (s + gap), x0 + 3 * (s + gap)];
      pic(pics.x, cols[0], ym, s, "x");
      pic(pics.gx, cols[1], y1, s, `${g}·x`);
      pic(pics.fx, cols[1], y2, s, "f(x)");
      pic(pics.fgx, cols[2], y1, s, `f(${g}·x)`);
      pic(pics.gfx, cols[2], y2, s, invariant ? "f(x)" : `${g}·f(x)`);
      pic(pics.diff, cols[3], ym, s, "difference", true);
      arrowLabel(cols[0] + s + 6, ym + s / 2 - 8, cols[1] - 6, y1 + s / 2, g);
      arrowLabel(cols[0] + s + 6, ym + s / 2 + 8, cols[1] - 6, y2 + s / 2, "f", true);
      arrowLabel(cols[1] + s + 6, y1 + s / 2, cols[2] - 6, y1 + s / 2, "f");
      arrowLabel(cols[1] + s + 6, y2 + s / 2, cols[2] - 6, y2 + s / 2, invariant ? "id" : g, true);
      arrowLabel(cols[2] + s + 6, y1 + s / 2, cols[3] - 6, ym + s / 2 - 8, "");
      arrowLabel(cols[2] + s + 6, y2 + s / 2, cols[3] - 6, ym + s / 2 + 8, "");
      c.font = `16px ${t.fontMath}`;
      c.textAlign = "center";
      c.textBaseline = "middle";
      if (gap >= 60) haloText(c, "−", (cols[2] + s + cols[3]) / 2 + 8, (y2 + s / 2 + ym + s / 2) / 2 + 12, t.ink);
      // the diff's scale and this sample's error
      c.font = `11px ${t.fontMono}`;
      c.textBaseline = "top";
      c.fillStyle = t.muted;
      c.fillText(`error ${fmtErr(X.error)}`, cols[3] + s / 2, ym + s + 24);
      return;
    }

    // vector outputs: x → g·x, then f(g·x) against f(x) (or g·f(x)) as paired bars
    const gap = Math.max(40, Math.min(80, avW * 0.05));
    const fLen = Math.max(56, Math.min(110, avW * 0.1));
    const minBars = Math.max(150, avW * 0.38);
    const axisW = 44; // the bar chart's tick labels, left of its frame
    const s = Math.max(24, Math.min(170, avH - cap - 10, avW * 0.18, (avW - minBars - gap - fLen - axisW) / 2));
    const yI = diagTop + Math.max(0, (avH - s - cap) / 2);
    const xI = 24 + Math.max(0, avW * 0.02);
    pic(pics.x, xI, yI, s, "x");
    pic(pics.gx, xI + s + gap, yI, s, `${g}·x`);
    arrowLabel(xI + s + 6, yI + s / 2, xI + s + gap - 6, yI + s / 2, g);
    const bx = xI + 2 * s + gap + fLen + axisW;
    const br: Rect = { x: bx, y: diagTop + 22, w: Math.max(80, w - bx - 30), h: Math.max(40, avH - 54) };
    arrowLabel(xI + 2 * s + gap + 8, yI + s / 2, bx - axisW - 4, yI + s / 2, "f");
    const A = X.vector.fgx;
    const B = X.vector.gfx;
    const k = Math.min(A.length, B.length);
    const [lo, hi] = niceRange([Float64Array.from(A), Float64Array.from(B)], 0.1, [0]);
    const ya = axis(lo, hi, br.y + br.h, br.y);
    c.font = `11px ${t.fontMono}`;
    c.textAlign = "right";
    c.textBaseline = "middle";
    for (const tk of axisTicks(ya, br.h, 28)) {
      const Y = Math.round(ya.to(tk.v)) + 0.5;
      c.beginPath();
      c.moveTo(br.x, Y);
      c.lineTo(br.x + br.w, Y);
      c.strokeStyle = tk.v === 0 ? "rgba(255,255,255,0.25)" : "rgba(255,255,255,0.05)";
      c.lineWidth = 1;
      c.stroke();
      if (tk.label) {
        c.fillStyle = t.muted;
        c.fillText(tk.label, br.x - 6, Y);
      }
    }
    const bb = br.w / Math.max(1, k);
    const bw = Math.max(2, Math.min(22, bb * 0.36));
    const Y0 = ya.to(0);
    for (let i = 0; i < k; i++) {
      const cx = br.x + bb * (i + 0.5);
      for (const [v, col, dx] of [
        [A[i], t.accent, -bw / 2 - 1],
        [B[i], t.muted, bw / 2 + 1],
      ] as [number, string, number][]) {
        const Y = ya.to(v);
        c.fillStyle = alpha(col, 0.8);
        c.fillRect(cx + dx - bw / 2, Math.min(Y, Y0), bw, Math.max(1, Math.abs(Y - Y0)));
      }
      if (k <= 32) {
        c.fillStyle = t.faint;
        c.textAlign = "center";
        c.textBaseline = "top";
        c.fillText(String(i), cx, br.y + br.h + 5);
      }
    }
    // Title on the left, stats on the right; stacked when the panel is too narrow for both.
    const titleA = `f(${g}·x)`;
    const titleB = `  vs  ${invariant ? "f(x)" : `${g}·f(x)`}`;
    let stats = `${k} output components · error ${fmtErr(X.error)}`;
    c.font = `italic 14px ${t.fontMath}`;
    const wA = c.measureText(titleA).width;
    const wTitle = wA + c.measureText(titleB).width;
    c.font = `11px ${t.fontMono}`;
    const wStats = c.measureText(stats).width;
    const stacked = wTitle + wStats + 16 > br.w - 4;
    if (stacked && wStats > br.w - 4) {
      const short = `${k} outputs · error ${fmtErr(X.error)}`;
      stats = c.measureText(short).width <= br.w - 4 ? short : `error ${fmtErr(X.error)}`;
    }
    const titleY = stacked ? br.y - 18 : br.y - 2;
    c.font = `italic 14px ${t.fontMath}`;
    c.textAlign = "left";
    c.textBaseline = "bottom";
    haloText(c, titleA, br.x + 4, titleY, t.accent);
    haloText(c, titleB, br.x + 4 + wA, titleY, t.muted);
    c.font = `11px ${t.fontMono}`;
    c.textAlign = stacked ? "left" : "right";
    c.textBaseline = "bottom";
    c.fillStyle = t.muted;
    c.fillText(stats, stacked ? br.x + 4 : br.x + br.w, br.y - 3);
  };

  const redraw = useRedraw(draw);
  const redrawRef = useRef(redraw);
  redrawRef.current = redraw;

  const local = (e: React.PointerEvent | React.MouseEvent) => {
    const b = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return [e.clientX - b.left, e.clientY - b.top];
  };
  const onMove = (e: React.PointerEvent) => {
    const [x, y] = local(e);
    const i = barAt(x, y);
    const v = i >= 0 ? i : null;
    (e.currentTarget as HTMLElement).style.cursor = v !== null ? "pointer" : "default";
    if (v !== hover.current) {
      hover.current = v;
      if (v !== null && R) {
        const r = R.rows[v];
        setCursor(`${names[v]}: mean relative error ${fmtErr(r.error)}${R.samples > 1 ? `, max ${fmtErr(r.max)}` : ""} (${r.max <= R.tol ? "within" : "above"} tol ${fmtErr(R.tol)})`);
      } else setCursor(null);
      redrawRef.current();
    }
  };

  const verdict = R
    ? R.equivariant
      ? `${word}${G ? ` under ${G}` : ""}: max error ${fmtErr(R.maxError)}`
      : `not ${word}: error ${fmtErr(R.rows[worst]?.max ?? R.maxError)} at ${names[worst] ?? "?"}`
    : "";
  const summary = R ? `Equivariance report ${object.name}: ${verdict} (tolerance ${fmtErr(R.tol)}, ${n} elements, ${R.samples} samples).` : `Equivariance report ${object.name}: loading.`;
  const setSample = (k: number) => R && setState({ sample: ((k % R.samples) + R.samples) % R.samples });

  return (
    <ViewFrame
      busy={rq.busy || xq.busy}
      error={rq.error ?? xq.error}
      label={summary}
      keys={{
        arrowright: () => n && pick(Math.min(n - 1, el + 1)),
        arrowleft: () => n && pick(Math.max(0, el - 1)),
        arrowdown: () => setSample(smp + 1),
        arrowup: () => setSample(smp - 1),
        "]": () => setSample(smp + 1),
        "[": () => setSample(smp - 1),
        l: () => setState({ log: !log }),
        a: () => setState({ amp: !amp }),
        w: () => pick(worst),
        escape: () => pick(null),
      }}
    >
      <canvas ref={canvas} role="img" aria-label={summary} />
      <div
        className="dyn-hit"
        style={{ cursor: "default" }}
        onPointerMove={onMove}
        onPointerLeave={() => {
          hover.current = null;
          setCursor(null);
          redrawRef.current();
        }}
        onClick={(e) => {
          const [x, y] = local(e);
          const i = barAt(x, y);
          if (i >= 0) pick(i);
        }}
      />
      <ToolStrip>
        {R && R.samples > 1 && (
          <>
            <button type="button" className="dyn-tool" title="Previous sample (↑ or [)" onClick={() => setSample(smp - 1)}>
              ‹
            </button>
            <span className="eq-step" title="The input shown in the diagram">
              sample {smp + 1}/{R.samples}
            </span>
            <button type="button" className="dyn-tool" title="Next sample (↓ or ])" onClick={() => setSample(smp + 1)}>
              ›
            </button>
            <Sep />
          </>
        )}
        <Toggles
          items={[
            { id: "log", label: "Log", key: "l", icon: "log", on: log, set: (v) => setState({ log: v }) },
            { id: "amp", label: "Amplify difference", key: "a", icon: "contours", on: amp, set: (v) => setState({ amp: v }) },
          ]}
        />
      </ToolStrip>
      <div className="ml-chips sym-chips" ref={chipsRef}>
        {R && (
          <>
            <span className={"ml-chip eq-verdict " + (R.equivariant ? "ok" : "bad")} title={`Largest relative error ‖f(g·x) − ${invariant ? "f(x)" : "g·f(x)"}‖ / ‖f(x)‖ over the elements and inputs, against the tolerance`}>
              <b className={R.equivariant ? "ok" : "bad"}>{R.equivariant ? "✓" : "✗"}</b>
              <span style={{ color: "var(--ink)" }}>{verdict}</span>
            </span>
            <span className="ml-chip" title="Tolerance, group elements tested, inputs (samples) averaged over, and how the group acts on the outputs">
              tol <b>{fmtErr(R.tol)}</b> · <b>{n}</b> elements · <b>{R.samples}</b> sample{R.samples === 1 ? "" : "s"} · output <b>{R.output === "same" ? "g·f(x)" : R.output === "invariant" ? "invariant" : "custom"}</b>
            </span>
          </>
        )}
      </div>
      {!R && !rq.error && <div className="view-empty">Loading the equivariance report {object.name}…</div>}
    </ViewFrame>
  );
}
