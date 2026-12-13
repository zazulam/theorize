import { describe, expect, it } from "vitest";
import type { PaperInfo } from "../schema/generated/ts/PaperInfo";
import type { Statement } from "../schema/generated/ts/Statement";
import type { StatementInfo } from "../schema/generated/ts/StatementInfo";
import { codeAnchors, findPage, heading, kindOf, parseAnchor, proseAnchors, resolveAnchor, statementId, tally } from "./papers";

const st = (over: Partial<Statement>): Statement => ({
  id: "lemma-2.1",
  kind: "lemma",
  name: "Lemma",
  number: "2.1",
  title: null,
  label: null,
  text: "",
  page: null,
  origin: "latex",
  read: false,
  lean: null,
  ...over,
});

const paper = (slug: string, ids: string[]): PaperInfo => ({
  slug,
  meta: { title: slug, authors: [], arxiv: null, url: null, file: null, added: "2026-01-01", pdf: "paper.pdf", main_tex: null },
  has_pdf: true,
  has_source: false,
  statements: ids.map((id) => ({ statement: st({ id }), statuses: [], citations: [] })),
  lean: null,
});

describe("anchors", () => {
  it("parse as the engine does", () => {
    expect(parseAnchor("lemma-2.1")).toEqual({ paper: null, id: "lemma-2.1" });
    expect(parseAnchor("@notes:eq-4")).toEqual({ paper: "notes", id: "eq-4" });
    expect(parseAnchor("2.1")).toBeNull();
    expect(parseAnchor("lemma-2.")).toBeNull();
  });

  it("resolve to one paper, or say why not", () => {
    const papers = [paper("notes", ["lemma-2.1", "def-1"]), paper("survey", ["lemma-2.1"])];
    expect(resolveAnchor(papers, "def-1")).toEqual({ slug: "notes", id: "def-1" });
    expect(resolveAnchor(papers, "survey:lemma-2.1")).toEqual({ slug: "survey", id: "lemma-2.1" });
    expect(resolveAnchor(papers, "lemma-2.1")).toMatchObject({ error: expect.stringContaining("several papers") });
    expect(resolveAnchor(papers, "theorem-9")).toMatchObject({ error: expect.stringContaining("No paper") });
    expect(resolveAnchor(papers, "other:def-1")).toMatchObject({ error: expect.stringContaining("no paper") });
  });

  it("are found after claims, not in strings or comments", () => {
    const line = 'check x > 0 "see @x" @lemma-2.1 @notes:eq-4 # @def-1';
    const found = codeAnchors(line);
    expect(found.map((a) => a.key)).toEqual(["lemma-2.1", "notes:eq-4"]);
    expect(line.slice(found[0].from, found[0].to)).toBe("@lemma-2.1");
    expect(codeAnchors("x = a@b")).toEqual([]);
  });

  it("are found in prose", () => {
    const text = "By {@lemma-2.1} and {@ nope}, {@notes:def-1}.";
    expect(proseAnchors(text).map((a) => [a.key, text.slice(a.from, a.to)])).toEqual([
      ["lemma-2.1", "{@lemma-2.1}"],
      ["notes:def-1", "{@notes:def-1}"],
    ]);
  });
});

describe("statements", () => {
  it("get the engine's kinds and ids", () => {
    expect(kindOf("Definition")).toBe("def");
    expect(kindOf("Equation")).toBe("eq");
    expect(kindOf("Main Theorem")).toBe("main-theorem");
    expect(statementId("lemma", " 2.1 ")).toBe("lemma-2.1");
    expect(statementId("theorem", "A")).toBe("theorem-a");
  });

  it("are headed as the paper heads them", () => {
    expect(heading(st({}))).toBe("Lemma 2.1");
    expect(heading(st({ kind: "eq", name: "Equation", number: "4" }))).toBe("Equation (4)");
    expect(heading(st({ number: "" }))).toBe("Lemma");
  });

  it("tally their claims", () => {
    const info: StatementInfo = {
      statement: st({}),
      statuses: ["instantiated"],
      citations: [
        { kind: "claim", doc: "d" as never, path: "a.md", cell: null, check: null, label: "x", status: "pass", at: 0 },
        { kind: "claim", doc: "d" as never, path: "a.md", cell: null, check: null, label: "y", status: "fail", at: 0 },
        { kind: "prose", doc: "d" as never, path: "a.md", cell: null, check: null, label: "z", status: null, at: 0 },
      ],
    };
    expect(tally(info)).toEqual({ pass: 1, fail: 1, total: 2 });
  });
});

describe("finding a statement's page", () => {
  const pages = [
    "Introduction. By Lemma 2.1 below, and Lemma 2.10, things hold.",
    "2 Setup\nDefinition 2.3. A thing is small. We have\n x = 1 (4)",
    "Lemma 2.1. Every box holds a small thing. Lemma 2.10 (Boxes). Also.",
  ];
  it("prefers the heading to a mention", () => {
    expect(findPage(pages, st({}))).toBe(3);
    expect(findPage(pages, st({ id: "lemma-2.10", number: "2.10" }))).toBe(3);
  });
  it("finds definitions, sections and equations", () => {
    expect(findPage(pages, st({ kind: "def", name: "Definition", number: "2.3" }))).toBe(2);
    expect(findPage(pages, st({ kind: "section", name: "Section", number: "2", title: "Setup" }))).toBe(2);
    expect(findPage(pages, st({ kind: "eq", name: "Equation", number: "4" }))).toBe(2);
  });
  it("uses a known page, and gives up without a number", () => {
    expect(findPage(pages, st({ page: 7 }))).toBe(7);
    expect(findPage(pages, st({ number: "" }))).toBeNull();
    expect(findPage(pages, st({ number: "9.9" }))).toBeNull();
  });
});
