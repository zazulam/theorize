// Hooks shared by the dynamics view kinds: redraw scheduling, query lists, and the planar
// camera controller (drag to pan, wheel to zoom, double-click to reset, click and hover).

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Answer, DataSource, QueryOpts } from "../types";
import { isCam, tidyCam, zoomAt, projection, type Cam, type Proj } from "./lib";

/**
 * Schedule `draw` on the next animation frame (coalesced). Every React render requests a
 * frame, so new data and props are drawn; interactions call the returned function directly.
 */
export function useRedraw(draw: () => void): () => void {
  const fn = useRef(draw);
  fn.current = draw;
  const raf = useRef(0);
  const request = useCallback(() => {
    if (raf.current) return;
    raf.current = requestAnimationFrame(() => {
      raf.current = 0;
      fn.current();
    });
  }, []);
  useLayoutEffect(() => {
    request();
  });
  useEffect(
    () => () => {
      cancelAnimationFrame(raf.current);
      raf.current = 0;
    },
    [],
  );
  return request;
}

export interface ListState<T> {
  data: (T | null)[];
  busy: boolean;
  error: string | null;
}

/**
 * Run `kind` once per entry of `list` (e.g. one trajectory per start point), re-running when
 * the source's version changes. Answers are cached per (version, args), so adding an entry
 * runs one query; the previous list stays until the whole new list has arrived.
 */
