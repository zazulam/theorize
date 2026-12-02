// Shared drawing helpers for the dynamics view kinds: HiDPI canvases, theme colours,
// number formatting, 2-D cameras, axis ticks, glyphs and colour ramps.

/* ── theme ─────────────────────────────────────────────────────────── */

export interface Theme {
  ground: string;
  deep: string;
  panel: string;
  rule: string;
  ink: string;
  muted: string;
  faint: string;
  accent: string;
  pass: string;
  fail: string;
  warn: string;
  s1: string;
  s2: string;
  cat: string[];
  fontUi: string;
  fontMono: string;
  fontMath: string;
}

let theme: Theme | null = null;

/** Theme tokens read from CSS custom properties (once; tokens don't change at run time). */
export function themeColours(): Theme {
  if (theme) return theme;
  const cs = getComputedStyle(document.documentElement);
  const v = (n: string, d: string) => cs.getPropertyValue(n).trim() || d;
  theme = {
    ground: v("--ground", "#0f1013"),
    deep: v("--deep", "#0a0b0d"),
    panel: v("--panel", "#15171b"),
    rule: v("--rule", "#2a2e35"),
    ink: v("--ink", "#ece8df"),
    muted: v("--muted", "#a3a6ad"),
    faint: v("--faint", "#7d818a"),
    accent: v("--accent", "#8cc8ff"),
    pass: v("--pass", "#7fd6a0"),
    fail: v("--fail", "#ff7b6b"),
    warn: v("--warn", "#f2c46b"),
    s1: v("--series-1", "#ff7b6b"),
    s2: v("--series-2", "#8cc8ff"),
    cat: [1, 2, 3, 4, 5, 6, 7, 8].map((i) => v(`--cat-${i}`, "#ccc")),
    fontUi: v("--font-ui", "IBM Plex Sans, sans-serif"),
    fontMono: v("--font-mono", "IBM Plex Mono, monospace"),
    fontMath: v("--font-math", "STIX Two Text, serif"),
  };
  return theme;
}

