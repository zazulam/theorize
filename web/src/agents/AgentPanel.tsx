// The agent panel (product design §6.12): the rightmost column. Collapsed, a 40 px rail
// with the agent glyph, a pulsing dot while an agent acts and badges for open proposals
// and questions; open, the agent picker, the transcript or the sessions' activity
// (§6.14), and the input.

import { Check, ChevronDown, History as HistoryIcon, ChevronRight, Plus, Power, RotateCw, ShieldQuestion, Square, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { cancelAgent, deliver, listAgents, setPanelOpen, startAgent, stopAgent, useAgents, type Outgoing } from "../engine/agents";
import { toast, useApp } from "../engine/store";
import type { AgentInfo } from "../schema/generated/ts/AgentInfo";
import { AgentGlyph, ProposalGlyph } from "./bits";
import { Composer } from "./Composer";
import { History } from "./History";
import { Transcript } from "./Transcript";
import "./agents.css";

const PREF = "theorize.agent.default";

function useOpenProposalCount() {
  return useApp((s) => s.proposals.filter((p) => p.status === "open" || p.status === "stale").length);
}

export function AgentPanel() {
  const open = useAgents((s) => s.panelOpen);
  return open ? <Panel /> : <Rail />;
}

// ── collapsed rail ──────────────────────────────────────────────────────────

function Rail() {
  const busy = useAgents((s) => Object.values(s.sessions).some((x) => x.busy));
  const asks = useAgents((s) => s.asks.length);
  const proposals = useOpenProposalCount();
  const label = [busy ? "agent acting" : null, proposals ? `${proposals} open proposal${proposals > 1 ? "s" : ""}` : null, asks ? `${asks} question${asks > 1 ? "s" : ""}` : null]
    .filter(Boolean)
    .join(", ");
  return (
    <aside className="agent-rail ag-rail" aria-label="Agent">
      <button className={`ag-rail-btn${busy ? " busy" : ""}`} title={`Agent (⌘I)${label ? ` — ${label}` : ""}`} aria-label={`Open agent panel${label ? `: ${label}` : ""}`} onClick={() => setPanelOpen(true)}>
        <AgentGlyph />
        {busy && <span className="ag-pulse" />}
      </button>
      {asks > 0 && (
        <button className="ag-badge ask" title={`${asks} question${asks > 1 ? "s" : ""} waiting for you`} onClick={() => setPanelOpen(true)}>
          <ShieldQuestion size={11} />
          {asks}
        </button>
      )}
      {proposals > 0 && (
        <button className="ag-badge prop" title={`${proposals} open proposal${proposals > 1 ? "s" : ""}`} onClick={() => setPanelOpen(true)}>
          <ProposalGlyph size={11} />
          {proposals}
        </button>
      )}
      <div className="ag-rail-label" onClick={() => setPanelOpen(true)}>
        Agent · ⌘I
      </div>
    </aside>
  );
}

// ── open panel ──────────────────────────────────────────────────────────────

type Starting = { agent: AgentInfo; error?: string; then?: Outgoing };

function Panel() {
  const available = useAgents((s) => s.available);
  const active = useAgents((s) => s.active);
  const ps = useAgents((s) => (s.active ? s.sessions[s.active] : undefined));
  const asks = useAgents((s) => s.asks);
  const [view, setView] = useState<"chat" | "history">("chat");
  const [starting, setStarting] = useState<Starting | null>(null);
  const [pref, setPref] = useState<string | null>(() => localStorage.getItem(PREF));

  useEffect(() => {
    if (!available.length) void listAgents().catch(() => {});
  }, [available.length]);

  // A question from another session than the one shown: switch to it.
  useEffect(() => {
    const a = asks[0];
    if (a && a.session !== active && useAgents.getState().sessions[a.session]) {
      useAgents.setState({ active: a.session });
      setView("chat");
    }
  }, [asks, active]);

  const preferred = available.find((a) => a.id === pref && a.available) ?? available.find((a) => a.available) ?? null;

  const start = async (agent: AgentInfo, then?: Starting["then"]) => {
    setView("chat");
    setStarting({ agent, then });
    try {
      const sid = await startAgent(agent.id);
      localStorage.setItem(PREF, agent.id);
      setPref(agent.id);
      setStarting(null);
      if (then) void deliver(sid, then, true);
    } catch (e) {
      setStarting({ agent, then, error: (e as Error).message });
    }
  };

  const live = !!ps && !ps.ended && ps.session.state !== "disconnected";
  const busy = !!ps?.busy;
  const send = (text: string, context: Record<string, unknown>[]) => {
    if (live && active) void deliver(active, { text, context }, false);
    else if (preferred) void start(preferred, { text, context });
  };

  // A prompt sent from elsewhere (Quiz me, Next quiz…): to the session shown if it's
  // running, else to a new session of the default agent, once the agents are known.
  const outbox = useAgents((s) => s.outbox);
  const handled = useRef(0);
  useEffect(() => {
    if (!outbox || handled.current === outbox.seq || (starting && !starting.error)) return;
    if (!live && !preferred && !available.length) return; // still looking for agents
    handled.current = outbox.seq;
    useAgents.setState({ outbox: null });
    if (live && active) {
      setView("chat");
      void deliver(active, outbox, false);
    } else if (preferred) void start(preferred, outbox);
    else toast("No agent is available: set one up in Settings › Agents.", "error");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [outbox, live, active, preferred, available.length]);

  const shownAgent = starting?.agent.name ?? ps?.session.name ?? preferred?.name ?? "Choose an agent";
  const state = starting && !starting.error ? "starting" : busy ? "acting" : live ? "idle" : ps?.ended ? "ended" : null;

  return (
    <aside className="agent-panel ag-panel" aria-label="Agent">
      <header className="ag-head">
        <AgentGlyph size={16} className="agent" />
        <Picker
          label={shownAgent}
          onStart={(a) => void start(a)}
          onSwitch={(sid) => {
            setStarting(null);
            setView("chat");
            useAgents.setState({ active: sid });
          }}
        />
        <span className="grow" />
        {state && (
          <span className={`ag-state ${state}`}>
            <span className="d" />
            {state}
          </span>
        )}
        {busy && active && (
          <button className="ag-stop" onClick={() => void cancelAgent(active)} title="Stop the current turn (Esc)">
            <Square size={12} /> Stop
          </button>
        )}
        <button className={`icon-btn${view === "history" ? " active" : ""}`} onClick={() => setView(view === "history" ? "chat" : "history")} title="Sessions and activity" aria-label="Sessions and activity" aria-pressed={view === "history"}>
          <HistoryIcon size={14} />
        </button>
        <button className="icon-btn" onClick={() => setPanelOpen(false)} title="Collapse (⌘I)" aria-label="Collapse the agent panel">
          <ChevronRight size={15} />
        </button>
      </header>

      {view === "history" ? (
        <History
          onBack={() => setView("chat")}
          onOpenTranscript={(sid) => {
            useAgents.setState({ active: sid });
            setStarting(null);
            setView("chat");
          }}
        />
      ) : (
        <>
          {starting ? (
            <StartState s={starting} onRetry={() => void start(starting.agent, starting.then)} onCancel={() => setStarting(null)} />
          ) : ps && active ? (
            <Transcript sid={active} />
          ) : (
            <Empty available={available} preferred={preferred} onPick={(a) => void start(a)} />
          )}
          {ps && !live && !starting && (
            <div className="ag-ended-bar">
              <span>This session has ended.</span>
              {preferred && (
                <button className="btn small" onClick={() => void start(available.find((a) => a.name === ps.session.name && a.available) ?? preferred)}>
                  <Plus size={12} /> New session
                </button>
              )}
            </div>
          )}
          <Composer
            busy={busy}
            disabled={(!live && !preferred) || (!!starting && !starting.error)}
            placeholder={live || preferred ? "Ask your agent…" : "No agent available"}
            onSend={send}
            onStop={() => active && void cancelAgent(active)}
          />
        </>
      )}
    </aside>
  );
}

// ── agent picker ▾ ──────────────────────────────────────────────────────────

function Picker({ label, onStart, onSwitch }: { label: string; onStart: (a: AgentInfo) => void; onSwitch: (sid: string) => void }) {
  const [open, setOpen] = useState(false);
  const available = useAgents((s) => s.available);
  const sessions = useAgents((s) => s.sessions);
  const active = useAgents((s) => s.active);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", esc);
    };
  }, [open]);
  const running = Object.values(sessions).filter((s) => s.session.client === "acp" && !s.ended && s.session.state !== "disconnected");
  const current = active ? sessions[active] : undefined;
  return (
    <div className="ag-picker" ref={ref}>
      <button className="ag-picker-btn" onClick={() => setOpen(!open)} aria-haspopup="menu" aria-expanded={open}>
        <span className="name">{label}</span>
        <ChevronDown size={13} />
      </button>
      {open && (
        <div className="ag-menu" role="menu">
          {running.length > 0 && (
            <>
              <div className="ag-menu-head">Sessions</div>
              {running.map((s) => (
                <button
                  key={s.session.id}
                  role="menuitem"
                  onClick={() => {
                    onSwitch(s.session.id);
                    setOpen(false);
                  }}
                >
                  <span className="tick">{s.session.id === active ? <Check size={12} /> : null}</span>
                  <span className="ag-menu-main">
                    <span>
                      {s.session.name}
                      <span className="faint"> · {s.busy ? "acting" : "idle"}</span>
                    </span>
                  </span>
                </button>
              ))}
            </>
          )}
          <div className="ag-menu-head">Start a session</div>
          {available.length === 0 && <div className="ag-menu-empty">Looking for agents…</div>}
          {available.map((a) => (
            <button
              key={a.id}
              role="menuitem"
              disabled={!a.available}
              onClick={() => {
                onStart(a);
                setOpen(false);
              }}
              title={a.note ?? a.command}
            >
              <span className="tick">
                <Plus size={12} />
              </span>
              <span className="ag-menu-main">
                {a.name}
                <span className="ag-menu-cmd mono">{a.available ? a.command : (a.note ?? "not found")}</span>
              </span>
            </button>
          ))}
          {current && !current.ended && active && (
            <>
              <div className="ag-menu-rule" />
              <button
                role="menuitem"
                className="danger"
                onClick={() => {
                  void stopAgent(active);
                  setOpen(false);
                }}
              >
                <span className="tick">
                  <Power size={12} />
                </span>
                <span className="ag-menu-main">End this session</span>
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
}

// ── empty, starting, failed ─────────────────────────────────────────────────

function Empty({ available, preferred, onPick }: { available: AgentInfo[]; preferred: AgentInfo | null; onPick: (a: AgentInfo) => void }) {
  return (
    <div className="ag-empty">
      <AgentGlyph size={28} className="ag-empty-glyph" />
      <div className="ag-empty-title">Ask about anything in this workspace</div>
      <div className="ag-empty-sub">Your agent reads your scratchpads, queries objects and proposes changes for you to review. It runs with your own account.</div>
      <div className="ag-agents">
        {available.length === 0 && <div className="faint">Looking for agents on this machine…</div>}
        {available.map((a) => (
          <button key={a.id} className={`ag-agent${a.id === preferred?.id ? " pref" : ""}`} disabled={!a.available} onClick={() => onPick(a)}>
            <span className="ag-agent-name">
              {a.name}
              {a.id === preferred?.id && <span className="ag-agent-tag">default</span>}
            </span>
            <span className="ag-agent-cmd mono">{a.available ? a.command : (a.note ?? "not found on this machine")}</span>
          </button>
        ))}
      </div>
    </div>
  );
}

function StartState({ s, onRetry, onCancel }: { s: Starting; onRetry: () => void; onCancel: () => void }) {
  if (!s.error)
    return (
      <div className="ag-empty">
        <span className="ag-starting">
          <AgentGlyph size={22} />
        </span>
        <div className="ag-empty-title">Starting {s.agent.name}…</div>
        <div className="ag-cmd mono">{s.agent.command}</div>
      </div>
    );
  return (
    <div className="ag-fail">
      <div className="ag-fail-head">
        <TriangleAlert size={15} />
        {s.agent.name} didn’t start
      </div>
      <div className="section-label">Command</div>
      <pre className="ag-cmd-box">{s.agent.command}</pre>
      <div className="section-label">Output</div>
      <pre className="ag-out-box">{s.error}</pre>
      <div className="ag-fail-actions">
        <button className="btn" onClick={onRetry}>
          <RotateCw size={12} /> Retry
        </button>
        <button className="btn ghost" onClick={onCancel}>
          Choose another agent
        </button>
      </div>
      <div className="faint ag-fail-hint">You can set the command in Settings › Agents (theorize.toml, [[acp]]).</div>
    </div>
  );
}
