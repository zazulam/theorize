// Chart helpers for the ML view kinds: framed plots with linear or log axes (ticks, grid,
// labels), an x-range controller (drag to pan, wheel to zoom, double-click to reset), marching
// squares for contour lines of a sampled grid, and payload decoding.

import { useEffect, useRef } from "react";
import { array } from "../../engine/codec";
import { fmt, haloText, themeColours, tickLabel, tickStep, ticks } from "../dynamics/lib";

/* ── payloads ──────────────────────────────────────────────────────── */

/** A buffer reference as a fresh Float64Array of exactly its element count. */
export function arr(ref: unknown, frames: ArrayBuffer[]): Float64Array {
  if (ref === undefined || ref === null) return new Float64Array(0);
  const a = array(ref as never, frames);
  const shape = (ref as { shape?: number[] }).shape;
  const n = shape ? shape.reduce((x, y) => x * y, 1) : a.length;
  return a.slice(0, n);
}

/** Plain JSON numbers (or a buffer reference) as a Float64Array. */
export function nums(v: unknown, frames: ArrayBuffer[]): Float64Array {
  if (Array.isArray(v)) return Float64Array.from(v.map((x) => (x === null ? NaN : Number(x))));
  return arr(v, frames);
}

/** Index of the last element ≤ v in an ascending array (−1 if none). */
export function floorIndex(a: ArrayLike<number>, v: number): number {
  let lo = 0,
    hi = a.length - 1,
    out = -1;
  while (lo <= hi) {
    const m = (lo + hi) >> 1;
    if (a[m] <= v) {
      out = m;
      lo = m + 1;
    } else hi = m - 1;
  }
  return out;
}

/** Index of the element nearest to v in an ascending array. */
export function nearestIndex(a: ArrayLike<number>, v: number): number {
  if (!a.length) return -1;
  const i = floorIndex(a, v);
  if (i < 0) return 0;
  if (i >= a.length - 1) return a.length - 1;
  return v - a[i] <= a[i + 1] - v ? i : i + 1;
}

/* ── axes ──────────────────────────────────────────────────────────── */

/** A map between data values and screen pixels, linear or base-10 logarithmic. */
export interface Axis {
  lo: number;
  hi: number;
  log: boolean;
  /** Pixel of `lo` and of `hi` (for y, p0 is the bottom). */
  p0: number;
  p1: number;
  to(v: number): number;
  from(p: number): number;
}

export function axis(lo: number, hi: number, p0: number, p1: number, log = false): Axis {
  if (log) {
    lo = Math.max(lo, 1e-300);
    hi = Math.max(hi, lo * 10);
  }
  if (!(hi > lo)) hi = lo + 1;
  const a = log ? Math.log10(lo) : lo,
    b = log ? Math.log10(hi) : hi;
  const k = (p1 - p0) / (b - a);
  return {
    lo,
    hi,
    log,
    p0,
    p1,
    to: (v) => p0 + ((log ? (v > 0 ? Math.log10(v) : -1e3) : v) - a) * k,
    from: (p) => {
      const u = a + (p - p0) / k;
      return log ? Math.pow(10, u) : u;
    },
  };
}

/** A padded linear range for values (finite ones only). */
export function niceRange(vals: ArrayLike<number>[], pad = 0.08, include?: number[]): [number, number] {
  let lo = Infinity,
    hi = -Infinity;
  for (const v of vals)
    for (let i = 0; i < v.length; i++) {
      const x = v[i];
      if (!Number.isFinite(x)) continue;
      if (x < lo) lo = x;
      if (x > hi) hi = x;
    }
  for (const x of include ?? []) {
    if (!Number.isFinite(x)) continue;
    lo = Math.min(lo, x);
    hi = Math.max(hi, x);
  }
  if (!Number.isFinite(lo)) return [0, 1];
  if (!(hi > lo)) {
    const d = Math.abs(lo) * 0.1 || 1;
    return [lo - d, hi + d];
  }
  const d = (hi - lo) * pad;
  return [lo - d, hi + d];
}

