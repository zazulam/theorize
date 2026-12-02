// Bottom panel: Problems (diagnostics) and Output (the latest run's text). The Python
// console comes with the console host mode.

import { ChevronDown, ChevronUp } from "lucide-react";
import { useState } from "react";
import { useApp } from "../engine/store";

export function BottomPanel({ open, setOpen }: { open: boolean; setOpen(f: (v: boolean) => boolean): void }) {
  const [tab, setTab] = useState<"problems" | "output">("problems");
  const doc = useApp((s) => (s.active ? s.open[s.active] : undefined));
  const problems = doc?.diagnostics ?? [];
  const errors = doc ? Object.entries(doc.cells).flatMap(([cell, c]) => c.outputs.filter((o) => o.kind === "error").map((o) => ({ cell, o }))) : [];
  const text = doc ? Object.values(doc.cells).flatMap((c) => c.outputs.filter((o) => o.kind === "text")) : [];
  const count = problems.length + errors.length;
  return (
    <div className={`bottom ${open ? "open" : ""}`}>
      <div className="bottom-tabs">
        <button className={tab === "problems" ? "on" : ""} onClick={() => { setTab("problems"); setOpen(() => true); }}>
          Problems {count > 0 && <span className="fail">{count}</span>}
        </button>
        <button className={tab === "output" ? "on" : ""} onClick={() => { setTab("output"); setOpen(() => true); }}>
          Output
        </button>
        <span className="grow" />
        <button className="icon-btn" onClick={() => setOpen((o) => !o)} aria-label={open ? "Collapse" : "Expand"}>
          {open ? <ChevronDown size={14} /> : <ChevronUp size={14} />}
        </button>
      </div>
      {open && (
        <div className="bottom-body mono">
          {tab === "problems" ? (
            count === 0 ? (
              <div className="faint">No problems.</div>
            ) : (
              <>
                {problems.map((d, i) => (
                  <div key={`d${i}`} className={d.severity === "error" ? "fail" : "warn"}>
                    {d.severity}: {d.message}
                  </div>
                ))}
                {errors.map(({ o }, i) =>
                  o.kind === "error" ? (
                    <div key={`e${i}`} className="fail">
                      {o.error.name}: {o.error.message}
                      {o.error.line ? ` (line ${o.error.line})` : ""}
                    </div>
                  ) : null,
                )}
              </>
            )
          ) : text.length === 0 ? (
            <div className="faint">Nothing printed yet.</div>
          ) : (
            text.map((o, i) => (o.kind === "text" ? <pre key={i}>{o.text}</pre> : null))
          )}
        </div>
      )}
    </div>
  );
}
