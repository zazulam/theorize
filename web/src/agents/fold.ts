// Folds a session's transcript (ACP SessionUpdates plus Theorize's own entries) into
// display items: consecutive chunks join into one message, tool call updates merge into
// their call, a plan replaces the turn's plan, and proposals slot in where they appeared.

import type { Proposal } from "../schema/generated/ts/Proposal";
import { useAgents, type Entry } from "../engine/agents";

/** An ACP content block (text, image, resource_link, resource, …). */
export type Block = Record<string, unknown> & { type: string };

export interface PlanEntry {
  content: string;
  priority?: string;
  status: string;
}

export interface ToolCall {
  id: string;
  title: string;
  kind: string;
  status: string;
  content: Record<string, unknown>[];
  rawInput?: unknown;
  /** When it was first seen / finished (ms since epoch), if known. */
  started?: number;
  ended?: number;
}

export type Item =
  | { type: "user"; key: string; blocks: Block[] }
  | { type: "agent"; key: string; text: string; images: Block[] }
  | { type: "thought"; key: string; text: string }
  | { type: "tool"; key: string; call: ToolCall }
  | { type: "plan"; key: string; entries: PlanEntry[] }
  | { type: "started"; key: string; agent: string; version?: string; mcp?: string }
  | { type: "permission"; key: string; request: string; title: string; kind: string }
  | { type: "error"; key: string; message: string }
  | { type: "stopped"; key: string; reason: string }
  | { type: "proposal"; key: string; proposal: Proposal };

// ── arrival times ───────────────────────────────────────────────────────────
// Entries carry no timestamps, so the panel stamps them as they arrive (for tool call
// durations and to place proposals). Entries loaded from a transcript stay unstamped.

const arrived = new WeakMap<object, number>();
export const arrivalOf = (e: object) => arrived.get(e);

useAgents.subscribe((s, prev) => {
  if (s.sessions === prev.sessions) return;
  const now = Date.now();
  for (const [sid, ps] of Object.entries(s.sessions)) {
    const before = prev.sessions[sid]?.entries;
    if (ps.entries === before) continue;
    // Only appended entries are live; a replaced array is a loaded transcript.
    const live = before && ps.entries.length > before.length && ps.entries[before.length - 1] === before[before.length - 1];
    if (!live) continue;
    for (let i = before.length; i < ps.entries.length; i++) arrived.set(ps.entries[i], now);
  }
});

// ── folding ─────────────────────────────────────────────────────────────────

function textOf(c: unknown): string {
  const b = c as Block | undefined;
  return b && b.type === "text" && typeof b.text === "string" ? b.text : "";
}

/** The text of a tool call's content (ACP `ToolCallContent[]`), for search and display. */
export function toolText(content: Record<string, unknown>[]): string {
  return content
    .map((c) => (c.type === "content" ? textOf(c.content) : ""))
    .filter(Boolean)
    .join("\n");
}

