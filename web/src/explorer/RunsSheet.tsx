// Run history and comparison (product design §6.8): one run's cells and outputs, or two
// runs side by side: code that changed, claims that changed, outputs.

import { useEffect, useState } from "react";
import type { CellExecution } from "../schema/generated/ts/CellExecution";
import type { Check } from "../schema/generated/ts/Check";
import type { Run } from "../schema/generated/ts/Run";
import { engine } from "../engine/client";
import { useApp, type DocId } from "../engine/store";

interface Detail {
  run: Run;
  executions: CellExecution[];
  claims: Record<string, Check>;
}

export function RunsSheet({ doc, runs, numberOf, onClose }: { doc: DocId; runs: Run[]; numberOf(id: string): number; onClose(): void }) {
  const [details, setDetails] = useState<Detail[] | null>(null);
  const checks = useApp((s) => s.open[doc]?.checks ?? {});
  useEffect(() => {
    let live = true;
    void (async () => {
      const out: Detail[] = [];
      for (const r of runs) {
        const d = await engine().ask({ type: "run.get", run: r.id }, "run.detail");
        out.push({ run: d.run, executions: d.executions, claims: {} });
      }
      // Claim results per run, from each claim's history.
      for (const c of Object.values(checks)) {
        const h = await engine().ask({ type: "check.history", check: c.id }, "check.history");
        for (const d of out) {
          const hit = [...h.history].reverse().find((x) => x.run === d.run.id);
          if (hit) d.claims[c.label] = hit;
        }
      }
      if (live) setDetails(out.sort((a, b) => a.run.started.localeCompare(b.run.started)));
    })();
    return () => {
      live = false;
    };
  }, [runs.map((r) => r.id).join()]); // eslint-disable-line react-hooks/exhaustive-deps
  const cellName = (id: string) => {
    const blocks = useApp.getState().open[doc]?.doc.blocks ?? [];
    const i = blocks.filter((b) => b.kind === "cell").findIndex((b) => (b as { id: string }).id === id);
    return i >= 0 ? `cell ${i + 1}` : id.slice(0, 10);
  };
  return (
    <div className="sheet-backdrop" onMouseDown={onClose}>
      <div className="sheet card" onMouseDown={(e) => e.stopPropagation()} role="dialog" aria-label="Runs">
        <div className="sheet-head">
          <b className="math">{runs.length === 2 ? `Compare run ${numberOf(runs[0].id)} → ${numberOf(runs[1].id)}` : `Run ${numberOf(runs[0].id)}`}</b>
          <span className="grow" />
          <span className="faint small">⇧-click a second run to compare</span>
          <button className="icon-btn" onClick={onClose} aria-label="Close">
            ×
          </button>
        </div>
        {!details ? (
          <div className="faint pad">Loading…</div>
        ) : details.length === 1 ? (
          <OneRun d={details[0]} cellName={cellName} />
        ) : (
          <Compare a={details[0]} b={details[1]} cellName={cellName} />
        )}
      </div>
    </div>
  );
}

function OneRun({ d, cellName }: { d: Detail; cellName(id: string): string }) {
  return (
    <div className="sheet-body">
      <div className="muted small">
        {new Date(d.run.started).toLocaleString()} · {d.run.status} · by {actor(d.run)}
      </div>
      {d.executions.map((x) => (
        <div key={x.seq} className="run-exec">
          <span className={x.status === "ok" ? "pass" : x.status === "error" ? "fail" : "faint"}>{x.status === "ok" ? "✓" : x.status === "error" ? "✗" : "–"}</span> {cellName(x.cell)} <span className="faint mono">{x.duration_ms.toFixed(1)} ms</span>
          {x.outputs.map((o, i) =>
            o.kind === "text" ? (
              <pre key={i} className="run-out">
                {o.text}
              </pre>
            ) : o.kind === "error" ? (
              <pre key={i} className="run-out fail">
                {o.error.name}: {o.error.message}
              </pre>
            ) : o.kind === "value" ? (
              <pre key={i} className="run-out">
                = {o.repr}
              </pre>
            ) : null,
          )}
        </div>
      ))}
      <Claims d={[d]} />
    </div>
  );
}

function Compare({ a, b, cellName }: { a: Detail; b: Detail; cellName(id: string): string }) {
  const cells = [...new Set([...a.executions, ...b.executions].map((x) => x.cell))];
  const by = (d: Detail, c: string) => d.executions.find((x) => x.cell === c);
  const changed = cells.filter((c) => by(a, c)?.source_hash !== by(b, c)?.source_hash);
  return (
    <div className="sheet-body compare">
      <div className="cmp-row">
        <span className="cmp-label">Code</span>
        <span>{changed.length === 0 ? <span className="faint">unchanged</span> : changed.map((c) => <span key={c} className="tagchip">{cellName(c)} changed</span>)}</span>
      </div>
      <div className="cmp-row">
        <span className="cmp-label">Status</span>
        <span>
          {a.run.status} → {b.run.status}
        </span>
      </div>
      <Claims d={[a, b]} />
      <div className="cmp-row">
        <span className="cmp-label">Outputs</span>
        <div className="cmp-cols">
          {[a, b].map((d) => (
            <div key={d.run.id}>
              {d.executions.map((x) => (
                <div key={x.seq} className="small">
                  {cellName(x.cell)}{" "}
                  {x.outputs
                    .filter((o) => o.kind === "text" || o.kind === "value" || o.kind === "error")
                    .map((o, i) => (
                      <pre key={i} className={`run-out ${o.kind === "error" ? "fail" : ""}`}>
                        {o.kind === "text" ? o.text : o.kind === "value" ? `= ${o.repr}` : o.kind === "error" ? `${o.error.name}: ${o.error.message}` : ""}
                      </pre>
                    ))}
                </div>
              ))}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function Claims({ d }: { d: Detail[] }) {
  const labels = [...new Set(d.flatMap((x) => Object.keys(x.claims)))];
  if (!labels.length) return null;
  const g = (c?: Check) => (!c ? <span className="faint">—</span> : c.status === "pass" ? <span className="pass">✓</span> : c.status === "fail" ? <span className="fail">✗</span> : <span className="warn">⚠</span>);
  return (
    <div className="cmp-row">
      <span className="cmp-label">Claims</span>
      <div>
        {labels.map((l) => (
          <div key={l}>
            {l}{" "}
            {d.map((x, i) => (
              <span key={x.run.id}>
                {i > 0 && " → "}
                {g(x.claims[l])}
              </span>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}

function actor(r: Run): string {
  const a = r.provenance.actor as unknown as { kind: string; name?: string } | string;
  if (typeof a === "string") return a;
  return a.kind === "agent" ? `${a.name ?? "agent"} (agent)` : "you";
}
