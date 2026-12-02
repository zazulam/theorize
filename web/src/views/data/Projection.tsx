// Projection: the rows of a data matrix (rows = samples) on their first principal
// components, in 2-D (pan / zoom) or 3-D (drag to rotate), coloured by label when the
// object has labels, with the explained variance beside it. Thousands of points draw to
// one canvas; hover and selection rings draw on a second one above it, and hit-testing
// goes through a screen-space grid rebuilt on each paint.

import { useEffect, useMemo, useRef } from "react";
import { array } from "../../engine/codec";
import { useQuery } from "../../engine/query";
import { alpha, attachPanZoom, drawAxes, FONT, fmt, local, nearestInDirection, oklchHex, T, useCanvas, xform, type Cam } from "../algebra/common";
import { Frame, Seg } from "../algebra/ui";
import { rampCss, rampGradient, robustRange } from "../dynamics/lib";
import type { Answer, SelectedItem, ViewProps } from "../types";
import { className, isDataset, readLabels, shapeOf, type Labels } from "./common";
import "./data.css";
import { useLayer } from "./layer";

interface Pca {
  k: number;
  n: number;
  d: number;
  coords: Float64Array;
  explained: number[];
  /** Fraction of the total variance for each of the first ≤ 10 components. */
  fracs: number[];
  variances: number[];
  mean: number[];
}

function readPca(a: Answer): Pca {
  const p = a.payload ?? {};
  const k = Number(p.k ?? 2);
  const n = Number(p.n ?? 0);
  const explained: number[] = (p.explained ?? []).map(Number);
  const variances: number[] = (p.variances ?? []).map(Number);
  const per = variances[0] > 0 && explained[0] > 0 ? explained[0] / variances[0] : 0;
  const fracs = per ? variances.map((v) => Math.max(0, v) * per) : explained;
  return { k, n, d: Number(p.d ?? 0), coords: array(p.coords, a.frames).slice(0, n * k), explained, fracs, variances, mean: (p.mean ?? []).map(Number) };
}

const pct = (f: number) => `${(100 * f).toFixed(f < 0.1 ? 1 : 0)}%`;
const CELL = 16;
const SLABS = 4;
const CONT_BINS = 24;

interface Rot {
  yaw: number;
  pitch: number;
  zoom: number;
}
const ROT0: Rot = { yaw: -0.55, pitch: 0.38, zoom: 1 };