export function fold(entries: Entry[], proposals: Proposal[]): Item[] {
  const items: Item[] = [];
  const calls = new Map<string, Extract<Item, { type: "tool" }>>();
  let plan: Extract<Item, { type: "plan" }> | null = null;
  // A turn boundary ends the message being streamed.
  let cut = false;
  const last = () => (cut ? undefined : items[items.length - 1]);

  entries.forEach((e, i) => {
    const key = `e${i}`;
    const at = arrived.get(e);
    if (e.sessionUpdate === "turn_start" || e.sessionUpdate === "turn_end") cut = true;
    switch (e.sessionUpdate) {
      case "agent_message_chunk": {
        const c = e.content as Block;
        const prev = last();
        const target = prev?.type === "agent" ? prev : null;
        if (c?.type === "image") {
          if (target) target.images.push(c);
          else items.push({ type: "agent", key, text: "", images: [c] });
        } else if (target) target.text += textOf(c);
        else items.push({ type: "agent", key, text: textOf(c), images: [] });
        break;
      }
      case "agent_thought_chunk": {
        const prev = last();
        if (prev?.type === "thought") prev.text += textOf(e.content);
        else items.push({ type: "thought", key, text: textOf(e.content) });
        break;
      }
      case "user_message_chunk": {
        const prev = last();
        if (prev?.type === "user") prev.blocks.push(e.content as Block);
        else items.push({ type: "user", key, blocks: [e.content as Block] });
        break;
      }
      case "user_message":
        items.push({ type: "user", key, blocks: (e.content as Block[]) ?? [] });
        break;
      case "turn_start":
        plan = null;
        break;
      case "turn_end": {
        const r = String(e.stopReason ?? "");
        if (r && r !== "end_turn" && r !== "error") items.push({ type: "stopped", key, reason: r });
        break;
      }
      case "plan": {
        const list = (e.entries as PlanEntry[]) ?? [];
        if (plan) plan.entries = list;
        else items.push((plan = { type: "plan", key, entries: list }));
        break;
      }
      case "tool_call": {
        const id = String(e.toolCallId);
        const call: ToolCall = {
          id,
          title: String(e.title ?? "tool call"),
          kind: String(e.kind ?? "other"),
          status: String(e.status ?? "pending"),
          content: (e.content as Record<string, unknown>[]) ?? [],
          rawInput: e.rawInput,
          started: at,
        };
        const existing = calls.get(id);
        if (existing) existing.call = { ...existing.call, ...call, started: existing.call.started ?? at };
        else {
          const it = { type: "tool" as const, key, call };
          calls.set(id, it);
          items.push(it);
        }
        break;
      }
      case "tool_call_update": {
        const id = String(e.toolCallId);
        let it = calls.get(id);
        if (!it) {
          it = { type: "tool", key, call: { id, title: "tool call", kind: "other", status: "pending", content: [], started: at } };
          calls.set(id, it);
          items.push(it);
        }
        const c = { ...it.call };
        if (e.title != null) c.title = String(e.title);
        if (e.kind != null) c.kind = String(e.kind);
        if (e.rawInput != null) c.rawInput = e.rawInput;
        if (Array.isArray(e.content)) c.content = e.content as Record<string, unknown>[];
        if (e.status != null) {
          c.status = String(e.status);
          if ((c.status === "completed" || c.status === "failed") && c.ended == null) c.ended = at;
        }
        it.call = c;
        break;
      }
      case "session_started": {
        const info = (e.agentInfo ?? {}) as { name?: string; version?: string };
        items.push({ type: "started", key, agent: String(e.agent ?? info.name ?? "agent"), version: info.version, mcp: e.mcp as string });
        break;
      }
      case "permission":
        items.push({ type: "permission", key, request: String(e.request), title: String(e.title ?? ""), kind: String(e.kind ?? "") });
        break;
      case "error":
        items.push({ type: "error", key, message: String(e.message ?? "error") });
        break;
    }
    if (e.sessionUpdate !== "turn_start" && e.sessionUpdate !== "turn_end") cut = false;
  });

  return placeProposals(items, entries, proposals);
}

/** Put each proposal after the tool call that made it (it names the id), else by time. */
function placeProposals(items: Item[], entries: Entry[], proposals: Proposal[]): Item[] {
  if (!proposals.length) return items;
  const out = [...items];
  const sorted = [...proposals].sort((a, b) => a.created.localeCompare(b.created));
  for (const p of sorted) {
    const card: Item = { type: "proposal", key: `p_${p.id}`, proposal: p };
    let at = out.findIndex((it) => it.type === "tool" && toolText(it.call.content).includes(p.id));
    if (at < 0) {
      const t = Date.parse(p.created);
      // The last item that arrived before the proposal was made.
      for (let i = out.length - 1; i >= 0; i--) {
        const it = out[i];
        const idx = it.key.startsWith("e") ? Number(it.key.slice(1)) : -1;
        const when = idx >= 0 ? arrived.get(entries[idx]) : undefined;
        if (when != null && when <= t + 50) {
          at = i;
          break;
        }
      }
    }
    if (at < 0) out.push(card);
    else out.splice(at + 1, 0, card);
  }
  return out;
}
