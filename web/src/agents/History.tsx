// Agent sessions and their activity (product design §6.14): past and current sessions,
// each with a timeline of reads, queries, parameter changes, runs, proposals and
// decisions, filterable by action.

import { ArrowLeft, ChevronRight, MessageSquare, RotateCw, TerminalSquare } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { loadActivity, loadTranscript, useAgents } from "../engine/agents";
import { openDoc, useApp } from "../engine/store";
import type { Activity } from "../schema/generated/ts/Activity";
import type { Proposal } from "../schema/generated/ts/Proposal";
import { ACTION_LABEL, actionIcon, AgentGlyph, basename, fmtDay, fmtTime, useDocPath } from "./bits";
import { reviewProposal } from "./ProposalCard";

interface SessionRow {
  id: string;
  name: string;
  client: string;
  first: string;
  last: string;
  count: number;
  live: boolean;
  busy: boolean;
}

/** Sessions known from the activity log, merged with the ones the panel holds. */
function useSessionRows(all: Activity[] | null): SessionRow[] {
  const sessions = useAgents((s) => s.sessions);
  return useMemo(() => {
    const rows = new Map<string, SessionRow>();
    for (const a of all ?? []) {
      if (a.actor.kind !== "agent") continue;
      const r = rows.get(a.actor.session);
      if (r) {
        r.count++;
        if (a.at < r.first) r.first = a.at;
        if (a.at > r.last) r.last = a.at;
      } else rows.set(a.actor.session, { id: a.actor.session, name: a.actor.name, client: a.actor.client, first: a.at, last: a.at, count: 1, live: false, busy: false });
    }
    for (const [id, ps] of Object.entries(sessions)) {
      const live = !ps.ended && ps.session.state !== "disconnected";
      const r = rows.get(id) ?? { id, name: ps.session.name, client: ps.session.client, first: ps.session.started, last: ps.session.started, count: 0, live, busy: ps.busy };
      r.name = ps.session.name;
      r.live = live;
      r.busy = ps.busy;
      rows.set(id, r);
    }
    return [...rows.values()].sort((a, b) => b.last.localeCompare(a.last));
  }, [all, sessions]);
}

