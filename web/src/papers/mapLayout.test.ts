import { describe, expect, it } from "vitest";
import type { StatementInfo } from "../schema/generated/ts/StatementInfo";
import { ancestors, depths, edgePath, layout, mainStatus, NODE_W, visible } from "./mapLayout";

const node = (id: string, deps: string[] = [], kind = "lemma"): StatementInfo => ({
  statement: { id, kind, name: kind, number: id.split("-")[1] ?? "", title: null, label: null, text: "", page: null, origin: "latex", read: false, depends_on: deps, depends_added: [], depends_removed: [] },
  statuses: [],
  citations: [],
});

// def-1 ← lemma-2 ← lemma-3 ← theorem-4 → eq-5; section-0 on its own.
const paper = [node("section-0", [], "section"), node("def-1", [], "def"), node("lemma-2", ["def-1"]), node("lemma-3", ["lemma-2"]), node("eq-5", [], "eq"), node("theorem-4", ["lemma-3", "eq-5"])];

describe("the proof map", () => {
  it("puts each statement below its deepest dependency", () => {
    const d = depths(paper);
    expect(d.get("def-1")).toBe(0);
    expect(d.get("lemma-2")).toBe(1);
    expect(d.get("lemma-3")).toBe(2);
    expect(d.get("theorem-4")).toBe(3);
    expect(d.get("eq-5")).toBe(0);
    const l = layout(paper, 600);
    const y = (id: string) => l.nodes.find((n) => n.id === id)!.y;
    expect(y("def-1")).toBeLessThan(y("lemma-2"));
    expect(y("lemma-3")).toBeLessThan(y("theorem-4"));
    expect(y("eq-5")).toBe(y("def-1"));
    expect(l.edges).toContainEqual({ from: "lemma-3", to: "theorem-4" });
  });
  it("survives a cycle", () => {
    const d = depths([node("a-1", ["b-2"]), node("b-2", ["a-1"])]);
    expect(d.size).toBe(2);
  });
  it("filters sections and equations, and shows what a statement rests on", () => {
    const f = { sections: false, equations: true, ancestorsOf: null };
    expect(visible(paper, f).map((s) => s.statement.id)).not.toContain("section-0");
    expect(visible(paper, { ...f, equations: false }).map((s) => s.statement.id)).not.toContain("eq-5");
    expect([...ancestors(paper, "lemma-3")].sort()).toEqual(["def-1", "lemma-2"]);
    expect(visible(paper, { ...f, ancestorsOf: "lemma-3" }).map((s) => s.statement.id)).toEqual(["def-1", "lemma-2", "lemma-3"]);
  });
  it("wraps a wide layer onto more rows", () => {
    const many = Array.from({ length: 40 }, (_, i) => node(`lemma-${i}`));
    const l = layout(many, 400);
    const perRow = Math.floor((400 - 32 + 14) / (NODE_W + 14));
    expect(new Set(l.nodes.map((n) => n.y)).size).toBe(Math.ceil(40 / perRow));
    expect(Math.max(...l.nodes.map((n) => n.x + NODE_W))).toBeLessThanOrEqual(400);
  });
  it("colours a node by its strongest status, keeping ones it doesn't know", () => {
    expect(mainStatus(["read", "relied_on"])).toBe("relied_on");
    expect(mainStatus(["read", "checked", "instantiated"])).toBe("checked");
    expect(mainStatus(["something_new"])).toBe("something_new");
    expect(mainStatus([])).toBeNull();
  });
  it("draws edges downwards, and loops back up for a cycle", () => {
    expect(edgePath({ id: "a", x: 0, y: 0, layer: 0 }, { id: "b", x: 0, y: 100, layer: 1 })).toMatch(/^M52,28 C/);
    expect(edgePath({ id: "a", x: 0, y: 100, layer: 1 }, { id: "b", x: 0, y: 0, layer: 0 })).toMatch(/^M104,114 C/);
  });
});