export function ProjectionView(p: ViewProps) {
  const { width: w, height: h } = p;
  const name = p.object.name;
  const [rows, cols] = shapeOf(p.object);
  // 3-D needs three columns; until the k = 3 answer arrives the 2-D one stays drawn in 2-D
  const dim: 2 | 3 = p.state.dim === 3 && cols >= 3 ? 3 : 2;
  const scale = p.state.scale === true;
  const hidden = useMemo(() => new Set<number>((p.state.hidden as number[] | undefined) ?? []), [p.state.hidden]);
  const pcaQ = useQuery<Pca>(p.source, "project.pca", { k: dim, scale }, {}, readPca);
  const hasLabels = p.object.queries.includes("data.labels");
  const labQ = useQuery<Labels | null>(p.source, hasLabels ? "data.labels" : null, {}, {}, readLabels);
  const pca = pcaQ.data;
  const view3 = dim === 3 && (pca?.k ?? 0) >= 3;
  const labels = labQ.data && pca && labQ.data.values.length === pca.n ? labQ.data : null;
  const t = T();

  // colour of each row: palette index per row, and the rows of each palette entry
  const colour = useMemo(() => {
    const n = pca?.n ?? 0;
    const idx = new Uint16Array(n);
    let palette: string[] = [t.s2];
    let range: [number, number] = [0, 1];
    let counts: number[] = [n];
    if (labels?.kind === "classes") {
      const nc = labels.classes.length;
      palette = labels.classes.map((_, i) => (i < 8 ? t.cat[i] : oklchHex(0.78, 0.11, (360 * i) / nc + 20)));
      const at = new Map(labels.classes.map((c, i) => [c, i]));
      counts = new Array(nc).fill(0);
      for (let i = 0; i < n; i++) {
        const j = at.get(labels.values[i]) ?? 0;
        idx[i] = j;
        counts[j]++;
      }
    } else if (labels?.kind === "continuous") {
      range = robustRange(labels.values, 0.01);
      palette = Array.from({ length: CONT_BINS }, (_, b) => rampCss((b + 0.5) / CONT_BINS));
      const span = range[1] - range[0] || 1;
      for (let i = 0; i < n; i++) idx[i] = Math.max(0, Math.min(CONT_BINS - 1, Math.floor(((labels.values[i] - range[0]) / span) * CONT_BINS)));
      counts = [];
    }
    const members: number[][] = palette.map(() => []);
    for (let i = 0; i < n; i++) members[idx[i]].push(i);
    return { idx, palette, members, range, counts };
  }, [pca, labels, t]);

  const visible = (i: number) => !(labels?.kind === "classes" && hidden.has(labels.classes[colour.idx[i]]));
  const radius = (pca?.n ?? 0) > 5000 ? 1.6 : (pca?.n ?? 0) > 1500 ? 2.2 : (pca?.n ?? 0) > 400 ? 2.8 : 3.4;

  // ── cameras ────────────────────────────────────────────────────────────────
  const fit = (): Cam => {
    if (!pca || pca.k < 2) return { cx: 0, cy: 0, span: 4 };
    let x0 = Infinity,
      x1 = -Infinity,
      y0 = Infinity,
      y1 = -Infinity;
    for (let i = 0; i < pca.n; i++) {
      const x = pca.coords[i * pca.k];
      const y = pca.coords[i * pca.k + 1];
      if (x < x0) x0 = x;
      if (x > x1) x1 = x;
      if (y < y0) y0 = y;
      if (y > y1) y1 = y;
    }
    if (!Number.isFinite(x0)) return { cx: 0, cy: 0, span: 4 };
    // leave room for the tool strip above and the cards below
    const top = 44;
    const bottom = h > 260 ? 96 : 8;
    const m = Math.min(w, h);
    const span = Math.max(((x1 - x0) * m) / (w - 24), ((y1 - y0) * m) / Math.max(40, h - top - bottom), 1e-9) * 1.08;
    const k = m / span;
    return { cx: (x0 + x1) / 2, cy: (y0 + y1) / 2 - (bottom - top) / 2 / k, span };
  };
  const dataKey = `${p.source.version}|${scale}|${pca?.n}|${pca?.k}`;
  const cam = useRef<Cam>({ cx: 0, cy: 0, span: 4 });
  const camKey = useRef("");
  if (pca && pca.k >= 2 && camKey.current !== `${dataKey}|${w}x${h}`) {
    const saved = p.state.cam as (Cam & { key?: string }) | undefined;
    const fresh = camKey.current === "" && saved?.key === dataKey;
    camKey.current = `${dataKey}|${w}x${h}`;
    cam.current = fresh ? { cx: saved.cx, cy: saved.cy, span: saved.span } : fit();
  }
  const rot = useRef<Rot>({ ...ROT0, ...((p.state.rot as Rot | undefined) ?? {}) });
  // 3-D scale: the largest distance from the origin
  const R3 = useMemo(() => {
    if (!pca || pca.k < 3) return 1;
    let r = 0;
    for (let i = 0; i < pca.n; i++) r = Math.max(r, Math.hypot(pca.coords[i * 3], pca.coords[i * 3 + 1], pca.coords[i * 3 + 2]));
    return r || 1;
  }, [pca]);

  // screen positions of the last paint, and a grid over them for hit-testing
  const scr = useRef({ x: new Float32Array(0), y: new Float32Array(0), grid: new Map<number, number[]>(), cols: 1 });

  const project3 = (r: Rot) => {
    const cy = Math.cos(r.yaw),
      sy = Math.sin(r.yaw),
      cp = Math.cos(r.pitch),
      sp = Math.sin(r.pitch);
    const S = (r.zoom * Math.min(w, h - (h > 260 ? 60 : 0)) * 0.42) / R3;
    // centred between the tool strip and the cards
    const cy0 = h > 260 ? h / 2 - 26 : h / 2;
    return (x: number, y: number, z: number): [number, number, number] => {
      const x1 = x * cy - z * sy;
      const z1 = x * sy + z * cy;
      const y2 = y * cp - z1 * sp;
      const z2 = y * sp + z1 * cp;
      return [w / 2 + x1 * S, cy0 - y2 * S, z2 / R3];
    };
  };

  const base = useLayer(w, h, (c) => {
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!pca || pca.k < 2) return;
    const n = pca.n;
    const k = pca.k;
    const sx = new Float32Array(n);
    const sy = new Float32Array(n);
    const r = radius;
    if (!view3) {
      const X = xform(cam.current, w, h);
      drawAxes(c, X, w, h);
      for (let i = 0; i < n; i++) {
        sx[i] = X.sx(pca.coords[i * k]);
        sy[i] = X.sy(pca.coords[i * k + 1]);
      }
      c.globalAlpha = n > 3000 ? 0.7 : 0.88;
      colour.members.forEach((rows, g) => {
        c.fillStyle = colour.palette[g];
        c.beginPath();
        for (const i of rows) {
          if (!visible(i) || sx[i] < -r || sy[i] < -r || sx[i] > w + r || sy[i] > h + r) continue;
          c.moveTo(sx[i] + r, sy[i]);
          c.arc(sx[i], sy[i], r, 0, Math.PI * 2);
        }
        c.fill();
      });
      c.globalAlpha = 1;
      // axis titles
      c.font = `500 12px ${FONT.mono}`;
      c.fillStyle = t.ink2;
      c.strokeStyle = t.deep;
      c.lineWidth = 4;
      c.lineJoin = "round";
      const ay = Math.min(Math.max(X.sy(0) - 8, 16), h - 8);
      const ax = Math.min(Math.max(X.sx(0) + 8, 8), w - 120);
      const xl = `PC1 · ${pct(pca.explained[0] ?? 0)}`;
      const yl = `PC2 · ${pct(pca.explained[1] ?? 0)}`;
      c.textAlign = "right";
      c.strokeText(xl, w - 10, ay);
      c.fillText(xl, w - 10, ay);
      c.textAlign = "left";
      c.strokeText(yl, ax, 54);
      c.fillText(yl, ax, 54);
    } else {
      const P = project3(rot.current);
      // axes triad through the mean
      const L = R3 * 1.08;
      const ends: [number, number, number][] = [
        [L, 0, 0],
        [0, L, 0],
        [0, 0, L],
      ];
      c.lineWidth = 1;
      ends.forEach((e, a) => {
        const [x0, y0] = P(-e[0], -e[1], -e[2]);
        const [x1, y1] = P(e[0], e[1], e[2]);
        c.strokeStyle = alpha(t.ink, 0.22);
        c.beginPath();
        c.moveTo(x0, y0);
        c.lineTo(x1, y1);
        c.stroke();
        c.font = `500 12px ${FONT.mono}`;
        c.fillStyle = t.ink2;
        c.textAlign = "center";
        c.fillText(`PC${a + 1} · ${pct(pca.explained[a] ?? 0)}`, x1 + (x1 - w / 2 > 0 ? 6 : -6), y1 + (y1 - h / 2 > 0 ? 14 : -6));
      });
      const depth = new Float32Array(n);
      for (let i = 0; i < n; i++) {
        const q = P(pca.coords[i * 3], pca.coords[i * 3 + 1], pca.coords[i * 3 + 2]);
        sx[i] = q[0];
        sy[i] = q[1];
        depth[i] = q[2];
      }
      // back to front in a few depth slabs, batched by colour within each slab
      for (let s = 0; s < SLABS; s++) {
        const lo = -1 + (2 * s) / SLABS;
        const hi = s === SLABS - 1 ? 1.01 : -1 + (2 * (s + 1)) / SLABS;
        c.globalAlpha = 0.3 + (0.62 * (s + 0.5)) / SLABS;
        const rr = r * (0.75 + (0.5 * (s + 0.5)) / SLABS);
        colour.members.forEach((rows, g) => {
          c.fillStyle = colour.palette[g];
          c.beginPath();
          for (const i of rows) {
            if (!visible(i) || depth[i] < lo || depth[i] >= hi) continue;
            c.moveTo(sx[i] + rr, sy[i]);
            c.arc(sx[i], sy[i], rr, 0, Math.PI * 2);
          }
          c.fill();
        });
      }
      c.globalAlpha = 1;
    }
    // hit-test grid
    const gc = Math.ceil(w / CELL) + 1;
    const grid = new Map<number, number[]>();
    for (let i = 0; i < n; i++) {
      if (!visible(i) || sx[i] < 0 || sy[i] < 0 || sx[i] > w || sy[i] > h) continue;
      const key = Math.floor(sy[i] / CELL) * gc + Math.floor(sx[i] / CELL);
      const b = grid.get(key);
      if (b) b.push(i);
      else grid.set(key, [i]);
    }
    scr.current = { x: sx, y: sy, grid, cols: gc };
    over.redraw();
  }, [pca, colour, hidden, view3, radius, t]);

  const hover = useRef(-1);
  const selRow = typeof (p.state.selection as { row?: number } | undefined)?.row === "number" ? (p.state.selection as { row: number }).row : -1;
  const linkedRow = typeof (p.linked?.data as { row?: unknown } | undefined)?.row === "number" ? (p.linked!.data as { row: number }).row : -1;

  const over = useCanvas(w, h, (c) => {
    const S = scr.current;
    const ring = (i: number, col: string, rr: number, lw: number) => {
      if (i < 0 || i >= S.x.length) return;
      c.beginPath();
      c.arc(S.x[i], S.y[i], rr, 0, Math.PI * 2);
      c.strokeStyle = t.deep;
      c.lineWidth = lw + 2.5;
      c.stroke();
      c.strokeStyle = col;
      c.lineWidth = lw;
      c.stroke();
    };
    if (linkedRow >= 0 && linkedRow !== selRow) ring(linkedRow, alpha(t.accent, 0.7), 7, 1.5);
    ring(selRow, t.accent, 7, 2);
    if (hover.current >= 0 && hover.current !== selRow) ring(hover.current, alpha(t.ink, 0.85), 6, 1.5);
  });

  const hit = (x: number, y: number): number => {
    const S = scr.current;
    const cx = Math.floor(x / CELL);
    const cy = Math.floor(y / CELL);
    let best = -1;
    let bd = 8 * 8;
    for (let gy = cy - 1; gy <= cy + 1; gy++)
      for (let gx = cx - 1; gx <= cx + 1; gx++) {
        const b = S.grid.get(gy * S.cols + gx);
        if (!b) continue;
        for (const i of b) {
          const d = (S.x[i] - x) ** 2 + (S.y[i] - y) ** 2;
          if (d < bd) {
            bd = d;
            best = i;
          }
        }
      }
    return best;
  };

  // ── row facts ──────────────────────────────────────────────────────────────
  const entries = useRef<{ key: string; data: Float64Array | null } | null>(null);
  const rowValues = async (i: number): Promise<{ values: number[]; names: string[]; label: unknown } | null> => {
    const q = p.object.queries;
    if (isDataset(p.object) || q.includes("data.row")) {
      const a = await p.source.query("data.row", { index: i });
      return { values: (a.payload?.values ?? []).map(Number), names: (a.payload?.names ?? []).map(String), label: a.payload?.label };
    }
    if (q.includes("structure.entries") && rows * cols <= 4_000_000) {
      if (entries.current?.key !== p.source.version) {
        const a = await p.source.query("structure.entries");
        entries.current = { key: p.source.version, data: array(a.payload?.data, a.frames) };
      }
      const d = entries.current.data;
      if (!d || d.length < (i + 1) * cols) return null;
      return { values: Array.from(d.subarray(i * cols, Math.min((i + 1) * cols, i * cols + 200))), names: [], label: null };
    }
    return null;
  };

  const rowFacts = (i: number): SelectedItem["facts"] => {
    if (!pca) return [];
    const f: SelectedItem["facts"] = [];
    for (let a = 0; a < pca.k; a++) f.push({ label: `PC${a + 1}`, value: fmt(pca.coords[i * pca.k + a], 5), approx: true });
    if (labels) f.push({ label: labels.kind === "classes" ? "class" : "label", value: labels.kind === "classes" ? className(labels, labels.values[i]) : fmt(labels.values[i], 5) });
    return f;
  };

  const choose = (i: number) => {
    const L = live.current;
    if (i < 0) return;
    L.p.setState({ selection: { row: i } });
    const title = `Row ${i}`;
    const facts = L.rowFacts(i);
    L.p.select({ kind: "point", title, facts, data: { row: i } });
    L.rowValues(i)
      .then((r) => {
        if (!r || (live.current.p.state.selection as { row?: number } | undefined)?.row !== i) return;
        const more = [...facts];
        const mean = live.current.pca?.mean ?? [];
        if (mean.length === r.values.length && !live.current.scale) {
          const dist = Math.sqrt(r.values.reduce((s, v, j) => s + (v - mean[j]) ** 2, 0));
          more.push({ label: "‖x − x̄‖", value: fmt(dist, 5), approx: true });
        }
        if (r.names.length) r.values.slice(0, 8).forEach((v, j) => more.push({ label: r.names[j] ?? `x${j}`, value: fmt(v, 5), approx: true }));
        else if (r.values.length)
          more.push({ label: "x", value: `(${r.values.slice(0, 8).map((v) => fmt(v, 4)).join(", ")}${L.cols > 8 ? `, … ${L.cols} values` : ""})`, approx: true });
        live.current.p.select({ kind: "point", title, facts: more, data: { row: i, values: r.values } });
      })
      .catch(() => {});
  };

  const live = useRef({ p, hit, fit, choose, rowFacts, rowValues, name, cols, pca, scale, dataKey, view3, w, h });
  live.current = { p, hit, fit, choose, rowFacts, rowValues, name, cols, pca, scale, dataKey, view3, w, h };

  // ── pointer ────────────────────────────────────────────────────────────────
  useEffect(() => {
    const el = over.ref.current;
    if (!el) return;
    const tip = el.parentElement?.querySelector<HTMLDivElement>(".data-tip");
    let off = () => {};
    if (!view3) {
      off = attachPanZoom(el, {
        cam,
        size: () => ({ w: live.current.w, h: live.current.h }),
        onChange: base.redraw,
        onEnd: () => live.current.p.setState({ cam: { ...cam.current, key: live.current.dataKey } }),
        reset: () => live.current.fit(),
      });
    } else {
      let drag: { x: number; y: number; r: Rot; moved: boolean } | null = null;
      const down = (e: PointerEvent) => {
        if (e.button !== 0) return;
        drag = { x: e.clientX, y: e.clientY, r: { ...rot.current }, moved: false };
      };
      const move = (e: PointerEvent) => {
        if (!drag) return;
        const dx = e.clientX - drag.x;
        const dy = e.clientY - drag.y;
        if (!drag.moved && Math.hypot(dx, dy) < 3) return;
        if (!drag.moved) el.setPointerCapture?.(e.pointerId);
        drag.moved = true;
        el.style.cursor = "grabbing";
        rot.current = { ...drag.r, yaw: drag.r.yaw + dx * 0.008, pitch: Math.max(-1.5, Math.min(1.5, drag.r.pitch + dy * 0.008)) };
        base.redraw();
      };
      const up = (e: PointerEvent) => {
        if (drag?.moved) {
          el.releasePointerCapture?.(e.pointerId);
          el.style.cursor = "";
          const stop = (ev: Event) => {
            ev.stopPropagation();
            el.removeEventListener("click", stop, true);
          };
          el.addEventListener("click", stop, true);
          setTimeout(() => el.removeEventListener("click", stop, true), 0);
          live.current.p.setState({ rot: { ...rot.current } });
        }
        drag = null;
      };
      const wheel = (e: WheelEvent) => {
        e.preventDefault();
        const f = Math.exp(-Math.max(-0.5, Math.min(0.5, e.deltaY * (e.ctrlKey ? 0.01 : 0.0015))));
        rot.current = { ...rot.current, zoom: Math.max(0.2, Math.min(40, rot.current.zoom * f)) };
        base.redraw();
      };
      const dbl = () => {
        rot.current = { ...ROT0 };
        base.redraw();
        live.current.p.setState({ rot: { ...ROT0 } });
      };
      el.addEventListener("pointerdown", down);
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", up);
      el.addEventListener("wheel", wheel, { passive: false });
      el.addEventListener("dblclick", dbl);
      off = () => {
        el.removeEventListener("pointerdown", down);
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", up);
        el.removeEventListener("wheel", wheel);
        el.removeEventListener("dblclick", dbl);
      };
    }
    const move = (e: PointerEvent) => {
      if (e.buttons) return;
      const [x, y] = local(e, el);
      const L = live.current;
      const i = L.hit(x, y);
      if (i >= 0 && L.pca) {
        const pcs = Array.from({ length: L.pca.k }, (_, a) => `PC${a + 1} ${fmt(L.pca!.coords[i * L.pca!.k + a], 3)}`).join(", ");
        const lab = L.rowFacts(i).find((f) => f.label === "class" || f.label === "label");
        L.p.setCursor(`Row ${i} · ${pcs}${lab ? ` · ${lab.label} ${lab.value}` : ""}`);
        if (tip) {
          tip.textContent = `Row ${i}${lab ? ` · ${lab.value}` : ""}`;
          tip.style.display = "block";
          tip.style.left = `${Math.min(x + 12, L.w - 140)}px`;
          tip.style.top = `${Math.max(4, y - 30)}px`;
        }
      } else {
        if (tip) tip.style.display = "none";
        if (!L.view3 && L.pca) {
          const X = xform(cam.current, L.w, L.h);
          L.p.setCursor(`PC1 ${fmt(X.wx(x), 3)}, PC2 ${fmt(X.wy(y), 3)}`);
        } else L.p.setCursor(null);
      }
      if (i !== hover.current) {
        hover.current = i;
        el.style.cursor = i >= 0 ? "pointer" : "";
        over.redraw();
      }
    };
    const leave = () => {
      hover.current = -1;
      if (tip) tip.style.display = "none";
      live.current.p.setCursor(null);
      over.redraw();
    };
    const click = (e: MouseEvent) => live.current.choose(live.current.hit(...local(e, el)));
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerleave", leave);
    el.addEventListener("click", click);
    return () => {
      off();
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerleave", leave);
      el.removeEventListener("click", click);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view3, base.redraw, over.redraw, over.ref]);

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      p.setState({ selection: undefined });
      p.select(null);
      return;
    }
    const S = scr.current;
    if (!pca || !S.x.length) return;
    const cur = selRow >= 0 ? selRow : hover.current;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      if (cur >= 0) choose(cur);
      return;
    }
    if (!e.key.startsWith("Arrow")) return;
    e.preventDefault();
    if (cur < 0) {
      // start from the point nearest the centre
      choose(hit(w / 2, h / 2) >= 0 ? hit(w / 2, h / 2) : 0);
      return;
    }
    const pts: [number, number][] = [];
    const ids: number[] = [];
    for (let i = 0; i < S.x.length; i++)
      if (visible(i) && S.x[i] >= 0 && S.y[i] >= 0 && S.x[i] <= w && S.y[i] <= h) {
        pts.push([S.x[i], S.y[i]]);
        ids.push(i);
      }
    const nx = nearestInDirection([S.x[cur], S.y[cur]], pts, e.key, ids.indexOf(cur));
    if (nx >= 0) choose(ids[nx]);
  };

  const toggleClass = (cv: number) => {
    const s = new Set(hidden);
    if (s.has(cv)) s.delete(cv);
    else s.add(cv);
    p.setState({ hidden: [...s] });
  };

  // ── summary ────────────────────────────────────────────────────────────────
  const explainedText = pca ? pca.explained.map((f, a) => `PC${a + 1} ${pct(f)}`).join(", ") : "";
  const together = pca ? pca.explained.reduce((s, x) => s + x, 0) : 0;
  const colourText = labels ? (labels.kind === "classes" ? `coloured by ${labels.classes.length} classes` : "coloured by label") : "no labels";
  const summary = pca
    ? `Projection of ${name}: ${pca.n} rows × ${pca.d} columns on the first ${pca.k} principal components${scale ? " (columns scaled to unit variance)" : ""}. Explained variance ${explainedText} (together ${pct(together)}); ${colourText}.`
    : "Projection (loading).";
  const empty = rows > 0 && rows < 2 ? "A projection needs at least two rows." : null;
  const fracs = pca?.fracs ?? [];
  const fmax = Math.max(1e-9, ...fracs);

  return (
    <Frame busy={pcaQ.busy || labQ.busy} error={pcaQ.error ?? labQ.error} summary={summary} empty={empty}>
      <canvas ref={base.ref} className="alg-canvas" aria-hidden />
      <canvas ref={over.ref} className="alg-canvas" tabIndex={0} onKeyDown={onKey} role="img" aria-label={summary} />
      <div className="data-tip alg-tip" />
      <div className="view-tools">
        <Seg
          label="Dimensions"
          value={String(dim)}
          options={[
            { v: "2", label: "2-D", title: "First two principal components" },
            ...(cols >= 3 ? [{ v: "3", label: "3-D", title: "First three principal components (drag to rotate)" }] : []),
          ]}
          onChange={(v) => p.setState({ dim: Number(v) })}
        />
        <span className="alg-sep" />
        <button
          className={`alg-tool${scale ? " on" : ""}`}
          role="switch"
          aria-checked={scale}
          title="Divide each column by its standard deviation before PCA (use when columns have different units)"
          onClick={() => p.setState({ scale: !scale })}
        >
          Scale columns
        </button>
      </div>
      {pca && fracs.length > 0 && (
        <div className="view-legend data-scree" style={{ left: 8, right: "auto" }} aria-label="Explained variance">
          <div className="data-cardhead">
            Variance <span className="mono">{`PC1–${pca.k} ${pct(together)}`}</span>
          </div>
          <div className="data-bars">
            {fracs.map((f, a) => (
              <div key={a} className={`data-bar${a < pca.k ? " on" : ""}`} title={`PC${a + 1}: ${pct(f)} of the variance`}>
                <span style={{ height: `${Math.max(2, (f / fmax) * 100)}%` }} />
                <b>{a < pca.k ? pct(f) : `${a + 1}`}</b>
              </div>
            ))}
          </div>
        </div>
      )}
      {labels?.kind === "classes" && (
        <div className="view-legend data-legend">
          {labels.classes.slice(0, 16).map((cv, i) => (
            <button key={cv} className={`data-key${hidden.has(cv) ? " off" : ""}`} onClick={() => toggleClass(cv)} title={hidden.has(cv) ? "Show this class" : "Hide this class"}>
              <i style={{ background: colour.palette[i] }} />
              {className(labels, cv)} <span className="faint mono">{colour.counts[i]}</span>
            </button>
          ))}
          {labels.classes.length > 16 && <span className="faint">+{labels.classes.length - 16} more</span>}
        </div>
      )}
      {labels?.kind === "continuous" && (
        <div className="view-legend data-legend">
          <span>label</span>
          <span className="mono">{fmt(colour.range[0], 3)}</span>
          <i className="data-ramp" style={{ background: rampGradient() }} />
          <span className="mono">{fmt(colour.range[1], 3)}</span>
        </div>
      )}
    </Frame>
  );
}
