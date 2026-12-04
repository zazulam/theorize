// Handwriting nobody has reviewed as text: when a scratchpad opens (say, synced from an
// iPad), a bar offers to have the agent transcribe it. The agent only proposes; a sheet
// counts as reviewed once the user accepts a transcription, or says none is needed.

import { useEffect, useState } from "react";
import { PenLine, ScanText, X } from "lucide-react";
import { recogniseInk } from "../engine/agents";
import { engine } from "../engine/client";
import { toast, useApp } from "../engine/store";
import type { PendingInk } from "../schema/generated/ts/PendingInk";

export function InkReview() {
  const doc = useApp((s) => s.active);
  // Proposals decided: a transcription may have been accepted.
  const decided = useApp(
    (s) => s.proposals.filter((p) => p.status !== "open").length,
  );
  const [pending, setPending] = useState<PendingInk[]>([]);
  const [hidden, setHidden] = useState<Record<string, boolean>>({});

  useEffect(() => {
    if (!doc) return setPending([]);
    let alive = true;
    engine()
      .ask({ type: "ink.pending", doc: doc as never }, "ink.pending")
      .then((r) => alive && setPending(r.pending))
      .catch(() => alive && setPending([]));
    return () => {
      alive = false;
    };
  }, [doc, decided]);

  if (!doc || !pending.length || hidden[doc]) return null;
  const n = pending.length;
  const changed = pending.every((p) => p.changed);
  const what = n === 1 ? "1 handwriting sheet" : `${n} handwriting sheets`;
  const notNeeded = async () => {
    try {
      for (const p of pending)
        await engine().request({ type: "ink.reviewed", ink_id: p.ink_id });
      setPending([]);
    } catch (e) {
      toast((e as Error).message, "error");
    }
  };
  return (
    <div
      className="ink-review"
      role="status"
      aria-label="Handwriting to review"
    >
      <PenLine size={14} />
      <span className="ink-review-text">
        {what}{" "}
        {changed
          ? n === 1
            ? "changed since you last reviewed it"
            : "changed since you last reviewed them"
          : n === 1
            ? "hasn't been reviewed as text"
            : "haven't been reviewed as text"}
        .{" "}
        <span className="muted">
          Check what your agent proposes before accepting it: recognition makes
          mistakes.
        </span>
      </span>
      <span className="ink-review-actions">
        <button
          className="btn"
          onClick={() =>
            void recogniseInk(
              doc,
              pending.map((p) => p.ink_id),
            )
          }
        >
          <ScanText size={14} /> Review with agent
        </button>
        <button
          className="btn ghost"
          title="Keep it as handwriting (a sketch, say): don't ask again unless it changes"
          onClick={() => void notNeeded()}
        >
          Not needed
        </button>
        <button
          className="icon-btn"
          aria-label="Hide for now"
          title="Hide for now"
          onClick={() => setHidden({ ...hidden, [doc]: true })}
        >
          <X size={14} />
        </button>
      </span>
    </div>
  );
}
