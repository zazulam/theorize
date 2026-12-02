// Cayley graph of a finite group: vertices are elements, an edge x → x·s for each
// generator s (coloured per generator, arrows unless s is an involution). Honours the linked
// selection: a subgroup H rings its elements and tints every node by its coset gH; an
// element gets a dashed ring.

import { useEffect, useMemo, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { ViewProps } from "../types";
import { alpha, arrow, attachPanZoom, elementPalette, local, mathText, nearestInDirection, T, useCanvas, xform, type Cam } from "./common";
import { cosets, elementItem, readSel, useGroup, type GroupSel } from "./groups";
import { Frame, LegendRow, MathSpan, Swatch } from "./ui";

interface CayleyPayload {
  graph: {
    edges: { from: number; to: number; generator: number; generator_index: number; involution: boolean }[];
    generators: number[];
    vertices: string[];
  };
  positions: number[][];
  labels: string[];
}

/** Generator colours: amber, sky, green, pink, then the categorical set. */
export function generatorColours(k: number): string[] {
  const t = T();
  const base = [t.warn, t.s2, t.pass, t.cat[6], t.cat[0], t.cat[5], t.cat[3], t.cat[7]];
  return Array.from({ length: k }, (_, i) => base[i % base.length]);
}

/** Tints for cosets (halo fills). */
function cosetColours(k: number): string[] {
  const t = T();
  const base = [t.s2, t.cat[0], t.pass, t.cat[5], t.warn, t.cat[6], t.cat[3], t.cat[7]];
  return Array.from({ length: k }, (_, i) => base[i % base.length]);
}

function springLayout(n: number, edges: [number, number][], seed: [number, number][]): [number, number][] {
  const p = seed.map(([x, y], i) => [x + 1e-3 * Math.cos(i * 2.3), y + 1e-3 * Math.sin(i * 1.7)] as [number, number]);
  // scale seed so the ideal edge length is 1
  let mean = 0;
  for (const [a, b] of edges) mean += Math.hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]);
  mean = mean / Math.max(1, edges.length) || 1;
  for (const q of p) {
    q[0] /= mean;
    q[1] /= mean;
  }
  const iters = n > 200 ? 120 : 300;
  for (let it = 0; it < iters; it++) {
    const cool = 0.1 * (1 - it / iters) + 0.01;
    const f = p.map(() => [0, 0]);
    for (let i = 0; i < n; i++)
      for (let j = i + 1; j < n; j++) {
        const dx = p[i][0] - p[j][0];
        const dy = p[i][1] - p[j][1];
        const d2 = Math.max(1e-4, dx * dx + dy * dy);
        const r = 0.6 / d2;
        f[i][0] += dx * r;
        f[i][1] += dy * r;
        f[j][0] -= dx * r;
        f[j][1] -= dy * r;
      }
    for (const [a, b] of edges) {
      const dx = p[b][0] - p[a][0];
      const dy = p[b][1] - p[a][1];
      const d = Math.hypot(dx, dy) || 1e-3;
      const s = (d - 1) * 0.5;
      f[a][0] += (dx / d) * s;
      f[a][1] += (dy / d) * s;
      f[b][0] -= (dx / d) * s;
      f[b][1] -= (dy / d) * s;
    }
    for (let i = 0; i < n; i++) {
      const m = Math.hypot(f[i][0], f[i][1]);
      const step = Math.min(m, cool * 3) / (m || 1);
      p[i][0] += f[i][0] * step;
      p[i][1] += f[i][1] * step;
    }
  }
  return p;
}

