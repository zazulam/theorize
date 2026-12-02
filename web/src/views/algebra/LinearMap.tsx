// A 2×2 or 3×3 real matrix as a map of the plane / space: the grid, unit square (cube)
// and unit circle (sphere) before → after, the images of the basis vectors, eigenlines
// when the eigenvalues are real, and det as signed area (volume). The "morph" slider
// (state.t) animates I → A along (1 − t)·I + t·A.

import { Pause, Play } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { SelectedItem, ViewProps } from "../types";
import { alpha, arrow, attachPanZoom, drawAxes, FONT, fmt, local, mathText, T, useCanvas, xform, type Cam } from "./common";
import { useMatrix } from "./matrix";
import { sub } from "./Spectrum";
import { Frame, LegendRow, Swatch } from "./ui";

type V = number[];

interface EigenLine {
  value: number;
  dir: V; // unit
}

const reduced = () => typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;

function mul(A: number[], n: number, v: V): V {
  const out = new Array(n).fill(0);
  for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) out[i] += A[i * n + j] * v[j];
  return out;
}
function morph(A: number[], n: number, t: number): number[] {
  return A.map((a, k) => (Math.floor(k / n) === k % n ? 1 - t : 0) + t * a);
}
function det(A: number[], n: number): number {
  if (n === 2) return A[0] * A[3] - A[1] * A[2];
  return A[0] * (A[4] * A[8] - A[5] * A[7]) - A[1] * (A[3] * A[8] - A[5] * A[6]) + A[2] * (A[3] * A[7] - A[4] * A[6]);
}

/** Real eigenlines of a 2×2 matrix. */
function eigen2(A: number[]): { lines: EigenLine[]; complex: [number, number] | null } {
  const [a, b, c, d] = A;
  const tr = a + d;
  const dt = a * d - b * c;
  const disc = tr * tr - 4 * dt;
  if (disc < -1e-12) return { lines: [], complex: [tr / 2, Math.sqrt(-disc) / 2] };
  const s = Math.sqrt(Math.max(0, disc));
  const vals = s < 1e-12 ? [tr / 2] : [(tr + s) / 2, (tr - s) / 2];
  const lines: EigenLine[] = [];
  for (const l of vals) {
    // (A − λI)v = 0
    const cands: V[] = [
      [b, l - a],
      [l - d, c],
    ];
    const v = cands.sort((x, y) => Math.hypot(y[0], y[1]) - Math.hypot(x[0], x[1]))[0];
    const m = Math.hypot(v[0], v[1]);
    if (m < 1e-12) {
      // A = λI: every direction; show the axes
      lines.push({ value: l, dir: [1, 0] }, { value: l, dir: [0, 1] });
      continue;
    }
    lines.push({ value: l, dir: [v[0] / m, v[1] / m] });
  }
  return { lines, complex: null };
}

