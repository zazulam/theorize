// Shared helpers for the algebra view kinds: HiDPI canvases that redraw without React
// re-renders, theme colours, pan/zoom cameras, axes, number formatting and maths labels.

import { useCallback, useEffect, useLayoutEffect, useRef } from "react";

// ── theme ────────────────────────────────────────────────────────────────────

export interface Theme {
  ground: string;
  panel: string;
  raised: string;
  rule: string;
  ink: string;
  ink2: string;
  muted: string;
  faint: string;
  deep: string;
  accent: string;
  pass: string;
  fail: string;
  warn: string;
  s1: string;
  s2: string;
  cat: string[];
}

let theme: Theme | null = null;
/** Theme colours, read once from the CSS tokens (theme.css). */
export function T(): Theme {
  if (theme) return theme;
  const s = getComputedStyle(document.documentElement);
  const v = (n: string, d: string) => s.getPropertyValue(n).trim() || d;
  theme = {
    ground: v("--ground", "#0f1013"),
    panel: v("--panel", "#15171b"),
    raised: v("--raised", "#1d2026"),
    rule: v("--rule", "#2a2e35"),
    ink: v("--ink", "#ece8df"),
    ink2: v("--ink-2", "#d9d5cc"),
    muted: v("--muted", "#a3a6ad"),
    faint: v("--faint", "#7d818a"),
    deep: v("--deep", "#0a0b0d"),
    accent: v("--accent", "#8cc8ff"),
    pass: v("--pass", "#7fd6a0"),
    fail: v("--fail", "#ff7b6b"),
    warn: v("--warn", "#f2c46b"),
    s1: v("--series-1", "#ff7b6b"),
    s2: v("--series-2", "#8cc8ff"),
    cat: [1, 2, 3, 4, 5, 6, 7, 8].map((k, i) => v(`--cat-${k}`, ["#ff8f7a", "#f2c46b", "#a9d66f", "#6fd6b5", "#8cc8ff", "#b9a3ff", "#f09ad0", "#d6b48c"][i])),
  };
  return theme;
}

/** `#rrggbb` → `rgba(r, g, b, a)`. */
export function alpha(hex: string, a: number): string {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!m) return hex;
  return `rgba(${parseInt(m[1], 16)}, ${parseInt(m[2], 16)}, ${parseInt(m[3], 16)}, ${a})`;
}

/** Mix two `#rrggbb` colours (t = 0 → a). */
export function mix(a: string, b: string, t: number): string {
  const p = (h: string) => [1, 3, 5].map((i) => parseInt(h.trim().slice(i, i + 2), 16));
  const x = p(a);
  const y = p(b);
  return "#" + x.map((v, i) => Math.round(v + (y[i] - v) * t).toString(16).padStart(2, "0")).join("");
}

/** Identity element colour (chalk), as in the Groups mockup. */
export const IDENTITY = "#e9e4d8";

/** Colours for n group elements: identity chalk, then the categorical set, then equal-lightness hues. */
export function elementPalette(n: number, identity = 0): string[] {
  const t = T();
  const out: string[] = [];
  let k = 0;
  for (let i = 0; i < n; i++) {
    if (i === identity) out.push(IDENTITY);
    else if (n <= 9) out.push(t.cat[k++ % 8]);
    else {
      const h = (360 * k++) / Math.max(1, n - 1) + 20;
      out.push(oklchHex(0.8, 0.105, h));
    }
  }
  return out;
}

/** A cyclic hue for index i of n (rings ℤ/n under +), equal lightness. */
export function cyclicColour(i: number, n: number): string {
  return oklchHex(0.8, 0.105, (360 * i) / n + 20);
}