export function History({ onBack, onOpenTranscript }: { onBack: () => void; onOpenTranscript: (sid: string) => void }) {
  const [all, setAll] = useState<Activity[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const refresh = () => {
    setError(null);
    loadActivity(null, 2000).then(setAll, (e: Error) => setError(e.message));
  };
  useEffect(refresh, []);
  const rows = useSessionRows(all);
  const row = rows.find((r) => r.id === sel);

  if (sel)
    return (
      <Timeline
        sid={sel}
        row={row}
        onBack={() => {
          setSel(null);
          refresh();
        }}
        onOpenTranscript={onOpenTranscript}
      />
    );

  const current = rows.filter((r) => r.live);
  const past = rows.filter((r) => !r.live);
  return (
    <div className="hist">
      <div className="hist-head">
        <button className="icon-btn" onClick={onBack} aria-label="Back to the conversation" title="Back">
          <ArrowLeft size={15} />
        </button>
        <span className="hist-title">Agent sessions</span>
        <span className="grow" />
        <button className="icon-btn" onClick={refresh} aria-label="Refresh" title="Refresh">
          <RotateCw size={13} />
        </button>
      </div>
      <div className="hist-body">
        {error && <div className="tx-error">{error}</div>}
        {all === null && !error && <div className="hist-empty">Loading…</div>}
        {all !== null && rows.length === 0 && <div className="hist-empty">No agent has worked in this workspace yet. Sessions from the panel and from terminals appear here.</div>}
        {current.length > 0 && <div className="section-label hist-section">Current</div>}
        {current.map((r) => (
          <SessionLine key={r.id} r={r} onClick={() => setSel(r.id)} />
        ))}
        {past.length > 0 && <div className="section-label hist-section">Past</div>}
        {past.map((r) => (
          <SessionLine key={r.id} r={r} onClick={() => setSel(r.id)} />
        ))}
      </div>
    </div>
  );
}

function SessionLine({ r, onClick }: { r: SessionRow; onClick: () => void }) {
  const Via = r.client === "acp" ? MessageSquare : TerminalSquare;
  return (
    <button className="sess" onClick={onClick}>
      <span className={`sess-dot${r.busy ? " busy" : r.live ? " live" : ""}`} />
      <span className="sess-main">
        <span className="sess-name">{r.name}</span>
        <span className="sess-meta">
          <Via size={11} />
          {r.client === "acp" ? "panel" : "terminal"} · {fmtDay(r.first)} · {r.count} action{r.count === 1 ? "" : "s"}
        </span>
      </span>
      <ChevronRight size={14} className="faint" />
    </button>
  );
}

// ── timeline ────────────────────────────────────────────────────────────────

const ORDER = ["read", "query", "param.set", "run", "snapshot", "check", "proposal", "edit", "denied", "session"];

/** A proposal's decision, when the activity log (which lists the agent's own actions) lacks it. */
function decisionsOf(sid: string, proposals: Proposal[], acts: Activity[]): Activity[] {
  const seen = new Set(acts.filter((a) => a.action === "edit").map((a) => a.target.proposal));
  return proposals
    .filter((p) => p.session === sid && p.decided && !seen.has(p.id))
    .map((p) => ({
      at: p.decided!.at,
      actor: p.decided!.actor,
      action: "edit",
      tool: "proposal.decide",
      target: { doc: p.doc, proposal: p.id },
      detail: { status: p.status, summary: p.summary },
    }));
}

function Timeline({ sid, row, onBack, onOpenTranscript }: { sid: string; row?: SessionRow; onBack: () => void; onOpenTranscript: (sid: string) => void }) {
  const acts = useAgents((s) => s.activity[sid]);
  const ps = useAgents((s) => s.sessions[sid]);
  const proposals = useApp((s) => s.proposals);
  const [filter, setFilter] = useState<Set<string>>(new Set());
  const [canOpen, setCanOpen] = useState(!!ps && ps.session.client === "acp");
  useEffect(() => {
    void loadActivity(sid);
  }, [sid]);

  const list = useMemo(() => {
    const a = acts ?? [];
    return [...a, ...decisionsOf(sid, proposals, a)].sort((x, y) => x.at.localeCompare(y.at));
  }, [acts, proposals, sid]);
  const counts = useMemo(() => {
    const c: Record<string, number> = {};
    for (const a of list) c[a.action] = (c[a.action] ?? 0) + 1;
    return c;
  }, [list]);
  const shown = filter.size ? list.filter((a) => filter.has(a.action)) : list;
  const toggle = (k: string) => {
    const f = new Set(filter);
    if (f.has(k)) f.delete(k);
    else f.add(k);
    setFilter(f);
  };

  const openTranscript = async () => {
    try {
      if (!ps?.entries.length) await loadTranscript(sid);
      onOpenTranscript(sid);
    } catch {
      setCanOpen(false);
    }
  };

  let lastDay = "";
  return (
    <div className="hist">
      <div className="hist-head">
        <button className="icon-btn" onClick={onBack} aria-label="Back to sessions" title="Back">
          <ArrowLeft size={15} />
        </button>
        <AgentGlyph size={13} className="agent" />
        <span className="hist-title">{row?.name ?? ps?.session.name ?? "Session"}</span>
        <span className="faint hist-sub">{row?.client === "mcp" ? "terminal" : "panel"}</span>
        <span className="grow" />
        {canOpen && (
          <button className="btn ghost small" onClick={() => void openTranscript()}>
            <MessageSquare size={12} /> Transcript
          </button>
        )}
      </div>
      {ps && (
        <div className="hist-perms">
          <Perm on={ps.session.permissions.read} label="read" />
          <Perm on={ps.session.permissions.query} label="query" />
          <Perm on={ps.session.permissions.params} label="params" />
          <span>edit: {ps.session.permissions.edit}</span>
          <span>run: {ps.session.permissions.run}</span>
        </div>
      )}
      <div className="hist-filters" role="group" aria-label="Filter by action">
        <button className={`fchip${filter.size === 0 ? " on" : ""}`} onClick={() => setFilter(new Set())}>
          All <span className="n">{list.length}</span>
        </button>
        {ORDER.filter((k) => counts[k]).map((k) => {
          const Icon = actionIcon(k);
          return (
            <button key={k} className={`fchip${filter.has(k) ? " on" : ""}${k === "denied" ? " denied" : ""}`} onClick={() => toggle(k)} aria-pressed={filter.has(k)}>
              <Icon size={11} />
              {ACTION_LABEL[k] ?? k}
              <span className="n">{counts[k]}</span>
            </button>
          );
        })}
      </div>
      <div className="hist-body">
        {acts === undefined && <div className="hist-empty">Loading…</div>}
        {acts !== undefined && shown.length === 0 && <div className="hist-empty">{list.length ? "Nothing matches these filters." : "No activity recorded for this session."}</div>}
        <ol className="tl">
          {shown.map((a, i) => {
            const day = new Date(a.at).toDateString();
            const head = day !== lastDay ? (day === new Date().toDateString() ? "Today" : new Date(a.at).toLocaleDateString([], { weekday: "short", month: "short", day: "numeric" })) : null;
            lastDay = day;
            return (
              <li key={i}>
                {head && <div className="tl-day">{head}</div>}
                <TimelineRow a={a} />
              </li>
            );
          })}
        </ol>
      </div>
    </div>
  );
}

function Perm({ on, label }: { on: boolean; label: string }) {
  return <span className={on ? "" : "off"}>{on ? "✓" : "✗"} {label}</span>;
}

function humanTool(t: string) {
  return t.replace(/[_.]/g, " ");
}

function argSummary(detail: unknown): { text: string; ok: boolean } {
  if (!detail || typeof detail !== "object") return { text: detail == null ? "" : String(detail), ok: true };
  const d = detail as Record<string, unknown>;
  const ok = d.ok !== false;
  const parts = Object.entries(d)
    .filter(([k]) => k !== "ok" && k !== "doc" && k !== "permissions")
    .map(([k, v]) => `${k}: ${typeof v === "string" ? v : JSON.stringify(v)}`);
  return { text: parts.join(" · "), ok };
}

function TimelineRow({ a }: { a: Activity }) {
  const Icon = actionIcon(a.action);
  const path = useDocPath(a.target.doc);
  const proposal = useApp((s) => (a.target.proposal ? s.proposals.find((p) => p.id === a.target.proposal) : undefined));
  const d = (a.detail ?? {}) as Record<string, unknown>;
  const byUser = a.actor.kind === "user";
  let title: string;
  let sub = "";
  let ok = true;
  switch (a.action) {
    case "session":
      title = a.tool === "connect" ? "Connected" : humanTool(a.tool);
      break;
    case "proposal":
      title = `Proposed: ${String(d.summary ?? "an edit")}`;
      sub = d.hunks != null ? `${d.hunks} change${d.hunks === 1 ? "" : "s"}` : "";
      break;
    case "edit": {
      const st = String(d.status ?? d.decision ?? "");
      title = `${byUser ? "You " : ""}${st === "accepted" ? "accepted" : st === "rejected" ? "rejected" : st === "partially-accepted" ? "partly accepted" : st || "decided"} ${proposal ? `“${proposal.summary}”` : "a proposal"}`;
      break;
    }
    case "denied":
      title = `Denied: ${humanTool(a.tool)}`;
      sub = String(d.reason ?? "");
      ok = false;
      break;
    default: {
      title = humanTool(a.tool);
      const s = argSummary(a.detail);
      sub = s.text;
      ok = s.ok;
    }
  }
  const target = a.target.proposal && proposal ? () => void reviewProposal(proposal) : a.target.doc ? () => void openDoc(a.target.doc!) : null;
  return (
    <div className={`tl-row ${a.action.replace(".", "-")}${ok ? "" : " failed"}${byUser ? " user" : ""}`}>
      <span className="tl-time mono">{fmtTime(a.at)}</span>
      <span className="tl-node">
        <Icon size={12} />
      </span>
      <span className="tl-main">
        <span className="tl-title">
          {title}
          {!ok && a.action !== "denied" && <span className="fail"> · failed</span>}
        </span>
        {sub && <span className="tl-sub mono">{sub}</span>}
        {target && path && (
          <button className="tl-target" onClick={target}>
            {basename(path)}
            {a.target.cell ? ` · ${a.target.cell.slice(0, 8)}…` : ""}
          </button>
        )}
      </span>
    </div>
  );
}
