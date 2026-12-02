// Agents in the panel (ACP, run by the engine's agent hub) and proposals: state and
// actions. Engine events feed it through `handleAgentEvent` (called by the store).

import { create } from "zustand";
import type { Activity } from "../schema/generated/ts/Activity";
import type { AgentInfo } from "../schema/generated/ts/AgentInfo";
import type { AgentSession } from "../schema/generated/ts/AgentSession";
import type { EngineMsg } from "../schema/generated/ts/EngineMsg";
import type { PermissionAsk } from "../schema/generated/ts/PermissionAsk";
import type { Proposal } from "../schema/generated/ts/Proposal";
import { engine } from "./client";
import { setAgentHook, toast, useApp } from "./store";

/** One transcript entry: an ACP SessionUpdate (`sessionUpdate`: agent_message_chunk,
 *  agent_thought_chunk, tool_call, tool_call_update, plan, …) or Theorize's own
 *  (`session_started`, `user_message`, `turn_start`, `turn_end`, `permission`, `error`). */
export type Entry = Record<string, unknown> & { sessionUpdate: string };

export interface PanelSession {
  session: AgentSession;
  entries: Entry[];
  /** A turn is in progress. */
  busy: boolean;
  /** Set when the agent process ended (with its message). */
  ended?: string | null;
}

export interface AgentsState {
  available: AgentInfo[];
  /** Panel sessions (ACP) by id, plus terminal (MCP) sessions seen. */
  sessions: Record<string, PanelSession>;
  /** The session shown in the panel. */
  active: string | null;
  /** Open permission questions, oldest first. */
  asks: { session: string; ask: PermissionAsk }[];
  panelOpen: boolean;
  /** Activity per session, loaded on demand. */
  activity: Record<string, Activity[]>;
}

export const useAgents = create<AgentsState>(() => ({
  available: [],
  sessions: {},
  active: null,
  asks: [],
  panelOpen: false,
  activity: {},
}));

const set = useAgents.setState;
const get = useAgents.getState;

function patch(sid: string, f: (s: PanelSession) => Partial<PanelSession>) {
  const s = get().sessions[sid];
  if (!s) return;
  set({ sessions: { ...get().sessions, [sid]: { ...s, ...f(s) } } });
}

/** Feed an engine event in (store.ts calls this for every event). */
export function handleAgentEvent(m: EngineMsg) {
  switch (m.type) {
    case "agent.session": {
      const prev = get().sessions[m.session.id];
      set({ sessions: { ...get().sessions, [m.session.id]: { entries: prev?.entries ?? [], busy: prev?.busy ?? false, ended: prev?.ended, session: m.session } } });
      break;
    }
    case "agent.update": {
      const e = m.update as Entry;
      patch(m.session, (s) => ({
        entries: [...s.entries, e],
        busy: e.sessionUpdate === "turn_start" ? true : e.sessionUpdate === "turn_end" ? false : s.busy,
      }));
      if (e.sessionUpdate === "turn_end") void loadActivity(m.session);
      break;
    }
    case "agent.permission":
      set({ asks: [...get().asks, { session: m.session, ask: m.request }], panelOpen: true });
      break;
    case "agent.permission.closed":
      set({ asks: get().asks.filter((a) => a.ask.id !== m.request) });
      break;
    case "agent.ended":
      patch(m.session, () => ({ busy: false, ended: m.message ?? "ended" }));
      set({ asks: get().asks.filter((a) => a.session !== m.session) });
      break;
    case "activity": {
      const sid = (m.activity.actor as { kind?: string; session?: string }).session;
      if (sid && get().activity[sid]) set({ activity: { ...get().activity, [sid]: [...get().activity[sid], m.activity] } });
      break;
    }
  }
}

// ── actions ─────────────────────────────────────────────────────────────────

export async function listAgents(): Promise<AgentInfo[]> {
  const r = await engine().ask({ type: "agent.list" }, "agent.available");
  set({ available: r.agents });
  // The hub re-announced its live sessions (agent.session events, before this reply):
  // bring back their transcripts after a reload.
  const live = Object.values(get().sessions).filter((s) => s.session.state === "connected" && s.session.client === "acp" && s.entries.length === 0);
  await Promise.allSettled(live.map((s) => loadTranscript(s.session.id)));
  if (!get().active && live.length) set({ active: live[live.length - 1].session.id });
  return r.agents;
}

/** Start an agent in the panel; resolves with its session id. */
export async function startAgent(agent: string): Promise<string> {
  const r = await engine().ask({ type: "agent.start", agent }, "agent.session");
  const sid = r.session.id;
  const prev = get().sessions[sid];
  set({ sessions: { ...get().sessions, [sid]: { entries: prev?.entries ?? [], busy: false, session: r.session } }, active: sid, panelOpen: true });
  return sid;
}

/** Send a prompt: text plus attached context blocks (ACP content blocks). */
export async function promptAgent(sid: string, text: string, context: Record<string, unknown>[] = []) {
  try {
    await engine().request({ type: "agent.prompt", session: sid as never, prompt: [{ type: "text", text }, ...context] as never });
  } catch (e) {
    toast((e as Error).message, "error");
  }
}

export async function cancelAgent(sid: string) {
  await engine().request({ type: "agent.cancel", session: sid as never });
}

export async function stopAgent(sid: string) {
  await engine().request({ type: "agent.stop", session: sid as never });
}

export async function replyPermission(request: string, option: string) {
  try {
    await engine().request({ type: "agent.permission.reply", request, option });
  } catch (e) {
    toast((e as Error).message, "error");
  }
  set({ asks: get().asks.filter((a) => a.ask.id !== request) });
}

export async function loadTranscript(sid: string) {
  const r = await engine().ask({ type: "agent.transcript", session: sid as never }, "agent.transcript");
  patch(sid, () => ({ entries: r.entries as Entry[] }));
}

export async function loadActivity(sid: string | null, limit = 500): Promise<Activity[]> {
  const r = await engine().ask({ type: "activity.list", session: (sid ?? null) as never, limit }, "activity.list");
  if (sid) set({ activity: { ...get().activity, [sid]: r.activity } });
  return r.activity;
}

export function setPanelOpen(open: boolean) {
  set({ panelOpen: open });
}

// ── proposals ───────────────────────────────────────────────────────────────

export async function loadProposals() {
  const r = await engine().ask({ type: "proposal.list", doc: null, all: true }, "proposal.list");
  useApp.setState({ proposals: r.proposals });
}

/** Accept or reject a proposal, whole or some hunks (indices into `proposal.hunks`). */
export async function decideProposal(id: string, decision: "accept" | "reject", hunks?: number[]): Promise<Proposal | null> {
  try {
    const r = await engine().ask({ type: "proposal.decide", proposal: id as never, decision, hunks: hunks ?? null }, "proposal.update");
    useApp.setState({ proposals: [r.proposal, ...useApp.getState().proposals.filter((p) => p.id !== id)] });
    return r.proposal;
  } catch (e) {
    toast((e as Error).message, "error");
    return null;
  }
}

/** Open proposals for a document, oldest first. */
export function openProposals(doc: string): Proposal[] {
  return useApp
    .getState()
    .proposals.filter((p) => p.doc === doc && (p.status === "open" || p.status === "stale"))
    .sort((a, b) => a.created.localeCompare(b.created));
}

setAgentHook(handleAgentEvent);
