import { describe, expect, it } from "vitest";
import { eigenvector, parseRepr, reconstruct, singularValues, symEigenvalues, type Eigen } from "./matrix";

const close = (a: number[], b: number[], digits = 9) => {
  expect(a).toHaveLength(b.length);
  a.forEach((x, i) => expect(x).toBeCloseTo(b[i], digits));
};

describe("parseRepr", () => {
  it("reads a mat(…) repr, including typographic minus signs", () => {
    expect(parseRepr("mat(1, 2; 3, −4)", 2, 2)).toEqual([1, 2, 3, -4]);
  });
  it("rejects the wrong shape or anything else", () => {
    expect(parseRepr("mat(1, 2; 3)", 2, 2)).toBeNull();
    expect(parseRepr("[[1,2],[3,4]]", 2, 2)).toBeNull();
    expect(parseRepr(null, 2, 2)).toBeNull();
  });
});

describe("symEigenvalues", () => {
  it("finds the eigenvalues of a symmetric matrix, descending", () => {
    close(symEigenvalues([2, 1, 1, 2], 2), [3, 1]);
    close(symEigenvalues([4, 0, 0, 0, -1, 0, 0, 0, 2], 3), [4, 2, -1]);
  });

  it("keeps trace and determinant (3×3 with off-diagonal terms)", () => {
    const S = [6, 2, 1, 2, 3, 1, 1, 1, 1];
    const ev = symEigenvalues(S, 3);
    const det = 6 * (3 - 1) - 2 * (2 - 1) + 1 * (2 - 3);
    expect(ev.reduce((a, b) => a + b)).toBeCloseTo(10, 9);
    expect(ev.reduce((a, b) => a * b)).toBeCloseTo(det, 9);
  });
});

describe("singularValues", () => {
  it("are the square roots of the Gram matrix's eigenvalues", () => {
    close(singularValues([3, 0, 4, 5], 2, 2), [Math.sqrt(45), Math.sqrt(5)]);
  });
  it("handle wide and tall matrices alike", () => {
    const wide = [1, 0, 0, 0, 2, 0]; // 2×3
    const tall = [1, 0, 0, 2, 0, 0]; // 3×2, its transpose
    close(singularValues(wide, 2, 3), [2, 1]);
    close(singularValues(tall, 3, 2), [2, 1]);
  });
});

describe("reconstruct", () => {
  it("recovers A = VΛV⁻¹ for real eigenvectors", () => {
    const e: Eigen = { values: [[3, 0], [1, 0]], vectors: { rows: 2, cols: 2, data: [[1, 0], [1, 0], [1, 0], [-1, 0]] } };
    expect(reconstruct(e)).toEqual([2, 1, 1, 2]);
  });

  it("recovers a rotation from complex eigenpairs", () => {
    // [[0,-1],[1,0]] has eigenvalues ±i with eigenvectors (1, ∓i)
    const e: Eigen = { values: [[0, 1], [0, -1]], vectors: { rows: 2, cols: 2, data: [[1, 0], [1, 0], [0, -1], [0, 1]] } };
    expect(reconstruct(e)).toEqual([0, -1, 1, 0]);
  });

  it("gives up when the eigenvectors are dependent", () => {
    const e: Eigen = { values: [[1, 0], [1, 0]], vectors: { rows: 2, cols: 2, data: [[1, 0], [2, 0], [1, 0], [2, 0]] } };
    expect(reconstruct(e)).toBeNull();
  });
});

describe("eigenvector", () => {
  it("normalises to unit length with the largest component real and positive", () => {
    const e: Eigen = { values: [[0, 1]], vectors: { rows: 2, cols: 1, data: [[0, -2], [1, 0]] } };
    const v = eigenvector(e, 0);
    const norm = Math.hypot(...v.flat());
    expect(norm).toBeCloseTo(1, 12);
    // largest was -2i: rotated to +2 (then normalised)
    expect(v[0][0]).toBeGreaterThan(0);
    expect(v[0][1]).toBeCloseTo(0, 12);
  });
});
