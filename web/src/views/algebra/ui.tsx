// Small React pieces shared by the algebra views: the frame (busy / error states and a
// screen-reader summary), legend swatches and segmented tool buttons.

import type { ReactNode } from "react";
import "./algebra.css";

export function Frame(p: { busy?: boolean; error?: string | null; summary: string; children: ReactNode; empty?: string | null }) {
  return (
    <div className={`alg-root${p.busy ? " busy" : ""}${p.error ? " failed" : ""}`}>
      {p.children}
      {p.busy && <div className="view-progress" />}
      {p.empty && !p.error && <div className="alg-note">{p.empty}</div>}
      {p.error && (
        <div className="view-error card" role="alert">
          <b className="fail">The view couldn’t update.</b> <span className="muted">{p.error}</span>
        </div>
      )}
      <div className="alg-sr" aria-live="polite">
        {p.summary}
      </div>
    </div>
  );
}

export function Seg<T extends string>(p: { value: T; options: { v: T; label: ReactNode; title?: string }[]; onChange(v: T): void; label: string }) {
  return (
    <div role="radiogroup" aria-label={p.label} style={{ display: "flex", gap: 2 }}>
      {p.options.map((o) => (
        <button
          key={o.v}
          className={`alg-tool${o.v === p.value ? " on" : ""}`}
          role="radio"
          aria-checked={o.v === p.value}
          title={o.title}
          onClick={() => p.onChange(o.v)}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** Legend swatches: a line, an arrow, a dot, a ring, a cross, a box. */
export function Swatch(p: { kind: "line" | "arrow" | "dashed" | "dot" | "ring" | "cross" | "box" | "dashring"; colour: string; fill?: string }) {
  const c = p.colour;
  return (
    <svg width="18" height="12" viewBox="0 0 18 12" aria-hidden>
      {p.kind === "line" && <path d="M1 6H17" stroke={c} strokeWidth="2" />}
      {p.kind === "dashed" && <path d="M1 6H17" stroke={c} strokeWidth="2" strokeDasharray="4 2.5" />}
      {p.kind === "arrow" && (
        <>
          <path d="M1 6H12" stroke={c} strokeWidth="2" />
          <path d="M17 6L11 2.5V9.5Z" fill={c} />
        </>
      )}
      {p.kind === "dot" && <circle cx="9" cy="6" r="4.5" fill={c} />}
      {p.kind === "ring" && <circle cx="9" cy="6" r="4.2" fill={p.fill ?? "none"} stroke={c} strokeWidth="1.8" />}
      {p.kind === "dashring" && <circle cx="9" cy="6" r="4.6" fill="none" stroke={c} strokeWidth="1.5" strokeDasharray="2.5 2" />}
      {p.kind === "cross" && <path d="M5 2L13 10M13 2L5 10" stroke={c} strokeWidth="2" />}
      {p.kind === "box" && <rect x="3" y="1.5" width="12" height="9" rx="1.5" fill={p.fill ?? c} stroke={c} strokeWidth="1" />}
    </svg>
  );
}

export function LegendRow(p: { children: ReactNode }) {
  return <span className="row">{p.children}</span>;
}

/** A maths label as HTML: latin letters italic, the rest upright (as `mathText` on canvas). */
export function MathSpan(p: { text: string }) {
  const parts = p.text.split(/([A-Za-z]+)/).filter(Boolean);
  return (
    <span className="math">
      {parts.map((s, i) => {
        const letters = /^[A-Za-z]+$/.test(s);
        const groupName = /^[ZSADQCVF]$/.test(s) && /^[₀-₉0-9]/.test(parts[i + 1] ?? "");
        const fn = s.length > 1 && /^(GL|SL|PSL|Dic|det|tr|id)$/.test(s);
        return letters && !groupName && !fn ? <i key={i}>{s}</i> : <span key={i}>{s}</span>;
      })}
    </span>
  );
}
