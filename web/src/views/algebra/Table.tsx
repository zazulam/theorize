// Cayley (multiplication) table of a finite group, or the + / × tables of ℤ/n. Cells are
// coloured by element (labels typeset too, so colour is never the only signal); hovering
// lights a row and column; a selected subgroup can reorder rows and columns by cosets
// (gH or Hg), which shows the quotient's table as blocks when H is normal.

import { useEffect, useMemo, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { SelectedItem, ViewProps } from "../types";
import { alpha, cyclicColour, elementPalette, FONT, IDENTITY, local, mathText, mix, T, useCanvas } from "./common";
import { cosets, elementItem, readSel, useGroup, type GroupSel } from "./groups";
import { Frame, LegendRow, MathSpan, Seg, Swatch } from "./ui";

const gcd = (a: number, b: number): number => (b ? gcd(b, a % b) : Math.abs(a));

export function TableView(p: ViewProps) {
  const { width: w, height: h } = p;
  const isRing = p.object.type.name === "Ring" || p.object.type.name === "Field";
  const op = (p.state.op as string) === "add" ? "add" : "mul";
  const gq = useGroup(p.source, !isRing);
  const rq = useQuery<number[][]>(p.source, isRing ? "structure.table" : null, { op }, {}, (a) => (Array.isArray(a.payload) ? a.payload : a.payload?.table));
  const g = gq.group;
  const table = isRing ? rq.data : (g?.table ?? null);
  const n = table?.length ?? 0;
  const labels = useMemo(() => (isRing ? Array.from({ length: n }, (_, i) => String(i)) : (g?.labels ?? [])), [isRing, n, g]);
  const sel: GroupSel = readSel(p.state, n);
  const ordering = (p.state.order as string) ?? "Natural";
  const hasH = !isRing && !!sel.subgroup && sel.subgroup.length > 0;

  const palette = useMemo(() => {
    if (isRing) return Array.from({ length: n }, (_, i) => (i === 0 ? IDENTITY : cyclicColour(i - 1, Math.max(1, n - 1))));
    return g ? elementPalette(g.n, g.identity) : [];
  }, [isRing, n, g]);
  const units = useMemo(() => new Set(isRing ? Array.from({ length: n }, (_, i) => i).filter((i) => gcd(i, n) === 1 && n > 1) : []), [isRing, n]);

  // row / column order and coset block boundaries
  const { order, blocks } = useMemo(() => {
    const nat = Array.from({ length: n }, (_, i) => i);
    if (!g || !hasH || ordering === "Natural") return { order: nat, blocks: [] as number[] };
    const cs = cosets(g, sel.subgroup!, ordering === "Hg" ? "right" : "left");
    const ord = cs.members.flat();
    const b: number[] = [];
    let at = 0;
    for (const m of cs.members.slice(0, -1)) b.push((at += m.length));
    return { order: ord, blocks: b };
  }, [g, hasH, ordering, sel.subgroup, n]);
  const inH = useMemo(() => new Set(sel.subgroup ?? []), [sel.subgroup]);

  const top = 40;
  const geom = () => {
    const gapB = blocks.length ? 3 : 0;
    const extra = blocks.length * gapB;
    const cs = Math.max(3, Math.min(44, Math.floor(Math.min((w - 24 - extra) / (n + 1), (h - top - 12 - extra) / (n + 1)))));
    const total = cs * (n + 1) + extra;
    const x0 = Math.round((w - total) / 2);
    const y0 = Math.round(top + Math.max(0, (h - top - 12 - total) / 2));
    const off: number[] = [0];
    let o = cs;
    for (let k = 0; k < n; k++) {
      if (blocks.includes(k)) o += gapB;
      off.push(o);
      o += cs;
    }
    return { cs, x0, y0, off, total };
  };

  const hover = useRef<[number, number] | null>(null); // [row k, col k] in display positions, -1 = header

  const { ref, redraw } = useCanvas(w, h, (c) => {
    const t = T();
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!table || !n) return;
    const { cs, x0, y0, off } = geom();
    const gap = cs >= 10 ? 1 : 0;
    const fs = Math.max(9, Math.min(16, cs * 0.4));
    const showText = cs >= 13;
    // shrink long labels ((1 2 3)) to fit their cell
    const fitSize = labels.map((l) => {
      const lw = mathText(c, l, 0, 0, fs, { measure: true });
      return lw > cs - gap - 5 ? (fs * (cs - gap - 5)) / lw : fs;
    });
    const hv = hover.current;
    const cellRect = (r: number, col: number) => [x0 + off[col + 1], y0 + off[r + 1]] as const;
    const dimOf = (r: number, col: number, v: number) => {
      if (hv) return r !== hv[0] && col !== hv[1] ? 0.5 : 0;
      return sel.element !== undefined && v !== sel.element ? 0.55 : 0;
    };
    const fillCell = (x: number, y: number, v: number, header: boolean, d: number) => {
      let col = palette[v] ?? t.ink;
      if (isRing && op === "mul" && v === 0 && !header) col = "#2a2e35";
      if (header) col = mix(col, t.ground, 0.3);
      c.fillStyle = col;
      c.fillRect(x, y, cs - gap, cs - gap);
      if (d > 0) {
        c.fillStyle = alpha(t.deep, d);
        c.fillRect(x, y, cs - gap, cs - gap);
      }
      if (showText) {
        const dark = !(isRing && op === "mul" && v === 0 && !header);
        c.fillStyle = dark ? (d > 0 ? alpha("#111111", 1 - d * 0.6) : "#111") : t.faint;
        if (isRing) {
          c.font = `${Math.min(13, fs)}px ${FONT.mono}`;
          c.textAlign = "center";
          c.fillText(labels[v], x + (cs - gap) / 2, y + (cs - gap) / 2 + Math.min(13, fs) * 0.36);
        } else {
          const f = fitSize[v];
          if (f >= 7.5) mathText(c, labels[v], x + (cs - gap) / 2, y + (cs - gap) / 2 + f * 0.33, f, { align: "center" });
        }
      }
    };
    // corner
    c.fillStyle = t.panel;
    c.fillRect(x0, y0, cs - gap, cs - gap);
    if (showText) {
      c.fillStyle = t.faint;
      c.font = `${Math.min(15, fs + 1)}px ${FONT.math}`;
      c.textAlign = "center";
      c.fillText(isRing ? (op === "add" ? "+" : "×") : "·", x0 + (cs - gap) / 2, y0 + (cs - gap) / 2 + fs * 0.35);
    }
    for (let k = 0; k < n; k++) {
      const v = order[k];
      const dimH = (on: boolean) => (hv ? (on ? 0 : 0.4) : sel.element !== undefined && v !== sel.element ? 0.4 : 0);
      fillCell(x0 + off[k + 1], y0, v, true, dimH(hv?.[1] === k || hv?.[0] === -1));
      fillCell(x0, y0 + off[k + 1], v, true, dimH(hv?.[0] === k || hv?.[1] === -1));
      if (isRing && op === "mul" && units.has(v) && cs >= 10) {
        c.fillStyle = "#111";
        for (const [x, y] of [
          [x0 + off[k + 1] + cs - gap - 5, y0 + 5],
          [x0 + cs - gap - 5, y0 + off[k + 1] + 5],
        ]) {
          c.beginPath();
          c.arc(x, y, 2.2, 0, Math.PI * 2);
          c.fill();
        }
      }
    }
    for (let r = 0; r < n; r++)
      for (let col = 0; col < n; col++) {
        const v = table[order[r]][order[col]];
        const [x, y] = cellRect(r, col);
        fillCell(x, y, v, false, dimOf(r, col, v));
      }
    // H×H block and H's headers
    c.lineWidth = 2;
    if (hasH) {
      c.strokeStyle = t.ink;
      if (ordering !== "Natural") {
        const m = sel.subgroup!.length;
        c.strokeRect(x0 + off[1] - 0.5, y0 + off[1] - 0.5, off[m] + cs - off[1] - gap + 1, off[m] + cs - off[1] - gap + 1);
      }
      for (let k = 0; k < n && ordering === "Natural"; k++)
        if (inH.has(order[k])) {
          c.strokeRect(x0 + off[k + 1] + 1, y0 + 1, cs - gap - 2, cs - gap - 2);
          c.strokeRect(x0 + 1, y0 + off[k + 1] + 1, cs - gap - 2, cs - gap - 2);
        }
    }
    if (sel.element !== undefined && cs >= 8 && !hv) {
      c.strokeStyle = t.accent;
      c.lineWidth = cs >= 16 ? 2 : 1.25;
      for (let r = 0; r < n; r++)
        for (let col = 0; col < n; col++)
          if (table[order[r]][order[col]] === sel.element) {
            const [x, y] = cellRect(r, col);
            c.strokeRect(x + 1, y + 1, cs - gap - 2, cs - gap - 2);
          }
    }
    if (hv && hv[0] >= 0 && hv[1] >= 0) {
      const [x, y] = cellRect(hv[0], hv[1]);
      c.strokeStyle = "#ffffff";
      c.lineWidth = 1.5;
      c.strokeRect(x - 0.5, y - 0.5, cs - gap + 1, cs - gap + 1);
    }
  });

  const hit = (x: number, y: number): [number, number] | null => {
    if (!n) return null;
    const { cs, x0, y0, off } = geom();
    const find = (v: number) => {
      for (let k = -1; k < n; k++) if (v >= off[k + 1] && v < off[k + 1] + cs) return k;
      return -2;
    };
    const col = find(x - x0);
    const r = find(y - y0);
    if (col < -1 || r < -1 || (col === -1 && r === -1)) return null;
    return [r, col];
  };

  const describe = (r: number, col: number) => {
    if (!table) return null;
    if (r === -1) return `${labels[order[col]]}`;
    if (col === -1) return `${labels[order[r]]}`;
    const a = order[r];
    const b = order[col];
    const sym = isRing ? (op === "add" ? "+" : "×") : "·";
    return `${labels[a]} ${sym} ${labels[b]} = ${labels[table[a][b]]}`;
  };

  const ringItem = (v: number, extra: { label: string; value: string }[] = []): SelectedItem => {
    const facts: SelectedItem["facts"] = [
      { label: "additive order", value: String(n / gcd(v, n)) },
      { label: "unit", value: units.has(v) ? "yes" : "no" },
    ];
    if (units.has(v)) {
      let inv = 1;
      for (let k = 1; k < n; k++) if ((v * k) % n === 1) inv = k;
      let o = 1;
      let x = v % n;
      while (x !== 1 % n && o <= n) {
        x = (x * v) % n;
        o++;
      }
      facts.push({ label: "inverse", value: String(inv) }, { label: "multiplicative order", value: String(o) });
    } else if (v !== 0) facts.push({ label: "zero divisor", value: `yes (× ${n / gcd(v, n)} = 0)` });
    return { kind: "element", title: `Element ${v} of ℤ/${n}`, facts: [...facts, ...extra], data: { element: v } };
  };

  const live = useRef({ p, g, sel, hit, describe });
  live.current = { p, g, sel, hit, describe };

  const choose = (r: number, col: number) => {
    const { p, g, sel } = live.current;
    if (!table) return;
    let v: number;
    const extra: { label: string; value: string }[] = [];
    if (r === -1) v = order[col];
    else if (col === -1) v = order[r];
    else {
      v = table[order[r]][order[col]];
      extra.push({ label: "product", value: describe(r, col) ?? "" });
    }
    if (sel.element === v && extra.length === 0) {
      p.setState({ selection: { ...sel, element: undefined } });
      p.select(null);
      return;
    }
    p.setState({ selection: { ...sel, element: v } });
    p.select(isRing ? ringItem(v, extra) : g ? elementItem(g, v, sel, extra) : null);
  };

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const move = (e: PointerEvent) => {
      const [x, y] = local(e, el);
      const hc = live.current.hit(x, y);
      const prev = hover.current;
      if (hc?.[0] !== prev?.[0] || hc?.[1] !== prev?.[1]) {
        hover.current = hc;
        el.style.cursor = hc ? "pointer" : "";
        live.current.p.setCursor(hc ? live.current.describe(hc[0], hc[1]) : null);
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

  const onClick = (e: React.MouseEvent) => {
    const [x, y] = local(e, e.currentTarget);
    const hc = hit(x, y);
    if (hc) choose(hc[0], hc[1]);
    else if (sel.element !== undefined) {
      p.setState({ selection: { ...sel, element: undefined } });
      p.select(null);
    }
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (!n) return;
    if (e.key === "Escape") {
      p.setState({ selection: undefined });
      p.select(null);
      return;
    }
    const cur = hover.current ?? [0, 0];
    const d: Record<string, [number, number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };
    if (d[e.key]) {
      e.preventDefault();
      const nx: [number, number] = [Math.max(-1, Math.min(n - 1, cur[0] + d[e.key][0])), Math.max(-1, Math.min(n - 1, cur[1] + d[e.key][1]))];
      if (nx[0] === -1 && nx[1] === -1) return;
      hover.current = nx;
      p.setCursor(describe(nx[0], nx[1]));
      redraw();
    } else if ((e.key === "Enter" || e.key === " ") && hover.current) {
      e.preventDefault();
      choose(hover.current[0], hover.current[1]);
    }
  };

  const summary = table
    ? isRing
      ? `${op === "add" ? "Addition" : "Multiplication"} table of ℤ/${n}; ${units.size} units.`
      : `Multiplication table of a group of order ${n}` + (hasH && ordering !== "Natural" ? `, ordered by ${ordering} cosets of a subgroup of order ${sel.subgroup!.length}.` : ".")
    : "Table (loading).";

  return (
    <Frame busy={gq.busy || rq.busy} error={isRing ? rq.error : gq.error} summary={summary}>
      <canvas ref={ref} className="alg-canvas" tabIndex={0} onKeyDown={onKey} onClick={onClick} aria-label={summary} role="img" />
      <div className="view-tools">
        {isRing ? (
          <Seg
            label="Operation"
            value={op}
            onChange={(v) => p.setState({ op: v })}
            options={[
              { v: "mul", label: "× Multiplication" },
              { v: "add", label: "+ Addition" },
            ]}
          />
        ) : (
          <div role="radiogroup" aria-label="Order rows and columns" style={{ display: "flex", gap: 2 }}>
            {(["Natural", "gH", "Hg"] as const).map((o) => (
              <button
                key={o}
                className={`alg-tool${(hasH ? ordering : "Natural") === o ? " on" : ""}`}
                role="radio"
                aria-checked={ordering === o}
                disabled={o !== "Natural" && !hasH}
                title={o === "Natural" ? "Natural order" : hasH ? `Group rows and columns by ${o === "gH" ? "left" : "right"} cosets of H` : "Select a subgroup (in the lattice) to order by its cosets"}
                onClick={() => p.setState({ order: o })}
              >
                {o === "Natural" ? o : <MathSpan text={o} />}
              </button>
            ))}
          </div>
        )}
        {isRing && op === "mul" && n > 0 && (
          <>
            <span className="alg-sep" />
            <span className="alg-readout alg-legend" style={{ gap: 10 }}>
              <LegendRow>
                <Swatch kind="dot" colour={T().ink} /> unit
              </LegendRow>
              <LegendRow>
                <Swatch kind="box" colour="#3a3f48" fill="#2a2e35" /> product 0
              </LegendRow>
            </span>
          </>
        )}
        {hasH && (
          <>
            <span className="alg-sep" />
            <span className="alg-readout alg-legend">
              <LegendRow>
                <Swatch kind="box" colour={T().ink} fill="none" /> in <MathSpan text="H" />, order {sel.subgroup!.length}
              </LegendRow>
            </span>
          </>
        )}
      </div>
    </Frame>
  );
}
