// Plot overlays: other 1-D functions of the same document drawn over a plot, each in its
// own colour (view state `overlay: [g, h]`), and the menu items that add them.

import { useEffect } from "react";
import type { DataSource, ObjectMeta, Sibling } from "../types";
import { useSamples1D, type Samples } from "./data";
import type { Theme } from "./lib";

/** A real function of one variable (or a 1-D map): something a plot can draw. */
export function isFunction1D(o: ObjectMeta): boolean {
  return o.views.includes("plot") && o.queries.includes("sample.grid1d");
}

/** The overlay names in a view's state (`overlay: [g, h]` or `overlay: g`). */
export function overlayNames(state: Record<string, unknown>): string[] {
  const v = state.overlay;
  const list = Array.isArray(v) ? v : typeof v === "string" && v ? [v] : [];
  return [...new Set(list.map(String).filter(Boolean))];
}

/** Colours for overlays, after the main curve's series-1. */
export function overlayColours(t: Theme): string[] {
  return [t.s2, t.cat[1], t.cat[3], t.cat[5], t.cat[6], t.cat[2], t.cat[7]];
}

/** Samples one overlay on the plot's grid; reports them to the plot (renders nothing). */
export function OverlaySampler({
  name,
  source,
  meta,
  lo,
  hi,
  n,
  onData,
}: {
  name: string;
  source: DataSource;
  meta: ObjectMeta;
  lo: number;
  hi: number;
  n: number;
  onData(name: string, data: Samples | null, error: string | null): void;
}) {
  const q = useSamples1D(source, meta, lo, hi, n);
  useEffect(() => {
    onData(name, q.data, q.error);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [name, q.data, q.error]);
  return null;
}

/** "Add overlay" items for a plot's ⋯ menu: the document's other 1-D functions, ticked when shown. */
export function OverlayMenuItems({ others, name, state, onChange }: { others: Sibling[] | undefined; name: string; state: Record<string, unknown>; onChange(list: string[]): void }) {
  const fns = (others ?? []).filter((o) => o.name !== name && isFunction1D(o.meta));
  const on = overlayNames(state);
  return (
    <>
      <div className="embed-menu-head">Add overlay</div>
      {fns.length === 0 && <div className="embed-menu-empty">No other functions of one variable here</div>}
      {fns.map((o) => {
        const shown = on.includes(o.name);
        return (
          <button
            key={o.name}
            role="menuitemcheckbox"
            aria-checked={shown}
            title={o.meta.summary}
            onClick={() => onChange(shown ? on.filter((x) => x !== o.name) : [...on, o.name])}
          >
            <span className="embed-menu-tick">{shown ? "✓" : ""}</span>
            <span className="math">{o.name}</span>
          </button>
        );
      })}
    </>
  );
}
