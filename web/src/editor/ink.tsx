// Ink blocks (`::: ink {#ink_… height=360}`): handwriting on a sheet of paper, saved as
// strokes in `ink/<id>.json` through the engine. Pointer events, so it takes Apple Pencil
// (with pressure) on iPad, a stylus, a mouse or a trackpad.
//
// A pen draws. While a pen is in use, touches are a resting palm and are ignored; a finger
// scrolls the page unless "draw with finger" is on (for devices with no pen).

import { useCallback, useEffect, useRef, useState } from "react";
import { Code2, Eraser, Hand, PenLine, Redo2, ScanText, Trash2, Undo2 } from "lucide-react";
import { recogniseInk } from "../engine/agents";
import { engine } from "../engine/client";
import { toast, type DocId } from "../engine/store";
import type { Ink } from "../schema/generated/ts/Ink";
import type { InkStroke } from "../schema/generated/ts/InkStroke";

/** The drawing area's width in ink units (the engine's `ink::WIDTH`). */
export const INK_WIDTH = 1000;
/** Ink colours, dark enough on the paper in both themes. */
export const INK_COLOURS = ["#1f2937", "#2563eb", "#dc2626", "#15803d"];
const PEN_WIDTH = 2.6;
const ERASER_RADIUS = 12;

/** A stroke's width at a pressure (the engine's `ink::width_at`). */
const widthAt = (base: number, p: number) => base * (0.5 + Math.min(1, Math.max(0, p)));

export function drawStrokes(ctx: CanvasRenderingContext2D, strokes: InkStroke[], scale: number) {
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  for (const s of strokes) drawStroke(ctx, s, scale);
}

function drawStroke(ctx: CanvasRenderingContext2D, s: InkStroke, scale: number) {
  ctx.strokeStyle = s.color;
  ctx.fillStyle = s.color;
  const pts = s.points;
  if (pts.length === 1) {
    ctx.beginPath();
    ctx.arc(pts[0][0] * scale, pts[0][1] * scale, (widthAt(s.width, pts[0][2]) * scale) / 2, 0, Math.PI * 2);
    ctx.fill();
    return;
  }
  for (let i = 1; i < pts.length; i++) {
    const a = pts[i - 1];
    const b = pts[i];
    ctx.lineWidth = widthAt(s.width, (a[2] + b[2]) / 2) * scale;
    ctx.beginPath();
    ctx.moveTo(a[0] * scale, a[1] * scale);
    ctx.lineTo(b[0] * scale, b[1] * scale);
    ctx.stroke();
  }
}

/** Whether a stroke passes within `r` ink units of (x, y). */
function hits(s: InkStroke, x: number, y: number, r: number): boolean {
  const r2 = r * r;
  const pts = s.points;
  for (let i = 0; i < pts.length; i++) {
    const a = pts[i];
    if ((a[0] - x) ** 2 + (a[1] - y) ** 2 <= r2) return true;
    if (i > 0) {
      const b = pts[i - 1];
      const dx = a[0] - b[0];
      const dy = a[1] - b[1];
      const len2 = dx * dx + dy * dy;
      if (len2 > 0) {
        const t = Math.max(0, Math.min(1, ((x - b[0]) * dx + (y - b[1]) * dy) / len2));
        if ((b[0] + t * dx - x) ** 2 + (b[1] + t * dy - y) ** 2 <= r2) return true;
      }
    }
  }
  return false;
}

type Tool = "pen" | "eraser";