/** OKLCH → sRGB hex (so colours can be mixed and alpha'd like the tokens). */
export function oklchHex(L: number, C: number, hDeg: number): string {
  const h = (hDeg * Math.PI) / 180;
  const a = C * Math.cos(h);
  const b = C * Math.sin(h);
  const l_ = L + 0.3963377774 * a + 0.2158037573 * b;
  const m_ = L - 0.1055613458 * a - 0.0638541728 * b;
  const s_ = L - 0.0894841775 * a - 1.291485548 * b;
  const l = l_ ** 3;
  const m = m_ ** 3;
  const s = s_ ** 3;
  const rgb = [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
  return (
    "#" +
    rgb
      .map((x) => {
        const v = x <= 0.0031308 ? 12.92 * x : 1.055 * Math.pow(Math.max(0, x), 1 / 2.4) - 0.055;
        return Math.round(Math.min(1, Math.max(0, v)) * 255)
          .toString(16)
          .padStart(2, "0");
      })
      .join("")
  );
}

export const FONT = {
  ui: '"IBM Plex Sans", system-ui, sans-serif',
  mono: '"IBM Plex Mono", ui-monospace, monospace',
  math: '"STIX Two Text", Georgia, serif',
};

let fontsReady: Promise<unknown> | null = null;
function loadFonts(): Promise<unknown> {
  fontsReady ??= Promise.all(
    [`italic 15px ${FONT.math}`, `15px ${FONT.math}`, `12px ${FONT.mono}`, `500 12px ${FONT.mono}`, `12px ${FONT.ui}`].map((f) =>
      document.fonts?.load(f).catch(() => null),
    ),
  );
  return fontsReady;
}

// ── canvas ───────────────────────────────────────────────────────────────────

/**
 * A HiDPI 2D canvas sized to `width × height` CSS pixels. `draw` is called on every React
 * render and whenever `redraw()` is called (coalesced into one animation frame), always
 * with the latest closure, so pointer interaction can repaint without re-rendering.
 */
export function useCanvas(width: number, height: number, draw: (c: CanvasRenderingContext2D, w: number, h: number) => void) {
  const ref = useRef<HTMLCanvasElement>(null);
  const drawRef = useRef(draw);
  drawRef.current = draw;
  const size = useRef({ w: width, h: height });
  size.current = { w: width, h: height };
  const raf = useRef(0);
  const paint = useCallback(() => {
    raf.current = 0;
    const cv = ref.current;
    if (!cv) return;
    const { w, h } = size.current;
    const dpr = window.devicePixelRatio || 1;
    const W = Math.max(1, Math.round(w * dpr));
    const H = Math.max(1, Math.round(h * dpr));
    if (cv.width !== W || cv.height !== H) {
      cv.width = W;
      cv.height = H;
    }
    cv.style.width = `${w}px`;
    cv.style.height = `${h}px`;
    const c = cv.getContext("2d");
    if (!c) return;
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    c.clearRect(0, 0, w, h);
    drawRef.current(c, w, h);
  }, []);
  const redraw = useCallback(() => {
    if (!raf.current) raf.current = requestAnimationFrame(paint);
  }, [paint]);
  useLayoutEffect(() => {
    paint();
  });
  useEffect(() => {
    let live = true;
    void loadFonts().then(() => live && redraw());
    return () => {
      live = false;
      cancelAnimationFrame(raf.current);
      raf.current = 0;
    };
  }, [redraw]);
  return { ref, redraw };
}

/** Pointer position in CSS pixels relative to the element. */
export function local(e: { clientX: number; clientY: number }, el: Element): [number, number] {
  const r = el.getBoundingClientRect();
  return [e.clientX - r.left, e.clientY - r.top];
}

// ── 2D camera ────────────────────────────────────────────────────────────────

/** A world-space camera: centre and the span of the shorter canvas side. */
export interface Cam {
  cx: number;
  cy: number;
  span: number;
}

export interface Xf {
  /** world → screen */
  sx(x: number): number;
  sy(y: number): number;
  /** screen → world */
  wx(px: number): number;
  wy(py: number): number;
  /** pixels per world unit */
  k: number;
  x0: number;
  x1: number;
  y0: number;
  y1: number;
}

export function xform(cam: Cam, w: number, h: number): Xf {
  const k = Math.min(w, h) / cam.span;
  const x0 = cam.cx - w / 2 / k;
  const y1 = cam.cy + h / 2 / k;
  return {
    k,
    sx: (x) => (x - x0) * k,
    sy: (y) => (y1 - y) * k,
    wx: (px) => x0 + px / k,
    wy: (py) => y1 - py / k,
    x0,
    x1: x0 + w / k,
    y0: y1 - h / k,
    y1,
  };
}

/**
 * Drag to pan, wheel / pinch to zoom about the pointer, double-click to reset. The camera
 * lives in `cam` (a ref); `onChange` repaints, `onEnd` persists. A `shouldPan` predicate
 * lets a view claim drags that start on an item.
 */
export function attachPanZoom(
  el: HTMLElement,
  o: {
    cam: { current: Cam };
    size: () => { w: number; h: number };
    onChange: () => void;
    onEnd: () => void;
    reset: () => Cam;
    shouldPan?: (x: number, y: number) => boolean;
  },
): () => void {
  let drag: { x: number; y: number; cam: Cam; moved: boolean } | null = null;
  let endT = 0;
  const end = () => {
    clearTimeout(endT);
    endT = window.setTimeout(o.onEnd, 180);
  };
  const down = (e: PointerEvent) => {
    if (e.button !== 0) return;
    const [x, y] = local(e, el);
    if (o.shouldPan && !o.shouldPan(x, y)) return;
    drag = { x: e.clientX, y: e.clientY, cam: { ...o.cam.current }, moved: false };
  };
  const move = (e: PointerEvent) => {
    if (!drag) return;
    const dx = e.clientX - drag.x;
    const dy = e.clientY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 3) return;
    if (!drag.moved) el.setPointerCapture?.(e.pointerId);
    drag.moved = true;
    el.style.cursor = "grabbing";
    const { w, h } = o.size();
    const k = Math.min(w, h) / drag.cam.span;
    o.cam.current = { ...drag.cam, cx: drag.cam.cx - dx / k, cy: drag.cam.cy + dy / k };
    o.onChange();
  };
  const up = (e: PointerEvent) => {
    if (drag?.moved) {
      el.releasePointerCapture?.(e.pointerId);
      el.style.cursor = "";
      // swallow the click that follows a drag
      const stop = (ev: Event) => {
        ev.stopPropagation();
        el.removeEventListener("click", stop, true);
      };
      el.addEventListener("click", stop, true);
      setTimeout(() => el.removeEventListener("click", stop, true), 0);
      end();
    }
    drag = null;
  };
  const wheel = (e: WheelEvent) => {
    e.preventDefault();
    const [px, py] = local(e, el);
    const { w, h } = o.size();
    const c = o.cam.current;
    const X = xform(c, w, h);
    const wx = X.wx(px);
    const wy = X.wy(py);
    const f = Math.exp(Math.max(-0.5, Math.min(0.5, e.deltaY * (e.ctrlKey ? 0.01 : 0.0015))));
    const span = Math.min(1e6, Math.max(1e-6, c.span * f));
    const k = Math.min(w, h) / span;
    o.cam.current = { span, cx: wx - (px - w / 2) / k, cy: wy + (py - h / 2) / k };
    o.onChange();
    end();
  };
  const dbl = () => {
    o.cam.current = o.reset();
    o.onChange();
    end();
  };
  el.addEventListener("pointerdown", down);
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  el.addEventListener("wheel", wheel, { passive: false });
  el.addEventListener("dblclick", dbl);
  return () => {
    clearTimeout(endT);
    el.removeEventListener("pointerdown", down);
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    el.removeEventListener("wheel", wheel);
    el.removeEventListener("dblclick", dbl);
  };
}

