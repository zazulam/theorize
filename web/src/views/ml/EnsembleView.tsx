// The ensemble overview (Ensemble): training and validation loss by round, with the best
// validation round marked (overfitting shows as the gap opening after it), feature importance
// beside it (split gain or permutation), and a round scrubber shared with the tree view.

import { useMemo, useRef } from "react";
import { useQuery } from "../../engine/query";
import type { SelectedItem, ViewProps } from "../types";
import { useRedraw } from "../dynamics/hooks";
import { alpha, drawCard, fmt, haloText, prepCanvas, themeColours } from "../dynamics/lib";
import { NumField, ViewFrame } from "../dynamics/ui";
import { axis, drawFrame, logRange, nearestIndex, niceRange, nums, seriesPath, type Axis, type Rect } from "./chart";
import { Stepper, fact, fitText, intState, linkedRound, useSummary, useTop } from "./ensemble";
import { Choice, Sep, Toggles } from "./ui";
import "./ml.css";

interface Staged {
  loss: string;
  rounds: Float64Array;
  train: Float64Array;
  valid: Float64Array;
  best: { round: number; loss: number } | null;
}

interface Importance {
  method: "gain" | "permutation";
  values: number[];
  features: string[];
  meaning: string;
  on: string | null;
  baseline: number | null;
}

const M = { l: 58, r: 18, b: 28, foot: 26, gap: 22 };

