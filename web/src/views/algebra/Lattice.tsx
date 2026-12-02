// Subgroup lattice (Hasse diagram by order). Normal subgroups are filled chalk dots;
// the others are hollow rings coloured by conjugacy class. Clicking a subgroup selects it
// (inspector facts) and sets the linked selection `{ subgroup: elements }`, which the
// Cayley graph and the table light up.

import { useEffect, useMemo, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { SelectedItem, ViewProps } from "../types";
import { alpha, FONT, local, mathText, T, useCanvas } from "./common";
import { generated, readSel, setLabel, useGroup, type Group, type GroupSel } from "./groups";
import { Frame, LegendRow, Swatch } from "./ui";

interface SubgroupInfo {
  abelian: boolean;
  above: number[];
  below: number[];
  class: number;
  identification: { certain: boolean; name: string };
  name: string;
  normal: boolean;
  order: number;
  subgroup: { elements: number[]; generators: number[] };
}

interface LatticePayload {
  lattice: { classes: number[][]; complete: boolean; subgroups: SubgroupInfo[] };
  layout: {
    edges: { lower: number; upper: number }[];
    nodes: { class_size: number; normal: boolean; order: number; row: number; subgroups: number[]; x: number; y: number }[];
    rows: { order: number; y: number }[];
  };
  hasse: [number, number][];
}

const sameSet = (a: number[], b: number[]) => a.length === b.length && a.every((x) => b.includes(x));

export function LatticeView(p: ViewProps) {
  const { width: w, height: h } = p;
  const byClass = p.state.mode === "Up to conjugacy";
  const q = useQuery<LatticePayload>(p.source, "structure.subgroups", { byClass }, {}, (a) => a.payload);
  const gq = useGroup(p.source);
  const g = gq.group;
  const data = q.data;
  const subs = data?.lattice.subgroups ?? [];
  const nodes = data?.layout.nodes ?? [];
  const n = g?.n ?? (subs.length ? Math.max(...subs.map((s) => s.order)) : 0);
  const sel: GroupSel = readSel(p.state, n);

  // which node shows the selected subgroup (or ⟨g⟩ for a selected element)
  const selNode = useMemo(() => {
    if (!sel.subgroup) return -1;
    return nodes.findIndex((nd) => nd.subgroups.some((s) => sameSet(subs[s].subgroup.elements, sel.subgroup!)));
  }, [nodes, subs, sel.subgroup]);
  const elemNode = useMemo(() => {
    if (sel.element === undefined || !g) return -1;
    const cyc = generated(g, [sel.element]);
    return nodes.findIndex((nd) => nd.subgroups.some((s) => sameSet(subs[s].subgroup.elements, cyc)));
  }, [nodes, subs, sel.element, g]);

  // conjugacy-class colours for non-normal classes
  const classColour = useMemo(() => {
    const t = T();
    const m = new Map<number, string>();
    let k = 0;
    const order = [t.cat[0], t.cat[3], t.cat[1], t.cat[5], t.cat[2], t.cat[6], t.cat[4], t.cat[7]];
    for (const s of subs) if (!s.normal && !m.has(s.class)) m.set(s.class, order[k++ % order.length]);
    return m;
  }, [subs]);

  const pad = { l: 40, r: 24, t: 26, b: 34 };
  const geom = () => {
    if (!nodes.length) return { pts: [] as [number, number][], sy: (y: number) => y };
    let x0 = Infinity,
      x1 = -Infinity,
      y0 = Infinity,
      y1 = -Infinity;
    for (const nd of nodes) {
      x0 = Math.min(x0, nd.x);
      x1 = Math.max(x1, nd.x);
      y0 = Math.min(y0, nd.y);
      y1 = Math.max(y1, nd.y);
    }
    const iw = w - pad.l - pad.r;
    const ih = h - pad.t - pad.b - 28;
    const kx = x1 > x0 ? iw / (x1 - x0) : 0;
    const ky = y1 > y0 ? ih / (y1 - y0) : 0;
    const sx = (x: number) => (kx ? pad.l + (x - x0) * kx : pad.l + iw / 2);
    const sy = (y: number) => (ky ? pad.t + (y1 - y) * ky : pad.t + ih / 2);
    return { pts: nodes.map((nd) => [sx(nd.x), sy(nd.y)] as [number, number]), sy };
  };

  const hover = useRef(-1);
  const labelOf = (i: number) => {
    const nd = nodes[i];
    const s = subs[nd.subgroups[0]];
    if (!s) return "";
    if (s.order === n) return s.identification.name || s.name;
    if (s.order === 1) return "1";
    const iso = s.identification.name;
    // long generator lists read worse than the isomorphism type; hover / inspector give both
    let base = s.name.length > 11 && iso ? iso : s.name;
    if (base === s.name && iso && s.order >= 4 && !/[()]/.test(s.name) && s.name.length + iso.length < 14) base += ` ≅ ${iso}`;
    return byClass && nd.class_size > 1 ? `${base} ×${nd.class_size}` : base;
  };

  const { ref, redraw } = useCanvas(w, h, (c) => {
    const t = T();
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (!data || !nodes.length) return;
    const { pts, sy } = geom();
    // order axis
    c.font = `11px ${FONT.mono}`;
    c.fillStyle = t.faint;
    c.textAlign = "left";
    for (const r of data.layout.rows) c.fillText(String(r.order), 10, sy(r.y) + 4);
    // edges
    const hi = selNode >= 0 ? selNode : hover.current;
    for (const e of data.layout.edges) {
      const a = pts[e.lower];
      const b = pts[e.upper];
      const on = hi >= 0 && (e.lower === hi || e.upper === hi);
      c.strokeStyle = on ? (selNode >= 0 ? t.accent : alpha(t.accent, 0.6)) : "#3a3f48";
      c.lineWidth = on ? 2 : 1.2;
      c.beginPath();
      c.moveTo(a[0], a[1]);
      c.lineTo(b[0], b[1]);
      c.stroke();
    }
    // nodes
    const rr = Math.max(4, Math.min(7, (w / Math.max(8, nodes.length)) * 0.5));
    for (let i = 0; i < nodes.length; i++) {
      const nd = nodes[i];
      const s = subs[nd.subgroups[0]];
      const [x, y] = pts[i];
      c.beginPath();
      c.arc(x, y, rr, 0, Math.PI * 2);
      if (nd.normal) {
        c.fillStyle = t.ink;
        c.fill();
      } else {
        c.fillStyle = t.deep;
        c.fill();
        c.lineWidth = 2;
        c.strokeStyle = classColour.get(s?.class ?? -1) ?? t.muted;
        c.stroke();
      }
      if (i === selNode) {
        c.beginPath();
        c.arc(x, y, rr + 5, 0, Math.PI * 2);
        c.lineWidth = 2;
        c.strokeStyle = t.accent;
        c.stroke();
      } else if (i === hover.current) {
        c.beginPath();
        c.arc(x, y, rr + 5, 0, Math.PI * 2);
        c.lineWidth = 1.5;
        c.strokeStyle = alpha(t.accent, 0.6);
        c.stroke();
      }
      if (i === elemNode) {
        c.beginPath();
        c.arc(x, y, rr + 9, 0, Math.PI * 2);
        c.setLineDash([3, 3]);
        c.lineWidth = 1.5;
        c.strokeStyle = t.accent;
        c.stroke();
        c.setLineDash([]);
      }
    }
    // labels below nodes (the whole group above), skipping any that would collide;
    // the selected, hovered and end labels go first
    const boxes: [number, number, number, number][] = [];
    const ordered = nodes.map((_, i) => i).sort((a, b) => prio(b) - prio(a));
    function prio(i: number) {
      return i === selNode ? 5 : i === hover.current ? 4 : i === elemNode ? 3 : nodes[i].row === 0 || nodes[i].order === n ? 2 : 0;
    }
    for (const i of ordered) {
      const nd = nodes[i];
      const [x, y] = pts[i];
      const lab = labelOf(i);
      const lw = mathText(c, lab, 0, 0, 13, { measure: true });
      const ly = nd.order === n ? y - rr - 7 : y + rr + 15;
      const box: [number, number, number, number] = [x - lw / 2 - 3, ly - 12, x + lw / 2 + 3, ly + 4];
      const clash = boxes.some((b) => b[0] < box[2] && box[0] < b[2] && b[1] < box[3] && box[1] < b[3]) || pts.some(([px, py], j) => j !== i && px > box[0] && px < box[2] && py + rr > box[1] && py - rr < box[3]);
      if (clash && prio(i) < 3) continue;
      boxes.push(box);
      c.fillStyle = prio(i) >= 3 ? t.ink : t.ink2;
      mathText(c, lab, x, ly, 13, { align: "center", halo: t.deep });
    }
  });

  const hit = (x: number, y: number) => {
    const { pts } = geom();
    let best = -1;
    let bd = 14;
    pts.forEach(([px, py], i) => {
      const d = Math.hypot(px - x, py - y);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    return best;
  };

  const item = (i: number, grp: Group | null): SelectedItem => {
    const nd = nodes[i];
    const s = subs[nd.subgroups[0]];
    const gl = (xs: number[]) => (grp ? xs.map((x) => grp.labels[x]).join(", ") : xs.join(", "));
    const facts: SelectedItem["facts"] = [
      { label: "order", value: String(s.order) },
      { label: "index", value: String(n / s.order) },
      { label: "normal", value: s.normal ? "yes" : "no" },
      { label: "generators", value: s.subgroup.generators.length ? `⟨${gl(s.subgroup.generators)}⟩` : "⟨⟩" },
      { label: "isomorphic to", value: s.identification.name + (s.identification.certain ? "" : " (probably)") },
      { label: "abelian", value: s.abelian ? "yes" : "no" },
      { label: "conjugates", value: String(data?.lattice.classes[s.class]?.length ?? nd.class_size) },
    ];
    if (grp) facts.push({ label: "elements", value: setLabel(grp, s.subgroup.elements, 12) });
    if (byClass && nd.class_size > 1) facts.push({ label: "class", value: `${nd.class_size} conjugate subgroups (showing one)` });
    return { kind: "subgroup", title: `Subgroup H = ${s.order === n ? s.identification.name : s.name}`, facts, data: { subgroup: s.subgroup.elements, generators: s.subgroup.generators } };
  };

  const live = useRef({ p, g, sel, hit, labelOf, nodes, subs, selNode });
  live.current = { p, g, sel, hit, labelOf, nodes, subs, selNode };

  const choose = (i: number, toggle: boolean) => {
    const { p, g, sel, nodes, subs, selNode } = live.current;
    if (i < 0 || !nodes[i]) return;
    if (toggle && i === selNode) {
      p.setState({ selection: { ...sel, subgroup: undefined } });
      p.select(null);
      return;
    }
    const s = subs[nodes[i].subgroups[0]];
    p.setState({ selection: { ...sel, subgroup: s.subgroup.elements } });
    p.select(item(i, g));
  };

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const move = (e: PointerEvent) => {
      const [x, y] = local(e, el);
      const i = live.current.hit(x, y);
      if (i !== hover.current) {
        hover.current = i;
        el.style.cursor = i >= 0 ? "pointer" : "";
        const L = live.current;
        const s = i >= 0 ? L.subs[L.nodes[i].subgroups[0]] : null;
        L.p.setCursor(s ? `${L.labelOf(i)} · order ${s.order}${s.normal ? " · normal" : ""}` : null);
        redraw();
      }
    };
    const leave = () => {
      hover.current = -1;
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
    const i = hit(x, y);
    if (i >= 0) choose(i, true);
    else if (sel.subgroup) {
      p.setState({ selection: { ...sel, subgroup: undefined } });
      p.select(null);
    }
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (!nodes.length) return;
    if (e.key === "Escape") {
      p.setState({ selection: undefined });
      p.select(null);
      return;
    }
    if (selNode < 0 && (e.key.startsWith("Arrow") || e.key === "Enter")) {
      // start from the whole group
      e.preventDefault();
      choose(nodes.findIndex((m) => m.order === n), false);
      return;
    }
    const cur = selNode;
    const nd = nodes[cur];
    let next = -1;
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      const row = nodes.map((m, i) => [m, i] as const).filter(([m]) => m.row === nd.row).sort((a, b) => a[0].x - b[0].x);
      const k = row.findIndex(([, i]) => i === cur) + (e.key === "ArrowRight" ? 1 : -1);
      if (row[k]) next = row[k][1];
    } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      // prefer Hasse neighbours, nearest in x
      const up = e.key === "ArrowUp";
      const nb = data!.layout.edges.filter((ed) => (up ? ed.lower === cur : ed.upper === cur)).map((ed) => (up ? ed.upper : ed.lower));
      const cand = nb.length ? nb : nodes.map((_, i) => i).filter((i) => nodes[i].row === nd.row + (up ? 1 : -1));
      let bd = Infinity;
      for (const i of cand)
        if (Math.abs(nodes[i].x - nd.x) < bd) {
          bd = Math.abs(nodes[i].x - nd.x);
          next = i;
        }
    } else if (e.key === "Enter" || e.key === " ") next = cur;
    if (next >= 0) {
      e.preventDefault();
      choose(next, false);
    }
  };

  const normals = subs.filter((s) => s.normal).length;
  const summary = data
    ? `Subgroup lattice: ${subs.length} subgroups (${normals} normal) in ${data.layout.rows.length} levels by order.` + (selNode >= 0 ? ` Selected ${labelOf(selNode)}.` : "")
    : "Subgroup lattice (loading).";

  return (
    <Frame busy={q.busy} error={q.error} summary={summary}>
      <canvas ref={ref} className="alg-canvas" tabIndex={0} onKeyDown={onKey} onClick={onClick} aria-label={summary} role="img" />
      {data && (
        <div className="view-legend alg-legend">
          <LegendRow>
            <Swatch kind="dot" colour={T().ink} /> normal
          </LegendRow>
          <LegendRow>
            <Swatch kind="ring" colour={T().cat[0]} /> not normal (colour: conjugacy class)
          </LegendRow>
          {!data.lattice.complete && <span className="warn">incomplete</span>}
        </div>
      )}
    </Frame>
  );
}