/** A "nice" tick step for about `target` ticks over `range`. */
export function niceStep(range: number, target: number): number {
  const raw = range / Math.max(1, target);
  const p = Math.pow(10, Math.floor(Math.log10(raw)));
  const m = raw / p;
  return (m < 1.5 ? 1 : m < 3.5 ? 2 : m < 7.5 ? 5 : 10) * p;
}

/** Grid, axes and tick labels for a camera. `ySuffix: "i"` labels the imaginary axis. */
export function drawAxes(c: CanvasRenderingContext2D, X: Xf, w: number, h: number, o: { ySuffix?: string; grid?: boolean; onImage?: boolean } = {}) {
  const t = T();
  const step = niceStep(Math.max(X.x1 - X.x0, X.y1 - X.y0), Math.max(w, h) / 90);
  c.save();
  c.lineWidth = 1;
  if (o.grid !== false) {
    c.strokeStyle = o.onImage ? "rgba(255,255,255,0.10)" : alpha(t.rule, 0.7);
    c.beginPath();
    for (let x = Math.ceil(X.x0 / step) * step; x <= X.x1; x += step) {
      const px = Math.round(X.sx(x)) + 0.5;
      c.moveTo(px, 0);
      c.lineTo(px, h);
    }
    for (let y = Math.ceil(X.y0 / step) * step; y <= X.y1; y += step) {
      const py = Math.round(X.sy(y)) + 0.5;
      c.moveTo(0, py);
      c.lineTo(w, py);
    }
    c.stroke();
  }
  c.strokeStyle = o.onImage ? "rgba(255,255,255,0.45)" : "#3a3f48";
  c.beginPath();
  const ax = Math.round(X.sx(0)) + 0.5;
  const ay = Math.round(X.sy(0)) + 0.5;
  c.moveTo(ax, 0);
  c.lineTo(ax, h);
  c.moveTo(0, ay);
  c.lineTo(w, ay);
  c.stroke();
  c.font = `11px ${FONT.mono}`;
  c.fillStyle = o.onImage ? "rgba(255,255,255,0.85)" : t.faint;
  c.strokeStyle = o.onImage ? "rgba(8,9,11,0.75)" : t.ground;
  c.lineWidth = 3;
  const lx = Math.min(Math.max(ax + 4, 4), w - 40);
  const ly = Math.min(Math.max(ay + 13, 14), h - 4);
  c.textAlign = "center";
  for (let x = Math.ceil(X.x0 / step) * step; x <= X.x1; x += step) {
    if (Math.abs(x) < step / 2) continue;
    const s = fmtTick(x, step);
    c.strokeText(s, X.sx(x), ly);
    c.fillText(s, X.sx(x), ly);
  }
  c.textAlign = "left";
  for (let y = Math.ceil(X.y0 / step) * step; y <= X.y1; y += step) {
    if (Math.abs(y) < step / 2) continue;
    const s = fmtTick(y, step) + (o.ySuffix ?? "");
    c.strokeText(s, lx, X.sy(y) + 4);
    c.fillText(s, lx, X.sy(y) + 4);
  }
  c.restore();
}