export function LinearMapView(p: ViewProps) {
  const { width: w, height: h } = p;
  const mx = useMatrix(p.object, p.source);
  const n = mx.rows === mx.cols && (mx.rows === 2 || mx.rows === 3) ? mx.rows : 0;
  const A = mx.a;
  const name = p.object.name;
  const mode = (p.state.mode as string) ?? "Grid";
  const showGrid = mode !== "Eigen";
  const showEigen = mode !== "Grid";
  const tState = typeof p.state.t === "number" ? (p.state.t as number) : 1;
  const tRef = useRef(tState);
  const [playing, setPlaying] = useState(false);
  if (!playing) tRef.current = tState;

  const eig = useMemo<{ lines: EigenLine[]; complex: [number, number] | null }>(() => {
    if (!A || !n) return { lines: [], complex: null };
    if (n === 2) return eigen2(A);
    const groups = (mx.analysis?.eigen?.groups ?? []) as { value: number; line: V | null; plane_normal: V | null }[];
    const lines = groups.filter((g) => g.line).map((g) => ({ value: g.value, dir: g.line! }));
    const cx = mx.analysis?.eigen?.complex;
    return { lines, complex: Array.isArray(cx) ? (cx as [number, number]) : cx && typeof cx === "object" && "re" in cx ? [cx.re, cx.im] : null };
  }, [A, n, mx.analysis]);

  const D = A && n ? det(A, n) : NaN;
  const reach = useMemo(() => {
    if (!A || !n) return 1.5;
    let r = 1.4;
    const corners = n === 2 ? [[1, 0], [0, 1]] : [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
    for (const v of corners) r = Math.max(r, Math.hypot(...mul(A, n, v)));
    r = Math.max(r, 0.75 * Math.hypot(...mul(A, n, n === 2 ? [1, 1] : [1, 1, 1])));
    return r;
  }, [A, n]);

  // ── 2D camera / 3D orbit ───────────────────────────────────────────────
  const fit = (): Cam => ({ cx: 0, cy: 0, span: 2 * reach * 1.25 });
  const cam = useRef<Cam>(fit());
  const camKey = useRef("");
  if (camKey.current !== `${reach}`) {
    camKey.current = `${reach}`;
    cam.current = fit();
  }
  const orbit = useRef({ yaw: -0.65, pitch: 0.42, zoom: 1 });
  const hover = useRef<string | null>(null);
  const sel = (p.state.selection as { item?: string } | undefined)?.item ?? null;

  const t3 = T();
  const basisCols = [t3.s1, t3.s2, t3.cat[2]];

  // projection for 3D
  const proj = (v: V) => {
    const { yaw, pitch, zoom } = orbit.current;
    const k = (Math.min(w, h) / (2 * reach * 1.35)) * zoom;
    const [x, y, z] = v;
    const x1 = x * Math.cos(yaw) - y * Math.sin(yaw);
    const y1 = x * Math.sin(yaw) + y * Math.cos(yaw);
    const z2 = z * Math.cos(pitch) - y1 * Math.sin(pitch);
    const d2 = y1 * Math.cos(pitch) + z * Math.sin(pitch);
    return { x: w / 2 + x1 * k, y: h / 2 + 10 - z2 * k, d: d2 };
  };

  /** Clickable things, in screen space (rebuilt each frame). */
  const targets = useRef<{ id: string; x0: number; y0: number; x1: number; y1: number; poly?: [number, number][] }[]>([]);

  const draw2 = (c: CanvasRenderingContext2D) => {
    const t = T();
    const X = xform(cam.current, w, h);
    drawAxes(c, X, w, h, { grid: true });
    if (!A) return;
    const M = morph(A, 2, tRef.current);
    const P = (v: V): [number, number] => {
      const q = mul(M, 2, v);
      return [X.sx(q[0]), X.sy(q[1])];
    };
    const tg: typeof targets.current = [];
    // transformed grid
    if (showGrid) {
      // the image of the grid on [−N, N]²: a finite lattice reads better than a
      // view-filling one when the map is close to singular
      const N = 4;
      c.lineWidth = 1;
      for (let k = -N; k <= N; k++) {
        c.strokeStyle = k === 0 ? alpha(t.accent, 0.8) : alpha(t.accent, 0.3);
        c.lineWidth = k === 0 ? 1.5 : 1;
        c.beginPath();
        let a = P([k, -N]);
        let b = P([k, N]);
        c.moveTo(a[0], a[1]);
        c.lineTo(b[0], b[1]);
        a = P([-N, k]);
        b = P([N, k]);
        c.moveTo(a[0], a[1]);
        c.lineTo(b[0], b[1]);
        c.stroke();
      }
      // unit square → parallelogram, det as area
      const sq = [P([0, 0]), P([1, 0]), P([1, 1]), P([0, 1])];
      const dNow = det(M, 2);
      c.beginPath();
      sq.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y)));
      c.closePath();
      const on = sel === "det" || hover.current === "det";
      c.fillStyle = alpha(dNow < 0 ? t.fail : t.warn, on ? 0.3 : 0.18);
      c.fill();
      c.strokeStyle = alpha(dNow < 0 ? t.fail : t.warn, 0.9);
      c.lineWidth = on ? 2 : 1.25;
      c.stroke();
      if (dNow < 0) {
        // hatch: orientation reversed (not colour alone)
        c.save();
        c.clip();
        c.strokeStyle = alpha(t.fail, 0.35);
        c.lineWidth = 1;
        const xs = sq.map((q) => q[0]);
        const ys = sq.map((q) => q[1]);
        const x0 = Math.min(...xs);
        const x1 = Math.max(...xs);
        const y0 = Math.min(...ys);
        const y1 = Math.max(...ys);
        c.beginPath();
        for (let x = x0 - (y1 - y0); x < x1; x += 7) {
          c.moveTo(x, y1);
          c.lineTo(x + (y1 - y0), y0);
        }
        c.stroke();
        c.restore();
      }
      const ctr = P([0.5, 0.5]);
      const area = Math.abs((sq[2][0] - sq[0][0]) * (sq[3][1] - sq[1][1]) - (sq[3][0] - sq[1][0]) * (sq[2][1] - sq[0][1])) / 2;
      if (area > 900) {
        c.font = `12px ${FONT.mono}`;
        c.textAlign = "center";
        c.fillStyle = t.ink;
        c.strokeStyle = t.deep;
        c.lineWidth = 3;
        const s = `det = ${fmt(dNow, 4)}`;
        c.strokeText(s, ctr[0], ctr[1] + 4);
        c.fillText(s, ctr[0], ctr[1] + 4);
      }
      tg.push({ id: "det", x0: 0, y0: 0, x1: 0, y1: 0, poly: sq });
    }
    // unit circle → ellipse
    if (showEigen) {
      c.setLineDash([4, 4]);
      c.strokeStyle = alpha(t.ink, 0.35);
      c.lineWidth = 1;
      c.beginPath();
      c.arc(X.sx(0), X.sy(0), X.k, 0, Math.PI * 2);
      c.stroke();
      c.setLineDash([]);
      c.strokeStyle = alpha(t.ink, 0.85);
      c.lineWidth = 1.5;
      c.beginPath();
      for (let k = 0; k <= 96; k++) {
        const a = (2 * Math.PI * k) / 96;
        const [x, y] = P([Math.cos(a), Math.sin(a)]);
        if (k) c.lineTo(x, y);
        else c.moveTo(x, y);
      }
      c.stroke();
      // eigenlines and eigenvectors
      eig.lines.forEach((l, i) => {
        const id = `eig${i}`;
        const on = sel === id || hover.current === id;
        const L = 4 * reach;
        c.setLineDash([7, 5]);
        c.strokeStyle = alpha(t.pass, 0.55);
        c.lineWidth = 1.25;
        c.beginPath();
        c.moveTo(X.sx(-L * l.dir[0]), X.sy(-L * l.dir[1]));
        c.lineTo(X.sx(L * l.dir[0]), X.sy(L * l.dir[1]));
        c.stroke();
        c.setLineDash([]);
        const tip = P(l.dir);
        c.strokeStyle = t.pass;
        c.fillStyle = t.pass;
        c.lineWidth = on ? 3 : 2.25;
        arrow(c, X.sx(0), X.sy(0), tip[0], tip[1], 10);
        if (on) {
          c.beginPath();
          c.arc(tip[0], tip[1], 9, 0, Math.PI * 2);
          c.strokeStyle = t.accent;
          c.lineWidth = 2;
          c.stroke();
        }
        c.fillStyle = t.pass;
        mathText(c, `λ${sub(i + 1)} = ${fmt(l.value, 4)}`, tip[0] + 8, tip[1] + (tip[1] > X.sy(0) ? 16 : -8), 13, { halo: t.deep });
        tg.push({ id, x0: tip[0] - 10, y0: tip[1] - 10, x1: tip[0] + 10, y1: tip[1] + 10 });
      });
    }
    // basis images
    ([[1, 0], [0, 1]] as V[]).forEach((e, i) => {
      const id = `col${i}`;
      const on = sel === id || hover.current === id;
      const tip = P(e);
      c.strokeStyle = basisCols[i];
      c.fillStyle = basisCols[i];
      c.lineWidth = on ? 3.25 : 2.5;
      arrow(c, X.sx(0), X.sy(0), tip[0], tip[1], 11);
      if (on) {
        c.beginPath();
        c.arc(tip[0], tip[1], 9, 0, Math.PI * 2);
        c.strokeStyle = t.accent;
        c.lineWidth = 2;
        c.stroke();
      }
      const lab = tRef.current >= 0.999 ? `${name}e${sub(i + 1)}` : `e${sub(i + 1)}′`;
      const dx = tip[0] - X.sx(0);
      const dy = tip[1] - X.sy(0);
      const m = Math.hypot(dx, dy) || 1;
      c.fillStyle = basisCols[i];
      mathText(c, lab, tip[0] + (dx / m) * 12 - 8, tip[1] + (dy / m) * 12 + 5, 14, { halo: t.deep });
      tg.push({ id, x0: tip[0] - 11, y0: tip[1] - 11, x1: tip[0] + 11, y1: tip[1] + 11 });
    });
    targets.current = tg;
  };

  const draw3 = (c: CanvasRenderingContext2D) => {
    const t = T();
    if (!A) return;
    const M = morph(A, 3, tRef.current);
    const S = (v: V) => proj(v);
    const tg: typeof targets.current = [];
    const L = reach * 1.15;
    // axes
    const axl = ["x", "y", "z"];
    for (let i = 0; i < 3; i++) {
      const e = [0, 0, 0];
      e[i] = L;
      const a = S(e.map((x) => -x));
      const b = S(e);
      c.strokeStyle = "#3a3f48";
      c.lineWidth = 1;
      c.beginPath();
      c.moveTo(a.x, a.y);
      c.lineTo(b.x, b.y);
      c.stroke();
      c.fillStyle = t.faint;
      mathText(c, axl[i], b.x + 4, b.y - 4, 13);
    }
    // a faint grid on the plane z = 0
    c.strokeStyle = alpha(t.rule, 0.8);
    c.beginPath();
    const G = Math.min(4, Math.ceil(L));
    for (let k = -G; k <= G; k++) {
      let a = S([k, -G, 0]);
      let b = S([k, G, 0]);
      c.moveTo(a.x, a.y);
      c.lineTo(b.x, b.y);
      a = S([-G, k, 0]);
      b = S([G, k, 0]);
      c.moveTo(a.x, a.y);
      c.lineTo(b.x, b.y);
    }
    c.stroke();
    const cube: V[] = [];
    for (let k = 0; k < 8; k++) cube.push([k & 1, (k >> 1) & 1, (k >> 2) & 1]);
    const edges: [number, number][] = [];
    for (let a = 0; a < 8; a++) for (let b = a + 1; b < 8; b++) if ([1, 2, 4].includes(a ^ b)) edges.push([a, b]);
    // original cube, dashed
    c.setLineDash([3, 4]);
    c.strokeStyle = alpha(t.ink, 0.3);
    c.beginPath();
    for (const [a, b] of edges) {
      const p0 = S(cube[a]);
      const p1 = S(cube[b]);
      c.moveTo(p0.x, p0.y);
      c.lineTo(p1.x, p1.y);
    }
    c.stroke();
    c.setLineDash([]);
    const dNow = det(M, 3);
    if (showGrid) {
      const img = cube.map((v) => S(mul(M, 3, v)));
      const faces = [
        [0, 1, 3, 2],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 3, 7, 5],
      ].sort((f, g) => g.reduce((s, k) => s + img[k].d, 0) - f.reduce((s, k) => s + img[k].d, 0));
      const on = sel === "det" || hover.current === "det";
      const col = dNow < 0 ? t.fail : t.warn;
      for (const f of faces) {
        c.beginPath();
        f.forEach((k, i) => (i ? c.lineTo(img[k].x, img[k].y) : c.moveTo(img[k].x, img[k].y)));
        c.closePath();
        c.fillStyle = alpha(col, on ? 0.13 : 0.07);
        c.fill();
      }
      c.strokeStyle = alpha(col, 0.85);
      c.lineWidth = on ? 1.75 : 1.2;
      c.beginPath();
      for (const [a, b] of edges) {
        c.moveTo(img[a].x, img[a].y);
        c.lineTo(img[b].x, img[b].y);
      }
      c.stroke();
      const hull = img.map((q) => [q.x, q.y] as [number, number]);
      tg.push({ id: "det", x0: Math.min(...hull.map((q) => q[0])), y0: Math.min(...hull.map((q) => q[1])), x1: Math.max(...hull.map((q) => q[0])), y1: Math.max(...hull.map((q) => q[1])) });
    }
    if (showEigen) {
      // unit sphere's great circles, mapped
      c.strokeStyle = alpha(t.ink, 0.55);
      c.lineWidth = 1.1;
      for (let ax = 0; ax < 3; ax++) {
        c.beginPath();
        for (let k = 0; k <= 72; k++) {
          const a = (2 * Math.PI * k) / 72;
          const v = [0, 0, 0];
          v[(ax + 1) % 3] = Math.cos(a);
          v[(ax + 2) % 3] = Math.sin(a);
          const q = S(mul(M, 3, v));
          if (k) c.lineTo(q.x, q.y);
          else c.moveTo(q.x, q.y);
        }
        c.stroke();
      }
      eig.lines.forEach((l, i) => {
        const id = `eig${i}`;
        const on = sel === id || hover.current === id;
        const a = S(l.dir.map((x) => -x * L * 1.4));
        const b = S(l.dir.map((x) => x * L * 1.4));
        c.setLineDash([7, 5]);
        c.strokeStyle = alpha(t.pass, 0.55);
        c.lineWidth = 1.25;
        c.beginPath();
        c.moveTo(a.x, a.y);
        c.lineTo(b.x, b.y);
        c.stroke();
        c.setLineDash([]);
        const o = S([0, 0, 0]);
        const tip = S(mul(M, 3, l.dir));
        c.strokeStyle = t.pass;
        c.fillStyle = t.pass;
        c.lineWidth = on ? 3 : 2.25;
        arrow(c, o.x, o.y, tip.x, tip.y, 10);
        c.fillStyle = t.pass;
        mathText(c, `λ${sub(i + 1)} = ${fmt(l.value, 4)}`, tip.x + 8, tip.y - 8, 13, { halo: t.deep });
        tg.push({ id, x0: tip.x - 10, y0: tip.y - 10, x1: tip.x + 10, y1: tip.y + 10 });
      });
    }
    const o = S([0, 0, 0]);
    ([[1, 0, 0], [0, 1, 0], [0, 0, 1]] as V[]).forEach((e, i) => {
      const id = `col${i}`;
      const on = sel === id || hover.current === id;
      const tip = S(mul(M, 3, e));
      c.strokeStyle = basisCols[i];
      c.fillStyle = basisCols[i];
      c.lineWidth = on ? 3.25 : 2.5;
      arrow(c, o.x, o.y, tip.x, tip.y, 11);
      if (on) {
        c.beginPath();
        c.arc(tip.x, tip.y, 9, 0, Math.PI * 2);
        c.strokeStyle = t.accent;
        c.lineWidth = 2;
        c.stroke();
      }
      c.fillStyle = basisCols[i];
      mathText(c, tRef.current >= 0.999 ? `${name}e${sub(i + 1)}` : `e${sub(i + 1)}′`, tip.x + 6, tip.y - 6, 14, { halo: t.deep });
      tg.push({ id, x0: tip.x - 11, y0: tip.y - 11, x1: tip.x + 11, y1: tip.y + 11 });
    });
    targets.current = tg;
  };

  const { ref, redraw } = useCanvas(w, h, (c) => {
    c.fillStyle = T().deep;
    c.fillRect(0, 0, w, h);
    if (n === 2) draw2(c);
    else if (n === 3) draw3(c);
  });

  const inPoly = (x: number, y: number, poly: [number, number][]) => {
    let inside = false;
    for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
      const [xi, yi] = poly[i];
      const [xj, yj] = poly[j];
      if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
    }
    return inside;
  };
  const hit = (x: number, y: number): string | null => {
    for (const tg of targets.current) if (!tg.poly && x >= tg.x0 && x <= tg.x1 && y >= tg.y0 && y <= tg.y1) return tg.id;
    for (const tg of targets.current) if (tg.poly ? inPoly(x, y, tg.poly) : n === 3 && tg.id === "det" && x >= tg.x0 && x <= tg.x1 && y >= tg.y0 && y <= tg.y1) return tg.id;
    return null;
  };

  const item = (id: string): SelectedItem | null => {
    if (!A || !n) return null;
    const desc = typeof mx.analysis?.description === "string" ? mx.analysis.description : null;
    if (id === "det")
      return {
        kind: "determinant",
        title: `det ${name} = ${fmt(D, 6)}`,
        facts: [
          { label: "det", value: fmt(D, 8), approx: !Number.isInteger(D) },
          { label: n === 2 ? "area scale" : "volume scale", value: fmt(Math.abs(D), 6) },
          { label: "orientation", value: D < 0 ? "reversed" : D === 0 ? "collapses" : "preserved" },
          { label: "trace", value: fmt(n === 2 ? A[0] + A[3] : A[0] + A[4] + A[8], 8) },
          ...(desc ? [{ label: "what it does", value: desc }] : []),
        ],
      };
    if (id.startsWith("col")) {
      const i = +id.slice(3);
      const col = Array.from({ length: n }, (_, r) => A[r * n + i]);
      return {
        kind: "column",
        title: `${name}e${sub(i + 1)} (column ${i + 1})`,
        facts: [
          { label: `${name}e${sub(i + 1)}`, value: `(${col.map((x) => fmt(x, 6)).join(", ")})` },
          { label: "length", value: fmt(Math.hypot(...col), 6), approx: true },
        ],
      };
    }
    if (id.startsWith("eig")) {
      const i = +id.slice(3);
      const l = eig.lines[i];
      return {
        kind: "eigenpair",
        title: `Eigenpair λ${sub(i + 1)} of ${name}`,
        facts: [
          { label: "λ", value: fmt(l.value, 8), approx: !Number.isInteger(l.value) },
          { label: "eigenvector v", value: `(${l.dir.map((x) => fmt(x, 5)).join(", ")})`, approx: true },
          { label: `${name}v = λv`, value: l.value > 0 ? (l.value > 1 ? "stretches" : l.value < 1 ? "shrinks" : "fixes") + " the line" : l.value < 0 ? "flips the line" : "collapses the line" },
        ],
        data: { value: l.value, vector: l.dir },
      };
    }
    return null;
  };

  const live = useRef({ p, hit, item, n, fit });
  live.current = { p, hit, item, n, fit };

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    let off = () => {};
    let rot: { x: number; y: number; yaw: number; pitch: number } | null = null;
    const isDim3 = live.current.n === 3;
    if (!isDim3)
      off = attachPanZoom(el, {
        cam,
        size: () => ({ w: live.current.p.width, h: live.current.p.height }),
        onChange: redraw,
        onEnd: () => {},
        reset: () => live.current.fit(),
        shouldPan: (x, y) => live.current.hit(x, y) === null,
      });
    const down = (e: PointerEvent) => {
      if (!isDim3 || e.button !== 0) return;
      rot = { x: e.clientX, y: e.clientY, ...orbit.current };
    };
    const move = (e: PointerEvent) => {
      if (rot) {
        orbit.current = {
          ...orbit.current,
          yaw: rot.yaw + (e.clientX - rot.x) * 0.01,
          pitch: Math.max(-1.5, Math.min(1.5, rot.pitch + (e.clientY - rot.y) * 0.01)),
        };
        redraw();
        return;
      }
      const id = live.current.hit(...local(e, el));
      if (id !== hover.current) {
        hover.current = id;
        el.style.cursor = id ? "pointer" : isDim3 ? "grab" : "";
        const it = id ? live.current.item(id) : null;
        live.current.p.setCursor(it ? `${it.title}` : null);
        redraw();
      }
    };
    const up = () => (rot = null);
    const wheel = (e: WheelEvent) => {
      if (!isDim3) return;
      e.preventDefault();
      orbit.current = { ...orbit.current, zoom: Math.max(0.2, Math.min(8, orbit.current.zoom * Math.exp(-e.deltaY * 0.0015))) };
      redraw();
    };
    const dbl = () => {
      if (!isDim3) return;
      orbit.current = { yaw: -0.65, pitch: 0.42, zoom: 1 };
      redraw();
    };
    const leave = () => {
      hover.current = null;
      live.current.p.setCursor(null);
      redraw();
    };
    el.addEventListener("pointerdown", down);
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    el.addEventListener("wheel", wheel, { passive: false });
    el.addEventListener("dblclick", dbl);
    el.addEventListener("pointerleave", leave);
    return () => {
      off();
      el.removeEventListener("pointerdown", down);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      el.removeEventListener("wheel", wheel);
      el.removeEventListener("dblclick", dbl);
      el.removeEventListener("pointerleave", leave);
    };
  }, [redraw, ref, n]);

  const choose = (id: string | null) => {
    if (!id) return;
    if (id === sel) {
      p.setState({ selection: undefined });
      p.select(null);
      return;
    }
    p.setState({ selection: { item: id } });
    p.select(item(id));
  };
  const order = useMemo(() => ["col0", "col1", ...(n === 3 ? ["col2"] : []), ...eig.lines.map((_, i) => `eig${i}`), "det"], [n, eig.lines]);
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      p.setState({ selection: undefined });
      p.select(null);
      return;
    }
    const k = sel ? order.indexOf(sel) : -1;
    if (e.key === "ArrowRight" || e.key === "ArrowDown" || e.key === "ArrowLeft" || e.key === "ArrowUp") {
      e.preventDefault();
      const d = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : -1;
      choose(order[(k + d + order.length) % order.length]);
    } else if (e.key === " " && !e.repeat) {
      e.preventDefault();
      toggle();
    }
  };

  // ── morph animation (no React renders per frame) ───────────────────────
  const slider = useRef<HTMLInputElement>(null);
  const readout = useRef<HTMLSpanElement>(null);
  const anim = useRef(0);
  const syncUi = () => {
    if (slider.current) slider.current.value = String(tRef.current);
    if (readout.current) readout.current.textContent = `t = ${tRef.current.toFixed(2)}`;
  };
  const stop = () => {
    cancelAnimationFrame(anim.current);
    anim.current = 0;
    setPlaying(false);
    p.setState({ t: Math.round(tRef.current * 1000) / 1000 });
  };
  const toggle = () => {
    if (anim.current) return stop();
    if (reduced()) {
      tRef.current = tRef.current >= 1 ? 0 : 1;
      p.setState({ t: tRef.current });
      return;
    }
    if (tRef.current >= 0.999) tRef.current = 0;
    setPlaying(true);
    let last = performance.now();
    const step = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      tRef.current = Math.min(1, tRef.current + dt / 2.2);
      syncUi();
      redraw();
      if (tRef.current >= 1) {
        anim.current = 0;
        setPlaying(false);
        p.setState({ t: 1 });
        return;
      }
      anim.current = requestAnimationFrame(step);
    };
    anim.current = requestAnimationFrame(step);
  };
  useEffect(() => () => cancelAnimationFrame(anim.current), []);
  // the slider is uncontrolled while dragging; commit t to the view state on release
  useEffect(() => {
    if (!anim.current) syncUi();
  });
  useEffect(() => {
    const el = slider.current;
    if (!el) return;
    const commit = () => live.current.p.setState({ t: Number(el.value) });
    el.addEventListener("change", commit);
    return () => el.removeEventListener("change", commit);
  }, []);

  const t = T();
  const summary = A
    ? `Linear map ${name} (${n}×${n}) at t = ${tState.toFixed(2)}: det ${fmt(D, 4)}` +
      (eig.lines.length ? `, real eigenvalues ${eig.lines.map((l) => fmt(l.value, 4)).join(", ")}` : "") +
      (eig.complex ? `, complex eigenvalues ${fmt(eig.complex[0], 4)} ± ${fmt(Math.abs(eig.complex[1]), 4)}i` : "") +
      (typeof mx.analysis?.description === "string" ? `. ${mx.analysis.description}.` : ".")
    : "Linear map (loading).";
  return (
    <Frame busy={mx.busy} error={mx.error} summary={summary} empty={!n && !mx.busy ? "The linear-map view draws 2×2 and 3×3 matrices; use the matrix view." : null}>
      <canvas
        ref={ref}
        className="alg-canvas"
        tabIndex={0}
        onKeyDown={onKey}
        onClick={(e) => choose(hit(...local(e, e.currentTarget)))}
        aria-label={summary}
        role="img"
        style={n === 3 ? { cursor: "grab" } : undefined}
      />
      <div className="view-tools" style={{ alignItems: "center" }}>
        <button className="alg-tool" onClick={toggle} aria-label={playing ? "Pause morph" : "Play morph I → A"} title={`Morph I → ${name} (Space)`}>
          {playing ? <Pause size={13} /> : <Play size={13} />} Morph
        </button>
        <input
          ref={slider}
          className="alg-slider"
          type="range"
          min={0}
          max={1}
          step={0.01}
          defaultValue={tState}
          aria-label="Morph parameter t"
          onInput={(e) => {
            if (anim.current) stop();
            tRef.current = Number((e.target as HTMLInputElement).value);
            syncUi();
            redraw();
          }}
        />
        <span className="alg-readout" ref={readout}>
          t = {tState.toFixed(2)}
        </span>
      </div>
      {A && (
        <div className="view-legend alg-legend">
          {Array.from({ length: n }, (_, i) => (
            <LegendRow key={i}>
              <Swatch kind="arrow" colour={basisCols[i]} />
              <span className="math">
                <i>{name}e</i>
                {sub(i + 1)}
              </span>
            </LegendRow>
          ))}
          {showGrid && (
            <LegendRow>
              <Swatch kind="box" colour={D < 0 ? t.fail : t.warn} fill={alpha(D < 0 ? t.fail : t.warn, 0.25)} /> det {fmt(D, 4)}
              {D < 0 ? " (flips orientation)" : ""}
            </LegendRow>
          )}
          {showEigen && eig.lines.length > 0 && (
            <LegendRow>
              <Swatch kind="dashed" colour={t.pass} /> eigenline
            </LegendRow>
          )}
          {showEigen && eig.complex && <LegendRow>complex λ = {fmt(eig.complex[0], 3)} ± {fmt(Math.abs(eig.complex[1]), 3)}i</LegendRow>}
        </div>
      )}
    </Frame>
  );
}
