import { describe, expect, it } from "vitest";
import { cosets, derive, elementItem, generated, isNormal, readSel, setLabel } from "./groups";

// S3 as permutations of {0,1,2}, composed right to left: (a∘b)(x) = a(b(x)).
const PERMS = [
  [0, 1, 2], // e
  [1, 0, 2], // (01)
  [2, 1, 0], // (02)
  [0, 2, 1], // (12)
  [1, 2, 0], // (012)
  [2, 0, 1], // (021)
];
const LABELS = ["e", "(01)", "(02)", "(12)", "(012)", "(021)"];
const key = (p: number[]) => p.join("");
const index = new Map(PERMS.map((p, i) => [key(p), i]));
const TABLE = PERMS.map((a) => PERMS.map((b) => index.get(key(b.map((x) => a[x])))!));
const CLASSES = [[0], [1, 2, 3], [4, 5]];
const CLASS_OF = [0, 1, 1, 1, 2, 2];
const S3 = derive(LABELS, TABLE, CLASS_OF, CLASSES);

// Z/4 with the identity not first, to check it is found rather than assumed.
const Z4 = derive(["1", "0", "2", "3"], [
  // elements are labels; entry = index of (a+b) mod 4
  [2, 0, 3, 1],
  [0, 1, 2, 3],
  [3, 2, 1, 0],
  [1, 3, 0, 2],
], null, null);

describe("derive", () => {
  it("finds the identity, inverses and element orders", () => {
    expect(S3.identity).toBe(0);
    expect(S3.order).toEqual([1, 2, 2, 2, 3, 3]);
    expect(S3.inverse).toEqual([0, 1, 2, 3, 5, 4]);
    for (let x = 0; x < S3.n; x++) expect(TABLE[x][S3.inverse[x]]).toBe(S3.identity);
  });

  it("finds an identity that isn't the first element", () => {
    expect(Z4.identity).toBe(1);
    expect(Z4.order).toEqual([4, 1, 2, 4]);
    expect(Z4.labels[Z4.inverse[0]]).toBe("3");
  });
});

describe("subgroups and cosets", () => {
  it("generates the closure of the generators", () => {
    expect(generated(S3, [4])).toEqual([0, 4, 5]);
    expect(generated(S3, [1])).toEqual([0, 1]);
    expect(generated(S3, [1, 4])).toEqual([0, 1, 2, 3, 4, 5]);
    expect(generated(S3, [])).toEqual([0]);
  });

  it("tells normal subgroups from the rest", () => {
    expect(isNormal(S3, [0, 4, 5])).toBe(true); // A3
    expect(isNormal(S3, [0, 1])).toBe(false);
    expect(isNormal(S3, [0])).toBe(true);
  });

  it("partitions the group into cosets, H first", () => {
    for (const side of ["left", "right"] as const) {
      const c = cosets(S3, [0, 1], side);
      expect(c.members).toHaveLength(3);
      expect(c.members[0]).toEqual([0, 1]);
      expect(c.members.flat().sort()).toEqual([0, 1, 2, 3, 4, 5]);
      c.members.forEach((block, k) => block.forEach((x) => expect(c.cosetOf[x]).toBe(k)));
    }
  });

  it("gives different left and right cosets for a non-normal subgroup", () => {
    const left = cosets(S3, [0, 1], "left").members.map((b) => [...b].sort().join());
    const right = cosets(S3, [0, 1], "right").members.map((b) => [...b].sort().join());
    expect(new Set(left)).not.toEqual(new Set(right));
    // …and the same ones for a normal subgroup
    const l = cosets(S3, [0, 4, 5], "left").members.map((b) => [...b].sort().join());
    const r = cosets(S3, [0, 4, 5], "right").members.map((b) => [...b].sort().join());
    expect(new Set(l)).toEqual(new Set(r));
  });
});

describe("selection and inspector", () => {
  it("drops selection entries that aren't elements", () => {
    expect(readSel({ selection: { subgroup: [0, 4, 9, -1, 1.5], element: 7 } }, 6)).toEqual({ subgroup: [0, 4] });
    expect(readSel({ selection: { element: 2 } }, 6)).toEqual({ element: 2 });
    expect(readSel({}, 6)).toEqual({});
  });

  it("labels long sets with a count", () => {
    expect(setLabel(S3, [0, 1, 2, 3, 4, 5], 3)).toBe("{e, (01), (02), … (6)}");
  });

  it("describes an element: order, inverse, class, centraliser, ⟨g⟩, coset", () => {
    const item = elementItem(S3, 4, { subgroup: [0, 1] });
    const facts = Object.fromEntries(item.facts.map((f) => [f.label, f.value]));
    expect(facts).toMatchObject({
      order: "3",
      inverse: "(021)",
      "conjugacy class": "{(012), (021)}",
      "centraliser order": "3",
      "⟨g⟩": "{e, (012), (021)}",
    });
    // gH = (012)·{e, (01)} = {(012), (02)}, listed in coset order
    expect(facts["coset gH"]).toBe("{(02), (012)}");
  });
});
