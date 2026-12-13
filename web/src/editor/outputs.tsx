// What renders below a cell (product design §6.3): object and parameter chips, the value
// line, text (collapsed after 10 lines), claims, errors; and the embedded view frame.

import { AlertTriangle, Check as CheckIcon, ChevronRight, Maximize2, MoreHorizontal, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type DragEvent, type ReactNode } from "react";
import { FAMILY_GLYPH } from "../explorer/glyphs";
import { engineSource, siblingsOf } from "../engine/query";
import { OverlayMenuItems } from "../views/dynamics/overlays";
import { useClaimMask, type ClaimMask } from "../engine/lessons";
import { docData, fmtParam, objectByName, openView, runDoc, select, useApp, type CellState, type DocId, type SnapshotRecord } from "../engine/store";
import { copyViewImage, freezeView, snapshotImage } from "../app/figures";
import type { CellOutput } from "../schema/generated/ts/CellOutput";
import type { Check } from "../schema/generated/ts/Check";
import type { ErrorInfo } from "../schema/generated/ts/ErrorInfo";
import type { ObjectRecord } from "../schema/generated/ts/ObjectRecord";
import type { Param } from "../schema/generated/ts/Param";
import type { TypeRef } from "../schema/generated/ts/TypeRef";
import { viewKind } from "../views/registry";
import { ViewHost } from "../views/ViewHost";
import { inlineHtml, katexHtml } from "./math";
import { openAnchor } from "../papers/papers";

export const OBJECT_MIME = "application/x-theorize-object";

const GREEK: Record<string, string> = {
  alpha: "α", beta: "β", gamma: "γ", delta: "δ", epsilon: "ε", zeta: "ζ", eta: "η", theta: "θ", iota: "ι", kappa: "κ",
  lambda: "λ", lam: "λ", mu: "μ", nu: "ν", xi: "ξ", pi: "π", rho: "ρ", sigma: "σ", tau: "τ", phi: "φ", chi: "χ", psi: "ψ", omega: "ω",
  Gamma: "Γ", Delta: "Δ", Theta: "Θ", Lambda: "Λ", Xi: "Ξ", Pi: "Π", Sigma: "Σ", Phi: "Φ", Psi: "Ψ", Omega: "Ω",
};

/** A name as it is typeset: Greek letter names become letters (`mu` → μ). */
export function mathName(n: string): string {
  const m = /^([A-Za-z]+)(_?\d*)$/.exec(n);
  if (m && GREEK[m[1]]) return GREEK[m[1]] + m[2].replace("_", "");
  return n;
}

/** `VectorField{dim: 2}` → "VectorField(2)"; `PythonObject{class: LimitCycle}` → "LimitCycle". */
export function typeLabel(t: TypeRef): string {
  if (t.name === "PythonObject" && typeof t.params.class === "string") return t.params.class;
  const vals = Object.values(t.params).filter((v) => typeof v === "number" || typeof v === "string");
  return vals.length && vals.length <= 3 ? `${t.name}(${vals.join(", ")})` : t.name;
}

function fmtNum(v: number): string {
  if (v === 0) return "0";
  const a = Math.abs(v);
  const s = a < 0.01 || a >= 1e5 ? v.toExponential(a < 0.01 && Number(v.toExponential(0)) === v ? 0 : 1).replace("e+", "e") : String(Number(v.toPrecision(4)));
  return s.replace(/-/g, "−");
}

function paramText(v: Param["value"]): string {
  if (typeof v === "number") return Number.isInteger(v) ? String(v) : v.toFixed(Math.abs(v) < 10 ? 2 : 1);
  return fmtParam(v);
}

// ── cell outputs ────────────────────────────────────────────────────────────

const EMPTY: CellOutput[] = [];

