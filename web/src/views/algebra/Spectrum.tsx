// Spectrum: eigenvalues as points in ℂ (unit circle, axes, spectral radius) beside the
// singular values as bars. Selecting an eigenvalue shows its eigenpair in the inspector.

import { useEffect, useMemo, useRef, type ReactNode } from "react";
import { array } from "../../engine/codec";
import { useQuery } from "../../engine/query";
import { isDataset, shapeOf } from "../data/common";
import type { SelectedItem, ViewProps } from "../types";
import { alpha, attachPanZoom, drawAxes, FONT, fmt, fmtC, local, mathText, nearestInDirection, T, useCanvas, xform, type Cam } from "./common";
import { eigenvector, singularValues, useMatrix, type Cx } from "./matrix";
import { DensityView } from "./SpectrumDensity";
import { Frame, LegendRow, Seg, Swatch } from "./ui";

const SUB = "₀₁₂₃₄₅₆₇₈₉";
export const sub = (k: number) => String(k).replace(/\d/g, (d) => SUB[+d]);
export const fmtVec = (v: Cx[]) => "(" + v.map((x) => fmtC(x[0], x[1], 4)).join(", ") + ")";
export const fmtAngle = (a: number) => {
  if (Math.abs(a) < 1e-12) return "0";
  const k = a / Math.PI;
  return `${fmt(k, 4)}π`;
};

type Display = "density" | "eigen";

/**
 * Density (histogram + fitted law) is the default for data matrices: not square, more
 * than 64 rows, or a Dataset / array without an eigen query. Small square matrices start
 * on their eigenvalues in ℂ.
 */
export function defaultDisplay(p: ViewProps): Display {
  const [r, c] = shapeOf(p.object);
  const q = p.object.queries;
  if (!q.includes("spectrum.density")) return "eigen";
  if (r !== c || r > 64 || isDataset(p.object) || !q.includes("spectrum.eigen")) return "density";
  return "eigen";
}

export function SpectrumView(p: ViewProps) {
  const q = p.object.queries;
  const canDensity = q.includes("spectrum.density");
  const canEigen = q.includes("spectrum.eigen");
  const chosen = p.state.display as Display | undefined;
  let display: Display = chosen ?? defaultDisplay(p);
  if (display === "density" && !canDensity) display = "eigen";
  if (display === "eigen" && !canEigen) display = "density";
  const modeSwitch =
    canDensity && canEigen ? (
      <Seg<Display>
        label="Spectrum display"
        value={display}
        options={[
          { v: "density", label: "Density", title: "Histogram of the spectrum against a reference law" },
          { v: "eigen", label: "Eigenvalues", title: "Eigenvalues in ℂ and singular values" },
        ]}
        onChange={(v) => p.setState({ display: v, selection: undefined })}
      />
    ) : null;
  return display === "density" ? <DensityView {...p} modeSwitch={modeSwitch} /> : <EigenView {...p} modeSwitch={modeSwitch} />;
}