/** `#rrggbb` + alpha → `rgba(...)`. */
export function alpha(hex: string, a: number): string {
  const h = hex.replace("#", "");
  if (h.length !== 6) return hex;
  const n = parseInt(h, 16);
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${a})`;
}

/** Trajectory / series colours after the first (ink): distinct from field arrows (sky). */
export function seriesColour(i: number): string {
  const t = themeColours();
  const list = [t.ink, "#9be3b0", t.cat[6], t.cat[7], t.cat[3], t.cat[2]];
  return list[i % list.length];
}

/* ── canvas ────────────────────────────────────────────────────────── */

/** Size a canvas for the device pixel ratio and return a context in CSS pixels, cleared. */
export function prepCanvas(c: HTMLCanvasElement | null, w: number, h: number): CanvasRenderingContext2D | null {
  if (!c) return null;
  const dpr = window.devicePixelRatio || 1;
  const W = Math.max(1, Math.round(w * dpr));
  const H = Math.max(1, Math.round(h * dpr));
  if (c.width !== W || c.height !== H) {
    c.width = W;
    c.height = H;
    c.style.width = `${w}px`;
    c.style.height = `${h}px`;
  }
  const ctx = c.getContext("2d");
  if (!ctx) return null;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  return ctx;
}

/** Stroke the current path with a dark halo underneath (legible over any background). */
export function haloStroke(c: CanvasRenderingContext2D, col: string, w: number, halo = "rgba(8,9,11,0.75)") {
  c.lineJoin = "round";
  c.lineCap = "round";
  c.strokeStyle = halo;
  c.lineWidth = w + 2.5;
  c.stroke();
  c.strokeStyle = col;
  c.lineWidth = w;
  c.stroke();
}

/** Text with a dark halo. */
export function haloText(c: CanvasRenderingContext2D, s: string, x: number, y: number, col: string, halo = "rgba(10,11,13,0.92)", width = 3) {
  c.lineJoin = "round";
  c.lineWidth = width;
  c.strokeStyle = halo;
  c.strokeText(s, x, y);
  c.fillStyle = col;
  c.fillText(s, x, y);
}

/** Arrow head at (x, y) pointing along (dx, dy) (unit), as part of the current path. */
export function arrowHead(p: CanvasRenderingContext2D | Path2D, x: number, y: number, dx: number, dy: number, size: number, spread = 0.45) {
  const ca = Math.cos(spread),
    sa = Math.sin(spread);
  p.moveTo(x - size * (dx * ca - dy * sa), y - size * (dy * ca + dx * sa));
  p.lineTo(x, y);
  p.lineTo(x - size * (dx * ca + dy * sa), y - size * (dy * ca - dx * sa));
}

/** Polyline through screen points, breaking at non-finite or far-off points. */
export function polyline(c: CanvasRenderingContext2D | Path2D, pts: ArrayLike<number>[], sx: (p: ArrayLike<number>) => [number, number], from = 0, to = pts.length) {
  let pen = false,
    lx = 0,
    ly = 0;
  for (let i = from; i < to; i++) {
    const [X, Y] = sx(pts[i]);
    if (!Number.isFinite(X) || !Number.isFinite(Y) || Math.abs(X) > 1e5 || Math.abs(Y) > 1e5) {
      pen = false;
      continue;
    }
    if (pen && i < to - 1 && Math.abs(X - lx) + Math.abs(Y - ly) < 0.6) continue;
    if (pen) c.lineTo(X, Y);
    else c.moveTo(X, Y);
    pen = true;
    lx = X;
    ly = Y;
  }
}

/* ── numbers ───────────────────────────────────────────────────────── */

const MINUS = "−";

/** A compact number: 4 significant figures, tiny values to 0, Unicode minus. */
export function fmt(v: number, sig = 4, scale = 1): string {
  if (!Number.isFinite(v)) return Number.isNaN(v) ? "NaN" : v > 0 ? "∞" : `${MINUS}∞`;
  if (Math.abs(v) < 1e-10 * Math.max(1, Math.abs(scale))) return "0";
  const a = Math.abs(v);
  let s: string;
  if (a >= 1e5 || a < 1e-3) {
    s = v.toExponential(Math.max(0, sig - 2)).replace(/\.?0+e/, "e");
  } else {
    s = Number(v.toPrecision(sig)).toString();
  }
  return s.replace("-", MINUS);
}

/** Whether a number is (numerically) an integer or a short decimal, so `≈` is not needed. */
export function isRound(v: number): boolean {
  return Math.abs(v - Number(v.toPrecision(4))) < 1e-9 * Math.max(1, Math.abs(v));
}

export function fmtPoint(x: number, y: number, sig = 3, scale = 1): string {
  return `(${fmt(x, sig, scale)}, ${fmt(y, sig, scale)})`;
}

/** Complex value from the engine (`[re, im]` or `{re, im}`). */
export function complexOf(z: unknown): [number, number] {
  if (Array.isArray(z)) return [Number(z[0]), Number(z[1] ?? 0)];
  if (z && typeof z === "object") {
    const o = z as { re?: number; im?: number };
    return [Number(o.re ?? 0), Number(o.im ?? 0)];
  }
  return [Number(z), 0];
}

/** Eigenvalue pair text: "0.3 ± 1i" for conjugate pairs, "2, −1" for real ones. */
export function fmtEigen(ev: unknown[]): string {
  const [a, b] = ev.map(complexOf);
  if (!a) return "";
  const scale = Math.max(Math.abs(a[0]), Math.abs(a[1]), 1e-300);
  const tiny = (v: number) => Math.abs(v) < 1e-9 * Math.max(1, scale);
  if (b && !tiny(a[1]) && Math.abs(a[0] - b[0]) < 1e-9 * scale && Math.abs(a[1] + b[1]) < 1e-9 * scale) {
    const re = tiny(a[0]) ? "" : `${fmt(a[0])} `;
    return `${re}± ${fmt(Math.abs(a[1]))}i`;
  }
  return [a, b]
    .filter(Boolean)
    .map(([re, im]) => (tiny(im) ? fmt(re) : `${fmt(re)} ${im < 0 ? MINUS : "+"} ${fmt(Math.abs(im))}i`))
    .join(", ");
}

/** A 2×2 matrix as "[a b; c d]". */
export function fmtMatrix(m: number[][]): string {
  return `[${m.map((r) => r.map((v) => fmt(v)).join(" ")).join("; ")}]`;
}

/* ── ticks ─────────────────────────────────────────────────────────── */

/** "Nice" tick step for a range of `span` world units shown over `px` pixels. */
export function tickStep(span: number, px: number, minPx = 70): number {
  const raw = (span * minPx) / Math.max(px, 1);
  const p = Math.pow(10, Math.floor(Math.log10(raw)));
  const m = raw / p;
  return (m <= 1 ? 1 : m <= 2 ? 2 : m <= 5 ? 5 : 10) * p;
}

export function ticks(lo: number, hi: number, step: number): number[] {
  const out: number[] = [];
  if (!(step > 0) || !Number.isFinite(lo) || !Number.isFinite(hi)) return out;
  const i0 = Math.ceil(lo / step - 1e-9),
    i1 = Math.floor(hi / step + 1e-9);
  if (i1 - i0 > 400) return out;
  for (let i = i0; i <= i1; i++) out.push(i * step);
  return out;
}

export function tickLabel(v: number, step: number): string {
  if (Math.abs(v) < step * 1e-6) return "0";
  const d = Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
  const a = Math.abs(v);
  if (a >= 1e5 || (a < 1e-3 && a > 0)) return fmt(v, 3);
  return v.toFixed(Math.min(d, 8)).replace("-", MINUS);
}

/* ── 2-D cameras ───────────────────────────────────────────────────── */

/**
 * A planar camera as persisted in `state.camera`: centre and extent. With `yspan` absent the
 * aspect is equal and `span` is the extent across the shorter side of the view; with `yspan`
 * set, `span` is the x extent across the width and `yspan` the y extent across the height.
 */
export interface Cam {
  cx: number;
  cy: number;
  span: number;
  yspan?: number;
}

/** Pixel scales (world units per pixel) of a camera on a w × h view. */
export function camScale(cam: Cam, w: number, h: number): { kx: number; ky: number } {
  if (cam.yspan !== undefined) return { kx: cam.span / Math.max(w, 1), ky: cam.yspan / Math.max(h, 1) };
  const k = cam.span / Math.max(Math.min(w, h), 1);
  return { kx: k, ky: k };
}

export interface Proj {
  w: number;
  h: number;
  kx: number;
  ky: number;
  cam: Cam;
  /** World → screen. */
  X(x: number): number;
  Y(y: number): number;
  /** Screen → world. */
  x(X: number): number;
  y(Y: number): number;
  /** Visible world rectangle. */
  lo: [number, number];
  hi: [number, number];
}

export function projection(cam: Cam, w: number, h: number): Proj {
  const { kx, ky } = camScale(cam, w, h);
  return {
    w,
    h,
    kx,
    ky,
    cam,
    X: (x) => w / 2 + (x - cam.cx) / kx,
    Y: (y) => h / 2 - (y - cam.cy) / ky,
    x: (X) => cam.cx + (X - w / 2) * kx,
    y: (Y) => cam.cy - (Y - h / 2) * ky,
    lo: [cam.cx - (w / 2) * kx, cam.cy - (h / 2) * ky],
    hi: [cam.cx + (w / 2) * kx, cam.cy + (h / 2) * ky],
  };
}

/** Zoom a camera by `f` (< 1 zooms in) keeping the world point under (X, Y) fixed. */
export function zoomAt(cam: Cam, w: number, h: number, X: number, Y: number, fx: number, fy = fx): Cam {
  const p = projection(cam, w, h);
  const wx = p.x(X),
    wy = p.y(Y);
  if (cam.yspan === undefined) {
    const n: Cam = { ...cam, span: cam.span * fx };
    const q = projection(n, w, h);
    return { ...n, cx: cam.cx + (wx - q.x(X)), cy: cam.cy + (wy - q.y(Y)) };
  }
  const n: Cam = { ...cam, span: cam.span * fx, yspan: cam.yspan * fy };
  const q = projection(n, w, h);
  return { ...n, cx: cam.cx + (wx - q.x(X)), cy: cam.cy + (wy - q.y(Y)) };
}

/** Round a camera's numbers so persisted state stays readable. */
export function tidyCam(c: Cam): Cam {
  const r = (v: number) => Number(v.toPrecision(6));
  const o: Cam = { cx: r(c.cx), cy: r(c.cy), span: r(c.span) };
  if (c.yspan !== undefined) o.yspan = r(c.yspan);
  return o;
}

export function isCam(v: unknown): v is Cam {
  const c = v as Cam;
  return !!c && typeof c === "object" && Number.isFinite(c.cx) && Number.isFinite(c.cy) && c.span > 0;
}

/** Grid lines, axes and tick labels for a planar view. */
export function drawAxes(c: CanvasRenderingContext2D, p: Proj, opts: { labels?: boolean; xName?: string; yName?: string; minPx?: number; yTop?: number } = {}) {
  const t = themeColours();
  const { w, h } = p;
  const sx = tickStep(p.hi[0] - p.lo[0], w, opts.minPx ?? 80);
  const sy = tickStep(p.hi[1] - p.lo[1], h, opts.minPx ?? 80);
  const tx = ticks(p.lo[0], p.hi[0], sx),
    ty = ticks(p.lo[1], p.hi[1], sy);
  c.lineWidth = 1;
  c.strokeStyle = "rgba(255,255,255,0.05)";
  c.beginPath();
  for (const x of tx) {
    const X = Math.round(p.X(x)) + 0.5;
    c.moveTo(X, 0);
    c.lineTo(X, h);
  }
  for (const y of ty) {
    const Y = Math.round(p.Y(y)) + 0.5;
    c.moveTo(0, Y);
    c.lineTo(w, Y);
  }
  c.stroke();
  // axes
  const ax = Math.round(p.X(0)) + 0.5,
    ay = Math.round(p.Y(0)) + 0.5;
  c.strokeStyle = "rgba(255,255,255,0.22)";
  c.beginPath();
  if (ax >= 0 && ax <= w) {
    c.moveTo(ax, 0);
    c.lineTo(ax, h);
  }
  if (ay >= 0 && ay <= h) {
    c.moveTo(0, ay);
    c.lineTo(w, ay);
  }
  c.stroke();
  if (opts.labels === false) return;
  // tick labels ride along the axes, clamped to the edges
  c.font = `11px ${t.fontMono}`;
  const ly = Math.min(Math.max(ay + 4, 4), h - 16);
  const lx = Math.min(Math.max(ax - 5, 30), w - 4);
  c.textBaseline = "top";
  c.textAlign = "center";
  for (const x of tx) {
    const X = p.X(x);
    if (Math.abs(x) < sx * 1e-6 || X < 18 || X > w - 18) continue;
    haloText(c, tickLabel(x, sx), X, ly, t.muted, "rgba(10,11,13,0.8)", 2);
  }
  c.textAlign = "right";
  c.textBaseline = "middle";
  for (const y of ty) {
    const Y = p.Y(y);
    if (Math.abs(y) < sy * 1e-6 || Y < 10 || Y > h - 10) continue;
    haloText(c, tickLabel(y, sy), lx, Y, t.muted, "rgba(10,11,13,0.8)", 2);
  }
  // axis names
  c.font = `italic 16px ${t.fontMath}`;
  if (opts.xName) {
    c.textAlign = "right";
    c.textBaseline = ay > h - 30 ? "bottom" : "top";
    haloText(c, opts.xName, w - 8, ay > h - 30 ? ay - 4 : Math.min(Math.max(ay + 18, 4), h - 20), t.muted);
  }
  if (opts.yName) {
    c.textAlign = ax > w - 40 ? "right" : "left";
    c.textBaseline = "top";
    haloText(c, opts.yName, ax > w - 40 ? ax - 8 : Math.max(ax + 8, 8), opts.yTop ?? 50, t.muted);
  }
}

/* ── glyphs ────────────────────────────────────────────────────────── */

/** Glyph kinds (product design §9.2: filled = stable, hollow = unstable, × = saddle). */
export type Glyph = "stable" | "unstable" | "saddle" | "centre" | "degenerate" | "min" | "max";

export function drawGlyph(c: CanvasRenderingContext2D, X: number, Y: number, g: Glyph, opts: { selected?: boolean; hover?: boolean } = {}) {
  const t = themeColours();
  const ink = t.ink;
  if (opts.selected || opts.hover) {
    c.beginPath();
    c.arc(X, Y, 12, 0, Math.PI * 2);
    c.lineWidth = opts.selected ? 2 : 1.5;
    c.strokeStyle = opts.selected ? t.accent : alpha(t.accent, 0.5);
    c.stroke();
  }
  c.lineWidth = 2;
  switch (g) {
    case "saddle": {
      c.beginPath();
      c.moveTo(X - 5.5, Y - 5.5);
      c.lineTo(X + 5.5, Y + 5.5);
      c.moveTo(X + 5.5, Y - 5.5);
      c.lineTo(X - 5.5, Y + 5.5);
      haloStroke(c, ink, 2.2);
      return;
    }
    case "degenerate": {
      c.beginPath();
      c.rect(X - 5, Y - 5, 10, 10);
      c.fillStyle = t.deep;
      c.fill();
      c.lineWidth = 2;
      c.strokeStyle = ink;
      c.stroke();
      return;
    }
    case "max":
    case "min": {
      const s = g === "max" ? -1 : 1;
      c.beginPath();
      c.moveTo(X, Y + s * 6.5);
      c.lineTo(X + 6.5, Y - s * 4.5);
      c.lineTo(X - 6.5, Y - s * 4.5);
      c.closePath();
      c.lineJoin = "round";
      c.lineWidth = 4;
      c.strokeStyle = "rgba(8,9,11,0.7)";
      c.stroke();
      c.fillStyle = g === "min" ? ink : t.deep;
      c.fill();
      c.lineWidth = 2;
      c.strokeStyle = ink;
      c.stroke();
      return;
    }
    default: {
      c.beginPath();
      c.arc(X, Y, 7.5, 0, Math.PI * 2);
      c.fillStyle = "rgba(8,9,11,0.7)";
      c.fill();
      c.beginPath();
      c.arc(X, Y, 5.5, 0, Math.PI * 2);
      if (g === "stable") {
        c.fillStyle = ink;
        c.fill();
      } else {
        c.fillStyle = t.deep;
        c.fill();
        c.strokeStyle = ink;
        c.stroke();
      }
      if (g === "centre") {
        c.beginPath();
        c.arc(X, Y, 1.8, 0, Math.PI * 2);
        c.fillStyle = ink;
        c.fill();
      }
    }
  }
}

/** A diamond handle (trajectory start, cobweb x₀). */
export function drawHandle(c: CanvasRenderingContext2D, X: number, Y: number, col: string, on = false) {
  const r = on ? 7.5 : 6;
  c.beginPath();
  c.moveTo(X, Y - r);
  c.lineTo(X + r, Y);
  c.lineTo(X, Y + r);
  c.lineTo(X - r, Y);
  c.closePath();
  c.fillStyle = "rgba(10,11,13,0.85)";
  c.fill();
  c.lineWidth = on ? 2.4 : 2;
  c.lineJoin = "round";
  c.strokeStyle = col;
  c.stroke();
}

/* ── colour ramp ───────────────────────────────────────────────────── */

// A sequential ramp for dark grounds: dark indigo through teal and green to warm sand.
// Lightness rises monotonically, so it reads in greyscale too.
const RAMP_STOPS: [number, number, number][] = [
  [22, 22, 48],
  [33, 52, 104],
  [30, 98, 128],
  [44, 140, 128],
  [104, 176, 110],
  [184, 200, 104],
  [244, 226, 160],
];

const LUT = (() => {
  const n = 256;
  const out = new Uint8ClampedArray(n * 3);
  const lin = (v: number) => Math.pow(v / 255, 2.2);
  const enc = (v: number) => 255 * Math.pow(Math.max(0, v), 1 / 2.2);
  for (let i = 0; i < n; i++) {
    const t = (i / (n - 1)) * (RAMP_STOPS.length - 1);
    const k = Math.min(Math.floor(t), RAMP_STOPS.length - 2);
    const f = t - k;
    for (let ch = 0; ch < 3; ch++) out[i * 3 + ch] = enc(lin(RAMP_STOPS[k][ch]) * (1 - f) + lin(RAMP_STOPS[k + 1][ch]) * f);
  }
  return out;
})();

/** Colour of `t ∈ [0, 1]` on the ramp. */
export function ramp(t: number): [number, number, number] {
  const i = Math.max(0, Math.min(255, Math.round((Number.isFinite(t) ? t : 0) * 255)));
  return [LUT[i * 3], LUT[i * 3 + 1], LUT[i * 3 + 2]];
}

export function rampCss(t: number, a = 1): string {
  const [r, g, b] = ramp(t);
  return a === 1 ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${a})`;
}