export function CellOutputs({
  doc,
  cell,
  stale,
  hide,
  exercise,
  empty = null,
}: {
  doc: DocId;
  cell: string;
  stale: boolean;
  hide?: boolean;
  /** The exercise this cell checks: its claims' values stay hidden until the solution is shown. */
  exercise?: string | null;
  /** What to show when there are no outputs yet. */
  empty?: ReactNode;
}) {
  // An open scratchpad, or a past run being viewed (`run:<id>`).
  const st: CellState | undefined = useApp((s) => docData(s, doc)?.cells[cell]);
  const objects = useApp((s) => docData(s, doc)?.objects);
  const params = useApp((s) => docData(s, doc)?.params);
  const checks = useApp((s) => docData(s, doc)?.checks);
  const mine = useMemo(
    () =>
      Object.values(objects ?? {})
        .filter((o) => o.provenance.cell === cell)
        .sort((a, b) => a.provenance.line - b.provenance.line),
    [objects, cell],
  );
  const myParams = useMemo(() => Object.values(params ?? {}).filter((p) => p.owner.cell === cell), [params, cell]);
  const secret = useClaimMask(doc, exercise);
  // While the cell re-runs, keep showing what it showed last (dimmed) until new output
  // arrives: clearing it at once collapses the block and the page jumps, then regrows.
  const shown = useRef<CellOutput[]>(EMPTY);
  const running = st?.status === "running" || st?.status === "queued";
  const fresh = st?.outputs ?? EMPTY;
  const held = running && !fresh.length && shown.current.length > 0;
  const outputs = held ? shown.current : fresh;
  if (!running || fresh.length) shown.current = fresh;
  if (hide) return null;
  const paramNames = new Set(myParams.map((p) => p.name));
  const chips = mine.filter((o) => !o.names.every((n) => paramNames.has(n)));
  if (!outputs.length && !chips.length && !myParams.length) return empty;
  return (
    <div className={`cell-out ${stale || held ? "stale" : ""}`} data-cell={cell}>
      {(chips.length > 0 || myParams.length > 0) && (
        <div className="out-chips">
          {chips.map((o) => (
            <ObjectChip key={o.id} doc={doc} o={o} />
          ))}
          {myParams.map((p) => (
            <span key={p.id} className="chip out-param" title={`Parameter ${p.name}`}>
              <ParamGlyph />
              <span className="chip-name math">{mathName(p.name)}</span>
              <span className="chip-type">param · {paramText(p.value)}</span>
            </span>
          ))}
        </div>
      )}
      {groupOutputs(outputs).map((o, i) => (
        <Output key={i} o={o} checks={checks} secret={secret} />
      ))}
    </div>
  );
}

/** Merge consecutive text chunks of the same stream (output streams in small pieces). */
function groupOutputs(outputs: CellOutput[]): CellOutput[] {
  const out: CellOutput[] = [];
  for (const o of outputs) {
    const prev = out[out.length - 1];
    if (o.kind === "text" && prev?.kind === "text" && prev.stream === o.stream) out[out.length - 1] = { ...prev, text: prev.text + o.text };
    else out.push(o);
  }
  return out;
}

function Output({ o, checks, secret }: { o: CellOutput; checks: Record<string, Check> | undefined; secret: ClaimMask }) {
  switch (o.kind) {
    case "text":
      return <TextOutput text={o.text} stream={o.stream} />;
    case "value":
      return (
        <div className="out-value">
          <span className="out-arrow">→</span>
          {o.latex ? <span className="math" dangerouslySetInnerHTML={{ __html: katexHtml(o.latex, false) }} /> : <span className="mono">{o.repr}</span>}
        </div>
      );
    case "check": {
      const c = checks?.[o.check];
      return c ? <ClaimLine c={c} secret={secret} /> : null;
    }
    case "error":
      return <ErrorOutput e={o.error} />;
    case "rich":
      if (o.mime.startsWith("image/"))
        return (
          <div className="out-rich">
            <img alt="" src={o.data.startsWith("data:") ? o.data : `data:${o.mime};base64,${o.data}`} />
          </div>
        );
      return <div className="out-text mono faint">({o.mime} output)</div>;
  }
}

