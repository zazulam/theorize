import { describe, expect, it } from "vitest";
import type { Entry } from "../engine/agents";
import type { Proposal } from "../schema/generated/ts/Proposal";
import { fold, toolText } from "./fold";

const e = (sessionUpdate: string, rest: object = {}) => ({ sessionUpdate, ...rest }) as unknown as Entry;
const text = (t: string) => ({ type: "text", text: t });
const chunk = (t: string) => e("agent_message_chunk", { content: text(t) });

describe("fold", () => {
  it("joins streamed chunks into one message, and a turn boundary starts a new one", () => {
    const items = fold([chunk("Hel"), chunk("lo"), e("turn_end", { stopReason: "end_turn" }), e("turn_start"), chunk("Again")], []);
    expect(items.map((i) => i.type === "agent" && i.text)).toEqual(["Hello", "Again"]);
  });

  it("keeps thoughts, user messages and agent text apart", () => {
    const items = fold(
      [e("user_message_chunk", { content: text("q") }), e("agent_thought_chunk", { content: text("hmm ") }), e("agent_thought_chunk", { content: text("ok") }), chunk("a")],
      [],
    );
    expect(items.map((i) => i.type)).toEqual(["user", "thought", "agent"]);
    expect(items[1]).toMatchObject({ text: "hmm ok" });
  });

  it("collects images into the message they arrive in", () => {
    const img = { type: "image", data: "…", mimeType: "image/png" };
    const items = fold([chunk("see:"), e("agent_message_chunk", { content: img })], []);
    expect(items).toHaveLength(1);
    expect(items[0]).toMatchObject({ type: "agent", text: "see:", images: [img] });
  });

  it("merges tool call updates into their call", () => {
    const items = fold(
      [
        e("tool_call", { toolCallId: "t1", title: "Run cell", kind: "execute", status: "pending" }),
        chunk("working"),
        e("tool_call_update", { toolCallId: "t1", status: "completed", content: [{ type: "content", content: text("done: 42") }] }),
      ],
      [],
    );
    expect(items.map((i) => i.type)).toEqual(["tool", "agent"]);
    const call = (items[0] as Extract<(typeof items)[0], { type: "tool" }>).call;
    expect(call).toMatchObject({ title: "Run cell", kind: "execute", status: "completed" });
    expect(toolText(call.content)).toBe("done: 42");
  });

  it("shows an update for a call it never saw as a call of its own", () => {
    const items = fold([e("tool_call_update", { toolCallId: "t9", status: "failed", title: "Edit" })], []);
    expect(items[0]).toMatchObject({ type: "tool", call: { id: "t9", title: "Edit", status: "failed" } });
  });

  it("replaces a turn's plan in place and starts a new one each turn", () => {
    const p1 = [{ content: "a", status: "pending" }];
    const p2 = [{ content: "a", status: "completed" }];
    const items = fold([e("turn_start"), e("plan", { entries: p1 }), e("plan", { entries: p2 }), e("turn_start"), e("plan", { entries: p1 })], []);
    const plans = items.filter((i) => i.type === "plan");
    expect(plans).toHaveLength(2);
    expect(plans[0]).toMatchObject({ entries: p2 });
  });

  it("notes unusual stops but not normal ends or errors", () => {
    const items = fold([e("turn_end", { stopReason: "end_turn" }), e("turn_end", { stopReason: "cancelled" }), e("turn_end", { stopReason: "error" })], []);
    expect(items).toEqual([{ type: "stopped", key: "e1", reason: "cancelled" }]);
  });

  it("puts a proposal after the tool call that names it, else at the end", () => {
    const proposal = (id: string) => ({ id, created: "2026-12-01T00:00:00Z" }) as unknown as Proposal;
    const items = fold(
      [
        e("tool_call", { toolCallId: "t1", title: "propose", content: [{ type: "content", content: text("made p_A") }] }),
        chunk("after"),
      ],
      [proposal("p_A"), proposal("p_B")],
    );
    expect(items.map((i) => (i.type === "proposal" ? i.proposal.id : i.type))).toEqual(["tool", "p_A", "agent", "p_B"]);
  });
});