/** A log range covering the positive finite values (whole decades are not forced). */
export function logRange(vals: ArrayLike<number>[], floorRatio = 1e-12): [number, number] {
  let lo = Infinity,
    hi = -Infinity;
  for (const v of vals)
    for (let i = 0; i < v.length; i++) {
      const x = v[i];
      if (!(x > 0) || !Number.isFinite(x)) continue;
      if (x < lo) lo = x;
      if (x > hi) hi = x;
    }
  if (!Number.isFinite(lo)) return [0.1, 10];
  lo = Math.max(lo, hi * floorRatio);
  if (hi / lo < 10) {
    const m = Math.sqrt(hi * lo);
    lo = Math.min(lo, m / Math.sqrt(10));
    hi = Math.max(hi, m * Math.sqrt(10));
  }
  return [lo / Math.pow(hi / lo, 0.06), hi * Math.pow(hi / lo, 0.06)];
}

const SUP: Record<string, string> = { "-": "⁻", "0": "⁰", "1": "¹", "2": "²", "3": "³", "4": "⁴", "5": "⁵", "6": "⁶", "7": "⁷", "8": "⁸", "9": "⁹" };

/** 10^e as text: plain for small exponents, "10⁻⁴" otherwise. */
export function decade(e: number): string {
  if (e >= -2 && e <= 3) return fmt(Math.pow(10, e));
  return "10" + String(e).replace(/./g, (c) => SUP[c] ?? c);
}

export interface Tick {
  v: number;
  label: string | null;
  major: boolean;
}