export function CayleyView(p: ViewProps) {
  const { width: w, height: h } = p;
  const gq = useGroup(p.source);
  const g = gq.group;
  const gens = Array.isArray(p.state.generators) ? (p.state.generators as string[]) : null;
  const q = useQuery<CayleyPayload>(p.source, "structure.cayley", gens ? { generators: gens } : {}, {}, (a) => a.payload);
  const data = q.data;
  const n = data?.graph.vertices.length ?? 0;
  const labels = data?.labels ?? data?.graph.vertices ?? [];
  const mode = (p.state.mode as string) ?? "Symmetric";
  const sel: GroupSel = readSel(p.state, n);

  // layout in world units, y up
  const pos = useMemo<[number, number][]>(() => {
    if (!data) return [];
    const sym = data.positions.map((q) => [q[0] ?? 0, q[1] ?? 0] as [number, number]);
    if (mode === "Circle") return sym.map((_, i) => [Math.sin((2 * Math.PI * i) / n), Math.cos((2 * Math.PI * i) / n)]);
    if (mode === "Spring") {
      const e = data.graph.edges.map((x) => [x.from, x.to] as [number, number]);
      return springLayout(n, e, sym);
    }
    return sym;
  }, [data, mode, n]);

  const fit = (): Cam => {
    if (!pos.length) return { cx: 0, cy: 0, span: 2 };
    let x0 = Infinity,
      x1 = -Infinity,
      y0 = Infinity,
      y1 = -Infinity;
    for (const [x, y] of pos) {
      x0 = Math.min(x0, x);
      x1 = Math.max(x1, x);
      y0 = Math.min(y0, y);
      y1 = Math.max(y1, y);
    }
    const pad = 46;
    const bw = Math.max(x1 - x0, 1e-6);
    const bh = Math.max(y1 - y0, 1e-6);
    const k = Math.min((w - 2 * pad) / bw, (h - 2 * pad - 30) / bh);
    return { cx: (x0 + x1) / 2, cy: (y0 + y1) / 2 - 15 / k, span: Math.min(w, h) / k };
  };
  const cam = useRef<Cam>({ cx: 0, cy: 0, span: 2 });
  const camKey = useRef("");
  const key = `${mode}|${n}|${w}x${h}|${data ? data.positions.length : 0}`;
  if (camKey.current !== key && pos.length) {
    camKey.current = key;
    cam.current = fit();
  }
  const hover = useRef(-1);

  const palette = useMemo(() => (g ? elementPalette(g.n, g.identity) : elementPalette(n, 0)), [g, n]);
  const genCols = useMemo(() => generatorColours(data?.graph.generators.length ?? 0), [data]);
  const cs = useMemo(() => (g && sel.subgroup && sel.subgroup.length ? cosets(g, sel.subgroup, "left") : null), [g, sel.subgroup]);
  const inH = useMemo(() => new Set(sel.subgroup ?? []), [sel.subgroup]);

  const geom = () => {
    const X = xform(cam.current, w, h);
    const pts = pos.map(([x, y]) => [X.sx(x), X.sy(y)] as [number, number]);
    let dmin = Infinity;
    if (pts.length < 400)
      for (let i = 0; i < pts.length; i++)
        for (let j = i + 1; j < pts.length; j++) dmin = Math.min(dmin, Math.hypot(pts[i][0] - pts[j][0], pts[i][1] - pts[j][1]));
    const r = Math.max(5, Math.min(16, (Number.isFinite(dmin) ? dmin : 60) * 0.3));
    return { pts, r };
  };

  const { ref, redraw } = useCanvas(w, h, (c) => {
    const t = T();
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!data || !pos.length) return;
    const { pts, r } = geom();
    // edges, bundled per unordered pair so parallel edges curve apart
    const pairs = new Map<string, number>();
    const seen = new Map<string, number>();
    for (const e of data.graph.edges) {
      const k = e.from < e.to ? `${e.from},${e.to}` : `${e.to},${e.from}`;
      pairs.set(k, (pairs.get(k) ?? 0) + 1);
    }
    c.lineWidth = r > 9 ? 2 : 1.5;
    for (const e of data.graph.edges) {
      if (e.from === e.to) continue;
      const k = e.from < e.to ? `${e.from},${e.to}` : `${e.to},${e.from}`;
      const m = pairs.get(k) ?? 1;
      const idx = seen.get(k) ?? 0;
      seen.set(k, idx + 1);
      const [ax, ay] = pts[e.from];
      const [bx, by] = pts[e.to];
      const d = Math.hypot(bx - ax, by - ay) || 1;
      const ux = (bx - ax) / d;
      const uy = (by - ay) / d;
      // canonical normal (independent of direction) for curving parallel edges
      const sgn = e.from < e.to ? 1 : -1;
      const off = m > 1 ? (idx - (m - 1) / 2) * Math.min(26, d * 0.25) * sgn : 0;
      const col = genCols[e.generator_index] ?? t.muted;
      c.strokeStyle = col;
      c.fillStyle = c.strokeStyle;
      const gap = r + 5;
      if (off === 0) {
        const x0 = ax + ux * gap;
        const y0 = ay + uy * gap;
        const x1 = bx - ux * (gap + (e.involution ? 0 : 1));
        const y1 = by - uy * (gap + (e.involution ? 0 : 1));
        if (e.involution) {
          c.beginPath();
          c.moveTo(x0, y0);
          c.lineTo(x1, y1);
          c.stroke();
        } else arrow(c, x0, y0, x1, y1, r > 9 ? 9 : 7);
      } else {
        const mx = (ax + bx) / 2 - uy * off;
        const my = (ay + by) / 2 + ux * off;
        const a0 = Math.atan2(my - ay, mx - ax);
        const a1 = Math.atan2(by - my, bx - mx);
        const sx = ax + Math.cos(a0) * gap;
        const sy = ay + Math.sin(a0) * gap;
        const ex = bx - Math.cos(a1) * gap;
        const ey = by - Math.sin(a1) * gap;
        c.beginPath();
        c.moveTo(sx, sy);
        c.quadraticCurveTo(mx, my, ex, ey);
        c.stroke();
        if (!e.involution) {
          const hh = r > 9 ? 9 : 7;
          c.beginPath();
          c.moveTo(ex, ey);
          c.lineTo(ex - hh * Math.cos(a1 - 0.42), ey - hh * Math.sin(a1 - 0.42));
          c.lineTo(ex - hh * Math.cos(a1 + 0.42), ey - hh * Math.sin(a1 + 0.42));
          c.closePath();
          c.fill();
        }
      }
    }
    // nodes
    const cc = cs ? cosetColours(cs.members.length) : null;
    const fontSize = Math.max(9, Math.min(15, r * 0.95));
    for (let i = 0; i < pts.length; i++) {
      const [x, y] = pts[i];
      const halo = r + Math.max(4, r * 0.4);
      c.beginPath();
      c.arc(x, y, halo, 0, Math.PI * 2);
      c.fillStyle = cs && cc ? alpha(cc[cs.cosetOf[i]], 0.3) : t.deep;
      c.fill();
      if (cs) {
        c.lineWidth = inH.has(i) ? 2.5 : 1.5;
        c.strokeStyle = inH.has(i) ? t.ink : t.rule;
        c.stroke();
      } else if (hover.current === i) {
        c.lineWidth = 1.5;
        c.strokeStyle = alpha(t.accent, 0.6);
        c.stroke();
      }
      c.beginPath();
      c.arc(x, y, r, 0, Math.PI * 2);
      c.fillStyle = palette[i] ?? t.ink;
      c.fill();
      if (hover.current === i) {
        c.lineWidth = 2;
        c.strokeStyle = t.accent;
        c.stroke();
      }
      const lab = labels[i] ?? String(i);
      c.fillStyle = "#111";
      const tw = mathText(c, lab, 0, 0, fontSize, { measure: true });
      if (tw <= 2 * r - 3) mathText(c, lab, x, y + fontSize * 0.33, fontSize, { align: "center" });
      else {
        c.fillStyle = t.ink2;
        mathText(c, lab, x + halo + 2, y - halo + 2, Math.max(11, fontSize), { halo: t.deep });
      }
      if (sel.element === i) {
        c.beginPath();
        c.arc(x, y, halo + 5, 0, Math.PI * 2);
        c.setLineDash([4, 3]);
        c.lineWidth = 2;
        c.strokeStyle = t.accent;
        c.stroke();
        c.setLineDash([]);
      }
    }
  });

  const hit = (x: number, y: number) => {
    const { pts, r } = geom();
    let best = -1;
    let bd = r + 6;
    pts.forEach(([px, py], i) => {
      const d = Math.hypot(px - x, py - y);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    return best;
  };

  // latest-props refs for the event handlers attached once
  const live = useRef({ p, g, sel, fit, hit, labels });
  live.current = { p, g, sel, fit, hit, labels };

  const choose = (i: number, toggle: boolean) => {
    const { p, g, sel } = live.current;
    if (i < 0 || !g) return;
    if (toggle && sel.element === i) {
      p.setState({ selection: { ...sel, element: undefined } });
      p.select(null);
      return;
    }
    p.setState({ selection: { ...sel, element: i } });
    p.select(elementItem(g, i, sel));
  };

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const off = attachPanZoom(el, {
      cam,
      size: () => ({ w: live.current.p.width, h: live.current.p.height }),
      onChange: redraw,
      onEnd: () => {},
      reset: () => live.current.fit(),
      shouldPan: (x, y) => live.current.hit(x, y) < 0,
    });
    const move = (e: PointerEvent) => {
      const [x, y] = local(e, el);
      const i = live.current.hit(x, y);
      if (i !== hover.current) {
        hover.current = i;
        el.style.cursor = i >= 0 ? "pointer" : "";
        const g = live.current.g;
        live.current.p.setCursor(i >= 0 ? `${live.current.labels[i]}${g ? ` · order ${g.order[i]}` : ""}` : null);
        redraw();
      }
    };
    const leave = () => {
      hover.current = -1;
      live.current.p.setCursor(null);
      redraw();
    };
    const click = (e: MouseEvent) => {
      const [x, y] = local(e, el);
      const i = live.current.hit(x, y);
      if (i >= 0) choose(i, true);
      else if (live.current.sel.element !== undefined) {
        live.current.p.setState({ selection: { ...live.current.sel, element: undefined } });
        live.current.p.select(null);
      }
    };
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
  }, [redraw]);

  const onKey = (e: React.KeyboardEvent) => {
    if (!g || !pos.length) return;
    if (e.key === "Escape") {
      p.setState({ selection: undefined });
      p.select(null);
      return;
    }
    const { pts } = geom();
    const cur = sel.element ?? g.identity;
    if (e.key === "Enter" || e.key === " ") {
      choose(cur, false);
      e.preventDefault();
      return;
    }
    const nx = nearestInDirection(pts[cur], pts, e.key, cur);
    if (nx >= 0) {
      e.preventDefault();
      choose(nx, false);
    }
  };

  const genInfo = data?.graph.generators ?? [];
  const summary = data
    ? `Cayley graph with generators ${genInfo.map((x) => labels[x]).join(", ")}: ${n} vertices, ${data.graph.edges.length} edges.` +
      (sel.subgroup ? ` Subgroup of order ${sel.subgroup.length} highlighted with its ${cs?.members.length ?? 0} cosets.` : "") +
      (sel.element !== undefined ? ` Selected ${labels[sel.element]}.` : "")
    : "Cayley graph (loading).";

  return (
    <Frame busy={q.busy || gq.busy} error={q.error} summary={summary}>
      <canvas ref={ref} className="alg-canvas" tabIndex={0} onKeyDown={onKey} aria-label={summary} role="img" />
      {data && (
        <div className="view-legend alg-legend">
          {genInfo.map((s, k) => {
            const ord = g?.order[s];
            const inv = ord === 2;
            return (
              <LegendRow key={s}>
                <Swatch kind={inv ? "line" : "arrow"} colour={genCols[k]} />
                <MathSpan text={labels[s]} />
                <span>{inv ? "(involution)" : ord ? `(order ${ord})` : ""}</span>
              </LegendRow>
            );
          })}
          {sel.subgroup && (
            <LegendRow>
              <Swatch kind="ring" colour={T().ink} />
              in <MathSpan text="H" />
              {cs ? ` · ${cs.members.length} cosets` : ""}
            </LegendRow>
          )}
        </div>
      )}
    </Frame>
  );
}