function fmtTick(v: number, step: number): string {
  const d = Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
  return v.toFixed(d).replace("-", "−");
}

// ── numbers ──────────────────────────────────────────────────────────────────

/** A readable number: 4–6 significant figures, trailing zeros trimmed, true minus sign. */
export function fmt(x: number, sig = 5): string {
  if (!Number.isFinite(x)) return Number.isNaN(x) ? "NaN" : x > 0 ? "∞" : "−∞";
  if (Math.abs(x) < 1e-12) return "0";
  const a = Math.abs(x);
  let s: string;
  if (a >= 1e6 || a < 1e-4) s = x.toExponential(sig - 1).replace(/\.?0+e/, "e");
  else {
    s = x.toPrecision(sig);
    if (s.includes(".")) s = s.replace(/0+$/, "").replace(/\.$/, "");
  }
  return s.replace("-", "−");
}

/** Is the number (numerically) an integer? */
export const isInt = (x: number) => Math.abs(x - Math.round(x)) < 1e-9;

/** `0.31 + 0.12i` */
export function fmtC(re: number, im: number, sig = 4): string {
  const tiny = (v: number) => Math.abs(v) < 1e-10 * Math.max(1, Math.abs(re), Math.abs(im));
  if (tiny(im)) return fmt(re, sig);
  const ims0 = fmt(Math.abs(im), sig);
  const ims = ims0 === "1" ? "" : ims0;
  if (tiny(re)) return `${im < 0 ? "−" : ""}${ims}i`;
  return `${fmt(re, sig)} ${im < 0 ? "−" : "+"} ${ims}i`;
}

