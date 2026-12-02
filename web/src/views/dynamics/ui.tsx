// The frame, tool strip and legend shared by the dynamics view kinds (product design §6.5).

import { useState, type ReactNode } from "react";
import "./dynamics.css";

/* ── icons (16 px line icons, 1.5 px stroke) ───────────────────────── */

const ICONS: Record<string, ReactNode> = {
  pan: <path d="M5 8V3.5a1 1 0 012 0V7M7 7V2.5a1 1 0 012 0V7M9 7V3.5a1 1 0 012 0V9c0 3-1.5 5-4 5S3.5 12.5 3 10.5L2.5 8.5a1 1 0 011.8-.8L5 9" />,
  trajectory: (
    <>
      <path d="M3 13c3 0 2-5 5-5s2-5 5-5" />
      <circle cx="3" cy="13" r="1.3" />
    </>
  ),
  probe: (
    <>
      <circle cx="8" cy="8" r="5" />
      <path d="M8 1v3M8 12v3M1 8h3M12 8h3" />
    </>
  ),
  erase: <path d="M6 13.5h8M2.5 9.5l6-6 4 4-6 6h-2z" />,
  select: <path d="M3.5 2.5l9 4.5-4 1.2-1.6 4.3z" />,
  nullclines: <path d="M2 12c3-1 5-5 6-9M2 6c4 0 8 2 12 6" />,
  contours: (
    <>
      <ellipse cx="8" cy="8" rx="6" ry="4.5" />
      <ellipse cx="8" cy="8" rx="3" ry="2" />
    </>
  ),
  points: (
    <>
      <circle cx="5" cy="5" r="2" />
      <path d="M9.5 9.5l4 4M13.5 9.5l-4 4" />
    </>
  ),
  diagonal: <path d="M2.5 13.5l11-11" />,
  rotate: <path d="M13 8a5 5 0 11-1.5-3.5M13 2.5v3h-3" />,
  wire: <path d="M2 5l6-3 6 3-6 3zM2 5v6l6 3 6-3V5M8 8v6M5 3.5v6l6 3M11 3.5v6l-6 3" />,
};

export function Icon({ name }: { name: string }) {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {ICONS[name]}
    </svg>
  );
}

/* ── tool strip ────────────────────────────────────────────────────── */

export interface Tool {
  id: string;
  label: string;
  /** Single-key shortcut (lower case). */
  key: string;
  icon: string;
}

export interface Toggle {
  id: string;
  label: string;
  key: string;
  icon: string;
  on: boolean;
  set(on: boolean): void;
}

export function ToolStrip(p: { tools?: Tool[]; active?: string; onTool?(id: string): void; toggles?: Toggle[]; children?: ReactNode }) {
  return (
    <div className="view-tools dyn-tools" role="toolbar" aria-label="View tools" onPointerDown={(e) => e.stopPropagation()}>
      {p.tools?.map((t) => (
        <button
          key={t.id}
          type="button"
          className={"dyn-tool" + (t.id === p.active ? " on" : "")}
          aria-pressed={t.id === p.active}
          title={`${t.label} (${t.key.toUpperCase()})`}
          onClick={() => p.onTool?.(t.id)}
        >
          <Icon name={t.icon} />
          {t.label}
        </button>
      ))}
      {p.tools?.length && p.toggles?.length ? <span className="dyn-sep" /> : null}
      {p.toggles?.map((t) => (
        <button
          key={t.id}
          type="button"
          className={"dyn-tool toggle" + (t.on ? " lit" : "")}
          aria-pressed={t.on}
          title={`${t.label} (${t.key.toUpperCase()})`}
          onClick={() => t.set(!t.on)}
        >
          <Icon name={t.icon} />
          {t.label}
        </button>
      ))}
      {p.children}
    </div>
  );
}

/* ── legend ────────────────────────────────────────────────────────── */

export type Swatch =
  | { kind: "glyph"; glyph: "stable" | "unstable" | "saddle" | "centre" | "degenerate" | "min" | "max" }
  | { kind: "line"; colour: string; dash?: boolean; width?: number }
  | { kind: "handle"; colour: string }
  | { kind: "ramp"; gradient: string; lo: string; hi: string }
  | { kind: "arrow"; colour: string };

export interface LegendItem {
  swatch: Swatch;
  label: ReactNode;
}

