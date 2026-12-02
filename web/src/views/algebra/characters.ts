// Character tables: the `structure.characters` payload (also inside `rep.character`),
// derived facts (Frobenius–Schur indicators from the power map when the source gives none,
// inner products, kernels, centres) and value formatting.

import { katexHtml } from "../../editor/math";
import { fmt, mix, oklchHex, T } from "./common";

export interface Cx {
  re: number;
  im: number;
}

export interface CharValue extends Cx {
  text: string | null;
  latex: string | null;
}

export interface ClassInfo {
  rep: string;
  size: number;
  order: number;
  centralizer: number;
  /** Class index of g². */
  square: number;
}

export interface Character {
  name: string;
  degree: number;
  /** Frobenius–Schur indicator: 1 real, 0 complex, −1 quaternionic. */
  indicator: 1 | 0 | -1 | null;
  /** True when the indicator was computed here from the power map (the source gave none). */
  indicatorDerived: boolean;
  kernel: number[];
  values: CharValue[];
}

export interface CharTable {
  method: string;
  order: number;
  exact: boolean;
  residual: number;
  gap: boolean;
  classes: ClassInfo[];
  characters: Character[];
  /** Every value is real. */
  real: boolean;
}

const num = (v: unknown, d = NaN) => (v === null || v === undefined ? d : Number(v));

export function cx(v: unknown): Cx {
  if (typeof v === "number") return { re: v, im: 0 };
  if (Array.isArray(v)) return { re: num(v[0], 0), im: num(v[1], 0) };
  const o = (v ?? {}) as Record<string, unknown>;
  return { re: num(o.re, 0), im: num(o.im, 0) };
}

/** Decode a `structure.characters` payload. */
export function parseTable(d: Record<string, unknown> | null | undefined): CharTable | null {
  if (!d || !Array.isArray(d.classes) || !Array.isArray(d.characters)) return null;
  const order = num(d.order, 0);
  const classes: ClassInfo[] = (d.classes as Record<string, unknown>[]).map((c, k) => {
    const size = num(c.size, 1);
    return {
      rep: String(c.rep ?? `C${k + 1}`),
      size,
      order: num(c.order, 0),
      centralizer: num(c.centralizer, order && size ? order / size : NaN),
      square: Number.isInteger(c.square) ? (c.square as number) : -1,
    };
  });
  let real = true;
  const characters: Character[] = (d.characters as Record<string, unknown>[]).map((ch, i) => {
    const values: CharValue[] = ((ch.values as unknown[]) ?? []).map((v) => {
      const z = cx(v);
      const o = (v ?? {}) as Record<string, unknown>;
      if (Math.abs(z.im) > 1e-9) real = false;
      return { ...z, text: typeof o.text === "string" ? o.text : null, latex: typeof o.latex === "string" ? o.latex : null };
    });
    const given = ch.indicator;
    let indicator: Character["indicator"] = given === 1 || given === 0 || given === -1 ? given : null;
    let derived = false;
    if (indicator === null && order > 0 && classes.every((c) => c.square >= 0 && c.square < values.length)) {
      // ν(χ) = (1/|G|) Σ_g χ(g²), summed by class with the power map
      let s = 0;
      classes.forEach((c) => (s += c.size * values[c.square].re));
      const nu = Math.round(s / order);
      if (Math.abs(s / order - nu) < 1e-6 && nu >= -1 && nu <= 1) {
        indicator = nu as 1 | 0 | -1;
        derived = true;
      }
    }
    return {
      name: String(ch.name ?? `χ${i + 1}`),
      degree: num(ch.degree, values[0]?.re ?? 0),
      indicator,
      indicatorDerived: derived,
      kernel: Array.isArray(ch.kernel) ? (ch.kernel as number[]) : [],
      values,
    };
  });
  const method = String(d.method ?? "");
  return {
    method,
    order,
    exact: !!d.exact,
    residual: num(d.residual, 0),
    gap: /gap/i.test(method),
    classes,
    characters,
    real,
  };
}

/** ⟨a, b⟩ = (1/|G|) Σ_classes |C| a(g) conj(b(g)). */
export function inner(t: CharTable, a: Cx[], b: Cx[]): Cx {
  let re = 0,
    im = 0;
  t.classes.forEach((c, k) => {
    const x = a[k],
      y = b[k];
    if (!x || !y) return;
    re += c.size * (x.re * y.re + x.im * y.im);
    im += c.size * (x.im * y.re - x.re * y.im);
  });
  return { re: re / t.order, im: im / t.order };
}

/** Classes where |χ(g)| = χ(1): the centre Z(χ) (as class indices). */
export function centreClasses(t: CharTable, ch: Character): number[] {
  return t.classes.map((_, k) => k).filter((k) => Math.abs(Math.hypot(ch.values[k].re, ch.values[k].im) - ch.degree) < 1e-6);
}

export const near = (x: number, y: number, tol = 1e-6) => Math.abs(x - y) <= tol * Math.max(1, Math.abs(y));

/** An integer if x is one (to 1e-6), else null. */
export function asInt(x: number): number | null {
  const r = Math.round(x);
  return Math.abs(x - r) < 1e-6 ? r : null;
}

