// Matrix data for the linear-algebra views: entries (`structure.entries`), analysis,
// eigen-decomposition and singular values. Sources without `structure.entries` (older
// engines) fall back to `structure.analysis` (2×2, 3×3), the object's repr, or V·Λ·V⁻¹.

import { useMemo } from "react";
import { array } from "../../engine/codec";
import { useQuery } from "../../engine/query";
import type { DataSource, ObjectMeta } from "../types";

export type Cx = [number, number];

export interface Eigen {
  values: Cx[];
  /** row-major, columns are eigenvectors */
  vectors: { rows: number; cols: number; data: Cx[] };
}

export interface MatrixInfo {
  rows: number;
  cols: number;
  /** row-major entries, or null if they can't be recovered */
  a: number[] | null;
  /** where the entries came from */
  from: "entries" | "analysis" | "repr" | "eigen" | null;
  analysis: Record<string, any> | null; // eslint-disable-line @typescript-eslint/no-explicit-any
  eigen: Eigen | null;
  jordan: { exact: string | null; approx: Cx; multiplicity: number }[] | null;
  busy: boolean;
  error: string | null;
}

export function dims(o: ObjectMeta): [number, number] {
  const n = Number(o.type.params?.n ?? 0);
  const m = Number(o.type.params?.m ?? n);
  return [n, m];
}

export function parseRepr(repr: unknown, rows: number, cols: number): number[] | null {
  if (typeof repr !== "string") return null;
  const m = /^\s*mat\((.*)\)\s*$/s.exec(repr);
  if (!m) return null;
  const out = m[1].split(";").flatMap((r) => r.split(",").map((x) => Number(x.trim().replace("−", "-"))));
  return out.length === rows * cols && out.every(Number.isFinite) ? out : null;
}

export function useMatrix(object: ObjectMeta, source: DataSource | null, need: { eigen?: boolean; jordan?: boolean } = {}): MatrixInfo {
  const [rows, cols] = dims(object);
  const small = rows === cols && (rows === 2 || rows === 3);
  const an = useQuery<Record<string, any>>(source, small ? "structure.analysis" : null, {}, {}, (a) => a.payload?.analysis ?? null); // eslint-disable-line @typescript-eslint/no-explicit-any
  const square = rows === cols && rows > 0;
  const ei = useQuery<Eigen>(source, square && (need.eigen || (!small && !object.queries.includes("structure.entries"))) ? "spectrum.eigen" : null, {}, {}, (a) => a.payload);
  const jo = useQuery<MatrixInfo["jordan"]>(source, square && need.jordan ? "exact.jordan" : null, {}, {}, (a) => {
    const p = a.payload ?? {};
    const body = p.Numeric ?? p.Exact ?? p.exact ?? p;
    const list = body?.eigenvalues;
    return Array.isArray(list)
      ? list.map((e: { exact?: unknown; approx?: Cx; value?: Cx; multiplicity?: number }) => ({
          exact: typeof e.exact === "string" ? e.exact : e.exact ? JSON.stringify(e.exact) : null,
          approx: (e.approx ?? e.value ?? [NaN, NaN]) as Cx,
          multiplicity: e.multiplicity ?? 1,
        }))
      : null;
  });
  const hasEntries = object.queries.includes("structure.entries");
  const en = useQuery<number[] | null>(source, hasEntries ? "structure.entries" : null, {}, {}, (a) => {
    const d = Array.from(array(a.payload?.data, a.frames));
    return d.length === (a.payload?.rows ?? rows) * (a.payload?.cols ?? cols) ? d : null;
  });
  const repr = (object as unknown as { repr?: unknown }).repr;
  const a = useMemo(() => {
    if (en.data) return { a: en.data, from: "entries" as const };
    const m = an.data?.matrix;
    if (Array.isArray(m) && m.length === rows * cols) return { a: m as number[], from: "analysis" as const };
    const r = parseRepr(repr, rows, cols);
    if (r) return { a: r, from: "repr" as const };
    if (ei.data) {
      const x = reconstruct(ei.data);
      if (x) return { a: x, from: "eigen" as const };
    }
    return { a: null, from: null };
  }, [en.data, an.data, repr, ei.data, rows, cols]);
  return {
    rows,
    cols,
    a: a.a,
    from: a.from,
    analysis: an.data ?? null,
    eigen: ei.data ?? null,
    jordan: jo.data ?? null,
    busy: en.busy || an.busy || ei.busy || jo.busy,
    error: en.error ?? an.error ?? ei.error ?? null,
  };
}

// ── complex linear algebra (small) ───────────────────────────────────────────

const cm = (a: Cx, b: Cx): Cx => [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]];
const cd = (a: Cx, b: Cx): Cx => {
  const d = b[0] * b[0] + b[1] * b[1];
  return [(a[0] * b[0] + a[1] * b[1]) / d, (a[1] * b[0] - a[0] * b[1]) / d];
};

