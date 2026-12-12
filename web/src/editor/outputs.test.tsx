import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Document } from "../schema/generated/ts/Document";
import type { EngineMsg } from "../schema/generated/ts/EngineMsg";
import { handleEvent, useApp } from "../engine/store";
import { CellOutputs } from "./outputs";

const DOC = "d_out";
const CELL = "c_out";
const send = (m: object) => act(() => handleEvent(m as EngineMsg));
const done = (...texts: string[]) =>
  send({
    type: "cell.done",
    doc: DOC,
    execution: { run: "r", cell: CELL, seq: 1, status: "ok", source_hash: "", duration_ms: 1, defines: [], outputs: texts.map((t) => ({ kind: "text", stream: "stdout", text: t })) },
  });

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
  useApp.setState({ open: {} });
  const doc: Document = { id: DOC, path: "o.md", title: "O", format: 1, blocks: [], params: {}, tags: [], quiz: null, hash: "h" };
  handleEvent({ type: "doc.opened", doc, diagnostics: [], text: "" } as EngineMsg);
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("CellOutputs while a cell re-runs", () => {
  it("keeps the last output, dimmed, until new output arrives", () => {
    const { container } = render(<CellOutputs doc={DOC} cell={CELL} stale={false} />);
    done("first result");
    expect(container.textContent).toContain("first result");
    expect(container.querySelector(".cell-out")!.classList.contains("stale")).toBe(false);

    // Re-run: the store clears the outputs, but the block doesn't collapse.
    send({ type: "cell.status", doc: DOC, cell: CELL, status: "running" });
    expect(container.textContent).toContain("first result");
    expect(container.querySelector(".cell-out")!.classList.contains("stale")).toBe(true);

    // New output replaces it.
    send({ type: "cell.output", doc: DOC, cell: CELL, output: { kind: "text", stream: "stdout", text: "second" } });
    act(() => vi.advanceTimersToNextFrame());
    expect(container.textContent).toContain("second");
    expect(container.textContent).not.toContain("first result");
    expect(container.querySelector(".cell-out")!.classList.contains("stale")).toBe(false);
  });

  it("shows nothing once a re-run finishes without output", () => {
    const { container } = render(<CellOutputs doc={DOC} cell={CELL} stale={false} />);
    done("before");
    send({ type: "cell.status", doc: DOC, cell: CELL, status: "running" });
    done();
    expect(container.textContent).toBe("");
  });

  it("merges consecutive pieces of the same stream into one block", () => {
    const { container } = render(<CellOutputs doc={DOC} cell={CELL} stale={false} />);
    done("a", "b", "c");
    expect(container.textContent).toContain("abc");
  });
});
