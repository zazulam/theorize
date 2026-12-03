// The transcript of one panel session (product design §6.12): your messages, the agent's
// messages (Markdown), its plan, one collapsible line per tool call, snapshots as
// thumbnails, and proposal cards where they appeared.

import { Check, ChevronRight, Circle, Clock3, Loader2, ShieldQuestion, TriangleAlert, X } from "lucide-react";
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useAgents, replyPermission, SKILL_RE, SKILL_URI } from "../engine/agents";
import { useApp } from "../engine/store";
import type { PermissionAsk } from "../schema/generated/ts/PermissionAsk";
import { AgentGlyph, fmtDuration, toolIcon } from "./bits";
import { fold, type Block, type Item, type PlanEntry, type ToolCall } from "./fold";
import { Markdown } from "./Markdown";
import { ProposalCard } from "./ProposalCard";

const EMPTY: never[] = [];

export function Transcript({ sid }: { sid: string }) {
  const ps = useAgents((s) => s.sessions[sid]);
  const asks = useAgents((s) => s.asks);
  const all = useApp((s) => s.proposals);
  const proposals = useMemo(() => all.filter((p) => p.session === sid), [all, sid]);
  const entries = ps?.entries ?? EMPTY;
  const items = useMemo(() => fold(entries, proposals), [entries, proposals]);
  const mine = asks.filter((a) => a.session === sid);

  // Stick to the bottom while new output arrives, unless the reader scrolled up.
  const ref = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);
  useLayoutEffect(() => {
    const el = ref.current;
    if (el && pinned.current) el.scrollTop = el.scrollHeight;
  });
  useEffect(() => {
    pinned.current = true;
  }, [sid]);

  // An open question shows where it was asked; answered ones leave a note.
  const placed = new Set<string>();
  const out: ReactNode[] = items.map((it) => {
    const ask = it.type === "permission" ? mine.find((a) => a.ask.id === it.request) : undefined;
    if (ask) {
      placed.add(ask.ask.id);
      return <PermissionPrompt key={it.key} ask={ask.ask} />;
    }
    return <ItemView key={it.key} item={it} />;
  });
  const last = items[items.length - 1];
  const streaming = last?.type === "agent" || (last?.type === "tool" && last.call.status === "in_progress");

  return (
    <div
      className="tx"
      ref={ref}
      onScroll={(e) => {
        const el = e.currentTarget;
        pinned.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
      }}
    >
      {out}
      {mine
        .filter((a) => !placed.has(a.ask.id))
        .map((a) => (
          <PermissionPrompt key={a.ask.id} ask={a.ask} />
        ))}
      {ps?.busy && !mine.length && !streaming && (
        <div className="tx-working">
          <span className="tx-dots">
            <i />
            <i />
            <i />
          </span>
          working
        </div>
      )}
      {ps?.ended && (
        <div className="tx-ended">
          Session ended{ps.ended !== "ended" && ps.ended !== "stopped" ? `: ${ps.ended}` : ""}
        </div>
      )}
    </div>
  );
}

const ItemView = memo(function ItemView({ item }: { item: Item }) {
  switch (item.type) {
    case "user":
      return <UserMessage blocks={item.blocks} />;
    case "agent":
      return (
        <div className="tx-agent">
          {item.text && <Markdown text={item.text} />}
          {item.images.length > 0 && <Thumbs images={item.images} />}
        </div>
      );
    case "thought":
      return <Thought text={item.text} />;
    case "plan":
      return <Plan entries={item.entries} />;
    case "tool":
      return <ToolLine call={item.call} />;
    case "proposal":
      return <ProposalCard proposal={item.proposal} />;
    case "started":
      return (
        <div className="tx-note">
          <AgentGlyph size={12} />
          {item.agent}
          {item.version ? ` ${item.version}` : ""} started · Theorize tools connected{item.mcp ? ` (${item.mcp})` : ""}
        </div>
      );
    case "permission":
      return (
        <div className="tx-note">
          <ShieldQuestion size={12} />
          Asked: {item.title}
        </div>
      );
    case "error":
      return (
        <div className="tx-error">
          <TriangleAlert size={14} />
          <span>{item.message}</span>
        </div>
      );
    case "stopped":
      return <div className="tx-note">{item.reason === "cancelled" ? "Stopped" : `Turn ended (${item.reason.replace(/_/g, " ")})`}</div>;
  }
});

