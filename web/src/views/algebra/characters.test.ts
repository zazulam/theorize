import { describe, expect, it } from "vitest";
import { asInt, centreClasses, cx, cxText, inner, parseTable } from "./characters";

// S3: classes e (1), transpositions (3), 3-cycles (2); squares land in e, e, 3-cycles.
const S3 = parseTable({
  order: 6,
  method: "exact",
  exact: true,
  classes: [
    { rep: "e", size: 1, order: 1, square: 0 },
    { rep: "(12)", size: 3, order: 2, square: 0 },
    { rep: "(123)", size: 2, order: 3, square: 2 },
  ],
  characters: [
    { name: "χ1", values: [1, 1, 1] },
    { name: "χ2", values: [1, -1, 1] },
    { name: "χ3", values: [2, 0, -1] },
  ],
})!;

// C3: complex characters, ω = e^{2πi/3}.
const w = { re: -0.5, im: Math.sqrt(3) / 2 };
const wb = { re: -0.5, im: -Math.sqrt(3) / 2 };
const C3 = parseTable({
  order: 3,
  method: "GAP",
  classes: [
    { rep: "e", size: 1, order: 1, square: 0 },
    { rep: "g", size: 1, order: 3, square: 2 },
    { rep: "g²", size: 1, order: 3, square: 1 },
  ],
  characters: [
    { name: "χ1", values: [1, 1, 1] },
    { name: "χ2", values: [1, w, wb] },
    { name: "χ3", values: [1, wb, w] },
  ],
})!;

const values = (t: typeof S3, i: number) => t.characters[i].values;

describe("parseTable", () => {
  it("reads classes, centralisers and degrees", () => {
    expect(S3.classes.map((c) => c.centralizer)).toEqual([6, 2, 3]);
    expect(S3.characters.map((c) => c.degree)).toEqual([1, 1, 2]);
    expect(S3.real).toBe(true);
    expect(C3.real).toBe(false);
    expect(C3.gap).toBe(true);
  });

  it("derives Frobenius–Schur indicators from the power map", () => {
    expect(S3.characters.map((c) => c.indicator)).toEqual([1, 1, 1]);
    expect(C3.characters.map((c) => c.indicator)).toEqual([1, 0, 0]);
    expect(C3.characters[1].indicatorDerived).toBe(true);
  });

  it("keeps an indicator the engine gives", () => {
    const t = parseTable({ order: 1, classes: [{ size: 1 }], characters: [{ values: [1], indicator: -1 }] })!;
    expect(t.characters[0].indicator).toBe(-1);
    expect(t.characters[0].indicatorDerived).toBe(false);
  });

  it("rejects a payload without classes or characters", () => {
    expect(parseTable(null)).toBeNull();
    expect(parseTable({ classes: [] })).toBeNull();
  });
});

describe("inner product", () => {
  it("makes the irreducible characters orthonormal", () => {
    for (const t of [S3, C3])
      for (let i = 0; i < 3; i++)
        for (let j = 0; j < 3; j++) {
          const z = inner(t, values(t, i), values(t, j));
          expect(z.re).toBeCloseTo(i === j ? 1 : 0, 9);
          expect(z.im).toBeCloseTo(0, 9);
        }
  });

  it("decomposes the regular representation by degree", () => {
    const regular = [cx(6), cx(0), cx(0)];
    expect(S3.characters.map((c) => inner(S3, regular, c.values).re)).toEqual([1, 1, 2]);
  });
});

describe("helpers", () => {
  it("finds a character's centre", () => {
    expect(centreClasses(S3, S3.characters[0])).toEqual([0, 1, 2]);
    expect(centreClasses(S3, S3.characters[2])).toEqual([0]);
  });

  it("reads complex values in every form the engine sends", () => {
    expect(cx(2)).toEqual({ re: 2, im: 0 });
    expect(cx([1, -1])).toEqual({ re: 1, im: -1 });
    expect(cx({ re: 0.5 })).toEqual({ re: 0.5, im: 0 });
  });

  it("recognises near-integers", () => {
    expect(asInt(2.0000000001)).toBe(2);
    expect(asInt(-1)).toBe(-1);
    expect(asInt(0.5)).toBeNull();
  });

  it("writes complex numbers readably", () => {
    expect(cxText({ re: 2, im: 0 })).not.toMatch(/i/);
    expect(cxText(w)).toMatch(/i/);
  });
});