function TextOutput({ text, stream }: { text: string; stream: string }) {
  const [open, setOpen] = useState(false);
  const lines = text.replace(/\n$/, "").split("\n");
  const long = lines.length > 10;
  const shown = long && !open ? lines.slice(0, 10).join("\n") : lines.join("\n");
  return (
    <div className={`out-text ${stream === "stderr" ? "stderr" : ""}`}>
      <pre className="mono">{shown}</pre>
      {long && (
        <button className="out-more" onClick={() => setOpen((x) => !x)}>
          {open ? "Show less" : `Show all ${lines.length} lines`}
        </button>
      )}
    </div>
  );
}

export function claimGlyph(status: Check["status"] | "running", size = 14) {
  if (status === "pass") return <CheckIcon size={size} strokeWidth={2} className="pass" aria-label="passes" />;
  if (status === "fail") return <X size={size} strokeWidth={2} className="fail" aria-label="fails" />;
  if (status === "error") return <AlertTriangle size={size - 1} strokeWidth={2} className="warn" aria-label="error" />;
  if (status === "unmet")
    return (
      <span className="claim-stale" aria-label="not an example">
        –
      </span>
    );
  return <span className="claim-stale" aria-label="stale">○</span>;
}

/** A claim: its label and status, then the values compared. An exercise's check shows no
 *  values before its solution is shown, and in a quiz no status before it's marked. */
export function ClaimLine({ c, secret }: { c: Check; secret: ClaimMask }) {
  const approx = c.tol !== null || /~=|approx/.test(c.expr);
  // The comparison the claim makes, to show between its two sides.
  const rel = approx ? "≈" : (/(<=|>=|!=|<|>)/.exec(c.expr)?.[1] ?? "=");
  const sym: Record<string, string> = { "<=": "≤", ">=": "≥", "!=": "≠", "<": "<", ">": ">", "=": "=", "≈": "≈" };
  const parts: string[] = [];
  if (secret.status)
    return (
      <div className="out-claim masked" title="Marked when you submit the quiz">
        <span className="claim-masked" aria-label="not marked yet">
          ·
        </span>
        <span className="claim-label">{c.label || "check"}</span>
      </div>
    );
  if (secret.values)
    return (
      <div className={`out-claim ${c.status}`}>
        {claimGlyph(c.status)}
        <span className="claim-label">{c.label || "check"}</span>
        {c.status === "error" && c.message && <span className="claim-msg">{c.message}</span>}
      </div>
    );
  if (c.lhs !== null && c.rhs !== null) parts.push(`${c.lhs} ${sym[rel]} ${c.rhs}`);
  if (c.err !== null && c.tol !== null) parts.push(`err ${fmtNum(c.err)}`);
  if (c.tol !== null) parts.push(`tol ${fmtNum(c.tol)}`);
  return (
    <div className={`out-claim ${c.status}`}>
      {claimGlyph(c.status)}
      <span className="claim-label">{c.label || c.expr}</span>
      {parts.length > 0 && <span className="claim-detail mono">{parts.join(" · ")}</span>}
      {c.message && <span className="claim-msg">{c.message}</span>}
      {c.anchors?.length > 0 && (
        <span className="claim-anchors">
          {c.anchors.map((a) => (
            <button key={a} className="anchor-chip" title="Open the statement in the paper" onClick={() => void openAnchor(a)}>
              @{a}
            </button>
          ))}
        </span>
      )}
    </div>
  );
}

