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
  /** A prompt from elsewhere in the app (Quiz me…) for the panel to send, starting an
   *  agent first if none is running. */
  outbox: (Outgoing & { seq: number }) | null;
}

/** A prompt to send: text, context blocks, and optionally a skill's instructions. */
export interface Outgoing {
  text: string;
  context?: Record<string, unknown>[];
  /** A built-in skill (`skill.get`) to attach; `once`: only if the session hasn't had it yet. */
  skill?: { name: string; lesson: string | null; once?: boolean };
}

export const useAgents = create<AgentsState>(() => ({
  available: [],
  sessions: {},
  active: null,
  asks: [],
  panelOpen: false,
  activity: {},
  outbox: null,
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

let outSeq = 0;
/** Open the panel and send a prompt there (the panel starts an agent if it must). */
export function sendToAgent(o: Outgoing) {
  set({ outbox: { ...o, seq: ++outSeq }, panelOpen: true });
}

/** Whether the agent of a session takes embedded resources in prompts (ACP
 *  `promptCapabilities.embeddedContext`, when the engine reports it). */
export function acceptsEmbedded(sid: string): boolean {
  const e = get().sessions[sid]?.entries.find((x) => x.sessionUpdate === "session_started");
  const caps = (e?.promptCapabilities ?? (e?.agentCapabilities as { promptCapabilities?: unknown } | undefined)?.promptCapabilities) as { embeddedContext?: boolean } | undefined;
  return caps?.embeddedContext === true;
}

/** Whether the agent of a session takes images in prompts (ACP `promptCapabilities.image`). */
export function acceptsImages(sid: string): boolean {
  const e = get().sessions[sid]?.entries.find((x) => x.sessionUpdate === "session_started");
  const caps = (e?.promptCapabilities ?? (e?.agentCapabilities as { promptCapabilities?: unknown } | undefined)?.promptCapabilities) as { image?: boolean } | undefined;
  return caps?.image === true;
}

/** A text block carrying a skill's instructions starts like this (the transcript shows a chip). */
export const SKILL_RE = /^<skill name="([\w-]+)">/;
export const SKILL_URI = "theorize://skill/";

/** A skill's instructions as a prompt block: an embedded resource if the agent takes them, else text. */
export async function skillBlock(sid: string, name: string, lesson: string | null): Promise<Record<string, unknown>> {
  const r = await engine().ask({ type: "skill.get", name, lesson }, "skill");
  if (acceptsEmbedded(sid)) return { type: "resource", resource: { uri: `${SKILL_URI}${name}`, mimeType: "text/markdown", text: r.text } };
  return { type: "text", text: `<skill name="${name}">\n${r.text}\n</skill>` };
}

/** Whether a skill's instructions were already sent in this session. */
function hadSkill(sid: string, name: string): boolean {
  return (get().sessions[sid]?.entries ?? []).some(
    (e) =>
      e.sessionUpdate === "user_message" &&
      ((e.content as Record<string, unknown>[]) ?? []).some(
        (b) => (b.type === "text" && SKILL_RE.exec(String(b.text))?.[1] === name) || (b.type === "resource" && (b.resource as { uri?: string })?.uri === `${SKILL_URI}${name}`),
      ),
  );
}

/** Send an `Outgoing` on a session (`fresh`: the session has just started). */
export async function deliver(sid: string, o: Outgoing, fresh: boolean) {
  // Images only go to agents that take them (ACP); the text says how to get them otherwise.
  const context = (o.context ?? []).filter((b) => b.type !== "image" || acceptsImages(sid));
  if (o.skill && (fresh || !o.skill.once || !hadSkill(sid, o.skill.name))) {
    try {
      context.push(await skillBlock(sid, o.skill.name, o.skill.lesson));
    } catch (e) {
      toast(`Couldn't load the ${o.skill.name} skill: ${(e as Error).message}`, "error");
    }
  }
  await promptAgent(sid, o.text, context);
}

/** Recognise: ask the agent to transcribe ink blocks, with the handwriting as images
 *  (agents that don't take images read it with the `read_ink` tool). The agent proposes;
 *  nothing changes until the user accepts. */
export async function recogniseInk(doc: string, inkIds: string[]) {
  const path = useApp.getState().docs.find((d) => d.id === doc)?.path ?? doc;
  const images: Record<string, unknown>[] = [];
  const ids: string[] = [];
  for (const id of inkIds) {
    try {
      const png = (await engine().ask({ type: "ink.image", ink_id: id as never }, "ink.image")).png;
      if (png) {
        images.push({ type: "image", mimeType: "image/png", data: png });
        ids.push(id);
      }
    } catch (e) {
      toast(`Couldn't render the handwriting: ${(e as Error).message}`, "error");
      return;
    }
  }
  if (!ids.length) {
    toast("There's no handwriting to recognise yet.");
    return;
  }
  const which = ids.length === 1 ? `ink block ${ids[0]}` : `ink blocks ${ids.join(", ")} (in that order)`;
  sendToAgent({
    text: `Transcribe my handwriting in ${which} of ${path} and propose each right after its block (if no image of one is attached, read it with read_ink).`,
    context: images,
    skill: { name: "handwriting", lesson: null, once: true },
  });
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