export function InkPad(p: { doc: DocId; id: string; height: number; caption: string; onShowSource(): void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [strokes, setStrokes] = useState<InkStroke[] | null>(null);
  const [undo, setUndo] = useState<InkStroke[][]>([]);
  const [redo, setRedo] = useState<InkStroke[][]>([]);
  const [tool, setTool] = useState<Tool>("pen");
  const [colour, setColour] = useState(INK_COLOURS[0]);
  const [finger, setFinger] = useState(false);
  const [width, setWidth] = useState(0);
  const live = useRef<InkStroke | null>(null);
  const penSeen = useRef(false);
  const saveTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  // Load the strokes once.
  useEffect(() => {
    let alive = true;
    engine()
      .ask({ type: "ink.get", ink_id: p.id }, "ink")
      .then((r) => alive && setStrokes((r.ink as Ink).strokes))
      .catch((e: Error) => {
        if (alive) setStrokes([]);
        toast(`Couldn't load the handwriting: ${e.message}`, "error");
      });
    return () => {
      alive = false;
    };
  }, [p.id]);

  // Follow the block's width.
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth));
    ro.observe(el);
    setWidth(el.clientWidth);
    return () => ro.disconnect();
  }, []);

  const scale = width / INK_WIDTH;
  const redraw = useCallback(() => {
    const c = canvas.current;
    if (!c || !strokes) return;
    const dpr = window.devicePixelRatio || 1;
    const w = Math.max(1, Math.round(width * dpr));
    const h = Math.max(1, Math.round(p.height * scale * dpr));
    if (c.width !== w || c.height !== h) {
      c.width = w;
      c.height = h;
    }
    const ctx = c.getContext("2d")!;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, p.height * scale);
    drawStrokes(ctx, strokes, scale);
    if (live.current) drawStrokes(ctx, [live.current], scale);
  }, [strokes, width, scale, p.height]);
  useEffect(redraw, [redraw]);

  // Saves wait for a pause in the writing; one still waiting goes out at once when the
  // sheet closes or the page is hidden (a reload, a closed tab), so no stroke is lost.
  const unsaved = useRef<InkStroke[] | null>(null);
  const flush = useCallback(() => {
    clearTimeout(saveTimer.current);
    const next = unsaved.current;
    if (!next) return;
    unsaved.current = null;
    engine()
      .ask({ type: "ink.save", ink_id: p.id, ink: { v: 1, strokes: next } }, "ok")
      .catch((e: Error) => toast(`Couldn't save the handwriting: ${e.message}`, "error"));
  }, [p.id]);
  useEffect(() => {
    window.addEventListener("pagehide", flush);
    return () => {
      window.removeEventListener("pagehide", flush);
      flush();
    };
  }, [flush]);
  const save = (next: InkStroke[]) => {
    clearTimeout(saveTimer.current);
    unsaved.current = next;
    saveTimer.current = setTimeout(flush, 250);
  };
  // Save now (not after the usual pause), then hand the handwriting to the agent.
  const recognise = async () => {
    clearTimeout(saveTimer.current);
    unsaved.current = null;
    try {
      await engine().ask({ type: "ink.save", ink_id: p.id, ink: { v: 1, strokes: strokes ?? [] } }, "ok");
    } catch (e) {
      toast(`Couldn't save the handwriting: ${(e as Error).message}`, "error");
      return;
    }
    await recogniseInk(p.doc, [p.id]);
  };
  const commit = (next: InkStroke[]) => {
    if (!strokes) return;
    setUndo((u) => [...u.slice(-99), strokes]);
    setRedo([]);
    setStrokes(next);
    save(next);
  };

  const toInk = (e: React.PointerEvent): [number, number, number] => {
    const r = canvas.current!.getBoundingClientRect();
    const x = ((e.clientX - r.left) / r.width) * INK_WIDTH;
    const y = ((e.clientY - r.top) / r.width) * INK_WIDTH;
    // Mice report 0.5 when pressed; pens report real pressure.
    const pressure = e.pointerType === "pen" ? e.pressure || 0.5 : 0.5;
    return [Math.round(x * 10) / 10, Math.round(y * 10) / 10, Math.round(pressure * 100) / 100];
  };
  /** Whether this pointer draws (or erases), rather than scrolling or being a palm. */
  const draws = (e: React.PointerEvent) => {
    if (e.pointerType === "pen") {
      penSeen.current = true;
      return true;
    }
    if (e.pointerType === "touch") return finger && !penSeen.current;
    return e.button === 0;
  };
  const erase = (pt: [number, number, number]) => {
    if (!strokes) return;
    const keep = strokes.filter((s) => !hits(s, pt[0], pt[1], ERASER_RADIUS));
    if (keep.length !== strokes.length) commit(keep);
  };
  // A finger scrolls the editor (the canvas takes no default touch scrolling, so a pen
  // never scrolls by accident).
  const scrollFrom = useRef<number | null>(null);

  const down = (e: React.PointerEvent) => {
    if (!strokes) return;
    if (!draws(e)) {
      if (e.pointerType === "touch") scrollFrom.current = e.clientY;
      return;
    }
    e.preventDefault();
    canvas.current!.setPointerCapture(e.pointerId);
    const pt = toInk(e);
    if (tool === "eraser") {
      erase(pt);
      return;
    }
    live.current = { color: colour, width: PEN_WIDTH, points: [pt] };
    redraw();
  };
  const move = (e: React.PointerEvent) => {
    if (scrollFrom.current !== null && e.pointerType === "touch") {
      const sc = box.current?.closest(".cm-scroller");
      if (sc) sc.scrollTop -= e.clientY - scrollFrom.current;
      scrollFrom.current = e.clientY;
      return;
    }
    if (!canvas.current?.hasPointerCapture(e.pointerId)) return;
    if (tool === "eraser") {
      erase(toInk(e));
      return;
    }
    const s = live.current;
    if (!s) return;
    // Coalesced events: every sample the pen made since the last frame.
    const evs = (e.nativeEvent as PointerEvent).getCoalescedEvents?.() ?? [e.nativeEvent];
    for (const ev of evs) {
      const pt = toInk({ ...e, clientX: ev.clientX, clientY: ev.clientY, pressure: ev.pressure, pointerType: e.pointerType } as React.PointerEvent);
      const last = s.points[s.points.length - 1];
      if (Math.hypot(pt[0] - last[0], pt[1] - last[1]) >= 0.8) s.points.push(pt);
    }
    redraw();
  };
  const up = (e: React.PointerEvent) => {
    scrollFrom.current = null;
    if (canvas.current?.hasPointerCapture(e.pointerId)) canvas.current.releasePointerCapture(e.pointerId);
    const s = live.current;
    live.current = null;
    if (s && strokes) commit([...strokes, s]);
  };

  const doUndo = () => {
    if (!undo.length || !strokes) return;
    setRedo((r) => [...r, strokes]);
    const prev = undo[undo.length - 1];
    setUndo((u) => u.slice(0, -1));
    setStrokes(prev);
    save(prev);
  };
  const doRedo = () => {
    if (!redo.length || !strokes) return;
    setUndo((u) => [...u, strokes]);
    const next = redo[redo.length - 1];
    setRedo((r) => r.slice(0, -1));
    setStrokes(next);
    save(next);
  };

  return (
    <figure className="ink-block" aria-label="Handwriting" data-ink={p.id}>
      <div className="ink-tools" role="toolbar" aria-label="Ink tools">
        <button className={`icon-btn ${tool === "pen" ? "on" : ""}`} aria-pressed={tool === "pen"} title="Pen" aria-label="Pen" onClick={() => setTool("pen")}>
          <PenLine size={14} />
        </button>
        <button className={`icon-btn ${tool === "eraser" ? "on" : ""}`} aria-pressed={tool === "eraser"} title="Eraser: removes whole strokes" aria-label="Eraser" onClick={() => setTool("eraser")}>
          <Eraser size={14} />
        </button>
        <span className="ink-colours">
          {INK_COLOURS.map((c) => (
            <button
              key={c}
              className={`ink-colour ${c === colour ? "on" : ""}`}
              style={{ background: c }}
              aria-label={`Ink colour ${c}`}
              aria-pressed={c === colour}
              onClick={() => (setColour(c), setTool("pen"))}
            />
          ))}
        </span>
        <span className="grow" />
        <button className={`icon-btn ${finger ? "on" : ""}`} aria-pressed={finger} title="Draw with a finger (when there's no pen)" aria-label="Draw with finger" onClick={() => setFinger((f) => !f)}>
          <Hand size={14} />
        </button>
        <button className="icon-btn" title="Undo" aria-label="Undo stroke" disabled={!undo.length} onClick={doUndo}>
          <Undo2 size={14} />
        </button>
        <button className="icon-btn" title="Redo" aria-label="Redo stroke" disabled={!redo.length} onClick={doRedo}>
          <Redo2 size={14} />
        </button>
        <button
          className="icon-btn"
          title="Clear"
          aria-label="Clear handwriting"
          disabled={!strokes?.length}
          onClick={() => strokes?.length && confirm("Clear this handwriting? (Undo brings it back.)") && commit([])}
        >
          <Trash2 size={14} />
        </button>
        <button
          className="btn ghost ink-recognise"
          title="Your agent transcribes it as maths, a cell or notes, for you to review"
          disabled={!strokes?.length}
          onClick={() => void recognise()}
        >
          <ScanText size={14} /> Recognise
        </button>
        <button className="icon-btn" title="Edit source" aria-label="Edit source" onClick={p.onShowSource}>
          <Code2 size={14} />
        </button>
      </div>
      <div ref={box} className={`ink-paper ${tool}`} style={{ height: p.height * scale || p.height }}>
        <canvas
          ref={canvas}
          className="ink-canvas"
          style={{ width: "100%", height: "100%" }}
          onPointerDown={down}
          onPointerMove={move}
          onPointerUp={up}
          onPointerCancel={up}
          aria-label={`Handwriting, ${strokes?.length ?? 0} strokes`}
        />
      </div>
      {p.caption && <figcaption className="ink-caption">{p.caption}</figcaption>}
    </figure>
  );
}