export function EnsembleView(p: ViewProps) {
  const { width: w, height: h, state, setState, source, object, select, setCursor } = p;
  const t = themeColours();
  const name = object.name;
  const logY = state.log !== false;
  const S = useSummary(source).data;
  const method = state.importance === "permutation" && !(S && !S.hasData && !S.hasValid) ? "permutation" : "gain";
  const canvas = useRef<HTMLCanvasElement>(null);
  const hit = useRef<HTMLDivElement>(null);
  const hover = useRef<{ X: number; Y: number; round: number | null; bar: number } | null>(null);

  const nTrees = S?.trees ?? Number(object.type.params?.trees ?? 0);
  const points = Math.max(2, Math.min(400, intState(state.points, 200)));
  const staged = useQuery<Staged>(source, "ensemble.staged", { points }, {}, (a) => {
    const d = a.payload;
    return {
      loss: String(d.loss ?? "loss"),
      rounds: nums(d.rounds, a.frames),
      train: nums(d.train, a.frames),
      valid: nums(d.valid, a.frames),
      best: d.best ? { round: Number(d.best.round), loss: Number(d.best.loss) } : null,
    };
  });
  const imp = useQuery<Importance>(source, "ensemble.importance", { method }, {}, (a) => {
    const d = a.payload;
    return {
      method: d.method === "permutation" ? "permutation" : "gain",
      values: ((d.importance ?? []) as unknown[]).map(Number),
      features: ((d.features ?? []) as unknown[]).map(String),
      meaning: String(d.meaning ?? ""),
      on: d.on ? String(d.on) : null,
      baseline: typeof d.baseline === "number" ? d.baseline : null,
    };
  });
  const D = staged.data;
  const I = imp.data;
  const hasCurve = !!D && D.rounds.length > 0 && (D.train.length > 0 || D.valid.length > 0);
  const lastRound = D && D.rounds.length ? D.rounds[D.rounds.length - 1] : Math.max(1, nTrees);
  const maxRound = Math.max(1, nTrees || lastRound);

  // the round: this view's state, else the one picked in another view of the object
  const lk = linkedRound(p.linked);
  const stRound = state.round === null || state.round === undefined ? null : intState(state.round, 0);
  const round = stRound !== null && stRound > 0 ? Math.min(maxRound, stRound) : lk !== null ? Math.min(maxRound, lk) : null;

  const valueAt = (series: Float64Array, r: number): number => {
    if (!D || !series.length) return NaN;
    const i = nearestIndex(D.rounds, r);
    // linear between sampled rounds
    const r0 = D.rounds[i];
    const j = r > r0 ? Math.min(i + 1, D.rounds.length - 1) : Math.max(i - 1, 0);
    if (j === i || D.rounds[j] === r0) return series[i];
    const u = (r - r0) / (D.rounds[j] - r0);
    return series[i] + u * (series[j] - series[i]);
  };
  const roundItem = (r: number): SelectedItem => {
    const facts: SelectedItem["facts"] = [{ label: "round", value: `${r} of ${maxRound}` }];
    if (D?.train.length) facts.push({ label: `training ${D.loss}`, value: fmt(valueAt(D.train, r), 5), approx: true });
    if (D?.valid.length) facts.push({ label: `validation ${D.loss}`, value: fmt(valueAt(D.valid, r), 5), approx: true });
    if (D?.best) facts.push({ label: "best validation round", value: `${D.best.round} (${fmt(D.best.loss, 5)})` });
    return { kind: "round", title: `Round ${r} of ${name}`, facts, data: { round: r } };
  };
  const setRound = (r: number | null) => {
    if (r === null) {
      setState({ round: null });
      select(null);
      return;
    }
    const v = Math.max(1, Math.min(maxRound, Math.round(r)));
    setState({ round: v });
    select(roundItem(v));
  };

  // layout: curve and bars side by side when there is room, else stacked
  const tools = (
    <>
      <Toggles items={[{ id: "log", label: "Log", key: "l", icon: "log", on: logY, set: (v) => setState({ log: v }) }]} />
      <Sep />
      <Choice
        label="Importance"
        value={method}
        options={[
          { id: "gain", label: "Gain", key: "g" },
          // permutation importance needs data to shuffle
          ...(S && !S.hasData && !S.hasValid ? [] : [{ id: "permutation" as const, label: "Permutation", key: "p" }]),
        ]}
        set={(v) => setState({ importance: v })}
      />
      <Sep />
      <Stepper label="round" onPrev={() => setRound((round ?? maxRound + 1) - 1)} onNext={() => setRound((round ?? 0) + 1)} prevDisabled={round === 1} nextDisabled={round === maxRound}>
        <NumField label="round" value={round ?? maxRound} width={44} title={`Boosting round (1–${maxRound}): the ensemble of the first trees`} onCommit={(v) => setRound(v)} />
      </Stepper>
      <input
        className="ens-range"
        type="range"
        min={1}
        max={maxRound}
        step={1}
        value={round ?? maxRound}
        aria-label="Round"
        title="Scrub through the rounds"
        onChange={(e) => setRound(Number(e.target.value))}
      />
    </>
  );
  const depth = fact(object, "depth");
  const chips = S && (
    <>
      <span className="ml-chip kind" title="kind of ensemble · library">
        <b>{S.kind}</b> · {S.library}
      </span>
      <span className="ml-chip" title="trees, the deepest tree, and the learning rate (shrinkage)">
        <b>{S.trees.toLocaleString()}</b> trees{depth !== undefined && <> · max depth <b>{String(depth)}</b></>}
        {S.learningRate !== null && (
          <>
            {" "}· η <b>{fmt(S.learningRate, 3)}</b>
          </>
        )}
      </span>
      <span className="ml-chip" title="task">
        <b>{S.task + (S.classes > 2 ? ` (${S.classes} classes)` : "")}</b>
      </span>
      {D?.best && (
        <span className="ml-chip ens-best" title="The round with the lowest validation loss: after it, more trees fit the training data better and the validation data no better (overfitting)">
          <i className="ml-swatch" style={{ background: t.warn }} />
          best validation round <b>{D.best.round}</b> <span className="faint">({fmt(D.best.loss, 4)})</span>
        </span>
      )}
      {round !== null && D && hasCurve && (
        <span className="ml-chip ens-round" title="The selected round (drag on the curve or use the slider)">
          <i className="ml-swatch" style={{ background: t.accent }} />
          round <b>{round}</b>
          {D.train.length ? (
            <>
              {" "}· train <b>{fmt(valueAt(D.train, round), 3)}</b>
            </>
          ) : null}
          {D.valid.length ? (
            <>
              {" "}· valid <b>{fmt(valueAt(D.valid, round), 3)}</b>
            </>
          ) : null}
        </span>
      )}
    </>
  );
  const { top, el: topEl } = useTop(tools, chips);
  const side = w >= 520;
  const bottom = h - M.foot;
  const avail = Math.max(60, bottom - top);
  const nBars = imp.data?.values.length ?? 4;
  const barsW = side ? Math.max(190, Math.min(340, Math.round(w * 0.34))) : w;
  // stacked: the bars take what they need, up to 45% of the height
  const barsH = side ? avail - 8 : Math.max(60, Math.min(Math.round(avail * 0.45), 44 + 20 * nBars));
  const curveR: Rect = side
    ? { x: M.l, y: top, w: Math.max(60, w - barsW - M.l - M.gap), h: Math.max(40, avail - M.b) }
    : { x: M.l, y: top, w: Math.max(60, w - M.l - M.r), h: Math.max(40, avail - barsH - M.b - 10) };
  const barsR: Rect = side
    ? { x: w - barsW + 4, y: top, w: barsW - M.r - 4, h: barsH }
    : { x: 12, y: curveR.y + curveR.h + M.b + 10, w: w - 12 - M.r, h: barsH };

  const yRange = useMemo<[number, number]>(() => {
    if (!D) return [0, 1];
    const vals = [D.train, D.valid].filter((v) => v.length);
    const positive = vals.every((v) => Array.from(v).every((x) => !Number.isFinite(x) || x > 0));
    return logY && positive ? logRange(vals, 1e-9) : niceRange(vals, 0.08, [0]);
  }, [D, logY]);
  const useLog = logY && !!D && [D.train, D.valid].every((v) => Array.from(v).every((x) => !Number.isFinite(x) || x > 0));
  const xAxis = (): Axis => axis(1, Math.max(2, maxRound), curveR.x, curveR.x + curveR.w);
  const yAxis = (): Axis => axis(yRange[0], yRange[1], curveR.y + curveR.h, curveR.y, useLog);

  // importance bars, largest first
  const bars = useMemo(() => {
    if (!I) return [];
    return I.values.map((v, i) => ({ i, v, name: I.features[i] ?? `x${i}` })).sort((a, b) => b.v - a.v);
  }, [I]);
  const barGeom = () => {
    const head = side ? 40 : 24; // stacked: no subtitle (the line at the bottom says it)
    const rows = Math.max(1, Math.floor((barsR.h - head) / 14));
    const shown = bars.length > rows ? Math.max(1, rows - 1) : bars.length;
    const rowH = Math.max(14, Math.min(24, (barsR.h - head) / Math.max(1, shown + (bars.length > shown ? 1 : 0))));
    return { head, shown, rowH };
  };
  const barAt = (X: number, Y: number): number => {
    if (X < barsR.x || X > barsR.x + barsR.w) return -1;
    const g = barGeom();
    const k = Math.floor((Y - barsR.y - g.head) / g.rowH);
    return k >= 0 && k < g.shown ? k : -1;
  };

  const draw = () => {
    const c = prepCanvas(canvas.current, w, h);
    if (!c) return;
    c.fillStyle = t.deep;
    c.fillRect(0, 0, w, h);
    if (hasCurve && D) drawCurves(c);
    if (bars.length) drawBars(c);
  };

  const drawCurves = (c: CanvasRenderingContext2D) => {
    if (!D) return;
    const xa = xAxis(),
      ya = yAxis();
    const title = `loss by round${useLog ? " (log)" : ""}`;
    drawFrame(c, curveR, xa, ya, { title, titleColour: t.ink });
    // legend: right of the title when it fits, else below it
    c.font = `12px ${t.fontUi}`;
    const items: [string, string, boolean][] = [];
    if (D.train.length) items.push(["training", t.ink, false]);
    if (D.valid.length) items.push(["validation", t.s1, false]);
    const legW = items.reduce((s, it) => s + c.measureText(it[0]).width + 30, 0);
    c.font = `italic 15px ${t.fontMath}`;
    const titleW = c.measureText(title).width;
    const inline = titleW + legW + 30 < curveR.w;
    let lx = inline ? curveR.x + curveR.w - legW : curveR.x + 8;
    const ly = inline ? curveR.y + 14 : curveR.y + 34;
    c.font = `12px ${t.fontUi}`;
    c.textBaseline = "middle";
    c.textAlign = "left";
    for (const [label, col] of items) {
      c.beginPath();
      c.moveTo(lx, ly);
      c.lineTo(lx + 16, ly);
      c.strokeStyle = col;
      c.lineWidth = 2;
      c.stroke();
      haloText(c, label, lx + 21, ly, t.muted);
      lx += c.measureText(label).width + 30;
    }
    const headerBottom = ly + 10;

    c.save();
    c.beginPath();
    c.rect(curveR.x + 1, curveR.y - 2, curveR.w, curveR.h + 3);
    c.clip();
    // the gap after the best round (overfitting), shaded
    if (D.best && D.train.length && D.valid.length) {
      const Xb = xa.to(D.best.round);
      c.fillStyle = "rgba(242,196,107,0.045)";
      c.fillRect(Xb, curveR.y, curveR.x + curveR.w - Xb, curveR.h);
    }
    const clip: [number, number] = [curveR.y - 4, curveR.y + curveR.h + 4];
    if (D.train.length) {
      c.beginPath();
      seriesPath(c, xa, ya, D.rounds, D.train, clip);
      c.lineWidth = 1.7;
      c.lineJoin = "round";
      c.strokeStyle = t.ink;
      c.stroke();
    }
    if (D.valid.length) {
      c.beginPath();
      seriesPath(c, xa, ya, D.rounds, D.valid, clip);
      c.lineWidth = 1.9;
      c.lineJoin = "round";
      c.strokeStyle = t.s1;
      c.stroke();
    }
    c.restore();

    // best validation round: dashed amber line, label under the header
    if (D.best) {
      const Xb = Math.round(xa.to(D.best.round)) + 0.5;
      c.beginPath();
      c.moveTo(Xb, headerBottom + 4);
      c.lineTo(Xb, curveR.y + curveR.h);
      c.setLineDash([5, 4]);
      c.lineWidth = 1.3;
      c.strokeStyle = t.warn;
      c.stroke();
      c.setLineDash([]);
      const Yb = ya.to(D.best.loss);
      c.beginPath();
      c.arc(Xb, Yb, 3.5, 0, Math.PI * 2);
      c.fillStyle = t.warn;
      c.fill();
      c.font = `12px ${t.fontMono}`;
      const s = "best";
      const sw = c.measureText(s).width;
      const right = Xb + 6 + sw > curveR.x + curveR.w;
      c.textAlign = right ? "right" : "left";
      c.textBaseline = "top";
      haloText(c, s, Math.max(curveR.x + 4 + (right ? sw : 0), right ? Xb - 6 : Xb + 6), headerBottom + 6, t.warn);
    }

    // the selected round: solid accent line with dots on the curves, readout near the axis
    if (round !== null) {
      const X = Math.round(xa.to(round)) + 0.5;
      c.beginPath();
      c.moveTo(X, curveR.y);
      c.lineTo(X, curveR.y + curveR.h);
      c.lineWidth = 1.6;
      c.strokeStyle = t.accent;
      c.stroke();
      const dots: [Float64Array, string][] = [
        [D.train, t.ink],
        [D.valid, t.s1],
      ];
      for (const [s, col] of dots) {
        if (!s.length) continue;
        const v = valueAt(s, round);
        if (!Number.isFinite(v)) continue;
        c.beginPath();
        c.arc(X, ya.to(v), 4, 0, Math.PI * 2);
        c.fillStyle = col;
        c.fill();
        c.lineWidth = 1.5;
        c.strokeStyle = t.deep;
        c.stroke();
      }

    }

    const hv = hover.current;
    if (hv && hv.round !== null) {
      const X = xa.to(hv.round);
      c.beginPath();
      c.moveTo(Math.round(X) + 0.5, curveR.y);
      c.lineTo(Math.round(X) + 0.5, curveR.y + curveR.h);
      c.strokeStyle = "rgba(236,232,223,0.22)";
      c.lineWidth = 1;
      c.stroke();
      const lines = [`round ${hv.round}`];
      if (D.train.length) lines.push(`training ${fmt(valueAt(D.train, hv.round), 4)}`);
      if (D.valid.length) lines.push(`validation ${fmt(valueAt(D.valid, hv.round), 4)}`);
      drawCard(c, X, hv.Y, lines, w, h);
    }
  };

  const drawBars = (c: CanvasRenderingContext2D) => {
    if (!I) return;
    const g = barGeom();
    const r = barsR;
    // header: title and what the numbers mean
    c.font = `italic 15px ${t.fontMath}`;
    c.textAlign = "left";
    c.textBaseline = "top";
    haloText(c, fitText(c, "feature importance", r.w), r.x, r.y + 2, t.ink);
    c.font = `11px ${t.fontUi}`;
    const sub = I.method === "permutation" ? `loss increase when shuffled${I.on ? ` (${I.on})` : ""}` : "share of the total split gain";
    c.fillStyle = t.faint;
    if (side) c.fillText(fitText(c, sub, r.w), r.x, r.y + 21);
    const shown = bars.slice(0, g.shown);
    const vmax = Math.max(1e-300, ...bars.map((b) => Math.abs(b.v)));
    const hasNeg = bars.some((b) => b.v < 0);
    c.font = `12px ${t.fontMono}`;
    const nameW = Math.min(Math.round(r.w * 0.42), Math.max(40, ...shown.map((b) => c.measureText(b.name).width)) + 4);
    const valFmt = (v: number) => (I.method === "gain" ? `${fmt(100 * v, 3)}%` : fmt(v, 3));
    const valW = Math.max(...shown.map((b) => c.measureText(valFmt(b.v)).width)) + 8;
    const bx = r.x + nameW + 8;
    const bw = Math.max(20, r.w - nameW - 8 - valW);
    const zeroX = hasNeg ? bx + bw * 0.25 : bx;
    const scale = (hasNeg ? bw * 0.75 : bw) / vmax;
    const hb = hover.current?.bar ?? -1;
    shown.forEach((b, k) => {
      const y = r.y + g.head + k * g.rowH;
      const mid = y + g.rowH / 2;
      const on = hb === k;
      c.font = `12px ${t.fontMono}`;
      c.textAlign = "right";
      c.textBaseline = "middle";
      c.fillStyle = on ? t.ink : t.muted;
      c.fillText(fitText(c, b.name, nameW), r.x + nameW, mid);
      const bh = Math.max(6, Math.min(14, g.rowH - 6));
      const len = b.v * scale;
      c.fillStyle = on ? alpha(t.accent, 0.85) : b.v < 0 ? alpha(t.s2, 0.55) : "rgba(236,232,223,0.55)";
      c.fillRect(len >= 0 ? zeroX : zeroX + len, mid - bh / 2, Math.max(1, Math.abs(len)), bh);
      c.textAlign = "left";
      c.fillStyle = on ? t.ink : t.faint;
      c.fillText(valFmt(b.v), Math.max(zeroX, zeroX + len) + 5, mid);
    });
    if (hasNeg) {
      c.beginPath();
      c.moveTo(Math.round(zeroX) + 0.5, r.y + g.head - 2);
      c.lineTo(Math.round(zeroX) + 0.5, r.y + g.head + shown.length * g.rowH);
      c.strokeStyle = "rgba(255,255,255,0.2)";
      c.lineWidth = 1;
      c.stroke();
    }
    if (bars.length > shown.length) {
      c.font = `11px ${t.fontUi}`;
      c.textAlign = "left";
      c.textBaseline = "middle";
      c.fillStyle = t.faint;
      c.fillText(`+ ${bars.length - shown.length} more`, bx, r.y + g.head + shown.length * g.rowH + g.rowH / 2);
    }
  };

  const redraw = useRedraw(draw);

  // pointer: drag on the curve scrubs the round; hover reads values
  const roundAtX = (X: number): number | null => {
    if (!hasCurve || X < curveR.x - 4 || X > curveR.x + curveR.w + 4) return null;
    return Math.max(1, Math.min(maxRound, Math.round(xAxis().from(X))));
  };
  const inCurve = (Y: number) => Y >= curveR.y - 4 && Y <= curveR.y + curveR.h + 4;
  const dragging = useRef(false);
  const pos = (e: React.PointerEvent): [number, number] => {
    const r = hit.current!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  const onMove = (e: React.PointerEvent) => {
    const [X, Y] = pos(e);
    if (dragging.current) {
      const r = roundAtX(X);
      if (r !== null) setRound(r);
      return;
    }
    const r = inCurve(Y) ? roundAtX(X) : null;
    const bar = barAt(X, Y);
    hover.current = { X, Y, round: r, bar };
    if (hit.current) hit.current.style.cursor = r !== null ? "ew-resize" : bar >= 0 ? "pointer" : "default";
    if (r !== null && D) setCursor(`round ${r}${D.train.length ? ` · training ${fmt(valueAt(D.train, r), 4)}` : ""}${D.valid.length ? ` · validation ${fmt(valueAt(D.valid, r), 4)}` : ""}`);
    else if (bar >= 0) setCursor(`${bars[bar].name}: ${I?.method === "gain" ? `${fmt(100 * bars[bar].v, 3)}% of the split gain` : `Δ loss ${fmt(bars[bar].v, 4)}`}`);
    else setCursor(null);
    redraw();
  };
  const onDown = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    const [X, Y] = pos(e);
    hit.current?.closest<HTMLElement>(".dyn-view")?.focus({ preventScroll: true });
    const r = inCurve(Y) ? roundAtX(X) : null;
    if (r !== null) {
      dragging.current = true;
      hover.current = null;
      hit.current?.setPointerCapture(e.pointerId);
      setRound(r);
      return;
    }
    const bar = barAt(X, Y);
    if (bar >= 0 && I) {
      const b = bars[bar];
      select({
        kind: "feature",
        title: `Feature ${b.name}`,
        facts: [
          { label: I.method === "gain" ? "share of split gain" : `Δ ${D?.loss ?? "loss"} when shuffled`, value: I.method === "gain" ? `${fmt(100 * b.v, 4)}%` : fmt(b.v, 5), approx: true },
          { label: "rank", value: `${bar + 1} of ${bars.length}` },
          ...(I.baseline !== null ? [{ label: `baseline ${D?.loss ?? "loss"}`, value: fmt(I.baseline, 5), approx: true }] : []),
        ],
        data: { feature: b.name, index: b.i },
      });
    }
  };
  const onUp = (e: React.PointerEvent) => {
    dragging.current = false;
    if (hit.current?.hasPointerCapture(e.pointerId)) hit.current.releasePointerCapture(e.pointerId);
  };
  const onLeave = () => {
    if (dragging.current) return;
    hover.current = null;
    setCursor(null);
    redraw();
  };

  const label = D
    ? `Ensemble ${name}: ${S ? `${S.kind}, ${S.library}, ` : ""}${maxRound} rounds. ${D.train.length ? `Training ${D.loss} from ${fmt(D.train[0], 3)} to ${fmt(D.train[D.train.length - 1], 3)}. ` : ""}${D.best ? `Validation ${D.loss} is lowest at round ${D.best.round} (${fmt(D.best.loss, 4)}).` : ""}${round !== null ? ` Round ${round} selected.` : ""}`
    : `Ensemble ${name}: loading.`;
  return (
    <ViewFrame
      busy={staged.busy || imp.busy}
      error={staged.error ?? imp.error}
      label={label}
      keys={{
        l: () => setState({ log: !logY }),
        g: () => setState({ importance: "gain" }),
        p: () => setState({ importance: "permutation" }),
        b: () => D?.best && setRound(D.best.round),
        arrowright: (e) => setRound((round ?? 0) + (e.shiftKey ? 10 : 1)),
        arrowleft: (e) => setRound((round ?? maxRound + 1) - (e.shiftKey ? 10 : 1)),
        home: () => setRound(1),
        end: () => setRound(maxRound),
        escape: () => setRound(null),
      }}
    >
      <canvas ref={canvas} role="img" aria-label={label} />
      <div ref={hit} className="dyn-hit ens-hit" onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp} onPointerCancel={onUp} onPointerLeave={onLeave} />
      {topEl}
      {D && !hasCurve && (
        <div className="ens-note" style={{ top: top + 8, left: M.l, width: side ? curveR.w : undefined }}>
          No loss curve: give the data, <span className="mono">th.Ensemble(model, data=(X, y), valid=(Xv, yv))</span>.
        </div>
      )}
      {D && (
        <div className="ml-method">
          {hasCurve
            ? `${D.loss} on the ${[D.train.length ? "training" : "", D.valid.length ? "validation" : ""].filter(Boolean).join(" and ")} data at ${D.rounds.length} rounds${I ? " · " : ""}`
            : ""}
          {I ? `importance: ${I.meaning}` : ""}
        </div>
      )}
      {!D && !staged.error && <div className="view-empty">Computing the loss by round for {name}…</div>}
    </ViewFrame>
  );
}
