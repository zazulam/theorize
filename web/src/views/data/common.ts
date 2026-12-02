// Shared bits for the data views (projection, spectrum density): the shape of a data
// matrix whichever host made it, label decoding, and the KS verdict wording.

import { array } from "../../engine/codec";
import type { Answer, ObjectMeta } from "../types";

/** Rows × columns of a matrix-like object: native `{n, m}`, NumPy / torch `{shape}`, Dataset `{n, d}`. */
export function shapeOf(o: ObjectMeta): [number, number] {
  const p = (o.type.params ?? {}) as Record<string, unknown>;
  if (Array.isArray(p.shape)) return [Number(p.shape[0] ?? 0), Number(p.shape[1] ?? 1)];
  const n = Number(p.n ?? 0);
  return [n, Number(p.d ?? p.m ?? n)];
}

export const isDataset = (o: ObjectMeta) => o.type.name === "Dataset";

/** `data.labels`: per-row class index (into `classes`) or a continuous value. */
export interface Labels {
  kind: "classes" | "continuous";
  values: Float64Array;
  classes: number[];
  names: string[] | null;
}

export function readLabels(a: Answer): Labels | null {
  const p = a.payload ?? {};
  if (p.labels === null || p.labels === undefined) return null;
  const values = array(p.labels, a.frames);
  if (!values.length) return null;
  const kind = p.kind === "continuous" ? "continuous" : "classes";
  let classes: number[] = Array.isArray(p.classes) ? p.classes.map(Number) : [];
  if (kind === "classes" && !classes.length) classes = [...new Set(Array.from(values))].sort((x, y) => x - y);
  const names = Array.isArray(p.names) ? p.names.map(String) : null;
  return { kind, values, classes, names };
}

/** The name of a class value. */
export function className(l: Labels, v: number): string {
  const i = l.classes.indexOf(v);
  if (l.names && i >= 0 && l.names[i] !== undefined) return l.names[i];
  return Number.isInteger(v) ? String(v) : String(Math.round(v * 1000) / 1000);
}

/** KS distance in words. Thresholds follow help/views/spectrum.md. */
export function ksVerdict(ks: number): { word: string; tone: "pass" | "warn" | "fail" } {
  if (ks < 0.05) return { word: "fits", tone: "pass" };
  if (ks < 0.1) return { word: "rough fit", tone: "warn" };
  return { word: "doesn’t fit", tone: "fail" };
}

const SUB = "₀₁₂₃₄₅₆₇₈₉";
export const subscript = (k: number) => String(k).replace(/\d/g, (d) => SUB[+d]);
