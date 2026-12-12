// A proposal card in the transcript (product design §6.12, §6.13): what the agent wants
// to change, with Review ▸ (opens the scratchpad at the inline diff) · Accept all · Reject.

import { Check, ChevronRight } from "lucide-react";
import { useState } from "react";
import { decideProposal, promptAgent, useAgents } from "../engine/agents";
import { openDoc } from "../engine/store";
import type { Hunk } from "../schema/generated/ts/Hunk";
import type { Proposal } from "../schema/generated/ts/Proposal";
import { basename, ProposalGlyph, useDocPath } from "./bits";

/** Ask the editor to scroll to a proposal's diff (it listens for this event). */
export const REVEAL_PROPOSAL = "theorize:reveal-proposal";

export async function reviewProposal(p: Proposal) {
  await openDoc(p.doc);
  window.dispatchEvent(new CustomEvent(REVEAL_PROPOSAL, { detail: { proposal: p.id, doc: p.doc } }));
}

function firstLine(s: string) {
  const l = s.split("\n").map((x) => x.trim()).find(Boolean) ?? "";
  return l.length > 80 ? l.slice(0, 79) + "…" : l;
}

/** One line per hunk: "+ inserted", "− deleted" or "~ replaced → with". */
function hunkLine(h: Hunk): { sign: string; text: string } {
  const ins = h.edit.text;
  if (!h.before.trim()) {
    const fence = ins.match(/```\s*([\w]+)/);
    const body = ins.replace(/```[^\n]*\n?/g, "");
    return { sign: "+", text: (fence ? `${fence[1] === "th" ? "cell" : `${fence[1]} cell`}: ` : "") + firstLine(body) };
  }
  if (!ins.trim()) return { sign: "−", text: firstLine(h.before) };
  return { sign: "~", text: `${firstLine(h.before)} → ${firstLine(ins)}` };
}

const STATUS: Record<string, string> = {
  accepted: "Accepted",
  "partially-accepted": "Partly accepted",
  rejected: "Rejected",
  stale: "Stale",
};

export function ProposalCard({ proposal: p }: { proposal: Proposal }) {
  const path = useDocPath(p.doc);
  const [busy, setBusy] = useState(false);
  const live = useAgents((s) => {
    const ps = s.sessions[p.session];
    return !!ps && !ps.ended && ps.session.client === "acp";
  });
  const n = p.hunks.length;
  const open = p.status === "open" || p.status === "stale";
  const decide = async (d: "accept" | "reject") => {
    setBusy(true);
    await decideProposal(p.id, d);
    setBusy(false);
  };
  const checks = p.preview?.checks ?? [];
  const errors = p.preview?.errors ?? [];
  return (
    <div className={`prop ${p.status}`}>
      <div className="prop-head">
        <ProposalGlyph />
        <span className="prop-title">
          Proposal · {n} change{n === 1 ? "" : "s"} to <span title={path}>{basename(path)}</span>
        </span>
        {STATUS[p.status] && <span className={`prop-badge ${p.status}`}>{STATUS[p.status]}</span>}
      </div>
      {p.summary && <div className="prop-summary">{p.summary}</div>}
      <ul className="prop-hunks">
        {p.hunks.map((h, i) => {
          const l = hunkLine(h);
          return (
            <li key={i} className={h.decided === true ? "acc" : h.decided === false ? "rej" : ""}>
              <span className="sign">{l.sign}</span>
              <span className="text">{l.text}</span>
            </li>
          );
        })}
      </ul>
      {(checks.length > 0 || errors.length > 0) && (
        <div className="prop-preview">
          <span className="faint">If accepted:</span>
          {checks.map((c, i) => (
            <span key={i} className={c.status === "pass" ? "pass" : c.status === "fail" ? "fail" : c.status === "unmet" ? "faint" : "warn"}>
              {c.status === "pass" ? "✓" : c.status === "fail" ? "✗" : c.status === "unmet" ? "–" : "⚠"} {c.label}
            </span>
          ))}
          {errors.map((e, i) => (
            <span key={`e${i}`} className="fail" title={e}>
              ⚠ {firstLine(e)}
            </span>
          ))}
        </div>
      )}
      {p.rationale && <div className="prop-why">{p.rationale}</div>}
      <div className="prop-actions">
        <button className="btn" onClick={() => void reviewProposal(p)}>
          Review <ChevronRight size={12} />
        </button>
        {p.status === "open" && (
          <button className="btn prop-accept" disabled={busy} onClick={() => void decide("accept")}>
            <Check size={13} /> Accept all
          </button>
        )}
        {p.status === "stale" && live && (
          <button
            className="btn prop-accept"
            disabled={busy}
            onClick={() => void promptAgent(p.session, `Proposal ${p.id} to ${path} is stale: I edited the same lines. Please read the document again and propose an update.`)}
          >
            Ask agent to update
          </button>
        )}
        {open && (
          <button className="btn ghost" disabled={busy} onClick={() => void decide("reject")}>
            Reject
          </button>
        )}
      </div>
      {p.status === "stale" && <div className="warn prop-stale">You edited these lines first; this proposal no longer applies cleanly.</div>}
    </div>
  );
}