function EigenView(p: ViewProps & { modeSwitch: ReactNode }) {
  const { width: w, height: h } = p;
  const [r0, c0] = shapeOf(p.object);
  // big matrices: no exact Jordan form, and singular values from the engine, not JS Jacobi
  const big = Math.max(r0, c0) > 48;
  const mx = useMatrix(p.object, p.source, { eigen: true, jordan: !big });
  const sv = useQuery<number[]>(p.source, big && p.object.queries.includes("spectrum.density") ? "spectrum.density" : null, { of: "singular", law: "none" }, {}, (a) =>
    Array.from(array(a.payload?.values, a.frames)).sort((x, y) => y - x),
  );
  const name = p.object.name;
  const ev = mx.eigen;
  const vals = useMemo(() => (ev?.values ?? []).map((z) => [Math.abs(z[0]) < 1e-12 ? 0 : z[0], Math.abs(z[1]) < 1e-12 ? 0 : z[1]] as Cx), [ev]);
  const svals = useMemo(() => {
    const an = mx.analysis;
    if (an?.singular_values) return an.singular_values as number[];
    if (an?.singular_axes?.sigma) return an.singular_axes.sigma as number[];
    if (big) return sv.data;
    return mx.a ? singularValues(mx.a, mx.rows, mx.cols) : null;
  }, [mx.a, mx.analysis, mx.rows, mx.cols, big, sv.data]);

  // eigenvalue multiplicities (coincident values), with exact forms when the engine has them
  const groups = useMemo(() => {
    const out: { z: Cx; idx: number[]; exact: string | null }[] = [];
    vals.forEach((z, i) => {
      const g = out.find((o) => Math.hypot(o.z[0] - z[0], o.z[1] - z[1]) < 1e-7 * Math.max(1, Math.hypot(...z)));
      if (g) g.idx.push(i);
      else out.push({ z, idx: [i], exact: null });
    });
    for (const g of out) {
      const j = mx.jordan?.find((e) => Math.hypot(e.approx[0] - g.z[0], e.approx[1] - g.z[1]) < 1e-6 * Math.max(1, Math.hypot(...g.z)));
      if (j?.exact) g.exact = j.exact;
    }
    return out;
  }, [vals, mx.jordan]);

  const wide = w >= h * 1.25;
  const barsW = wide ? Math.round(Math.max(170, Math.min(300, w * 0.36))) : w;
  const barsH = wide ? h : Math.max(90, Math.min(150, h * 0.34));
  const planeW = wide ? w - barsW : w;
  const planeH = wide ? h : h - barsH;

  const fit = (): Cam => {
    let r = 1;
    let x0 = -1,
      x1 = 1,
      y0 = -1,
      y1 = 1;
    for (const [a, b] of vals) {
      x0 = Math.min(x0, a);
      x1 = Math.max(x1, a);
      y0 = Math.min(y0, b);
      y1 = Math.max(y1, b);
      r = Math.max(r, Math.hypot(a, b));
    }
    const span = Math.max((x1 - x0) * Math.min(planeW, planeH) / planeW, (y1 - y0) * Math.min(planeW, planeH) / planeH) * 1.35 + 0.4;
    return { cx: (x0 + x1) / 2, cy: (y0 + y1) / 2, span };
  };
  const cam = useRef<Cam>({ cx: 0, cy: 0, span: 3 });
  const camKey = useRef("");
  const key = `${vals.map((z) => z.join(",")).join(";")}|${planeW}x${planeH}`;
  if (camKey.current !== key && vals.length) {
    camKey.current = key;
    cam.current = fit();
  }
  const selIdx = (() => {
    const s = p.state.selection as { eigen?: number; singular?: number } | undefined;
    return { eigen: typeof s?.eigen === "number" ? s.eigen : -1, singular: typeof s?.singular === "number" ? s.singular : -1 };
  })();
  const hover = useRef(-1);

  const plane = useCanvas(planeW, planeH, (c) => {
    const t = T();
    c.fillStyle = t.deep;
    c.fillRect(0, 0, planeW, planeH);
    const X = xform(cam.current, planeW, planeH);
    drawAxes(c, X, planeW, planeH, { ySuffix: "i" });
    // unit circle and spectral radius
    c.save();
    c.setLineDash([5, 4]);
    c.strokeStyle = alpha(t.ink, 0.45);
    c.lineWidth = 1.2;
    c.beginPath();
    c.arc(X.sx(0), X.sy(0), X.k, 0, Math.PI * 2);
    c.stroke();
    const rho = Math.max(0, ...vals.map((z) => Math.hypot(...z)));
    if (rho > 0 && Math.abs(rho - 1) > 1e-6) {
      c.setLineDash([2, 4]);
      c.strokeStyle = alpha(t.warn, 0.6);
      c.beginPath();
      c.arc(X.sx(0), X.sy(0), rho * X.k, 0, Math.PI * 2);
      c.stroke();
      c.setLineDash([]);
      c.fillStyle = alpha(t.warn, 0.9);
      c.font = `italic 13px ${FONT.math}`;
      const a = -Math.PI / 4;
      c.fillText("ρ", X.sx(rho * Math.cos(a)) + 5, X.sy(rho * Math.sin(a)) + 12);
    }
    c.restore();
    // eigenvalues
    groups.forEach((g, gi) => {
      const x = X.sx(g.z[0]);
      const y = X.sy(g.z[1]);
      const on = g.idx.includes(selIdx.eigen);
      // many eigenvalues: small translucent dots without the dark rim, so dense runs stay visible
      const many = groups.length > 40;
      c.beginPath();
      c.arc(x, y, many ? 3 : 6, 0, Math.PI * 2);
      c.fillStyle = many ? alpha(t.s1, 0.7) : t.s1;
      c.fill();
      if (!many) {
        c.lineWidth = 2;
        c.strokeStyle = t.deep;
        c.stroke();
      }
      if (on || hover.current === gi) {
        c.beginPath();
        c.arc(x, y, 11, 0, Math.PI * 2);
        c.lineWidth = on ? 2 : 1.5;
        c.strokeStyle = on ? t.accent : alpha(t.accent, 0.6);
        c.stroke();
      }
      if (groups.length <= 12 || on || hover.current === gi) {
        c.fillStyle = t.ink2;
        const lab = `λ${sub(g.idx[0] + 1)}${g.idx.length > 1 ? ` ×${g.idx.length}` : ""}`;
        mathText(c, lab, x + 9, y - 9, 13, { halo: t.deep });
      }
    });
  });

  const maxS = Math.max(1e-300, ...(svals ?? [0]));
  const bars = useCanvas(barsW, barsH, (c) => {
    const t = T();
    c.fillStyle = t.panel;
    c.fillRect(0, 0, barsW, barsH);
    c.fillStyle = t.rule;
    if (wide) c.fillRect(0, 0, 1, barsH);
    else c.fillRect(0, 0, barsW, 1);
    c.font = `600 11px ${FONT.ui}`;
    c.fillStyle = t.faint;
    c.textAlign = "left";
    c.fillText("SINGULAR VALUES", 14, 22);
    if (!svals) {
      c.font = `12px ${FONT.ui}`;
      c.fillText(mx.busy ? "…" : "unavailable", 14, 44);
      return;
    }
    const top = 36;
    const bottom = barsH - 30;
    const bh = Math.max(3, Math.min(22, (bottom - top) / svals.length - 4));
    const step = Math.min(26, (bottom - top) / svals.length);
    const lx = 40;
    const vw = 64;
    const bw = barsW - lx - vw - 12;
    svals.forEach((s, i) => {
      const y = top + i * step;
      if (bh >= 8) {
        c.fillStyle = t.ink2;
        mathText(c, `σ${sub(i + 1)}`, 14, y + bh / 2 + 4, 13);
      }
      c.fillStyle = t.raised;
      c.fillRect(lx, y, bw, bh);
      c.fillStyle = i === selIdx.singular ? t.accent : alpha(t.s2, 0.85);
      c.fillRect(lx, y, Math.max(1, (bw * s) / maxS), bh);
      if (bh >= 8) {
        c.font = `12px ${FONT.mono}`;
        c.fillStyle = t.ink;
        c.textAlign = "right";
        c.fillText(fmt(s, 4), barsW - 12, y + bh / 2 + 4);
        c.textAlign = "left";
      }
    });
    const smin = svals[svals.length - 1];
    c.font = `12px ${FONT.mono}`;
    c.fillStyle = t.muted;
    c.fillText(`κ = ${smin > 1e-14 * maxS ? fmt(maxS / smin, 4) : "∞"}`, 14, barsH - 12);
    const rank = svals.filter((s) => s > 1e-10 * maxS).length;
    c.textAlign = "right";
    c.fillText(`rank ${rank}`, barsW - 12, barsH - 12);
  });

  const hitEig = (x: number, y: number) => {
    const X = xform(cam.current, planeW, planeH);
    let best = -1;
    let bd = 12;
    groups.forEach((g, i) => {
      const d = Math.hypot(X.sx(g.z[0]) - x, X.sy(g.z[1]) - y);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    return best;
  };

  const eigItem = (gi: number): SelectedItem => {
    const g = groups[gi];
    const j = g.idx[0];
    const [re, im] = g.z;
    const facts: SelectedItem["facts"] = [
      { label: "λ", value: g.exact ?? fmtC(re, im, 6), approx: !g.exact },
      { label: "|λ|", value: fmt(Math.hypot(re, im), 6), approx: true },
    ];
    if (im !== 0 || re < 0) facts.push({ label: "arg λ", value: fmtAngle(Math.atan2(im, re)), approx: true });
    facts.push({ label: "multiplicity", value: String(g.idx.length) });
    if (ev) facts.push({ label: "eigenvector v", value: fmtVec(eigenvector(ev, j)), approx: true });
    return { kind: "eigenpair", title: `Eigenpair λ${sub(j + 1)}`, facts, data: { index: j, value: g.z } };
  };

  const live = useRef({ p, hitEig, fit, groups, eigItem, planeW, planeH });
  live.current = { p, hitEig, fit, groups, eigItem, planeW, planeH };
  const chooseEig = (gi: number) => {
    const L = live.current;
    if (gi < 0 || !L.groups[gi]) return;
    L.p.setState({ selection: { eigen: L.groups[gi].idx[0] } });
    L.p.select(L.eigItem(gi));
  };

  useEffect(() => {
    const el = plane.ref.current;
    if (!el) return;
    const off = attachPanZoom(el, {
      cam,
      size: () => ({ w: live.current.planeW, h: live.current.planeH }),
      onChange: plane.redraw,
      onEnd: () => {},
      reset: () => live.current.fit(),
      shouldPan: (x, y) => live.current.hitEig(x, y) < 0,
    });
    const move = (e: PointerEvent) => {
      const [x, y] = local(e, el);
      const L = live.current;
      const i = L.hitEig(x, y);
      const X = xform(cam.current, L.planeW, L.planeH);
      L.p.setCursor(i >= 0 ? `λ${sub(L.groups[i].idx[0] + 1)} = ${fmtC(L.groups[i].z[0], L.groups[i].z[1], 6)}` : `z = ${fmtC(X.wx(x), X.wy(y), 3)}`);
      if (i !== hover.current) {
        hover.current = i;
        el.style.cursor = i >= 0 ? "pointer" : "";
        plane.redraw();
      }
    };
    const leave = () => {
      hover.current = -1;
      live.current.p.setCursor(null);
      plane.redraw();
    };
    const click = (e: MouseEvent) => chooseEig(live.current.hitEig(...local(e, el)));
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerleave", leave);
    el.addEventListener("click", click);
    return () => {
      off();
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerleave", leave);
      el.removeEventListener("click", click);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [plane.redraw, plane.ref]);

  const onBarsClick = (e: React.MouseEvent) => {
    if (!svals) return;
    const [, y] = local(e, e.currentTarget);
    const step = Math.min(26, (barsH - 30 - 36) / svals.length);
    const i = Math.floor((y - 36) / step);
    if (i < 0 || i >= svals.length) return;
    p.setState({ selection: { singular: i } });
    p.select({
      kind: "singular value",
      title: `Singular value σ${sub(i + 1)}`,
      facts: [
        { label: "σ", value: fmt(svals[i], 8), approx: true },
        { label: "σ / σ₁", value: fmt(svals[i] / maxS, 4), approx: true },
      ],
      data: { index: i, value: svals[i] },
    });
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      p.setState({ selection: undefined });
      p.select(null);
      return;
    }
    if (!groups.length) return;
    const X = xform(cam.current, planeW, planeH);
    const pts = groups.map((g) => [X.sx(g.z[0]), X.sy(g.z[1])] as [number, number]);
    const cur = Math.max(0, groups.findIndex((g) => g.idx.includes(selIdx.eigen)));
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      chooseEig(cur);
      return;
    }
    let nx = nearestInDirection(pts[cur], pts, e.key, cur);
    if (nx < 0 && (e.key === "ArrowRight" || e.key === "ArrowLeft")) nx = (cur + (e.key === "ArrowRight" ? 1 : groups.length - 1)) % groups.length;
    if (nx >= 0) {
      e.preventDefault();
      chooseEig(nx);
    }
  };

  const rho = Math.max(0, ...vals.map((z) => Math.hypot(...z)));
  const summary = ev
    ? `Spectrum of ${name}: ${vals.length} eigenvalues (${vals.slice(0, 12).map((z) => fmtC(z[0], z[1], 4)).join(", ")}${vals.length > 12 ? ", …" : ""}); spectral radius ${fmt(rho, 4)}` + (svals ? `; singular values ${svals.slice(0, 12).map((s) => fmt(s, 4)).join(", ")}${svals.length > 12 ? ", …" : ""}.` : ".")
    : "Spectrum (loading).";
  const t = T();
  return (
    <Frame busy={mx.busy || sv.busy} error={mx.error} summary={summary} empty={mx.rows !== mx.cols ? "Eigenvalues need a square matrix." : null}>
      <canvas ref={plane.ref} className="alg-canvas" tabIndex={0} onKeyDown={onKey} aria-label={summary} role="img" />
      <canvas ref={bars.ref} className="alg-canvas" style={wide ? { left: planeW } : { top: planeH }} onClick={onBarsClick} aria-hidden />
      {p.modeSwitch && <div className="view-tools">{p.modeSwitch}</div>}
      <div className="view-legend alg-legend" style={{ right: barsW + 8, ...(wide ? {} : { right: 8, bottom: barsH + 8 }) }}>
        <LegendRow>
          <Swatch kind="dot" colour={t.s1} /> eigenvalue
        </LegendRow>
        <LegendRow>
          <Swatch kind="dashed" colour={alpha(t.ink, 0.6)} /> |z| = 1
        </LegendRow>
        {Math.abs(rho - 1) > 1e-6 && rho > 0 && (
          <LegendRow>
            <Swatch kind="dashed" colour={t.warn} /> ρ = {fmt(rho, 4)}
          </LegendRow>
        )}
      </div>
    </Frame>
  );
}