/** Ticks for an axis spanning `px` pixels. */
export function axisTicks(ax: Axis, px: number, minPx = 44): Tick[] {
  if (!ax.log) {
    const s = tickStep(ax.hi - ax.lo, Math.abs(px), minPx);
    return ticks(ax.lo, ax.hi, s).map((v) => ({ v, label: tickLabel(v, s), major: true }));
  }
  const a = Math.log10(ax.lo),
    b = Math.log10(ax.hi);
  if (b - a < 1.2) {
    // less than about a decade: linear ticks read better
    const s = tickStep(ax.hi - ax.lo, Math.abs(px), minPx);
    return ticks(ax.lo, ax.hi, s)
      .filter((v) => v > 0)
      .map((v) => ({ v, label: fmt(v, 3), major: true }));
  }
  const perDecade = Math.abs(px) / (b - a);
  const every = Math.max(1, Math.ceil(minPx / perDecade));
  const out: Tick[] = [];
  for (let e = Math.floor(a); e <= Math.ceil(b); e++) {
    const v = Math.pow(10, e);
    if (v >= ax.lo && v <= ax.hi) out.push({ v, label: e % every === 0 ? decade(e) : null, major: true });
    if (perDecade > 60)
      for (let m = 2; m <= 9; m++) {
        const u = m * v;
        if (u >= ax.lo && u <= ax.hi) out.push({ v: u, label: perDecade > 260 && (m === 2 || m === 5) ? fmt(u, 2) : null, major: false });
      }
  }
  return out;
}

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Grid lines, a baseline and tick labels for a framed plot. */
export function drawFrame(
  c: CanvasRenderingContext2D,
  r: Rect,
  xa: Axis,
  ya: Axis,
  o: { xLabels?: boolean; yLabels?: boolean; title?: string; titleColour?: string; xName?: string; zeroLine?: boolean; labelGap?: number } = {},
) {
  const t = themeColours();
  const xt = axisTicks(xa, r.w, 80),
    yt = axisTicks(ya, r.h, 36);
  c.save();
  c.lineWidth = 1;
  c.beginPath();
  for (const k of xt) {
    const X = Math.round(xa.to(k.v)) + 0.5;
    if (X < r.x - 0.5 || X > r.x + r.w + 0.5) continue;
    c.moveTo(X, r.y);
    c.lineTo(X, r.y + r.h);
  }
  c.strokeStyle = "rgba(255,255,255,0.05)";
  c.stroke();
  c.beginPath();
  for (const k of yt) {
    const Y = Math.round(ya.to(k.v)) + 0.5;
    if (Y < r.y - 0.5 || Y > r.y + r.h + 0.5) continue;
    c.moveTo(r.x, Y);
    c.lineTo(r.x + r.w, Y);
  }
  c.strokeStyle = "rgba(255,255,255,0.045)";
  c.stroke();
  c.beginPath();
  for (const k of yt) {
    if (!k.major) continue;
    const Y = Math.round(ya.to(k.v)) + 0.5;
    if (Y < r.y - 0.5 || Y > r.y + r.h + 0.5) continue;
    c.moveTo(r.x, Y);
    c.lineTo(r.x + r.w, Y);
  }
  c.strokeStyle = "rgba(255,255,255,0.06)";
  c.stroke();
  // frame rules: left and bottom
  c.beginPath();
  c.moveTo(r.x + 0.5, r.y);
  c.lineTo(r.x + 0.5, r.y + r.h + 0.5);
  c.lineTo(r.x + r.w, r.y + r.h + 0.5);
  c.strokeStyle = "rgba(255,255,255,0.2)";
  c.stroke();
  if (o.zeroLine && !xa.log && xa.lo < 0 && xa.hi > 0) {
    const X = Math.round(xa.to(0)) + 0.5;
    c.beginPath();
    c.moveTo(X, r.y);
    c.lineTo(X, r.y + r.h);
    c.strokeStyle = "rgba(255,255,255,0.2)";
    c.stroke();
  }
  c.font = `11px ${t.fontMono}`;
  c.fillStyle = t.muted;
  if (o.yLabels !== false) {
    c.textAlign = "right";
    c.textBaseline = "middle";
    for (const k of yt) {
      if (!k.label) continue;
      const Y = ya.to(k.v);
      if (Y < r.y - 1 || Y > r.y + r.h + 1) continue;
      c.fillText(k.label, r.x - 7, Math.max(r.y + 6, Math.min(r.y + r.h - 4, Y)));
    }
  }
  if (o.xLabels !== false) {
    c.textAlign = "center";
    c.textBaseline = "top";
    for (const k of xt) {
      if (!k.label) continue;
      const X = xa.to(k.v);
      if (X < r.x - 1 || X > r.x + r.w + 1) continue;
      c.fillText(k.label, Math.max(r.x + 10, Math.min(r.x + r.w - 12, X)), r.y + r.h + (o.labelGap ?? 6));
    }
    if (o.xName) {
      c.font = `italic 15px ${t.fontMath}`;
      c.textAlign = "right";
      c.textBaseline = "bottom";
      haloText(c, o.xName, r.x + r.w - 2, r.y + r.h - 4, t.muted);
    }
  }
  if (o.title) {
    c.font = `italic 15px ${t.fontMath}`;
    c.textAlign = "left";
    c.textBaseline = "top";
    haloText(c, o.title, r.x + 8, r.y + 5, o.titleColour ?? t.ink);
  }
  c.restore();
}

/** A polyline of (x[i], y[i]) on two axes, breaking at non-finite values. */
export function seriesPath(c: CanvasRenderingContext2D, xa: Axis, ya: Axis, xs: ArrayLike<number>, ys: ArrayLike<number>, clipY?: [number, number]) {
  let pen = false,
    lX = -1e9;
  const [y0, y1] = clipY ?? [-1e6, 1e6];
  for (let i = 0; i < xs.length; i++) {
    const v = ys[i];
    if (!Number.isFinite(v) || (ya.log && !(v > 0))) {
      pen = false;
      continue;
    }
    const X = xa.to(xs[i]);
    const Y = Math.max(y0, Math.min(y1, ya.to(v)));
    if (pen && Math.abs(X - lX) < 0.35 && i < xs.length - 1) continue;
    if (pen) c.lineTo(X, Y);
    else c.moveTo(X, Y);
    pen = true;
    lX = X;
  }
}

/* ── x-range controller ────────────────────────────────────────────── */