/** A = V Λ V⁻¹ (real part), or null when V is (numerically) singular. */
export function reconstruct(e: Eigen): number[] | null {
  const n = e.vectors.rows;
  if (!n || e.vectors.cols !== n || e.values.length !== n) return null;
  const V = (i: number, j: number) => e.vectors.data[i * n + j];
  // invert V by Gauss–Jordan with partial pivoting
  const M: Cx[][] = Array.from({ length: n }, (_, i) => [...Array.from({ length: n }, (_, j) => V(i, j)), ...Array.from({ length: n }, (_, j) => (i === j ? [1, 0] : [0, 0]) as Cx)]);
  for (let c = 0; c < n; c++) {
    let piv = c;
    for (let r = c + 1; r < n; r++) if (Math.hypot(...M[r][c]) > Math.hypot(...M[piv][c])) piv = r;
    if (Math.hypot(...M[piv][c]) < 1e-10) return null;
    [M[c], M[piv]] = [M[piv], M[c]];
    const p = M[c][c];
    for (let j = 0; j < 2 * n; j++) M[c][j] = cd(M[c][j], p);
    for (let r = 0; r < n; r++) {
      if (r === c) continue;
      const f = M[r][c];
      if (f[0] === 0 && f[1] === 0) continue;
      for (let j = 0; j < 2 * n; j++) {
        const t = cm(f, M[c][j]);
        M[r][j] = [M[r][j][0] - t[0], M[r][j][1] - t[1]];
      }
    }
  }
  const out: number[] = [];
  for (let i = 0; i < n; i++)
    for (let j = 0; j < n; j++) {
      let s: Cx = [0, 0];
      for (let k = 0; k < n; k++) {
        const t = cm(cm(V(i, k), e.values[k]), M[k][n + j]);
        s = [s[0] + t[0], s[1] + t[1]];
      }
      out.push(Math.abs(s[0]) < 1e-12 ? 0 : Math.round(s[0] * 1e10) / 1e10);
    }
  return out;
}

/** Eigenvalues of a symmetric matrix (cyclic Jacobi), descending. */
export function symEigenvalues(S: number[], n: number): number[] {
  const A = S.slice();
  for (let sweep = 0; sweep < 60; sweep++) {
    let off = 0;
    for (let p = 0; p < n; p++) for (let q = p + 1; q < n; q++) off += A[p * n + q] ** 2;
    if (off < 1e-22) break;
    for (let p = 0; p < n; p++)
      for (let q = p + 1; q < n; q++) {
        const apq = A[p * n + q];
        if (Math.abs(apq) < 1e-300) continue;
        const th = (A[q * n + q] - A[p * n + p]) / (2 * apq);
        const t = Math.sign(th || 1) / (Math.abs(th) + Math.sqrt(th * th + 1));
        const c = 1 / Math.sqrt(t * t + 1);
        const s = t * c;
        for (let k = 0; k < n; k++) {
          const akp = A[k * n + p];
          const akq = A[k * n + q];
          A[k * n + p] = c * akp - s * akq;
          A[k * n + q] = s * akp + c * akq;
        }
        for (let k = 0; k < n; k++) {
          const apk = A[p * n + k];
          const aqk = A[q * n + k];
          A[p * n + k] = c * apk - s * aqk;
          A[q * n + k] = s * apk + c * aqk;
        }
      }
  }
  return Array.from({ length: n }, (_, i) => A[i * n + i]).sort((x, y) => y - x);
}

/** Singular values of a rows × cols matrix, descending. */
export function singularValues(a: number[], rows: number, cols: number): number[] {
  const k = Math.min(rows, cols);
  // Gram matrix of the smaller side
  const useCols = cols <= rows;
  const m = useCols ? cols : rows;
  const G = new Array(m * m).fill(0);
  for (let i = 0; i < m; i++)
    for (let j = 0; j < m; j++) {
      let s = 0;
      if (useCols) for (let r = 0; r < rows; r++) s += a[r * cols + i] * a[r * cols + j];
      else for (let c = 0; c < cols; c++) s += a[i * cols + c] * a[j * cols + c];
      G[i * m + j] = s;
    }
  return symEigenvalues(G, m)
    .slice(0, k)
    .map((x) => Math.sqrt(Math.max(0, x)));
}

/** An eigenvector (column j) normalised so its largest component is real and positive. */
export function eigenvector(e: Eigen, j: number): Cx[] {
  const n = e.vectors.rows;
  const v = Array.from({ length: n }, (_, i) => e.vectors.data[i * e.vectors.cols + j]);
  let big = v[0];
  for (const x of v) if (Math.hypot(...x) > Math.hypot(...big)) big = x;
  const mag = Math.hypot(...big) || 1;
  const ph: Cx = [big[0] / mag, -big[1] / mag];
  let norm = 0;
  for (const x of v) norm += x[0] * x[0] + x[1] * x[1];
  norm = Math.sqrt(norm) || 1;
  return v.map((x) => {
    const y = cm(x, ph);
    return [y[0] / norm, y[1] / norm];
  });
}
