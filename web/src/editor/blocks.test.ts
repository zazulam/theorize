import { Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { cellAt, parseAttrs, scanBlocks } from "./blocks";
import { toBytes } from "./utf8";
import { readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

// The engine's view of the same documents (crates/theorize-engine/tests/blocks_golden.rs).
const DIR = resolve(__dirname, "../../../crates/theorize-engine/tests/fixtures/blocks");
const FIXTURES = readdirSync(DIR)
  .filter((n) => n.endsWith(".md"))
  .sort()
  .map((n) => [n, readFileSync(resolve(DIR, n), "utf8")] as const);
const golden = JSON.parse(readFileSync(resolve(DIR, "blocks.golden.json"), "utf8")) as Golden;

type Golden = Record<string, { cells: { lang: string; range: number[]; source: number[] }[]; directives: { kind: string; range: number[] }[] }>;

const doc = (s: string) => Text.of(s.split("\n"));

/** The editor's scan, in the engine's units (UTF-8 byte ranges). */
function scan(text: string) {
  const b = scanBlocks(doc(text));
  const bytes = (...p: number[]) => toBytes(text, p);
  // The one difference in convention: the engine's block range ends after the closing
  // line's newline, the editor's just before it (see CellInfo.to).
  const end = (to: number) => (text[to] === "\n" ? to + 1 : to);
  return {
    // The engine indexes runnable cells; other fenced code is prose to it.
    cells: b.cells
      .filter((c) => c.runnable)
      .map((c) => ({ lang: c.lang === "py" ? "python" : c.lang, range: bytes(c.from, end(c.to)), source: bytes(c.sourceFrom, c.sourceTo) })),
    directives: b.directives.map((d) => ({ kind: d.kind, range: bytes(d.from, end(d.to)) })),
  };
}

describe("the editor's block scanner agrees with the engine's", () => {
  it("has the shared fixtures", () => {
    expect(FIXTURES.length).toBeGreaterThanOrEqual(5);
  });
  it.each(FIXTURES)("%s", (name, text) => {
    expect(scan(text)).toEqual(golden[name]);
  });
});

describe("parseAttrs", () => {
  it("reads an id, quoted and bare values, and flags", () => {
    expect(parseAttrs('#c_01 name="set up" height=360 run=manual hide')).toEqual({
      id: "c_01",
      pairs: { name: "set up", height: "360", run: "manual", hide: "true" },
    });
  });
  it("tolerates an unterminated quote", () => {
    expect(parseAttrs('name="open').pairs.name).toBe("open");
  });
});

describe("cellAt", () => {
  it("finds the runnable cell around a position, and nothing in prose or shown-only code", () => {
    const text = "intro\n```th\nx = 1\n```\n\n```rust\nfn f() {}\n```\n";
    const b = scanBlocks(doc(text));
    expect(cellAt(b, text.indexOf("x = 1"))?.lang).toBe("th");
    expect(cellAt(b, 2)).toBeUndefined();
    expect(cellAt(b, text.indexOf("fn f"))).toBeUndefined();
  });
});

describe("cell attributes", () => {
  it("reads lesson and review markers", () => {
    const b = scanBlocks(doc('```th {#c_X answer=det}\n```\n```th {check=det hide=code by="agent:a"}\n```\n'));
    expect(b.cells[0]).toMatchObject({ id: "c_X", answerFor: "det" });
    expect(b.cells[1]).toMatchObject({ id: null, checkFor: "det", hideCode: true, by: "agent:a" });
  });
  it("reads front matter", () => {
    expect(scanBlocks(doc("---\nid: d_1\n---\n# T\n")).front).toEqual({ from: 0, to: 15 });
  });
});