export interface XRangeOptions {
  el: React.RefObject<HTMLElement | null>;
  /** The range shown when none is stored, and the bounds of panning and zooming. */
  full: [number, number];
  /** Stored range (state), or null for the full range. */
  stored: [number, number] | null | undefined;
  commit(r: [number, number] | null): void;
  /** Screen span of the x axis (pixels of `lo` and `hi`). */
  px(): [number, number];
  redraw(): void;
  onHover?(X: number, Y: number): void;
  onLeave?(): void;
  onClick?(X: number, Y: number): void;
  cursorAt?(X: number, Y: number): string | null;
  /** Keep the range inside `full` (default true). */
  clamp?: boolean;
}

function validRange(r: unknown): r is [number, number] {
  return Array.isArray(r) && r.length === 2 && Number.isFinite(r[0]) && Number.isFinite(r[1]) && r[1] > r[0];
}

/** Drag to pan and wheel to zoom along x; double-click resets. Returns the live range. */
export function useXRange(o: XRangeOptions): { range(): [number, number] } {
  const committed: [number, number] = validRange(o.stored) ? o.stored : o.full;
  const live = useRef<[number, number]>(committed);
  const busy = useRef(false);
  const pending = useRef<ReturnType<typeof setTimeout> | null>(null);
  const opts = useRef(o);
  opts.current = o;
  if (!busy.current && !pending.current && (live.current[0] !== committed[0] || live.current[1] !== committed[1])) live.current = committed;

  useEffect(() => {
    const el = o.el.current;
    if (!el) return;
    const pos = (e: MouseEvent): [number, number] => {
      const r = el.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    };
    const fit = (r: [number, number]): [number, number] => {
      const [f0, f1] = opts.current.full;
      if (opts.current.clamp === false || !(f1 > f0)) return r;
      let [a, b] = r;
      const span = Math.min(b - a, f1 - f0);
      if (a < f0) a = f0;
      if (a + span > f1) a = f1 - span;
      b = a + span;
      return [a, b];
    };
    const commit = () => {
      if (pending.current) clearTimeout(pending.current);
      pending.current = null;
      const [f0, f1] = opts.current.full;
      const r = live.current;
      const whole = Math.abs(r[0] - f0) < 1e-9 * (f1 - f0 || 1) && Math.abs(r[1] - f1) < 1e-9 * (f1 - f0 || 1);
      opts.current.commit(whole ? null : [Number(r[0].toPrecision(7)), Number(r[1].toPrecision(7))]);
    };
    let down: { X: number; Y: number; r: [number, number]; moved: boolean } | null = null;
    const setCur = (X: number, Y: number) => {
      el.style.cursor = opts.current.cursorAt?.(X, Y) ?? "crosshair";
    };
    const onDown = (e: PointerEvent) => {
      if (e.button !== 0) return;
      const [X, Y] = pos(e);
      el.closest<HTMLElement>(".dyn-view")?.focus({ preventScroll: true });
      down = { X, Y, r: live.current, moved: false };
      el.setPointerCapture(e.pointerId);
    };
    const onMove = (e: PointerEvent) => {
      const [X, Y] = pos(e);
      if (!down) {
        setCur(X, Y);
        opts.current.onHover?.(X, Y);
        return;
      }
      if (!down.moved && Math.hypot(X - down.X, Y - down.Y) < 4) return;
      down.moved = true;
      busy.current = true;
      el.style.cursor = "grabbing";
      const [p0, p1] = opts.current.px();
      const k = (down.r[1] - down.r[0]) / Math.max(1, p1 - p0);
      live.current = fit([down.r[0] - (X - down.X) * k, down.r[1] - (X - down.X) * k]);
      opts.current.redraw();
      opts.current.onHover?.(X, Y);
    };
    const onUp = (e: PointerEvent) => {
      if (!down) return;
      const [X, Y] = pos(e);
      const d = down;
      down = null;
      if (el.hasPointerCapture(e.pointerId)) el.releasePointerCapture(e.pointerId);
      if (d.moved) {
        busy.current = false;
        commit();
      } else opts.current.onClick?.(X, Y);
      setCur(X, Y);
    };
    const onLeave = () => {
      if (down) return;
      opts.current.onLeave?.();
    };
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const [X, Y] = pos(e);
      const dy = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY;
      const f = Math.exp(Math.max(-0.5, Math.min(0.5, dy * 0.0015)));
      const [p0, p1] = opts.current.px();
      const r = live.current;
      const u = Math.max(0, Math.min(1, (X - p0) / Math.max(1, p1 - p0)));
      const at = r[0] + u * (r[1] - r[0]);
      const [f0, f1] = opts.current.full;
      const span = Math.max((f1 - f0) * 1e-4, Math.min((opts.current.clamp === false ? Infinity : f1 - f0), (r[1] - r[0]) * f));
      live.current = fit([at - u * span, at - u * span + span]);
      opts.current.redraw();
      opts.current.onHover?.(X, Y);
      if (pending.current) clearTimeout(pending.current);
      pending.current = setTimeout(commit, 220);
    };
    const onDbl = (e: MouseEvent) => {
      e.preventDefault();
      if (pending.current) clearTimeout(pending.current);
      pending.current = null;
      live.current = opts.current.full;
      opts.current.commit(null);
      opts.current.redraw();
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
      if (pending.current) clearTimeout(pending.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return { range: () => live.current };
}

/* ── contours (marching squares) ───────────────────────────────────── */

export interface GridData {
  nx: number;
  ny: number;
  lo: [number, number];
  hi: [number, number];
  /** Row-major, row j at y = lo[1] + j·dy. */
  v: Float64Array;
}

/** Line segments [x0, y0, x1, y1, …] (world coordinates) where the grid crosses `level`. */
export function isoSegments(g: GridData, level: number): Float64Array {
  const { nx, ny, v } = g;
  const dx = (g.hi[0] - g.lo[0]) / (nx - 1),
    dy = (g.hi[1] - g.lo[1]) / (ny - 1);
  const out: number[] = [];
  const lerp = (a: number, b: number) => (level - a) / (b - a);
  for (let j = 0; j < ny - 1; j++)
    for (let i = 0; i < nx - 1; i++) {
      const a = v[j * nx + i],
        b = v[j * nx + i + 1],
        c = v[(j + 1) * nx + i + 1],
        d = v[(j + 1) * nx + i];
      if (!(Number.isFinite(a) && Number.isFinite(b) && Number.isFinite(c) && Number.isFinite(d))) continue;
      const k = (a > level ? 1 : 0) | (b > level ? 2 : 0) | (c > level ? 4 : 0) | (d > level ? 8 : 0);
      if (k === 0 || k === 15) continue;
      const x0 = g.lo[0] + i * dx,
        y0 = g.lo[1] + j * dy;
      // edge points: bottom (a-b), right (b-c), top (d-c), left (a-d)
      const B = (): [number, number] => [x0 + lerp(a, b) * dx, y0];
      const R = (): [number, number] => [x0 + dx, y0 + lerp(b, c) * dy];
      const T = (): [number, number] => [x0 + lerp(d, c) * dx, y0 + dy];
      const L = (): [number, number] => [x0, y0 + lerp(a, d) * dy];
      const seg = (p: [number, number], q: [number, number]) => out.push(p[0], p[1], q[0], q[1]);
      const centre = (a + b + c + d) / 4 > level;
      switch (k) {
        case 1:
        case 14:
          seg(L(), B());
          break;
        case 2:
        case 13:
          seg(B(), R());
          break;
        case 3:
        case 12:
          seg(L(), R());
          break;
        case 4:
        case 11:
          seg(R(), T());
          break;
        case 6:
        case 9:
          seg(B(), T());
          break;
        case 7:
        case 8:
          seg(L(), T());
          break;
        case 5:
          if (centre) {
            seg(L(), T());
            seg(B(), R());
          } else {
            seg(L(), B());
            seg(R(), T());
          }
          break;
        case 10:
          if (centre) {
            seg(L(), B());
            seg(R(), T());
          } else {
            seg(L(), T());
            seg(B(), R());
          }
          break;
      }
    }
  return Float64Array.from(out);
}