export function useQueryList<T = Answer>(
  source: DataSource | null,
  kind: string | null,
  list: Record<string, unknown>[],
  opts: QueryOpts = {},
  map?: (a: Answer) => T,
): ListState<T> {
  const [st, setSt] = useState<ListState<T>>({ data: [], busy: false, error: null });
  const cache = useRef(new Map<string, T | null>());
  const seq = useRef(0);
  const version = source?.version;
  const key = JSON.stringify([version, kind, list, opts]);
  useEffect(() => {
    if (!source || !kind) {
      setSt({ data: [], busy: false, error: null });
      return;
    }
    const n = ++seq.current;
    const keys = list.map((a) => JSON.stringify([version, kind, a, opts]));
    // forget answers for older versions
    for (const k of cache.current.keys()) if (!k.startsWith(JSON.stringify([version]).slice(0, -1))) cache.current.delete(k);
    const missing = keys.map((k, i) => (cache.current.has(k) ? -1 : i)).filter((i) => i >= 0);
    if (!missing.length) {
      setSt({ data: keys.map((k) => cache.current.get(k) ?? null), busy: false, error: null });
      return;
    }
    setSt((s) => ({ ...s, busy: true }));
    let error: string | null = null;
    void Promise.all(
      missing.map((i) =>
        source
          .query(kind, list[i], opts)
          .then((a) => {
            cache.current.set(keys[i], map ? map(a) : (a as unknown as T));
          })
          .catch((e: Error) => {
            error = e.message;
            cache.current.set(keys[i], null);
          }),
      ),
    ).then(() => {
      if (n !== seq.current) return;
      setSt({ data: keys.map((k) => cache.current.get(k) ?? null), busy: false, error });
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return st;
}

/** A value that follows `v` after it has been stable for `ms`. */
export function useDebounced<T>(v: T, ms: number): T {
  const [d, setD] = useState(v);
  const k = JSON.stringify(v);
  useEffect(() => {
    const t = setTimeout(() => setD(v), ms);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [k, ms]);
  return d;
}

/** What a view does with a pointer drag that starts on one of its handles. */
export interface DragHandler {
  move(X: number, Y: number): void;
  end(X: number, Y: number): void;
  cursor?: string;
}

export interface CameraOptions {
  el: React.RefObject<HTMLElement | null>;
  state: Record<string, unknown>;
  setState(patch: Record<string, unknown>): void;
  /** The camera when none is stored (the default view, or an auto-fit). */
  fallback: Cam;
  width: number;
  height: number;
  redraw(): void;
  /** A click (pointer down and up without moving). */
  onClick?(X: number, Y: number, e: PointerEvent): void;
  /** Hover (null on leave). */
  onHover?(X: number, Y: number): void;
  onLeave?(): void;
  /** A drag starting at (X, Y) that the view handles itself (handles, points). */
  grab?(X: number, Y: number, e: PointerEvent): DragHandler | null;
  /** Cursor for hover at (X, Y) (e.g. "pointer" over a selectable item). */
  cursorAt?(X: number, Y: number): string | null;
  /** Default cursor. */
  cursor?: string;
}

export interface CameraController {
  /** The live camera (moves during a drag before it is committed to state). */
  cam(): Cam;
  /** Its projection on the current size. */
  proj(): Proj;
  /** The committed camera (persisted in state; queries use this one). */
  committed: Cam;
  /** Last hover position (screen), or null. */
  hover: React.RefObject<[number, number] | null>;
}

/** Pan / zoom / reset for planar views; the camera lives in `state.camera`. */
export function useCamera2D(o: CameraOptions): CameraController {
  const committed: Cam = isCam(o.state.camera) ? (o.state.camera as Cam) : o.fallback;
  const live = useRef<Cam>(committed);
  const pending = useRef<ReturnType<typeof setTimeout> | null>(null);
  const dragging = useRef(false);
  const hover = useRef<[number, number] | null>(null);
  const opts = useRef(o);
  opts.current = o;
  const ck = JSON.stringify(committed);
  if (!dragging.current && !pending.current && JSON.stringify(live.current) !== ck) live.current = committed;

  useEffect(() => {
    const el = o.el.current;
    if (!el) return;
    const pos = (e: MouseEvent): [number, number] => {
      const r = el.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    };
    const commit = () => {
      if (pending.current) clearTimeout(pending.current);
      pending.current = null;
      opts.current.setState({ camera: tidyCam(live.current) });
    };
    let down: { X: number; Y: number; cam: Cam; id: number; moved: boolean; handle: DragHandler | null } | null = null;
    const setCursor = (X: number, Y: number) => {
      const c = opts.current.cursorAt?.(X, Y);
      el.style.cursor = c ?? opts.current.cursor ?? "crosshair";
    };
    const onDown = (e: PointerEvent) => {
      if (e.button !== 0) return;
      const [X, Y] = pos(e);
      el.closest<HTMLElement>(".dyn-view")?.focus({ preventScroll: true });
      const handle = opts.current.grab?.(X, Y, e) ?? null;
      down = { X, Y, cam: live.current, id: e.pointerId, moved: false, handle };
      if (handle?.cursor) el.style.cursor = handle.cursor;
      el.setPointerCapture(e.pointerId);
    };
    const onMove = (e: PointerEvent) => {
      const [X, Y] = pos(e);
      hover.current = [X, Y];
      if (!down) {
        setCursor(X, Y);
        opts.current.onHover?.(X, Y);
        return;
      }
      if (!down.moved && Math.hypot(X - down.X, Y - down.Y) < 4) return;
      down.moved = true;
      if (down.handle) {
        down.handle.move(X, Y);
        return;
      }
      dragging.current = true;
      el.style.cursor = "grabbing";
      const p = projection(down.cam, opts.current.width, opts.current.height);
      live.current = { ...down.cam, cx: down.cam.cx - (X - down.X) * p.kx, cy: down.cam.cy + (Y - down.Y) * p.ky };
      opts.current.redraw();
    };
    const onUp = (e: PointerEvent) => {
      if (!down) return;
      const [X, Y] = pos(e);
      const d = down;
      down = null;
      if (el.hasPointerCapture(e.pointerId)) el.releasePointerCapture(e.pointerId);
      if (d.handle && d.moved) d.handle.end(X, Y);
      else if (dragging.current) {
        dragging.current = false;
        commit();
      } else if (!d.moved) {
        if (d.handle) d.handle.end(X, Y);
        opts.current.onClick?.(X, Y, e);
      }
      setCursor(X, Y);
    };
    const onLeave = () => {
      if (down) return;
      hover.current = null;
      opts.current.onLeave?.();
    };
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const [X, Y] = pos(e);
      const dy = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY;
      const f = Math.exp(Math.max(-0.5, Math.min(0.5, dy * 0.0015)));
      const free = live.current.yspan !== undefined;
      const fx = free && e.altKey ? 1 : f;
      const fy = free && e.shiftKey ? 1 : f;
      live.current = zoomAt(live.current, opts.current.width, opts.current.height, X, Y, fx, fy);
      opts.current.redraw();
      if (pending.current) clearTimeout(pending.current);
      pending.current = setTimeout(commit, 220);
    };
    const onDbl = (e: MouseEvent) => {
      e.preventDefault();
      if (pending.current) clearTimeout(pending.current);
      pending.current = null;
      opts.current.setState({ camera: null });
    };
    el.addEventListener("pointerdown", onDown);
    el.addEventListener("pointermove", onMove);
    el.addEventListener("pointerup", onUp);
    el.addEventListener("pointercancel", onUp);
    el.addEventListener("pointerleave", onLeave);
    el.addEventListener("wheel", onWheel, { passive: false });
    el.addEventListener("dblclick", onDbl);
    return () => {
      el.removeEventListener("pointerdown", onDown);
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("pointerup", onUp);
      el.removeEventListener("pointercancel", onUp);
      el.removeEventListener("pointerleave", onLeave);
      el.removeEventListener("wheel", onWheel);
      el.removeEventListener("dblclick", onDbl);
      if (pending.current) clearTimeout(pending.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return {
    cam: () => live.current,
    proj: () => projection(live.current, o.width, o.height),
    committed,
    hover,
  };
}

/** Visible region of a camera, padded by `pad` (fraction of the extent), for queries. */
export function regionOf(p: Proj, pad = 0): { lo: number[]; hi: number[] } {
  const dx = (p.hi[0] - p.lo[0]) * pad,
    dy = (p.hi[1] - p.lo[1]) * pad;
  const r = (v: number) => Number(v.toPrecision(7));
  return { lo: [r(p.lo[0] - dx), r(p.lo[1] - dy)], hi: [r(p.hi[0] + dx), r(p.hi[1] + dy)] };
}
