import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CellOutput } from "../schema/generated/ts/CellOutput";
import type { Document } from "../schema/generated/ts/Document";
import type { EngineMsg } from "../schema/generated/ts/EngineMsg";
import { applyEdits, fmtParam, handleEvent, useApp } from "./store";

const DOC = "d_test";
const CELL = "c_one";

function open(text = "# T\n") {
  const doc: Document = { id: DOC, path: "t.md", title: "T", format: 1, blocks: [], params: {}, tags: [], quiz: null, hash: "h0" };
  handleEvent({ type: "doc.opened", doc, diagnostics: [], text } as EngineMsg);
}
const cell = () => useApp.getState().open[DOC].cells[CELL];
const text = (t: string): CellOutput => ({ kind: "text", stream: "stdout", text: t });
const send = (m: object) => handleEvent(m as EngineMsg);

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame", "setTimeout", "clearTimeout"] });
  useApp.setState({ open: {} });
  open();
});
afterEach(() => vi.useRealTimers());

describe("cell events", () => {
  it("clears a cell's outputs when it starts running and records the start", () => {
    send({ type: "cell.done", doc: DOC, execution: { run: "r", cell: CELL, seq: 1, status: "ok", source_hash: "", duration_ms: 1, outputs: [text("old")], defines: [] } });
    send({ type: "cell.status", doc: DOC, cell: CELL, status: "running" });
    expect(cell().status).toBe("running");
    expect(cell().outputs).toEqual([]);
    expect(cell().started).toBeTypeOf("number");
  });

  it("applies streamed output once per frame, in arrival order", () => {
    send({ type: "cell.status", doc: DOC, cell: CELL, status: "running" });
    const renders = vi.fn();
    const unsub = useApp.subscribe(renders);
    for (let i = 0; i < 50; i++) send({ type: "cell.output", doc: DOC, cell: CELL, output: text(`${i}\n`) });
    expect(cell().outputs).toEqual([]); // nothing yet: waiting for the frame
    vi.advanceTimersToNextFrame();
    expect(renders).toHaveBeenCalledTimes(1);
    expect(cell().outputs.map((o) => (o as { text: string }).text).join("")).toBe(Array.from({ length: 50 }, (_, i) => `${i}\n`).join(""));
    unsub();
  });

  it("flushes pending output before the cell finishes, so none is lost or reordered", () => {
    send({ type: "cell.status", doc: DOC, cell: CELL, status: "running" });
    send({ type: "cell.output", doc: DOC, cell: CELL, output: text("a") });
    const done = [text("a"), text("b")];
    send({ type: "cell.done", doc: DOC, execution: { run: "r", cell: CELL, seq: 1, status: "ok", source_hash: "", duration_ms: 1, outputs: done, defines: [] } });
    vi.advanceTimersToNextFrame();
    expect(cell().status).toBe("ok");
    expect(cell().outputs).toEqual(done);
  });

  it("flushes pending output of a cell before the next one starts", () => {
    send({ type: "cell.status", doc: DOC, cell: CELL, status: "running" });
    send({ type: "cell.output", doc: DOC, cell: CELL, output: text("first") });
    send({ type: "cell.status", doc: DOC, cell: "c_two", status: "running" });
    expect(cell().outputs).toEqual([text("first")]);
  });

  it("ignores output for a document that isn't open", () => {
    send({ type: "cell.output", doc: "d_other", cell: CELL, output: text("x") });
    vi.advanceTimersToNextFrame();
    expect(useApp.getState().open.d_other).toBeUndefined();
  });
});

describe("text changes", () => {
  it("applies the engine's edits to the stored text", () => {
    open("μ = 1\n");
    send({ type: "doc.changed", doc: DOC, hash: "h1", edits: [{ range: { start: 5, end: 6 }, text: "2" }] });
    const st = useApp.getState().open[DOC];
    expect(st.text).toBe("μ = 2\n");
    expect(st.doc.hash).toBe("h1");
  });
});

describe("applyEdits", () => {
  it("takes UTF-8 byte ranges against the original text and applies them back to front", () => {
    const t = "α + β = γ";
    // "α" is bytes 0..2, "β" 5..7, "γ" 10..12
    expect(
      applyEdits(t, [
        { range: { start: 0, end: 2 }, text: "a" },
        { range: { start: 10, end: 12 }, text: "gamma" },
        { range: { start: 5, end: 7 }, text: "b" },
      ]),
    ).toBe("a + b = gamma");
  });

  it("inserts at a point and deletes a range", () => {
    expect(applyEdits("abc", [{ range: { start: 3, end: 3 }, text: "d" }])).toBe("abcd");
    expect(applyEdits("abcdef", [{ range: { start: 1, end: 4 }, text: "" }])).toBe("aef");
  });
});

describe("fmtParam", () => {
  it("shows integers plainly and others to four significant figures", () => {
    expect(fmtParam(3)).toBe("3");
    expect(fmtParam(0.30000000000000004)).toBe("0.3");
    expect(fmtParam(1 / 3)).toBe("0.3333");
    expect(fmtParam(true as never)).toBe("true");
  });
});
