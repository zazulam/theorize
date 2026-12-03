// The frame every view kind lives in (product design §6.5): header with title and
// display modes, the canvas area sized for the view, and the empty / unknown states.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { Component as ReactComponent } from "react";
import { viewKind } from "./registry";
import type { DataSource, ObjectMeta, SelectedItem, Sibling } from "./types";
import "./views.css";

export interface ViewHostProps {
  kind: string;
  name: string;
  object: ObjectMeta | undefined;
  source: DataSource | null;
  state: Record<string, unknown>;
  setState(patch: Record<string, unknown>): void;
  select(item: SelectedItem | null): void;
  setCursor(text: string | null): void;
  /** Extra header buttons (pop out, close, ⋯). */
  actions?: ReactNode;
  /** Shown when the object isn't defined yet (e.g. a Run button). */
  emptyAction?: ReactNode;
  /** The shared selection for this object (see ViewProps.linked). */
  linked?: SelectedItem | null;
  /** The document's other objects (see ViewProps.others). */
  others?: Sibling[];
  /** Hide the header (embedded views draw their own). */
  bare?: boolean;
  height?: number;
}

export function ViewHost(p: ViewHostProps) {
  const def = viewKind(p.kind);
  const body = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  useEffect(() => {
    const el = body.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => {
      const r = e.contentRect;
      setSize({ w: Math.floor(r.width), h: Math.floor(r.height) });
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const mode = (p.state.mode as string | undefined) ?? def?.modes?.[0];

  return (
    <div className="view" style={p.height ? { height: p.height } : undefined} data-view-kind={p.kind}>
      {!p.bare && (
        <div className="view-head">
          <span className="view-title math">
            {def?.title ?? p.kind}: <i>{p.name}</i>
          </span>
          <span className="grow" />
          {def?.modes && def.modes.length > 1 && (
            <div className="seg" role="radiogroup" aria-label="Display mode">
              {def.modes.map((m) => (
                <button key={m} className={m === mode ? "on" : ""} role="radio" aria-checked={m === mode} onClick={() => p.setState({ mode: m })}>
                  {m}
                </button>
              ))}
            </div>
          )}
          {p.actions}
        </div>
      )}
      <div className="view-body" ref={body}>
        {!def ? (
          <div className="view-empty">No view of kind “{p.kind}” yet.</div>
        ) : !p.object || !p.source ? (
          <div className="view-empty">
            <div>
              This view needs <span className="mono">{p.name}</span>, which isn’t defined yet. Run the cell that defines it.
            </div>
            {p.emptyAction}
          </div>
        ) : size.w > 0 && size.h > 0 ? (
          <ErrorBoundary key={`${p.kind}:${p.name}`}>
            <def.Component
              object={p.object}
              source={p.source}
              state={{ ...p.state, mode }}
              setState={p.setState}
              select={p.select}
              setCursor={p.setCursor}
              linked={p.linked ?? null}
              others={p.others}
              width={size.w}
              height={size.h}
            />
          </ErrorBoundary>
        ) : null}
      </div>
    </div>
  );
}

class ErrorBoundary extends ReactComponent<{ children: ReactNode }, { error: string | null }> {
  state = { error: null as string | null };
  static getDerivedStateFromError(e: Error) {
    return { error: e.message };
  }
  render() {
    if (this.state.error)
      return (
        <div className="view-error card">
          <b className="fail">The view failed.</b> <span className="muted">{this.state.error}</span>
        </div>
      );
    return this.props.children;
  }
}
