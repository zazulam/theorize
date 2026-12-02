// Data helpers shared by several dynamics views: sampling a real function of one variable
// (including 1-D maps, which only answer `orbit`), and critical points of f(x, y).

import { array } from "../../engine/codec";
import { useQuery } from "../../engine/query";
import type { DataSource, ObjectMeta, SelectedItem } from "../types";
import { fmt, fmtPoint, type Glyph } from "./lib";

/** Whether the object is a 1-D map (answers `orbit`). */
export function isMap(o: ObjectMeta): boolean {
  return o.queries.includes("orbit") || o.queries.includes("cobweb");
}

export interface Samples {
  x: Float64Array;
  y: Float64Array;
}

/** Samples of y = f(x) on [lo, hi] (`sample.grid1d`; real functions and 1-D maps). */
export function useSamples1D(source: DataSource | null, _object: ObjectMeta, lo: number, hi: number, n: number): { data: Samples | null; busy: boolean; error: string | null } {
  const r = (v: number) => Number(v.toPrecision(8));
  return useQuery<Samples>(source, "sample.grid1d", {}, { region: { lo: [r(lo), 0], hi: [r(hi), 0] }, resolution: [n] }, (a) => ({
    x: array(a.payload.x, a.frames).slice(),
    y: array(a.payload.y, a.frames).slice(),
  }));
}

/* ── critical points of f(x, y) ── */

export interface CriticalPoint {
  x: number;
  y: number;
  f: number;
  hessian: { xx: number; xy: number; yy: number };
  eigenvalues: [number, number];
  kind: "Min" | "Max" | "Saddle" | "Degenerate" | string;
}

export function critGlyph(c: CriticalPoint): Glyph {
  const k = String(c.kind).toLowerCase();
  return k === "min" ? "min" : k === "max" ? "max" : k === "saddle" ? "saddle" : "degenerate";
}

const KIND_WORD: Record<string, string> = { min: "local minimum", max: "local maximum", saddle: "saddle point", degenerate: "degenerate (test inconclusive)" };

export function critSelection(c: CriticalPoint, name: string, scale = 1): SelectedItem {
  const k = String(c.kind).toLowerCase();
  const H = c.hessian;
  return {
    kind: "critical point",
    title: `Critical point ${fmtPoint(c.x, c.y, 4, scale)}`,
    facts: [
      { label: "type", value: KIND_WORD[k] ?? k },
      { label: `${name}(x, y)`, value: fmt(c.f, 5), approx: true },
      { label: "Hessian", value: `[${fmt(H.xx)} ${fmt(H.xy)}; ${fmt(H.xy)} ${fmt(H.yy)}]`, approx: true },
      { label: "eigenvalues", value: c.eigenvalues.map((v) => fmt(v)).join(", "), approx: true },
      { label: "det H", value: fmt(H.xx * H.yy - H.xy * H.xy), approx: true },
    ],
    data: c,
  };
}

export const critNames: Record<Glyph, string> = {
  min: "minimum",
  max: "maximum",
  saddle: "saddle",
  degenerate: "degenerate",
  stable: "stable",
  unstable: "unstable",
  centre: "centre",
};
