// Comparing two runs (product design §6.8): code that changed (per cell, line diffs),
// parameters, claims, objects, and the runs' snapshots side by side.

import { useEffect, useState } from "react";
import type { Run } from "../schema/generated/ts/Run";
import { fmtParam, useApp, type DocId, type DocState, type SnapshotRecord } from "../engine/store";
import { exerciseKey, runResultsHidden, useLessons, type ClaimMask } from "../engine/lessons";
import { blobUrl } from "../app/figures";
import { mathName } from "../editor/outputs";
import { viewKind } from "../views/registry";
import { compareRuns, restoreRun, typeName, type DiffLine, type ManifestCheck, type RunDiff } from "./history";
import { actor } from "./RunViewer";

export function RunsSheet({ doc, runs, numberOf, onClose }: { doc: DocId; runs: Run[]; numberOf(id: string): number; onClose(): void }) {
  // Older first: the comparison reads "13 → 14".
  const [a, b] = [...runs].sort((x, y) => x.started.localeCompare(y.started));
  const [diff, setDiff] = useState<RunDiff | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setDiff(null);
    compareRuns(a, b)
      .then((d) => live && setDiff(d))
      .catch((e: Error) => live && setError(e.message));
    return () => {
      live = false;
    };
  }, [a.id, b.id]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const h = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [onClose]);
  const blocks = useApp((s) => s.open[doc]?.doc.blocks ?? []);
  const cellName = (id: string) => {
    const cells = blocks.filter((x) => x.kind === "cell") as { id: string; name?: string | null }[];
    const i = cells.findIndex((c) => c.id === id);
    if (i < 0) return id.slice(0, 8);
    return cells[i].name ? `cell ${i + 1} · ${cells[i].name}` : `cell ${i + 1}`;
  };
  const na = numberOf(a.id);
  const nb = numberOf(b.id);
  return (
    <div className="sheet-backdrop" onMouseDown={onClose}>
      <div className="sheet card compare-sheet" onMouseDown={(e) => e.stopPropagation()} role="dialog" aria-label="Runs">
        <div className="sheet-head">
          <b className="math">
            Compare run {na} → {nb}
          </b>
          <span className="faint small">
            {apart(a, b)} · {actor(a) === actor(b) ? actor(b) : `${actor(a)} → ${actor(b)}`}
          </span>
          <span className="grow" />
          <button className="btn ghost" title={`Replace the scratchpad's text with run ${na}'s`} onClick={() => (onClose(), void restoreRun(doc, a, na))}>
            Restore run {na} code
          </button>
          <button className="icon-btn" onClick={onClose} aria-label="Close">
            ×
          </button>
        </div>
        {error ? <div className="fail pad">{error}</div> : !diff ? <div className="faint pad">Loading…</div> : <Compare doc={doc} d={diff} na={na} nb={nb} cellName={cellName} />}
      </div>
    </div>
  );
}

/** The exercise a recorded claim checks (by its id, label or text in the current document). */
function exerciseOf(doc: DocState | undefined, c: ManifestCheck | null): string | null {
  if (!doc || !c) return null;
  const checkFor = new Map<string, string>();
  for (const b of doc.doc.blocks) if (b.kind === "cell" && b.check_for) checkFor.set(b.id, b.check_for);
  if (!checkFor.size) return null;
  const now = doc.checks[c.id] ?? Object.values(doc.checks).find((k) => k.label && k.label === c.label);
  if (now && checkFor.has(now.cell)) return checkFor.get(now.cell)!;
  const expr = c.expr.split("\n")[0];
  for (const b of doc.doc.blocks) if (b.kind === "cell" && b.check_for && expr && b.source.includes(expr)) return b.check_for;
  return null;
}