/** CSS gradient of the ramp (for legends). */
export function rampGradient(dir = "90deg"): string {
  const stops = [0, 0.2, 0.4, 0.6, 0.8, 1].map((t) => `${rampCss(t)} ${t * 100}%`);
  return `linear-gradient(${dir}, ${stops.join(", ")})`;
}

/** Robust range of finite values (ignoring the outer `q` fraction on each side). */
export function robustRange(v: ArrayLike<number>, q = 0): [number, number] {
  const a: number[] = [];
  for (let i = 0; i < v.length; i++) if (Number.isFinite(v[i])) a.push(v[i]);
  if (!a.length) return [0, 1];
  if (q <= 0) {
    let lo = Infinity,
      hi = -Infinity;
    for (const x of a) {
      if (x < lo) lo = x;
      if (x > hi) hi = x;
    }
    return [lo, hi];
  }
  a.sort((x, y) => x - y);
  return [a[Math.floor(q * (a.length - 1))], a[Math.ceil((1 - q) * (a.length - 1))]];
}

/** Reduced motion preference. */
export function prefersReducedMotion(): boolean {
  return typeof window !== "undefined" && !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
}

/** A small readout card drawn near (X, Y), flipped to stay inside the view. */
export function drawCard(c: CanvasRenderingContext2D, X: number, Y: number, lines: string[], w: number, h: number) {
  const t = themeColours();
  c.font = `12px ${t.fontMono}`;
  const lw = Math.max(...lines.map((s) => c.measureText(s).width)) + 16;
  const lh = 17,
    ch = lines.length * lh + 10;
  let x = X + 14,
    y = Y > h / 2 ? Y - 14 - ch : Y + 14;
  if (x + lw > w - 4) x = X - 14 - lw;
  if (y + ch > h - 4) y = Y - 14 - ch;
  x = Math.max(4, x);
  y = Math.max(4, y);
  c.beginPath();
  c.roundRect(x, y, lw, ch, 6);
  c.fillStyle = "rgba(21,23,27,0.94)";
  c.fill();
  c.lineWidth = 1;
  c.strokeStyle = t.rule;
  c.stroke();
  c.textAlign = "left";
  c.textBaseline = "middle";
  lines.forEach((s, i) => {
    c.fillStyle = i === 0 ? t.ink : t.muted;
    c.fillText(s, x + 8, y + 5 + lh * (i + 0.5));
  });
}

