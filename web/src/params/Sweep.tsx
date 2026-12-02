// Sweep (product design F4): move a param through a range and record every claim at each
// value: "passes for 18 of 20 values; fails at μ ∈ {−0.4, −0.2}".

import { useState } from "react";
import type { Param } from "../schema/generated/ts/Param";
import { fmtParam, setParam, useApp, type DocId } from "../engine/store";
import { engine } from "../engine/client";
import { pretty } from "./Params";

interface Row {
  value: number;
  claims: Record<string, string>;
}

export function Sweep({ param, doc, onClose }: { param: Param; doc: DocId; onClose(): void }) {
  const d = param.domain as { lo?: number; hi?: number };
  const [lo, setLo] = useState(d.lo ?? 0);
  const [hi, setHi] = useState(d.hi ?? 1);
  const [n, setN] = useState(11);
  const [rows, setRows] = useState<Row[] | null>(null);
  const [busy, setBusy] = useState(false);
  const labels = rows ? [...new Set(rows.flatMap((r) => Object.keys(r.claims)))] : [];

  async function go() {
    setBusy(true);
    const original = param.value;
    const out: Row[] = [];
    for (let k = 0; k < n; k++) {
      const v = lo + ((hi - lo) * k) / Math.max(1, n - 1);
      await engine().request({ type: "param.set", pid: param.id, value: v });
      const st = useApp.getState().open[doc];
      out.push({ value: v, claims: Object.fromEntries(Object.values(st?.checks ?? {}).map((c) => [c.label, c.status])) });
      setRows([...out]);
    }
    setParam(param.id, original);
    setBusy(false);
  }

  return (
    <div className="sweep card" role="dialog" aria-label="Sweep">
      <div className="sweep-head">
        <b className="math">Sweep {pretty(param.name)}</b>
        <span className="grow" />
        <button className="icon-btn" onClick={onClose} aria-label="Close">
          ×
        </button>
      </div>
      <div className="sweep-form">
        <label>
          from <input className="field mono" type="number" value={lo} onChange={(e) => setLo(Number(e.target.value))} />
        </label>
        <label>
          to <input className="field mono" type="number" value={hi} onChange={(e) => setHi(Number(e.target.value))} />
        </label>
        <label>
          values <input className="field mono" type="number" min={2} max={200} value={n} onChange={(e) => setN(Math.max(2, Math.min(200, Number(e.target.value))))} />
        </label>
        <button className="btn primary" disabled={busy} onClick={() => void go()}>
          {busy ? "Sweeping…" : "Sweep"}
        </button>
      </div>
      {rows && (
        <>
          <div className="sweep-summary">
            {labels.map((l) => {
              const pass = rows.filter((r) => r.claims[l] === "pass").length;
              const bad = rows.filter((r) => r.claims[l] && r.claims[l] !== "pass").map((r) => fmtParam(r.value));
              return (
                <div key={l}>
                  <span className={bad.length ? "fail" : "pass"}>{bad.length ? "✗" : "✓"}</span> {l}: passes for {pass} of {rows.length} values
                  {bad.length > 0 && (
                    <span className="muted">
                      ; fails at {pretty(param.name)} ∈ {"{"}
                      {bad.slice(0, 8).join(", ")}
                      {bad.length > 8 ? ", …" : ""}
                      {"}"}
                    </span>
                  )}
                </div>
              );
            })}
          </div>
          <div className="sweep-strip" aria-label="Claims across the sweep">
            {labels.map((l) => (
              <div key={l} className="sweep-line" title={l}>
                {rows.map((r) => (
                  <span key={r.value} className={`cell ${r.claims[l] ?? "none"}`} title={`${pretty(param.name)} = ${fmtParam(r.value)}: ${r.claims[l] ?? "—"}`} />
                ))}
              </div>
            ))}
          </div>
        </>
      )}
    </div>
  );
}
