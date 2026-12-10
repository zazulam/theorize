import { describe, expect, it } from "vitest";
import { fromBytes, sha256Hex, toBytes, utf8Len } from "./utf8";

// The engine counts positions in UTF-8 bytes; these must agree with TextEncoder.
const bytes = (s: string) => new TextEncoder().encode(s).length;

const SAMPLES = ["", "plain ascii", "μ = 0.3", "λ₁ ≤ λ₂", "∮ E·dl", "emoji 🐝 and 𝔽₂", "mixed: é ü ß — ∑ 🧮"];

describe("utf8Len", () => {
  it.each(SAMPLES)("matches TextEncoder for %j", (s) => {
    expect(utf8Len(s)).toBe(bytes(s));
  });

  it("counts a lone surrogate at the end as three bytes", () => {
    expect(utf8Len("a\ud83d")).toBe(4);
  });
});

describe("toBytes / fromBytes", () => {
  it.each(SAMPLES)("round-trips every character boundary of %j", (s) => {
    const positions: number[] = [];
    for (let i = 0; i <= s.length; i++) {
      // skip the middle of a surrogate pair: not a character boundary
      const c = s.charCodeAt(i - 1);
      if (i > 0 && c >= 0xd800 && c <= 0xdbff) continue;
      positions.push(i);
    }
    const b = toBytes(s, positions);
    expect(b).toEqual(positions.map((p) => bytes(s.slice(0, p))));
    expect(fromBytes(s, b)).toEqual(positions);
  });

  it("keeps the caller's order for unsorted positions", () => {
    const s = "αβγ abc";
    expect(toBytes(s, [7, 0, 3])).toEqual([10, 0, 6]);
    expect(fromBytes(s, [10, 0, 6])).toEqual([7, 0, 3]);
  });

  it("snaps an offset inside a multi-byte character to its start", () => {
    // "μ" is 2 bytes, "🐝" is 4: offsets inside them land on their first code unit.
    expect(fromBytes("aμb", [2])).toEqual([1]);
    expect(fromBytes("x🐝y", [2, 3, 4])).toEqual([1, 1, 1]);
    expect(fromBytes("x🐝y", [5])).toEqual([3]);
  });

  it("clamps offsets past the end to the end", () => {
    expect(fromBytes("abc", [99])).toEqual([3]);
  });
});

describe("sha256Hex", () => {
  it("hashes the UTF-8 bytes", async () => {
    expect(await sha256Hex("")).toBe("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    expect(await sha256Hex("abc")).toBe("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
  });
});