/** Whether an exact value can be shown without ≈ (integer or short decimal). */
export const exactish = (x: number) => isInt(x * 1000);

// ── maths text ───────────────────────────────────────────────────────────────

/**
 * Draw a label in the maths font with latin letters italic and everything else upright
 * (`sr²`, `(1 2 3)`, `⟨r, s⟩ ≅ Z₄`). Returns the drawn width.
 */
export function mathText(
  c: CanvasRenderingContext2D,
  s: string,
  x: number,
  y: number,
  size: number,
  o: { align?: "left" | "center" | "right"; halo?: string; measure?: boolean; weight?: number } = {},
): number {
  const runs: { t: string; it: boolean }[] = [];
  // a run of letters is italic unless it is a known function / group name
  const re = /([A-Za-z]+)|([^A-Za-z]+)/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(s))) {
    if (m[1]) {
      const word = m[1];
      const upright = word.length > 1 && /^(Z|S|A|D|Q|C|GL|SL|PSL|Dic|SD|QD|M|F|V|det|tr|id)$/.test(word);
      const groupName = /^[ZSADQCVF]$/.test(word) && /^[₀-₉0-9]/.test(s.slice(re.lastIndex));
      runs.push({ t: word, it: !(upright || groupName) });
    } else runs.push({ t: m[2], it: false });
  }
  const w8 = o.weight ? `${o.weight} ` : "";
  const fonts = runs.map((r) => `${r.it ? "italic " : ""}${w8}${size}px ${FONT.math}`);
  let total = 0;
  const widths = runs.map((r, i) => {
    c.font = fonts[i];
    const ww = c.measureText(r.t).width + (r.it ? size * 0.04 : 0);
    total += ww;
    return ww;
  });
  if (o.measure) return total;
  let at = o.align === "center" ? x - total / 2 : o.align === "right" ? x - total : x;
  c.save();
  c.textAlign = "left";
  runs.forEach((r, i) => {
    c.font = fonts[i];
    if (o.halo) {
      c.strokeStyle = o.halo;
      c.lineWidth = 4;
      c.lineJoin = "round";
      c.strokeText(r.t, at, y);
    }
    c.fillText(r.t, at, y);
    at += widths[i];
  });
  c.restore();
  return total;
}

/** An arrow from (x0,y0) to (x1,y1) with a filled head. */
export function arrow(c: CanvasRenderingContext2D, x0: number, y0: number, x1: number, y1: number, head = 8) {
  const a = Math.atan2(y1 - y0, x1 - x0);
  const len = Math.hypot(x1 - x0, y1 - y0);
  const hh = Math.min(head, len * 0.5);
  c.beginPath();
  c.moveTo(x0, y0);
  c.lineTo(x1 - Math.cos(a) * hh * 0.8, y1 - Math.sin(a) * hh * 0.8);
  c.stroke();
  c.beginPath();
  c.moveTo(x1, y1);
  c.lineTo(x1 - hh * Math.cos(a - 0.42), y1 - hh * Math.sin(a - 0.42));
  c.lineTo(x1 - hh * Math.cos(a + 0.42), y1 - hh * Math.sin(a + 0.42));
  c.closePath();
  c.fill();
}

/** The nearest item in the direction of an arrow key (for keyboard navigation). */
export function nearestInDirection(from: [number, number], pts: [number, number][], key: string, skip: number): number {
  const d = { ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[key];
  if (!d) return -1;
  let best = -1;
  let bs = Infinity;
  pts.forEach((p, i) => {
    if (i === skip) return;
    const dx = p[0] - from[0];
    const dy = p[1] - from[1];
    const along = dx * d[0] + dy * d[1];
    if (along <= 0.5) return;
    const across = Math.abs(dx * d[1] - dy * d[0]);
    const s = along + 2.2 * across;
    if (s < bs) {
      bs = s;
      best = i;
    }
  });
  return best;
}