function ErrorOutput({ e }: { e: ErrorInfo }) {
  return (
    <div className="out-error" role="alert">
      <div className="err-msg">{e.message || e.name}</div>
      <div className="err-meta">
        <span className="mono">{e.name}</span>
        {e.line !== null && <span> · line {e.line}</span>}
      </div>
      {e.hint && <div className="err-hint">{e.hint}</div>}
      {e.traceback.length > 0 && (
        <details className="err-tb">
          <summary>
            <ChevronRight size={12} className="tb-chev" /> Traceback · {e.traceback.length} frame{e.traceback.length === 1 ? "" : "s"}
          </summary>
          <ol className="mono">
            {e.traceback.map((f, i) => (
              <li key={i}>
                <span className="faint">{shortFile(f.file)}:{f.line}</span> in <span>{f.function}</span>
              </li>
            ))}
          </ol>
        </details>
      )}
    </div>
  );
}

function shortFile(f: string) {
  const i = f.lastIndexOf("/");
  return i >= 0 ? f.slice(i + 1) : f;
}

function ParamGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" className="glyph" aria-hidden="true">
      <path d="M2 8h12" />
      <circle cx="9.5" cy="8" r="2" />
    </svg>
  );
}

export function ObjectChip({ doc, o }: { doc: DocId; o: ObjectRecord }) {
  const name = o.names[0] ?? "?";
  const kind = o.views[0];
  const onDragStart = (e: DragEvent) => {
    if (!kind) return;
    e.dataTransfer.setData(OBJECT_MIME, JSON.stringify({ doc, name, kind }));
    e.dataTransfer.setData("text/plain", name);
    e.dataTransfer.effectAllowed = "copy";
  };
  return (
    <span
      className={`chip out-obj ${o.status === "error" ? "errored" : ""}`}
      role="button"
      tabIndex={0}
      draggable={!!kind}
      title={kind ? `${o.summary}\nClick to open · drag into the scratchpad to embed` : o.summary}
      onDragStart={onDragStart}
      onClick={() => {
        select({ oid: o.id, doc });
        if (kind) openView(doc, name, kind);
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter" && kind) openView(doc, name, kind);
      }}
    >
      <span className="glyph">{FAMILY_GLYPH(o.type.name)}</span>
      <span className="chip-name math">{mathName(name)}</span>
      <span className="chip-type">{typeLabel(o.type)}</span>
    </span>
  );
}

// ── embedded views ──────────────────────────────────────────────────────────

export interface EmbedProps {
  doc: DocId;
  /** The view block's ID (`v_…`), once the engine has written one. */
  viewId: string | null;
  name: string;
  kind: string;
  height: number;
  state: Record<string, unknown>;
  onShowSource(): void;
  onRemove(): void;
  onState?(s: Record<string, unknown>): void;
  /** Write one key of the view block's state into its text (null removes it). */
  onStateLine?(key: string, value: string | null): void;
}

export function EmbeddedView(p: EmbedProps) {
  if (p.doc.startsWith("run:")) return <RunEmbed {...p} />;
  return <LiveEmbed {...p} />;
}

export function useMenu() {
  const [menu, setMenu] = useState(false);
  const menuRef = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!menu) return;
    const h = (e: MouseEvent) => {
      if (!menuRef.current?.contains(e.target as Node)) setMenu(false);
    };
    window.addEventListener("mousedown", h);
    return () => window.removeEventListener("mousedown", h);
  }, [menu]);
  return { menu, setMenu, menuRef };
}