function SwatchView({ s }: { s: Swatch }) {
  switch (s.kind) {
    case "glyph": {
      const g = s.glyph;
      return (
        <svg width="14" height="14" viewBox="-7 -7 14 14" aria-hidden="true">
          {g === "saddle" ? (
            <path d="M-4.5 -4.5L4.5 4.5M4.5 -4.5L-4.5 4.5" stroke="var(--ink)" strokeWidth="2" strokeLinecap="round" />
          ) : g === "degenerate" ? (
            <rect x="-4" y="-4" width="8" height="8" fill="none" stroke="var(--ink)" strokeWidth="1.8" />
          ) : g === "min" || g === "max" ? (
            <path d={g === "max" ? "M0 -5L5 3.5H-5z" : "M0 5L5 -3.5H-5z"} fill={g === "min" ? "var(--ink)" : "none"} stroke="var(--ink)" strokeWidth="1.6" strokeLinejoin="round" />
          ) : (
            <>
              <circle r="4.5" fill={g === "stable" ? "var(--ink)" : "none"} stroke="var(--ink)" strokeWidth="1.8" />
              {g === "centre" && <circle r="1.5" fill="var(--ink)" />}
            </>
          )}
        </svg>
      );
    }
    case "line":
      return (
        <svg width="18" height="10" viewBox="0 0 18 10" aria-hidden="true">
          <path d="M1 5H17" stroke={s.colour} strokeWidth={s.width ?? 2} strokeDasharray={s.dash ? "4 3" : undefined} strokeLinecap={s.dash ? "butt" : "round"} />
        </svg>
      );
    case "arrow":
      return (
        <svg width="18" height="10" viewBox="0 0 18 10" aria-hidden="true">
          <path d="M2 5H15M11.5 2L15 5L11.5 8" stroke={s.colour} strokeWidth="1.4" fill="none" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      );
    case "handle":
      return (
        <svg width="14" height="14" viewBox="-7 -7 14 14" aria-hidden="true">
          <path d="M0 -4.5L4.5 0L0 4.5L-4.5 0z" fill="none" stroke={s.colour} strokeWidth="1.8" strokeLinejoin="round" />
        </svg>
      );
    case "ramp":
      return (
        <span className="dyn-ramp">
          <span className="mono">{s.lo}</span>
          <span className="bar" style={{ background: s.gradient }} />
          <span className="mono">{s.hi}</span>
        </span>
      );
  }
}

export function Legend({ items, extra }: { items: LegendItem[]; extra?: ReactNode }) {
  const [open, setOpen] = useState(true);
  if (!items.length && !extra) return null;
  return (
    <div className={"view-legend dyn-legend" + (open ? "" : " closed")} onPointerDown={(e) => e.stopPropagation()}>
      {open && (
        <>
          {items.map((it, i) => (
            <span key={i} className="dyn-legend-item">
              <SwatchView s={it.swatch} />
              {it.label}
            </span>
          ))}
          {extra}
        </>
      )}
      <button type="button" className="dyn-legend-toggle" onClick={() => setOpen(!open)} title={open ? "Hide legend" : "Show legend"} aria-label={open ? "Hide legend" : "Show legend"}>
        {open ? (
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <path d="M2 3.5l3 3 3-3" stroke="currentColor" strokeWidth="1.4" fill="none" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        ) : (
          "Legend"
        )}
      </button>
    </div>
  );
}

/* ── frame ─────────────────────────────────────────────────────────── */

/**
 * The focusable body of a dynamics view: canvases, overlays, the busy line and the error
 * card. `keys` maps single keys (lower case, or names like "escape", "arrowleft") to actions
 * while the view has focus.
 */
export function ViewFrame(p: {
  busy: boolean;
  error: string | null;
  keys?: Record<string, (e: React.KeyboardEvent) => void>;
  label: string;
  children: ReactNode;
}) {
  return (
    <div
      className={"dyn-view" + (p.busy ? " view-busy" : "") + (p.error ? " dyn-error" : "")}
      tabIndex={0}
      aria-label={p.label}
      onKeyDown={(e) => {
        if (e.metaKey || e.ctrlKey || e.altKey) return;
        const t = e.target as HTMLElement;
        if (t.tagName === "INPUT" || t.tagName === "TEXTAREA") return;
        const k = e.key.length === 1 ? e.key.toLowerCase() : e.key.toLowerCase();
        const f = p.keys?.[k];
        if (f) {
          e.preventDefault();
          e.stopPropagation();
          f(e);
        }
      }}
    >
      {p.children}
      {p.busy && <div className="view-progress dyn-progress" />}
      {p.error && (
        <div className="view-error card dyn-error-card" role="alert">
          <b className="fail">The view couldn’t update.</b> <span className="muted">{p.error}</span>
        </div>
      )}
      <span className="dyn-sr" aria-live="polite">
        {p.label}
      </span>
    </div>
  );
}

/** A small labelled number field for the tool strip; commits on Enter or blur. */
export function NumField(p: { label: ReactNode; value: number; format?(v: number): string; parse?(s: string): number | null; onCommit(v: number): void; title?: string; width?: number }) {
  const show = p.format ?? ((v: number) => String(v));
  const [text, setText] = useState<string | null>(null);
  const commit = () => {
    if (text === null) return;
    const v = p.parse ? p.parse(text) : Number(text);
    setText(null);
    if (v !== null && Number.isFinite(v)) p.onCommit(v);
  };
  return (
    <label title={p.title}>
      {p.label}
      <input
        type="text"
        inputMode="decimal"
        spellCheck={false}
        style={p.width ? { width: p.width } : undefined}
        value={text ?? show(p.value)}
        onChange={(e) => setText(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          if (e.key === "Escape") setText(null);
          e.stopPropagation();
        }}
      />
    </label>
  );
}
