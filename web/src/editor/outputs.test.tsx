import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Document } from "../schema/generated/ts/Document";
import type { EngineMsg } from "../schema/generated/ts/EngineMsg";
import { handleEvent, useApp } from "../engine/store";
import type { Check } from "../schema/generated/ts/Check";
import { CellOutputs, ClaimLine } from "./outputs";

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

describe("ClaimLine", () => {
  const claim = (over: Partial<Check>): Check =>
    ({ id: "k", doc: DOC, cell: CELL, label: "c", expr: "a == b", status: "pass", lhs: null, rhs: null, err: null, tol: null, run: null, message: null, ...over }) as Check;
  const open = { status: false, values: false };

  it("shows the comparison a claim makes between its sides", () => {
    const shown = (expr: string, tol: number | null = null) =>
      render(<ClaimLine c={claim({ expr, lhs: "1", rhs: "2", tol })} secret={open} />).container.querySelector(".claim-detail")!.textContent;
    expect(shown("x <= y")).toBe("1 ≤ 2");
    expect(shown("x >= y")).toBe("1 ≥ 2");
    expect(shown("x != y")).toBe("1 ≠ 2");
    expect(shown("x < y")).toBe("1 < 2");
    expect(shown("x == y")).toBe("1 = 2");
    expect(shown("x ~= y")).toBe("1 ≈ 2");
    expect(shown("x == y", 1e-6)).toContain("1 ≈ 2");
  });

  it("shows a passing claim's message, and marks a claim about something that isn't an example", () => {
    const { container } = render(<ClaimLine c={claim({ message: "Holds for all 24" })} secret={open} />);
    expect(container.querySelector(".claim-msg")!.textContent).toBe("Holds for all 24");
    cleanup();
    const { getByLabelText } = render(<ClaimLine c={claim({ status: "unmet", message: "Not an example" })} secret={open} />);
    expect(getByLabelText("not an example")).toBeTruthy();
  });

  it("shows the paper statements a claim cites, as chips", () => {
    const { container } = render(<ClaimLine c={claim({ anchors: ["lemma-2.1", "notes:eq-4"] })} secret={open} />);
    const chips = [...container.querySelectorAll(".claim-anchors .anchor-chip")].map((b) => b.textContent);
    expect(chips).toEqual(["@lemma-2.1", "@notes:eq-4"]);
    cleanup();
    const { container: none } = render(<ClaimLine c={claim({})} secret={open} />);
    expect(none.querySelector(".claim-anchors")).toBeNull();
  });
});