/** A complex number in plain text: "3", "−0.5 + 0.866i", "≈" left to the caller. */
export function cxText(z: Cx, sig = 4): string {
  const r = Math.abs(z.re) < 1e-12 ? 0 : z.re;
  const i = Math.abs(z.im) < 1e-12 ? 0 : z.im;
  const f = (x: number) => {
    const n = asInt(x);
    return (n !== null ? String(n) : fmt(x, sig)).replace("-", "−");
  };
  if (Math.abs(i) < 1e-9) return f(r);
  const im = Math.abs(i);
  const ims = (asInt(im) === 1 ? "" : f(im)) + "i";
  if (Math.abs(r) < 1e-9) return (i < 0 ? "−" : "") + ims;
  return `${f(r)} ${i < 0 ? "−" : "+"} ${ims}`;
}

/** True when the number is shown exactly by `cxText` (integer real and imaginary parts). */
export const cxIsInt = (z: Cx) => asInt(z.re) !== null && asInt(z.im) !== null;

/** Display of a character value: KaTeX for exact values (unless `numeric`), else digits with ≈. */
export function valueHtml(v: CharValue, numeric: boolean): { html: string; approx: boolean; frac?: boolean } {
  if (!numeric && v.latex) {
    // tidy "\frac{-1}{2}" into "-\frac{1}{2}"
    const latex = v.latex.replace(/\\frac\{-([^{}]+)\}\{([^{}]+)\}/g, "-\\frac{$1}{$2}");
    return { html: katexHtml(latex, false), approx: false, frac: latex.includes("\\frac") };
  }
  const exact = cxIsInt(v);
  return { html: escape(cxText(v)), approx: !exact };
}

export function escape(s: string): string {
  return s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);
}

/** Small numbers in scientific form ("2.2e−15"), others to `sig` digits. */
export function sci(x: number, sig = 2): string {
  if (!Number.isFinite(x)) return "–";
  if (x === 0) return "0";
  if (Math.abs(x) < 1e-3 || Math.abs(x) >= 1e6) return x.toExponential(sig - 1).replace("e-", "e−").replace("e+", "e");
  return fmt(x, sig + 1);
}

/** "χ12" → KaTeX χ₁₂ (other names as they are). */
export function charNameHtml(name: string): string {
  const m = /^χ(\d+)$/.exec(name);
  return m ? katexHtml(`\\chi_{${m[1]}}`, false) : katexHtml(`\\text{${name.replace(/[{}\\]/g, "")}}`, false);
}

export function charNameLatex(name: string): string {
  const m = /^χ(\d+)$/.exec(name);
  return m ? `\\chi_{${m[1]}}` : `\\text{${name.replace(/[{}\\]/g, "")}}`;
}

/** "χ3" → "χ₃" for plain text. */
export function charNameText(name: string): string {
  return name.replace(/\d/g, (d) => "₀₁₂₃₄₅₆₇₈₉"[Number(d)]);
}

export const INDICATOR: Record<string, { word: string; long: string }> = {
  "1": { word: "real", long: "ν = 1: real (realisable over ℝ)" },
  "0": { word: "complex", long: "ν = 0: complex (not real-valued; χ ≠ χ̄)" },
  "-1": { word: "quaternionic", long: "ν = −1: quaternionic (real-valued, not realisable over ℝ)" },
};

/* ── cell colours ─────────────────────────────────────────────────── */

/**
 * Background of a value cell: a diverging heat by χ(g)/χ(1) for real tables (warm
 * positive, sky negative, as the matrix view), a phase wheel (hue = arg, strength = |χ(g)|/χ(1))
 * when the table has complex values.
 */
export function cellColour(v: Cx, degree: number, complex: boolean): string {
  const t = T();
  const d = Math.max(1e-9, Math.abs(degree));
  if (!complex) {
    const u = Math.max(-1, Math.min(1, v.re / d));
    if (Math.abs(u) < 1e-9) return t.panel;
    return mix(t.panel, u > 0 ? t.s1 : t.s2, 0.1 + 0.5 * Math.sqrt(Math.abs(u)));
  }
  const m = Math.min(1, Math.hypot(v.re, v.im) / d);
  if (m < 1e-9) return t.panel;
  return mix(t.panel, phaseHex(Math.atan2(v.im, v.re)), 0.1 + 0.5 * Math.sqrt(m));
}

/** The phase wheel: arg 0 warm (as positive reals in the heat), equal lightness. */
export function phaseHex(arg: number): string {
  return oklchHex(0.74, 0.13, 29 + (arg * 180) / Math.PI);
}

export function phaseGradient(): string {
  const stops = [-1, -0.5, 0, 0.5, 1].map((k, i) => `${phaseHex(k * Math.PI)} ${i * 25}%`);
  return `linear-gradient(90deg, ${stops.join(", ")})`;
}

export function heatGradient(): string {
  const t = T();
  return `linear-gradient(90deg, ${mix(t.panel, t.s2, 0.6)} 0%, ${t.panel} 50%, ${mix(t.panel, t.s1, 0.6)} 100%)`;
}
