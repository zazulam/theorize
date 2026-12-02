// Tool-strip buttons for the ML view kinds, in the dynamics tool strip's style, with their
// own 16 px line icons.

import { useEffect, useState, type ReactNode } from "react";
import "./ml.css";

const ICONS: Record<string, ReactNode> = {
  log: <path d="M2 13.5h12M2.5 13.5V2.5M3 12c2-6 4-8 11-9" />,
  grad: <path d="M2 13l3-5 3 2 3-6 3 3" />,
  contours: (
    <>
      <ellipse cx="8" cy="8" rx="6" ry="4.5" />
      <ellipse cx="8" cy="8" rx="3" ry="2" />
    </>
  ),
  law: <path d="M2 13.5C4 13.5 4.5 3 7 3s4 10.5 7 10.5" />,
  rug: <path d="M2 13.5h12M4 13.5v-3M6 13.5v-6M7.5 13.5v-2M10 13.5v-4M13 13.5V5" />,
  line: <path d="M2 11c2.5 0 3-6 6-6s3.5 6 6 6" />,
  plane: (
    <>
      <rect x="2.5" y="2.5" width="11" height="11" rx="1" />
      <ellipse cx="8" cy="8" rx="3.5" ry="2.5" />
    </>
  ),
};

export function MlIcon({ name }: { name: string }) {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {ICONS[name]}
    </svg>
  );
}

export interface MlToggle {
  id: string;
  label: string;
  key: string;
  icon: string;
  on: boolean;
  set(on: boolean): void;
}

/** Toggle buttons (lit when on). */
export function Toggles({ items }: { items: MlToggle[] }) {
  return (
    <>
      {items.map((t) => (
        <button
          key={t.id}
          type="button"
          className={"dyn-tool toggle" + (t.on ? " lit" : "")}
          aria-pressed={t.on}
          title={`${t.label} (${t.key.toUpperCase()})`}
          onClick={() => t.set(!t.on)}
        >
          <MlIcon name={t.icon} />
          {t.label}
        </button>
      ))}
    </>
  );
}

/** A small segmented choice inside the tool strip (one active). */
export function Choice<T extends string>(p: { value: T; options: { id: T; label: string; icon?: string; key?: string }[]; set(v: T): void; label: string }) {
  return (
    <span className="ml-choice" role="radiogroup" aria-label={p.label}>
      {p.options.map((o) => (
        <button
          key={o.id}
          type="button"
          role="radio"
          aria-checked={o.id === p.value}
          className={"dyn-tool" + (o.id === p.value ? " on" : "")}
          title={o.key ? `${o.label} (${o.key.toUpperCase()})` : o.label}
          onClick={() => p.set(o.id)}
        >
          {o.icon && <MlIcon name={o.icon} />}
          {o.label}
        </button>
      ))}
    </span>
  );
}

/** The thin separator of the tool strip. */
export const Sep = () => <span className="dyn-sep" />;

/** A layer filling its pane that dims its canvases and shows the progress line while busy. */
export function BusyLayer({ busy, children }: { busy: boolean; children: ReactNode }) {
  return (
    <div className={"ml-fill" + (busy ? " view-busy" : "")}>
      {children}
      {busy && <div className="view-progress dyn-progress" />}
    </div>
  );
}

/** The bottom edge (px from the top of its offset parent) of an element, kept current. */
export function useBottom(ref: React.RefObject<HTMLElement | null>, fallback: number): number {
  const [b, setB] = useState(fallback);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const upd = () => setB(el.children.length ? el.offsetTop + el.offsetHeight : fallback);
    upd();
    const ro = new ResizeObserver(upd);
    ro.observe(el);
    return () => ro.disconnect();
  });
  return b;
}