// ── your messages ───────────────────────────────────────────────────────────

/** Context blocks the composer attaches start with `Context: @name` or `Context: #cell`. */
export const CONTEXT_RE = /^Context: ([@#][^\s—]+)/;

function UserMessage({ blocks }: { blocks: Block[] }) {
  const texts: string[] = [];
  const chips: string[] = [];
  const images: Block[] = [];
  for (const b of blocks) {
    if (b.type === "text") {
      const m = String(b.text).match(CONTEXT_RE);
      const skill = String(b.text).match(SKILL_RE);
      if (m) chips.push(m[1]);
      else if (skill) chips.push(`${skill[1]} skill`);
      else texts.push(String(b.text));
    } else if (b.type === "image") images.push(b);
    else if (b.type === "resource_link") chips.push(String(b.name ?? b.uri));
    else if (b.type === "resource") {
      const uri = String((b.resource as { uri?: string })?.uri ?? "resource");
      chips.push(uri.startsWith(SKILL_URI) ? `${uri.slice(SKILL_URI.length)} skill` : uri);
    }
  }
  const text = texts.join("\n\n");
  // Mentions typed in the text are highlighted there; others show as chips.
  const extra = chips.filter((c) => !text.includes(c) && !(c.startsWith("#") && /#\S/.test(text)));
  return (
    <div className="tx-user">
      <div className="tx-user-text">
        {text.split(/((?:^|(?<=\s))[@#][\w.]+)/).map((part, i) =>
          /^[@#][\w.]+$/.test(part) ? (
            <span key={i} className="mention">
              {part}
            </span>
          ) : (
            part
          ),
        )}
      </div>
      {extra.length > 0 && (
        <div className="tx-ctx">
          {extra.map((c, i) => (
            <span key={i} className={`ctx-chip${c.endsWith(" skill") ? " skill-chip" : ""}`} title={c.endsWith(" skill") ? "The skill's instructions were sent with this message" : undefined}>
              {c}
            </span>
          ))}
        </div>
      )}
      {images.length > 0 && <Thumbs images={images} />}
    </div>
  );
}

// ── thinking, plan ──────────────────────────────────────────────────────────

function Thought({ text }: { text: string }) {
  const [open, setOpen] = useState(false);
  return (
    <div className={`tx-thought${open ? " open" : ""}`}>
      <button onClick={() => setOpen(!open)}>
        <ChevronRight size={12} className="chev" />
        Thinking
        {!open && <span className="tx-thought-peek">{text.replace(/\s+/g, " ").slice(-90)}</span>}
      </button>
      {open && <div className="tx-thought-body">{text}</div>}
    </div>
  );
}

function Plan({ entries }: { entries: PlanEntry[] }) {
  return (
    <ul className="tx-plan" aria-label="Plan">
      {entries.map((e, i) => (
        <li key={i} className={e.status} title={e.status.replace("_", " ")}>
          {e.status === "completed" ? <Check size={13} /> : e.status === "in_progress" ? <Clock3 size={13} /> : <Circle size={11} />}
          {e.content}
        </li>
      ))}
    </ul>
  );
}

// ── tool calls ──────────────────────────────────────────────────────────────

function useNow(active: boolean) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!active) return;
    const t = setInterval(() => setNow(Date.now()), 200);
    return () => clearInterval(t);
  }, [active]);
  return now;
}

function ToolLine({ call }: { call: ToolCall }) {
  const [open, setOpen] = useState(false);
  const running = call.status === "in_progress" || call.status === "pending";
  const now = useNow(running && call.started != null);
  const Icon = toolIcon(call.kind);
  const dur = call.started != null ? (call.ended ?? (running ? now : undefined)) : undefined;
  const images: Block[] = [];
  const texts: string[] = [];
  const diffs: { path: string; oldText?: string | null; newText: string }[] = [];
  for (const c of call.content) {
    if (c.type === "content") {
      const b = c.content as Block;
      if (b?.type === "image") images.push(b);
      else if (b?.type === "text") texts.push(String(b.text));
      else if (b?.type === "resource_link") texts.push(String(b.uri));
    } else if (c.type === "diff") diffs.push(c as never);
  }
  const input = call.rawInput && typeof call.rawInput === "object" ? Object.entries(call.rawInput as Record<string, unknown>) : [];
  const expandable = texts.length + diffs.length + input.length > 0;
  return (
    <div className={`tx-tool ${call.status}${open ? " open" : ""}`}>
      <button className="tx-tool-row" onClick={() => expandable && setOpen(!open)} aria-expanded={open} disabled={!expandable}>
        <ChevronRight size={12} className="chev" style={{ visibility: expandable ? "visible" : "hidden" }} />
        <Icon size={13} className="kind" aria-label={call.kind} />
        <span className="tx-tool-title" title={`${call.kind}: ${call.title}`}>
          {call.title}
        </span>
        <span className="tx-tool-status">
          {running ? (
            <Loader2 size={12} className="spin" />
          ) : call.status === "failed" ? (
            <span className="fail">failed</span>
          ) : null}
        </span>
        <span className="tx-tool-dur mono">{dur != null && call.started != null ? fmtDuration(dur - call.started) : ""}</span>
      </button>
      {images.length > 0 && (
        <div className="tx-snap">
          <Thumbs images={images} />
          <div className="tx-snap-text">
            <div className="tx-snap-title">{call.title}</div>
            {texts.join("\n").split("\n").filter(Boolean).slice(0, 3).join("\n")}
          </div>
        </div>
      )}
      {open && (
        <div className="tx-tool-body">
          {input.length > 0 && (
            <dl className="tx-args">
              {input.map(([k, v]) => (
                <div key={k}>
                  <dt>{k}</dt>
                  <dd className="mono">{typeof v === "string" ? v : JSON.stringify(v)}</dd>
                </div>
              ))}
            </dl>
          )}
          {texts.map((t, i) => (
            <pre key={i} className="tx-out">
              {t}
            </pre>
          ))}
          {diffs.map((d, i) => (
            <div key={i} className="tx-diff">
              <div className="tx-diff-path mono">{d.path}</div>
              <pre>
                {d.oldText
                  ? d.oldText.split("\n").map((l, j) => (
                      <div key={`o${j}`} className="del">
                        − {l}
                      </div>
                    ))
                  : null}
                {d.newText.split("\n").map((l, j) => (
                  <div key={`n${j}`} className="ins">
                    + {l}
                  </div>
                ))}
              </pre>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

// ── images ──────────────────────────────────────────────────────────────────

function srcOf(b: Block): string {
  if (typeof b.data === "string") return `data:${String(b.mimeType ?? "image/png")};base64,${b.data}`;
  return String(b.uri ?? "");
}

function Thumbs({ images }: { images: Block[] }) {
  const [big, setBig] = useState<string | null>(null);
  return (
    <div className="tx-thumbs">
      {images.map((b, i) => (
        <button key={i} className="tx-thumb" onClick={() => setBig(srcOf(b))} title="Snapshot (click to enlarge)">
          <img src={srcOf(b)} alt="snapshot" />
        </button>
      ))}
      {big && (
        <div className="tx-lightbox" onClick={() => setBig(null)} role="dialog" aria-label="Snapshot">
          <img src={big} alt="snapshot" />
          <button className="icon-btn" aria-label="Close">
            <X size={16} />
          </button>
        </div>
      )}
    </div>
  );
}

// ── permission questions (§12 F12) ──────────────────────────────────────────

export function PermissionPrompt({ ask }: { ask: PermissionAsk }) {
  const [busy, setBusy] = useState(false);
  const order = (k: string) => (k === "allow_once" ? 0 : k === "allow_always" ? 1 : 2);
  const options = [...ask.options].sort((a, b) => order(a.kind) - order(b.kind));
  const label = (o: PermissionAsk["options"][number]) =>
    o.kind === "allow_once" ? "Allow once" : o.kind === "allow_always" ? "Allow for session" : o.kind === "reject_once" ? "Deny" : o.name;
  return (
    <div className="perm" role="alertdialog" aria-label={ask.title}>
      <div className="perm-head">
        <TriangleAlert size={15} />
        <span>{ask.title}</span>
      </div>
      {ask.detail && <pre className="perm-detail">{ask.detail}</pre>}
      <div className="perm-actions">
        {options.map((o) => (
          <button
            key={o.id}
            className={`btn${o.kind.startsWith("reject") ? " ghost" : ""}`}
            disabled={busy}
            title={o.name}
            onClick={() => {
              setBusy(true);
              void replyPermission(ask.id, o.id);
            }}
          >
            {label(o)}
          </button>
        ))}
      </div>
    </div>
  );
}