function LiveEmbed(p: EmbedProps) {
  const d = useApp((s) => s.open[p.doc]);
  const obj = objectByName(d, p.name);
  const kind = p.kind === "auto" ? (obj?.views[0] ?? p.kind) : p.kind;
  // The shared selection for this object (§8.1 linking), as in the view area.
  const linked = useApp((s) => (s.selection && obj && s.selection.oid === obj.id ? (s.selection.item ?? null) : null));
  const [state, setState] = useState(p.state);
  // Overlays written in the block's text (`overlay: [g, h]`) follow the text.
  const overlayText = JSON.stringify(p.state.overlay ?? null);
  useEffect(() => {
    setState((s) => (JSON.stringify(s.overlay ?? null) === overlayText ? s : { ...s, overlay: p.state.overlay }));
  }, [overlayText]); // eslint-disable-line react-hooks/exhaustive-deps
  const source = useMemo(() => (obj ? engineSource(obj) : null), [obj?.id, obj?.version]); // eslint-disable-line react-hooks/exhaustive-deps
  const others = useMemo(() => (d ? siblingsOf(d.objects) : undefined), [d?.objects]); // eslint-disable-line react-hooks/exhaustive-deps
  const { menu, setMenu, menuRef } = useMenu();
  const frame = useRef<HTMLDivElement>(null);
  const title = viewKind(kind)?.title ?? kind;
  const ready = !!obj && !!viewKind(kind);
  const ref = () => ({ doc: p.doc, view: p.viewId, object: p.name, kind, state, el: frame.current?.querySelector<HTMLElement>(".view") ?? null });
  return (
    <div className="embed" aria-label={`${title}: ${p.name}`} ref={frame} data-view-block={p.viewId ?? undefined}>
      <ViewHost
        kind={kind}
        name={p.name}
        object={obj ? { name: p.name, type: obj.type, summary: obj.summary, latex: obj.latex, facts: obj.facts, views: obj.views, queries: obj.queries } : undefined}
        source={source}
        state={state}
        setState={(patch) =>
          setState((s) => {
            const n = { ...s, ...patch };
            p.onState?.(n);
            return n;
          })
        }
        select={(item) => (obj ? select(item ? { oid: obj.id, doc: p.doc, item } : { oid: obj.id, doc: p.doc }) : undefined)}
        setCursor={(c) => useApp.setState({ cursor: c })}
        height={p.height}
        linked={linked}
        others={others}
        emptyAction={
          <button className="btn" onClick={() => runDoc(p.doc)}>
            Run the scratchpad
          </button>
        }
        actions={
          <span className="embed-actions">
            <button className="icon-btn" title="Pop out as a tab" aria-label="Pop out" onClick={() => openView(p.doc, p.name, kind, state)}>
              <Maximize2 size={14} />
            </button>
            <span className="embed-menu-wrap" ref={menuRef}>
              <button className="icon-btn" title="More" aria-label="More" aria-expanded={menu} onClick={() => setMenu((m) => !m)}>
                <MoreHorizontal size={15} />
              </button>
              {menu && (
                <div className="embed-menu card" role="menu">
                  <button role="menuitem" onClick={() => (setMenu(false), p.onShowSource())}>
                    Show source
                  </button>
                  <button role="menuitem" disabled={!ready} title={ready ? "Keep this picture below the view, with a caption" : "Run the scratchpad first"} onClick={() => (setMenu(false), void freezeView(ref()))}>
                    Freeze as figure
                  </button>
                  <button role="menuitem" disabled={!ready} onClick={() => (setMenu(false), void copyViewImage(ref().el))}>
                    Copy as snapshot
                  </button>
                  {kind === "plot" && (
                    <OverlayMenuItems
                      others={others}
                      name={p.name}
                      state={state}
                      onChange={(overlay) => {
                        setState((s) => ({ ...s, overlay }));
                        // Kept in the block's text: `overlay: [g, h]`.
                        p.onStateLine?.("overlay", overlay.length ? `[${overlay.join(", ")}]` : null);
                      }}
                    />
                  )}
                  <div className="embed-menu-rule" />
                  <button role="menuitem" className="danger" onClick={() => (setMenu(false), p.onRemove())}>
                    Remove
                  </button>
                </div>
              )}
            </span>
          </span>
        }
      />
    </div>
  );
}

export interface FigureProps {
  doc: DocId;
  snapshot: string | null;
  caption: string;
  from: string | null;
  onShowSource(): void;
  onRemove(): void;
}