function Compare({ doc, d, na, nb, cellName }: { doc: DocId; d: RunDiff; na: number; nb: number; cellName(id: string): string }) {
  // Exercises' checks give nothing away (values until the solution is shown; in a quiz
  // never submitted, not even right or wrong).
  const st = useApp((s) => s.open[doc]);
  const ls = useLessons();
  const maskOf = (c: ClaimDiff): ClaimMask => {
    const x = exerciseOf(st, c.b ?? c.a);
    if (!x) return { status: false, values: false };
    if (runResultsHidden(doc)) return { status: true, values: true };
    return { status: false, values: !ls.seen[exerciseKey(doc, x)] };
  };
  const changedObjects = d.objects.filter((o) => o.change !== "same");
  const same = d.objects.length - changedObjects.length;
  const shots = d.snapshots.a.length + d.snapshots.b.length;
  const unchanged = d.claims.filter((c) => !c.changed);
  return (
    <div className="sheet-body compare">
      <div className="cmp-row">
        <span className="cmp-label">Code</span>
        <div className="cmp-code">
          {d.code.length === 0 && !d.prose_changed && <span className="faint">unchanged</span>}
          {d.code.map((c) => (
            <div key={c.cell} className="cmp-cell">
              <div className="small">
                <span>{cellName(c.cell)}</span> <span className="faint">{c.lang}</span> <span className={`tagchip ${c.change}`}>{c.change}</span>
              </div>
              <Lines lines={c.diff} />
            </div>
          ))}
          {d.prose_changed && (
            <details className="cmp-prose">
              <summary className="small muted">Text around the cells changed</summary>
              <Lines lines={d.text} />
            </details>
          )}
        </div>
      </div>
      <div className="cmp-row">
        <span className="cmp-label">Params</span>
        <div className="cmp-list">
          {d.params.length === 0 && <span className="faint">none</span>}
          {d.params.map((p) => (
            <div key={p.name} className={p.changed ? "" : "faint"}>
              <span className="math">{mathName(p.name)}</span> <span className="mono">{p.a === null ? "—" : fmtParam(p.a)}</span>
              {p.changed && (
                <>
                  {" "}
                  → <span className="mono changed">{p.b === null ? "—" : fmtParam(p.b)}</span>
                </>
              )}
            </div>
          ))}
        </div>
      </div>
      <div className="cmp-row">
        <span className="cmp-label">Claims</span>
        <div className="cmp-list">
          {d.claims.length === 0 && <span className="faint">none</span>}
          {d.claims
            .filter((c) => c.changed)
            .map((c) => (
              <ClaimRow key={c.label} c={c} mask={maskOf(c)} />
            ))}
          {unchanged.length > 0 && (
            <details className="cmp-unchanged">
              <summary className="small muted">
                {unchanged.length === d.claims.length ? "unchanged" : `${unchanged.length} unchanged`}
                {!unchanged.some((c) => maskOf(c).status) && (
                  <>
                    {" "}
                    · {tallyOf(unchanged).pass > 0 && <span className="pass">{tallyOf(unchanged).pass}✓</span>}{" "}
                    {tallyOf(unchanged).bad > 0 && <span className="fail">{tallyOf(unchanged).bad}✗</span>}
                  </>
                )}
              </summary>
              {unchanged.map((c) => (
                <ClaimRow key={c.label} c={c} mask={maskOf(c)} />
              ))}
            </details>
          )}
        </div>
      </div>
      <div className="cmp-row">
        <span className="cmp-label">Objects</span>
        <div className="cmp-list">
          {changedObjects.length === 0 && <span className="faint">{same ? "unchanged" : "none"}</span>}
          {changedObjects.map((o) => (
            <div key={o.name} className="cmp-obj">
              <div>
                <i className="math">{o.name}</i> <span className="faint small">{typeName(o.type)}</span>{" "}
                {o.change !== "changed" && <span className={`tagchip ${o.change}`}>{o.change}</span>}
              </div>
              {o.change === "changed" && o.a !== o.b && (
                <div className="small">
                  <span className="muted">{o.a}</span> → <span className="changed">{o.b}</span>
                </div>
              )}
              {o.change !== "changed" && <div className="small muted">{o.a ?? o.b}</div>}
              {o.facts
                .filter((f) => f.a !== f.b)
                .map((f) => (
                  <div key={f.key} className="small cmp-fact">
                    <span className="faint">{f.label}</span> <span className="mono">{f.a ?? "—"}</span> → <span className="mono changed">{f.b ?? "—"}</span>
                  </div>
                ))}
            </div>
          ))}
          {same > 0 && changedObjects.length > 0 && <div className="faint small">{same} unchanged</div>}
        </div>
      </div>
      {shots > 0 && (
        <div className="cmp-row">
          <span className="cmp-label">Views</span>
          <div className="cmp-cols">
            {([d.snapshots.a, d.snapshots.b] as const).map((list, i) => (
              <div key={i} className="cmp-shots">
                <div className="faint small">Run {i === 0 ? na : nb}</div>
                {list.length === 0 && <div className="faint small">No snapshots</div>}
                {list.map((s) => (
                  <Shot key={s.id} s={s} />
                ))}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

function Lines({ lines }: { lines: DiffLine[] }) {
  return (
    <pre className="cmp-diff mono">
      {lines.map((l, i) =>
        l.op === "…" ? (
          <div key={i} className="d-gap">
            ⋯
          </div>
        ) : (
          <div key={i} className={l.op === "+" ? "d-add" : l.op === "-" ? "d-del" : "d-ctx"}>
            <span className="d-op">{l.op}</span>
            {l.text || " "}
          </div>
        ),
      )}
    </pre>
  );
}

type ClaimDiff = RunDiff["claims"][number];

function tallyOf(cs: ClaimDiff[]) {
  const pass = cs.filter((c) => c.b?.status === "pass").length;
  return { pass, bad: cs.length - pass };
}

function ClaimRow({ c, mask }: { c: ClaimDiff; mask: ClaimMask }) {
  if (mask.status)
    return (
      <div className={`cmp-claim masked ${c.changed ? "" : "same"}`} title="A quiz question: marked when you submit the quiz">
        <span className="faint">·</span> → <span className="faint">·</span> <span className="claim-label">{c.label}</span>
      </div>
    );
  return (
    <div className={`cmp-claim ${c.changed ? "" : "same"}`}>
      <ClaimCell c={c.a} /> → <ClaimCell c={c.b} /> <span className="claim-label">{c.label}</span>
      {c.changed && (c.a || c.b) && !mask.values && (
        <div className="faint small mono cmp-claim-vals">
          {values(c.a)} → {values(c.b)}
        </div>
      )}
    </div>
  );
}

function ClaimCell({ c }: { c: ManifestCheck | null }) {
  if (!c) return <span className="faint">—</span>;
  if (c.status === "pass") return <span className="pass">✓</span>;
  if (c.status === "fail") return <span className="fail">✗</span>;
  if (c.status === "error") return <span className="warn">⚠</span>;
  if (c.status === "unmet") return <span className="faint" title="not an example">–</span>;
  return <span className="faint">○</span>;
}

function values(c: ManifestCheck | null): string {
  if (!c) return "—";
  if (c.lhs !== null && c.rhs !== null) return `${c.lhs} vs ${c.rhs}${c.err !== null ? ` (err ${Number(c.err.toPrecision(2))})` : ""}`;
  return c.message ?? c.status;
}

function Shot({ s }: { s: SnapshotRecord }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    void blobUrl(s.image).then((u) => live && setSrc(u));
    return () => {
      live = false;
    };
  }, [s.image]);
  const params = Object.entries(s.params ?? {});
  return (
    <figure className="cmp-shot">
      {src ? <img src={src} alt={`${s.viewKind} of ${s.name}`} /> : <div className="faint small pad">Loading…</div>}
      <figcaption className="faint small">
        {viewKind(s.viewKind)?.title ?? s.viewKind}: {s.name}
        {params.length > 0 && ` · ${params.map(([k, v]) => `${mathName(k)} = ${fmtParam(v)}`).join(", ")}`}
      </figcaption>
    </figure>
  );
}

function apart(a: Run, b: Run): string {
  const ms = Math.abs(new Date(b.started).getTime() - new Date(a.started).getTime());
  const m = Math.round(ms / 60_000);
  if (m < 1) {
    const sec = Math.max(1, Math.round(ms / 1000));
    return `${sec} second${sec === 1 ? "" : "s"} apart`;
  }
  if (m < 90) return `${m} minute${m === 1 ? "" : "s"} apart`;
  const h = Math.round(m / 60);
  if (h < 36) return `${h} hours apart`;
  return `${Math.round(h / 24)} days apart`;
}
