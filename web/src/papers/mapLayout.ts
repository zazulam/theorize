// The proof map (product design §14.4): a paper's statements as a graph, each below
// the statements it depends on. Layers are dependency depth (a statement with no
// dependencies is at the top; any other is one layer below its deepest dependency);
// within a layer, paper order, then a few barycentre sweeps so edges cross less. A
// layer wider than the view wraps onto more rows, so ~100 statements stay readable.

import type { StatementInfo } from "../schema/generated/ts/StatementInfo";

export interface MapFilter {
  sections: boolean;
  equations: boolean;
  /** Show only this statement and what it rests on (its dependencies, transitively). */
  ancestorsOf: string | null;
}

export const NODE_W = 104;
export const NODE_H = 28;
const GAP_X = 14;
const GAP_Y = 34;
const PAD = 16;

/** The statements `id` rests on, transitively (not `id` itself). */
export function ancestors(statements: StatementInfo[], id: string): Set<string> {
  const deps = new Map(statements.map((s) => [s.statement.id, s.statement.depends_on]));
  const out = new Set<string>();
  const stack = [...(deps.get(id) ?? [])];
  while (stack.length) {
    const d = stack.pop()!;
    if (out.has(d) || d === id || !deps.has(d)) continue;
    out.add(d);
    stack.push(...(deps.get(d) ?? []));
  }
  return out;
}

/** The statements the map shows, in paper order. */
export function visible(statements: StatementInfo[], f: MapFilter): StatementInfo[] {
  const keep = f.ancestorsOf ? ancestors(statements, f.ancestorsOf) : null;
  if (keep && f.ancestorsOf) keep.add(f.ancestorsOf);
  return statements.filter((s) => {
    const k = s.statement.kind;
    if (keep) return keep.has(s.statement.id);
    if (!f.sections && (k === "section" || k === "chapter")) return false;
    if (!f.equations && k === "eq") return false;
    return true;
  });
}

export interface MapNode {
  id: string;
  x: number;
  y: number;
  layer: number;
}

export interface MapEdge {
  /** The statement depended on (drawn above). */
  from: string;
  /** The statement that depends on it. */
  to: string;
}

export interface MapLayout {
  nodes: MapNode[];
  edges: MapEdge[];
  width: number;
  height: number;
}

/** Each statement's dependency depth among `ids`; a cycle is cut where it closes. */
export function depths(statements: StatementInfo[]): Map<string, number> {
  const ids = new Set(statements.map((s) => s.statement.id));
  const deps = new Map(statements.map((s) => [s.statement.id, s.statement.depends_on.filter((d) => ids.has(d) && d !== s.statement.id)]));
  const depth = new Map<string, number>();
  const visiting = new Set<string>();
  const visit = (id: string): number => {
    const known = depth.get(id);
    if (known !== undefined) return known;
    if (visiting.has(id)) return -1; // a cycle: this edge doesn't push it down
    visiting.add(id);
    let d = 0;
    for (const p of deps.get(id) ?? []) d = Math.max(d, visit(p) + 1);
    visiting.delete(id);
    depth.set(id, d);
    return d;
  };
  for (const s of statements) visit(s.statement.id);
  return depth;
}

/** Lay the statements out in `width` pixels: positions are each node's top-left. */
export function layout(statements: StatementInfo[], width: number): MapLayout {
  const order = new Map(statements.map((s, i) => [s.statement.id, i]));
  const depth = depths(statements);
  const layers: string[][] = [];
  for (const s of statements) {
    const d = depth.get(s.statement.id) ?? 0;
    (layers[d] ??= []).push(s.statement.id);
  }
  const deps = new Map(statements.map((s) => [s.statement.id, s.statement.depends_on.filter((d) => order.has(d))]));
  // Barycentre sweeps: a node sits near the average place of what it depends on.
  const pos = new Map<string, number>();
  const place = () => layers.forEach((l) => l?.forEach((id, i) => pos.set(id, l.length > 1 ? i / (l.length - 1) : 0.5)));
  place();
  for (let sweep = 0; sweep < 3; sweep++) {
    for (let k = 1; k < layers.length; k++) {
      const l = layers[k];
      if (!l) continue;
      const bary = new Map(
        l.map((id) => {
          const ps = (deps.get(id) ?? []).map((d) => pos.get(d)).filter((x): x is number => x !== undefined);
          return [id, ps.length ? ps.reduce((a, b) => a + b, 0) / ps.length : (pos.get(id) ?? 0.5)];
        }),
      );
      l.sort((a, b) => bary.get(a)! - bary.get(b)! || order.get(a)! - order.get(b)!);
    }
    place();
  }
  const perRow = Math.max(1, Math.floor((width - 2 * PAD + GAP_X) / (NODE_W + GAP_X)));
  const nodes: MapNode[] = [];
  let y = PAD;
  let widest = 0;
  layers.forEach((l, layer) => {
    if (!l?.length) return;
    for (let start = 0; start < l.length; start += perRow) {
      const row = l.slice(start, start + perRow);
      const rowW = row.length * NODE_W + (row.length - 1) * GAP_X;
      widest = Math.max(widest, rowW);
      const x0 = Math.max(PAD, (width - rowW) / 2);
      row.forEach((id, i) => nodes.push({ id, x: x0 + i * (NODE_W + GAP_X), y, layer }));
      y += NODE_H + (start + perRow < l.length ? GAP_X : GAP_Y);
    }
  });
  const edges: MapEdge[] = [];
  for (const s of statements) for (const d of deps.get(s.statement.id) ?? []) if (d !== s.statement.id) edges.push({ from: d, to: s.statement.id });
  return { nodes, edges, width: Math.max(width, widest + 2 * PAD), height: y - GAP_Y + PAD + NODE_H / 2 };
}

/** The status a node is coloured by: the strongest it has. Statuses this client doesn't
 *  know (added later) come after the ones it does, so a node still shows something. */
const STRENGTH = ["proved_here", "formalized", "checked", "instantiated", "relied_on", "read"];
export function mainStatus(statuses: string[]): string | null {
  for (const s of STRENGTH) if (statuses.includes(s)) return s;
  return statuses[0] ?? null;
}

/** An edge's path, from the bottom of the node depended on to the top of the one that
 *  depends on it (or, when that one isn't below, around the side). */
export function edgePath(a: MapNode, b: MapNode): string {
  const x1 = a.x + NODE_W / 2;
  const y1 = a.y + NODE_H;
  const x2 = b.x + NODE_W / 2;
  const y2 = b.y;
  if (y2 > y1) {
    const m = (y2 - y1) / 2;
    return `M${x1},${y1} C${x1},${y1 + m} ${x2},${y2 - m} ${x2},${y2}`;
  }
  // Same row or upwards (a cycle): leave from the side and loop.
  const sx = a.x + NODE_W;
  const sy = a.y + NODE_H / 2;
  const ex = b.x + NODE_W;
  const ey = b.y + NODE_H / 2;
  const bulge = 30 + Math.abs(ey - sy) / 4;
  return `M${sx},${sy} C${sx + bulge},${sy} ${ex + bulge},${ey} ${ex},${ey}`;
}
