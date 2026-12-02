// Any matrix as a heatmap with aligned numbers: a diverging scale centred on 0 (coral
// positive, sky negative), Plex Mono tabular figures aligned on the decimal point, row and
// column indices, hover readout, click / arrow keys to select an entry.

import { useEffect, useMemo, useRef } from "react";
import type { ViewProps } from "../types";
import { alpha, FONT, fmt, local, mix, T, useCanvas } from "./common";
import { useMatrix } from "./matrix";
import { Frame } from "./ui";

function decimals(x: number): number {
  if (!Number.isFinite(x) || Math.abs(x - Math.round(x)) < 1e-9) return 0;
  for (let d = 1; d <= 4; d++) if (Math.abs(x * 10 ** d - Math.round(x * 10 ** d)) < 1e-6 * 10 ** d * 1e-3) return d;
  return Math.abs(x) >= 1000 ? 1 : Math.abs(x) >= 1 ? 3 : 4;
}

export function MatrixView(p: ViewProps) {
  const { width: w, height: h } = p;
  const mx = useMatrix(p.object, p.source);
  const { rows, cols, a } = mx;
  const name = p.object.name;

  // per-column number formatting, aligned on the decimal point
  const cells = useMemo(() => {
    if (!a) return null;
    const max = Math.max(1e-300, ...a.map((x) => Math.abs(x)));
    const big = max >= 1e5 || max < 1e-3;
    const text: string[] = new Array(a.length);
    for (let j = 0; j < cols; j++) {
      let d = 0;
      for (let i = 0; i < rows; i++) d = Math.max(d, decimals(a[i * cols + j]));
      for (let i = 0; i < rows; i++) {
        const x = a[i * cols + j];
        text[i * cols + j] = (big ? fmt(x, 4) : Math.abs(x) < 0.5 * 10 ** -d ? (0).toFixed(d) : x.toFixed(d)).replace("-", "−");
      }
    }
    return { max, text };
  }, [a, rows, cols]);

  const sel = p.state.selection as { entry?: [number, number] } | undefined;
  const entry = Array.isArray(sel?.entry) ? sel!.entry : null;
  const hover = useRef<[number, number] | null>(null);

  const geom = (c?: CanvasRenderingContext2D) => {
    const padL = 34;
    const padT = 26;
    const padR = 24;
    const padB = 46;
    const aw = w - padL - padR;
    const ah = h - padT - padB;
    let colW: number[] = new Array(cols).fill(0);
    let showText = false;
    let ch = 0;
    if (c && cells) {
      c.font = `13px ${FONT.mono}`;
      for (let j = 0; j < cols; j++) for (let i = 0; i < rows; i++) colW[j] = Math.max(colW[j], c.measureText(cells.text[i * cols + j]).width);
      const cw = Math.max(46, Math.max(...colW) + 26);
      ch = Math.min(40, ah / rows);
      showText = cw * cols <= aw && ch >= 20;
      if (showText) colW = new Array(cols).fill(Math.min(cw * 1.25, aw / cols));
    }
    if (!showText) {
      const s = Math.max(2, Math.min(aw / cols, ah / rows, 40));
      colW = new Array(cols).fill(s);
      ch = s;
    }
    const tw = colW.reduce((s, x) => s + x, 0);
    const x0 = Math.round(padL + (aw - tw) / 2);
    const y0 = Math.round(padT + (ah - ch * rows) / 2);
    const xs = [x0];
    for (const cw of colW) xs.push(xs[xs.length - 1] + cw);
    return { xs, y0, ch, showText, tw };
  };
  const lastGeom = useRef<ReturnType<typeof geom> | null>(null);

  const { ref, redraw } = useCanvas(w, h, (c) => {
    const t = T();
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!a || !cells) return;
    const G = geom(c);
    lastGeom.current = G;
    const { xs, y0, ch, showText, tw } = G;
    const gap = ch >= 12 ? 1 : 0;
    const hv = hover.current;
    for (let i = 0; i < rows; i++)
      for (let j = 0; j < cols; j++) {
        const v = a[i * cols + j];
        const u = Math.min(1, Math.abs(v) / cells.max);
        const col = v === 0 ? t.panel : mix(t.panel, v > 0 ? t.s1 : t.s2, 0.12 + 0.78 * Math.sqrt(u));
        c.fillStyle = col;
        const x = xs[j];
        const y = y0 + i * ch;
        c.fillRect(x, y, xs[j + 1] - x - gap, ch - gap);
        if (hv && (hv[0] === i || hv[1] === j) && !(hv[0] === i && hv[1] === j)) {
          c.fillStyle = "rgba(255,255,255,0.06)";
          c.fillRect(x, y, xs[j + 1] - x - gap, ch - gap);
        }
        if (showText) {
          c.font = `${ch >= 34 ? 14 : 13}px ${FONT.mono}`;
          c.textAlign = "right";
          c.fillStyle = u > 0.62 ? "#111" : v === 0 ? t.faint : t.ink;
          c.fillText(cells.text[i * cols + j], xs[j + 1] - gap - 13, y + ch / 2 + 5);
        }
      }
    // brackets
    c.strokeStyle = t.ink2;
    c.lineWidth = 1.5;
    const bx0 = xs[0] - 6;
    const bx1 = xs[xs.length - 1] + 5;
    const by0 = y0 - 4;
    const by1 = y0 + rows * ch + 3;
    c.beginPath();
    c.moveTo(bx0 + 6, by0);
    c.lineTo(bx0, by0);
    c.lineTo(bx0, by1);
    c.lineTo(bx0 + 6, by1);
    c.moveTo(bx1 - 6, by0);
    c.lineTo(bx1, by0);
    c.lineTo(bx1, by1);
    c.lineTo(bx1 - 6, by1);
    c.stroke();
    // indices
    c.font = `11px ${FONT.mono}`;
    c.fillStyle = t.faint;
    const every = Math.max(1, Math.ceil(16 / ch));
    c.textAlign = "right";
    for (let i = 0; i < rows; i += every) c.fillText(String(i + 1), bx0 - 7, y0 + i * ch + ch / 2 + 4);
    c.textAlign = "center";
    const everyC = Math.max(1, Math.ceil(22 / (tw / cols)));
    for (let j = 0; j < cols; j += everyC) c.fillText(String(j + 1), (xs[j] + xs[j + 1]) / 2, by0 - 7);
    // selection and hover
    const box = (rc: [number, number], colr: string, lw: number) => {
      c.strokeStyle = colr;
      c.lineWidth = lw;
      c.strokeRect(xs[rc[1]] + 0.5, y0 + rc[0] * ch + 0.5, xs[rc[1] + 1] - xs[rc[1]] - gap - 1, ch - gap - 1);
    };
    if (entry && entry[0] < rows && entry[1] < cols) box(entry, t.accent, 2);
    if (hv) box(hv, alpha("#ffffff", 0.8), 1.25);
  });

  const hit = (x: number, y: number): [number, number] | null => {
    const G = lastGeom.current;
    if (!G) return null;
    const i = Math.floor((y - G.y0) / G.ch);
    let j = -1;
    for (let k = 0; k < cols; k++) if (x >= G.xs[k] && x < G.xs[k + 1]) j = k;
    return i >= 0 && i < rows && j >= 0 ? [i, j] : null;
  };
  const readout = (rc: [number, number]) => (a ? `${name}[${rc[0] + 1}, ${rc[1] + 1}] = ${fmt(a[rc[0] * cols + rc[1]], 6)}` : "");
  const choose = (rc: [number, number]) => {
    if (!a) return;
    const v = a[rc[0] * cols + rc[1]];
    p.setState({ selection: { entry: rc } });
    p.select({
      kind: "entry",
      title: `Entry ${name}[${rc[0] + 1}, ${rc[1] + 1}]`,
      facts: [
        { label: "value", value: fmt(v, 10), approx: mx.from === "eigen" },
        { label: "row", value: String(rc[0] + 1) },
        { label: "column", value: String(rc[1] + 1) },
        ...(rows === cols && rc[0] !== rc[1] ? [{ label: `${name}[${rc[1] + 1}, ${rc[0] + 1}]`, value: fmt(a[rc[1] * cols + rc[0]], 10) }] : []),
      ],
      data: { row: rc[0], col: rc[1], value: v },
    });
  };
  const live = useRef({ hit, readout, p });
  live.current = { hit, readout, p };

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const move = (e: PointerEvent) => {
      const hc = live.current.hit(...local(e, el));
      const pr = hover.current;
      if (hc?.[0] !== pr?.[0] || hc?.[1] !== pr?.[1]) {
        hover.current = hc;
        live.current.p.setCursor(hc ? live.current.readout(hc) : null);
        el.style.cursor = hc ? "pointer" : "";
        redraw();
      }
    };
    const leave = () => {
      hover.current = null;
      live.current.p.setCursor(null);
      redraw();
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerleave", leave);
    return () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerleave", leave);
    };
  }, [redraw, ref]);

  const onKey = (e: React.KeyboardEvent) => {
    if (!a) return;
    if (e.key === "Escape") {
      p.setState({ selection: undefined });
      p.select(null);
      return;
    }
    const d: Record<string, [number, number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };
    const cur = entry ?? [0, 0];
    if (d[e.key]) {
      e.preventDefault();
      const nx: [number, number] = [Math.max(0, Math.min(rows - 1, cur[0] + d[e.key][0])), Math.max(0, Math.min(cols - 1, cur[1] + d[e.key][1]))];
      choose(nx);
      p.setCursor(readout(nx));
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      choose(cur);
    }
  };

  const t = T();
  const summary = a
    ? `Matrix ${name}, ${rows}×${cols}, entries from ${fmt(Math.min(...a), 4)} to ${fmt(Math.max(...a), 4)}.`
    : mx.busy
      ? "Matrix (loading)."
      : `Matrix ${name}, ${rows}×${cols}: entries unavailable.`;
  const max = cells?.max ?? 1;
  return (
    <Frame busy={mx.busy} error={mx.error} summary={summary} empty={!a && !mx.busy ? "The engine doesn’t expose this matrix’s entries yet." : null}>
      <canvas ref={ref} className="alg-canvas" tabIndex={0} onKeyDown={onKey} onClick={(e) => {
        const hc = hit(...local(e, e.currentTarget));
        if (hc) choose(hc);
      }} aria-label={summary} role="img" />
      {a && (
        <div className="view-legend alg-legend" style={{ gap: 6 }}>
          <span className="mono">{fmt(-max, 3)}</span>
          <svg width="96" height="10" aria-hidden>
            <defs>
              <linearGradient id="alg-div" x1="0" x2="1">
                <stop offset="0" stopColor={mix(t.panel, t.s2, 0.9)} />
                <stop offset="0.5" stopColor={t.panel} />
                <stop offset="1" stopColor={mix(t.panel, t.s1, 0.9)} />
              </linearGradient>
            </defs>
            <rect width="96" height="10" rx="2" fill="url(#alg-div)" stroke={t.rule} />
          </svg>
          <span className="mono">{fmt(max, 3)}</span>
          {mx.from === "eigen" && <span className="warn" title="Entries rebuilt from the eigen-decomposition">≈</span>}
        </div>
      )}
    </Frame>
  );
}