/** A figure: a frozen view with a caption, in a thin frame with a "frozen" tag. */
export function FigureFrame(p: FigureProps) {
  const [src, setSrc] = useState<string | null | undefined>(undefined);
  const [snap, setSnap] = useState<SnapshotRecord | null>(null);
  const { menu, setMenu, menuRef } = useMenu();
  useEffect(() => {
    let live = true;
    setSrc(undefined);
    if (!p.snapshot) {
      setSrc(null);
      return;
    }
    void snapshotImage(p.snapshot).then((u) => live && setSrc(u));
    void import("../app/figures").then(({ getSnapshot }) => getSnapshot(p.snapshot!).then((x) => live && setSnap(x)));
    return () => {
      live = false;
    };
  }, [p.snapshot]);
  const params = snap ? Object.entries(snap.params ?? {}) : [];
  return (
    <figure className="embed figure" aria-label={`Figure: ${p.caption}`} data-snapshot={p.snapshot ?? undefined}>
      <div className="figure-head">
        <span className="figure-tag" title="A picture of the view when it was frozen; it doesn't change when the code does">
          frozen
        </span>
        {snap && (
          <span className="faint small math trunc">
            {viewKind(snap.viewKind)?.title ?? snap.viewKind}: <i>{snap.name}</i>
            {params.length > 0 && <span className="mono"> · {params.map(([k, v]) => `${mathName(k)} = ${fmtParam(v)}`).join(", ")}</span>}
          </span>
        )}
        <span className="grow" />
        <span className="embed-menu-wrap" ref={menuRef}>
          <button className="icon-btn" title="More" aria-label="More" aria-expanded={menu} onClick={() => setMenu((m) => !m)}>
            <MoreHorizontal size={15} />
          </button>
          {menu && (
            <div className="embed-menu card" role="menu">
              <button role="menuitem" onClick={() => (setMenu(false), p.onShowSource())}>
                Edit caption
              </button>
              {snap && (
                <button role="menuitem" onClick={() => (setMenu(false), openView(p.doc, snap.name, snap.viewKind, (snap.state as Record<string, unknown>) ?? {}))}>
                  Open live view
                </button>
              )}
              <button role="menuitem" className="danger" onClick={() => (setMenu(false), p.onRemove())}>
                Remove
              </button>
            </div>
          )}
        </span>
      </div>
      <div className="figure-body">
        {src ? <img src={src} alt={p.caption} /> : <span className="faint">{src === undefined ? "Loading…" : p.snapshot ? "The picture couldn’t be loaded." : "No picture recorded for this figure."}</span>}
      </div>
      {p.caption && <figcaption dangerouslySetInnerHTML={{ __html: inlineHtml(p.caption) }} />}
    </figure>
  );
}

/** A view block in a past run: the picture the run kept of it, if any. */
function RunEmbed(p: EmbedProps) {
  const run = useApp((s) => (s.viewingRun?.key === p.doc ? s.viewingRun : null));
  const shot = run?.snapshots.find((x) => x.name === p.name && (p.kind === "auto" || x.viewKind === p.kind));
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    if (shot) void import("../app/figures").then(({ blobUrl }) => blobUrl(shot.image).then((u) => live && setSrc(u)));
    return () => {
      live = false;
    };
  }, [shot?.image]); // eslint-disable-line react-hooks/exhaustive-deps
  const title = viewKind(p.kind)?.title ?? (p.kind === "auto" ? "View" : p.kind);
  return (
    <figure className="embed figure run-embed" aria-label={`${title}: ${p.name}`}>
      <div className="figure-head">
        <span className="faint small math">
          {title}: <i>{p.name}</i>
        </span>
      </div>
      <div className="figure-body" style={src ? undefined : { height: 90 }}>
        {src ? <img src={src} alt={`${title} of ${p.name}`} /> : <span className="faint small">A live view: not recorded with the run. Back to current to see it.</span>}
      </div>
    </figure>
  );
}