/** A value as a simple multiple of π when it is one ("2π", "π/2", "−3π/4"), else a number. */
export function fmtPi(v: number): string {
  if (Math.abs(v) < 1e-12) return "0";
  const r = v / Math.PI;
  for (const d of [1, 2, 3, 4, 6, 8, 12]) {
    const n = Math.round(r * d);
    if (n !== 0 && Math.abs(r * d - n) < 1e-9) {
      const sign = n < 0 ? MINUS : "";
      const a = Math.abs(n);
      return `${sign}${a === 1 ? "" : a}π${d === 1 ? "" : `/${d}`}`;
    }
  }
  return fmt(v, 5);
}

/** Parse "2pi", "2π", "pi/2", "-3*pi/4", "1.5" (no general expressions). */
export function parsePi(s: string): number | null {
  const x = s.trim().replace(/−/g, "-").replace(/π/g, "pi").replace(/\s+/g, "");
  if (!x) return null;
  const m = /^(-?)(\d*\.?\d*)\*?(pi)?(?:\/(\d*\.?\d+))?$/.exec(x);
  if (!m || (!m[2] && !m[3])) return null;
  const k = m[2] ? Number(m[2]) : 1;
  const v = (m[1] ? -1 : 1) * k * (m[3] ? Math.PI : 1) / (m[4] ? Number(m[4]) : 1);
  return Number.isFinite(v) ? v : null;
}
