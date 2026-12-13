import { describe, expect, it } from "vitest";
import type { LeanDecl } from "../schema/generated/ts/LeanDecl";
import { formatBytes, isAdded } from "../app/addons";
import { searchDecls } from "./lean";

const decl = (name: string, file = "Boxes/Main.lean", paper: string[] = []): LeanDecl => ({ name, kind: "theorem", file, line: 1, start: 1, end: 1, paper });

describe("declaration search", () => {
  const all = [decl("Boxes.small_fits"), decl("Boxes.Inner.small"), decl("Boxes.fits_small_of_le", "Boxes/Basic.lean"), decl("Other.unrelated", "Other.lean", ["lemma-2.1"])];
  it("needs every word, and puts the closest names first", () => {
    expect(searchDecls(all, "small").map((d) => d.name)).toEqual(["Boxes.Inner.small", "Boxes.small_fits", "Boxes.fits_small_of_le"]);
    expect(searchDecls(all, "fits of").map((d) => d.name)).toEqual(["Boxes.fits_small_of_le"]);
    expect(searchDecls(all, "basic").map((d) => d.name)).toEqual(["Boxes.fits_small_of_le"]);
    expect(searchDecls(all, "lemma-2.1").map((d) => d.name)).toEqual(["Other.unrelated"]);
    expect(searchDecls(all, "")).toHaveLength(4);
    expect(searchDecls(all, "nothing")).toEqual([]);
  });
});

describe("add-ons", () => {
  it("say their size plainly", () => {
    expect(formatBytes(0)).toBe("0 bytes");
    expect(formatBytes(1)).toBe("1 byte");
    expect(formatBytes(2048)).toBe("2.0 KB");
    expect(formatBytes(5 * 1024 * 1024 * 1024)).toBe("5.0 GB");
    expect(formatBytes(300 * 1024 * 1024)).toBe("300 MB");
  });
  it("are added or not", () => {
    const lean = { id: "lean", name: "Lean", summary: "", parts: [], bytes: 0, folder: "", added: null };
    expect(isAdded([{ ...lean, state: "added" }], "lean")).toBe(true);
    expect(isAdded([{ ...lean, state: "not_added" }], "lean")).toBe(false);
    expect(isAdded([], "lean")).toBe(false);
  });
});
