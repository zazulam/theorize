// Domain colouring of f: ℂ → ℂ, an enhanced phase portrait: hue = arg f, brightness =
// log₂|f| contours, faint isochromatic lines every 30°. Drawn per pixel in WebGL2 from the
// engine's `expr.compile`; otherwise from `sample.grid2d` into an image. Zeros (○) and
// poles (×) from `analysis.zerosPoles` are marked and selectable; pan / zoom; the cursor
// readout gives z and f(z).

import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "../../engine/query";
import { array } from "../../engine/codec";
import type { SelectedItem, ViewProps } from "../types";
import { attachPanZoom, drawAxes, fmt, fmtC, local, nearestInDirection, T, useCanvas, xform, type Cam } from "./common";
import { colourOf, compileJs, fragmentShader, MAX_PARAMS, VS } from "./glsl";
import type { Cx } from "./matrix";
import { Frame, LegendRow, Swatch } from "./ui";

const MODES = ["Enhanced", "Phase", "Modulus", "Re/Im"];

interface ZP {
  kind: "zero" | "pole" | string;
  order: number;
  residue: Cx | null;
  z: Cx;
}

interface GL {
  build(expr: string, lib: string): void;
  draw(o: { cx: number; cy: number; s: number; p: Float32Array; mode: number }): void;
  dispose(): void;
}

function makeGL(cv: HTMLCanvasElement): GL | null {
  const g = cv.getContext("webgl2", { antialias: false, depth: false, premultipliedAlpha: false, preserveDrawingBuffer: true }); // readable for figures and export
  if (!g) return null;
  const sh = (type: number, s: string) => {
    const x = g.createShader(type)!;
    g.shaderSource(x, s);
    g.compileShader(x);
    if (!g.getShaderParameter(x, g.COMPILE_STATUS)) {
      const l = g.getShaderInfoLog(x);
      g.deleteShader(x);
      throw new Error(l || "shader failed");
    }
    return x;
  };
  const vs = sh(g.VERTEX_SHADER, VS);
  const buf = g.createBuffer();
  g.bindBuffer(g.ARRAY_BUFFER, buf);
  g.bufferData(g.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), g.STATIC_DRAW);
  let prog: WebGLProgram | null = null;
  let src = "";
  let U: Record<string, WebGLUniformLocation | null> = {};
  return {
    build(expr, lib) {
      const fsrc = fragmentShader(expr, lib);
      if (fsrc === src && prog) return;
      const fs = sh(g.FRAGMENT_SHADER, fsrc);
      const p = g.createProgram()!;
      g.attachShader(p, vs);
      g.attachShader(p, fs);
      g.bindAttribLocation(p, 0, "p");
      g.linkProgram(p);
      if (!g.getProgramParameter(p, g.LINK_STATUS)) throw new Error(g.getProgramInfoLog(p) || "link failed");
      if (prog) g.deleteProgram(prog);
      prog = p;
      src = fsrc;
      U = {};
      for (const n of ["u_res", "u_c", "u_s", "u_p", "u_mode"]) U[n] = g.getUniformLocation(p, n);
    },
    draw(o) {
      if (!prog) return;
      g.viewport(0, 0, cv.width, cv.height);
      g.useProgram(prog);
      g.bindBuffer(g.ARRAY_BUFFER, buf);
      g.enableVertexAttribArray(0);
      g.vertexAttribPointer(0, 2, g.FLOAT, false, 0, 0);
      g.uniform2f(U.u_res, cv.width, cv.height);
      g.uniform2f(U.u_c, o.cx, o.cy);
      g.uniform1f(U.u_s, o.s);
      g.uniform1fv(U.u_p, o.p);
      g.uniform1i(U.u_mode, o.mode);
      g.drawArrays(g.TRIANGLES, 0, 3);
    },
    dispose() {
      // (no loseContext: React StrictMode remounts on the same canvas)
      if (prog) g.deleteProgram(prog);
      prog = null;
    },
  };
}

const DEFAULT: Cam = { cx: 0, cy: 0, span: 6 };

export function DomainColouringView(p: ViewProps) {
  const { width: w, height: h } = p;
  const name = p.object.name;
  const mode = Math.max(0, MODES.indexOf((p.state.mode as string) ?? "Enhanced"));
  const saved = p.state.camera as Cam | undefined;
  const committed: Cam = saved && Number.isFinite(saved.span) ? saved : DEFAULT;
  const cam = useRef<Cam>(committed);
  const lastSaved = useRef(saved);
  if (lastSaved.current !== saved) {
    lastSaved.current = saved;
    cam.current = committed;
  }
  const X0 = xform(committed, w, h);
  const region = useMemo(() => ({ lo: [X0.x0, X0.y0], hi: [X0.x1, X0.y1] }), [X0.x0, X0.y0, X0.x1, X0.y1]);

  // ── data ───────────────────────────────────────────────────────────────
  const canCompile = p.object.queries.includes("expr.compile");
  const comp = useQuery<{ glsl: string; lib?: string; params: string[]; values: number[] }>(p.source, canCompile ? "expr.compile" : null, {}, {}, (a) => a.payload);
  const glCanvas = useRef<HTMLCanvasElement>(null);
  const gl = useRef<GL | null>(null);
  const built = useRef<{ glsl: string; lib: string } | null>(null);
  const [glError, setGlError] = useState<string | null>(null);
  const useGl = canCompile && !comp.error && !glError && (comp.data?.params.length ?? 0) <= MAX_PARAMS;
  const params = useMemo(() => {
    const a = new Float32Array(MAX_PARAMS);
    (comp.data?.values ?? []).forEach((v, i) => (a[i] = v));
    return a;
  }, [comp.data]);
  const jsF = useMemo(() => (comp.data ? compileJs(comp.data.glsl) : null), [comp.data]);

  const res = useMemo(() => [Math.min(320, Math.ceil(w / 3)), Math.min(320, Math.ceil(h / 3))], [w, h]);
  const sample = useQuery<{ img: HTMLCanvasElement; region: { lo: number[]; hi: number[] }; vals: Float64Array; nx: number; ny: number }>(
    p.source,
    useGl || (canCompile && !comp.data && !comp.error) ? null : "sample.grid2d",
    { mode },
    { region, resolution: res },
    (a) => {
      const vals = array(a.payload.values, a.frames);
      // the WebAssembly source sends a bare buffer index (no shape): fall back to the request
      const shape = (a.payload.values as { shape?: number[] })?.shape;
      const [ny, nx] = shape ?? [res[1], res[0]];
      const img = document.createElement("canvas");
      img.width = nx;
      img.height = ny;
      const ctx = img.getContext("2d")!;
      const id = ctx.createImageData(nx, ny);
      for (let j = 0; j < ny; j++)
        for (let i = 0; i < nx; i++) {
          const k = (j * nx + i) * 2;
          const [r, g, b] = colourOf(vals[k], vals[k + 1], mode);
          const o = ((ny - 1 - j) * nx + i) * 4;
          id.data[o] = r;
          id.data[o + 1] = g;
          id.data[o + 2] = b;
          id.data[o + 3] = 255;
        }
      ctx.putImageData(id, 0, 0);
      return { img, region: a.payload.region, vals, nx, ny };
    },
  );
  const zp = useQuery<ZP[]>(p.source, p.object.queries.includes("analysis.zerosPoles") ? "analysis.zerosPoles" : null, {}, { region }, (a) =>
    (a.payload?.items ?? []).map((x: ZP) => ({ ...x, z: [Math.abs(x.z[0]) < 1e-12 ? 0 : x.z[0], Math.abs(x.z[1]) < 1e-12 ? 0 : x.z[1]] })),
  );
  const marks = zp.data ?? [];

  // ── GL setup ───────────────────────────────────────────────────────────
  useEffect(() => {
    const cv = glCanvas.current;
    if (!cv || !canCompile) return;
    try {
      gl.current = makeGL(cv);
      if (!gl.current) setGlError("WebGL2 unavailable");
      else if (built.current) gl.current.build(built.current.glsl, built.current.lib);
    } catch (e) {
      console.warn("domain colouring WebGL:", e);
      setGlError(String(e));
    }
    return () => {
      gl.current?.dispose();
      gl.current = null;
    };
  }, [canCompile]);
  useEffect(() => {
    if (!gl.current || !comp.data) return;
    try {
      if (!comp.data.lib) throw new Error("expr.compile sent no GLSL library");
      gl.current.build(comp.data.glsl, comp.data.lib);
      built.current = { glsl: comp.data.glsl, lib: comp.data.lib };
      setGlError(null);
      redraw();
    } catch (e) {
      console.warn("domain colouring shader:", e);
      setGlError(String(e));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [comp.data]);

  const sel = (p.state.selection as { point?: Cx } | undefined)?.point ?? null;
  const hover = useRef(-1);

  const { ref, redraw } = useCanvas(w, h, (c) => {
    const t = T();
    const X = xform(cam.current, w, h);
    const dpr = window.devicePixelRatio || 1;
    const gc = glCanvas.current;
    if (useGl && gc && gl.current) {
      const W = Math.round(w * dpr);
      const H = Math.round(h * dpr);
      if (gc.width !== W || gc.height !== H) {
        gc.width = W;
        gc.height = H;
      }
      gc.style.width = `${w}px`;
      gc.style.height = `${h}px`;
      gl.current.draw({ cx: cam.current.cx, cy: cam.current.cy, s: cam.current.span / Math.min(w, h) / dpr, p: params, mode });
    } else {
      c.fillStyle = t.deep;
      c.fillRect(0, 0, w, h);
      const s = sample.data;
      if (s) {
        c.imageSmoothingEnabled = true;
        const x0 = X.sx(s.region.lo[0]);
        const x1 = X.sx(s.region.hi[0]);
        const y0 = X.sy(s.region.hi[1]);
        const y1 = X.sy(s.region.lo[1]);
        c.drawImage(s.img, x0, y0, x1 - x0, y1 - y0);
      }
    }
    drawAxes(c, X, w, h, { ySuffix: "i", grid: false, onImage: true });
    // zeros ○ and poles ×
    marks.forEach((m, i) => {
      const x = X.sx(m.z[0]);
      const y = X.sy(m.z[1]);
      if (x < -20 || y < -20 || x > w + 20 || y > h + 20) return;
      const on = sel && Math.hypot(sel[0] - m.z[0], sel[1] - m.z[1]) < 1e-9;
      c.lineWidth = 2;
      if (m.kind === "zero") {
        c.beginPath();
        c.arc(x, y, 5.5, 0, Math.PI * 2);
        c.fillStyle = "#0b0c0f";
        c.fill();
        c.strokeStyle = "#f4f1ea";
        c.stroke();
      } else {
        c.beginPath();
        c.moveTo(x - 5, y - 5);
        c.lineTo(x + 5, y + 5);
        c.moveTo(x + 5, y - 5);
        c.lineTo(x - 5, y + 5);
        c.strokeStyle = "rgba(8,9,11,0.85)";
        c.lineWidth = 5;
        c.stroke();
        c.strokeStyle = "#f4f1ea";
        c.lineWidth = 2.2;
        c.stroke();
      }
      if (m.order > 1) {
        c.font = '600 12px "IBM Plex Sans", sans-serif';
        c.lineWidth = 3;
        c.strokeStyle = "rgba(8,9,11,.85)";
        c.fillStyle = "#f4f1ea";
        c.strokeText(String(m.order), x + 8, y - 7);
        c.fillText(String(m.order), x + 8, y - 7);
      }
      if (on || hover.current === i) {
        c.beginPath();
        c.arc(x, y, 11, 0, Math.PI * 2);
        c.lineWidth = on ? 2 : 1.5;
        c.strokeStyle = on ? t.accent : "rgba(255,255,255,0.7)";
        if (on) c.setLineDash([4, 3]);
        c.stroke();
        c.setLineDash([]);
      }
    });
  });

  const hit = (x: number, y: number) => {
    const X = xform(cam.current, w, h);
    let best = -1;
    let bd = 11;
    marks.forEach((m, i) => {
      const d = Math.hypot(X.sx(m.z[0]) - x, X.sy(m.z[1]) - y);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    return best;
  };
  const item = (m: ZP): SelectedItem => {
    const facts: SelectedItem["facts"] = [
      { label: "location", value: fmtC(m.z[0], m.z[1], 6), approx: true },
      { label: "order", value: String(m.order) },
    ];
    if (m.residue) facts.push({ label: "residue", value: fmtC(m.residue[0], m.residue[1], 6), approx: true });
    if (jsF && m.kind === "zero") {
      // derivative there, numerically
      const hh = 1e-6;
      const a = jsF([m.z[0] + hh, m.z[1]], params);
      const b = jsF([m.z[0] - hh, m.z[1]], params);
      if (m.order === 1) facts.push({ label: `${name}′(z)`, value: fmtC((a[0] - b[0]) / (2 * hh), (a[1] - b[1]) / (2 * hh), 4), approx: true });
    }
    return { kind: m.kind, title: `${m.kind === "zero" ? "Zero" : m.kind === "pole" ? "Pole" : m.kind} of ${name} at z = ${fmtC(m.z[0], m.z[1], 4)}`, facts, data: m };
  };
  const readout = (x: number, y: number) => {
    const X = xform(cam.current, w, h);
    const z: Cx = [X.wx(x), X.wy(y)];
    let f: Cx | null = jsF ? jsF(z, params) : null;
    const s = sample.data;
    if (!f && s) {
      const i = Math.round(((z[0] - s.region.lo[0]) / (s.region.hi[0] - s.region.lo[0])) * (s.nx - 1));
      const j = Math.round(((z[1] - s.region.lo[1]) / (s.region.hi[1] - s.region.lo[1])) * (s.ny - 1));
      if (i >= 0 && j >= 0 && i < s.nx && j < s.ny) f = [s.vals[(j * s.nx + i) * 2], s.vals[(j * s.nx + i) * 2 + 1]];
    }
    const zs = `z = ${fmtC(z[0], z[1], 3)}`;
    if (!f) return zs;
    const r = Math.hypot(f[0], f[1]);
    return `${zs}   ${name}(z) ${jsF ? "=" : "≈"} ${Number.isFinite(r) ? fmtC(f[0], f[1], 4) : "∞"}   |${name}| = ${fmt(r, 3)}`;
  };

  const live = useRef({ p, hit, readout, marks, item });
  live.current = { p, hit, readout, marks, item };
  const choose = (i: number) => {
    const L = live.current;
    const m = L.marks[i];
    if (!m) return;
    L.p.setState({ selection: { point: m.z } });
    L.p.select(L.item(m));
  };

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const off = attachPanZoom(el, {
      cam,
      size: () => ({ w: live.current.p.width, h: live.current.p.height }),
      onChange: redraw,
      onEnd: () => {
        const c = cam.current;
        lastSaved.current = c;
        live.current.p.setState({ camera: { ...c } });
      },
      reset: () => DEFAULT,
      shouldPan: (x, y) => live.current.hit(x, y) < 0,
    });
    const move = (e: PointerEvent) => {
      const [x, y] = local(e, el);
      const i = live.current.hit(x, y);
      if (i !== hover.current) {
        hover.current = i;
        el.style.cursor = i >= 0 ? "pointer" : "";
        redraw();
      }
      const m = i >= 0 ? live.current.marks[i] : null;
      live.current.p.setCursor(m ? `${m.kind} at ${fmtC(m.z[0], m.z[1], 4)}${m.order > 1 ? ` · order ${m.order}` : ""}` : live.current.readout(x, y));
    };
    const leave = () => {
      hover.current = -1;
      live.current.p.setCursor(null);
      redraw();
    };
    const click = (e: MouseEvent) => {
      const i = live.current.hit(...local(e, el));
      if (i >= 0) choose(i);
    };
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
  }, [redraw, ref]);

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      p.setState({ selection: undefined });
      p.select(null);
      return;
    }
    if (!marks.length) return;
    const X = xform(cam.current, w, h);
    const pts = marks.map((m) => [X.sx(m.z[0]), X.sy(m.z[1])] as [number, number]);
    const cur = sel ? marks.findIndex((m) => Math.hypot(m.z[0] - sel[0], m.z[1] - sel[1]) < 1e-9) : -1;
    if (cur < 0 && e.key.startsWith("Arrow")) {
      e.preventDefault();
      choose(0);
      return;
    }
    const nx = nearestInDirection(pts[cur], pts, e.key, cur);
    if (nx >= 0) {
      e.preventDefault();
      choose(nx);
    }
  };

  const zeros = marks.filter((m) => m.kind === "zero");
  const poles = marks.filter((m) => m.kind === "pole");
  const summary =
    `Domain colouring of ${name} on [${fmt(region.lo[0], 3)}, ${fmt(region.hi[0], 3)}] × [${fmt(region.lo[1], 3)}, ${fmt(region.hi[1], 3)}]i: ` +
    `${zeros.length} zeros${zeros.length ? ` (${zeros.map((m) => fmtC(m.z[0], m.z[1], 3)).join(", ")})` : ""}, ` +
    `${poles.length} poles${poles.length ? ` (${poles.map((m) => fmtC(m.z[0], m.z[1], 3)).join(", ")})` : ""}.`;
  const wheel = useMemo(() => {
    // conic gradients run clockwise from 3 o'clock (with `from 90deg`); arg runs anticlockwise
    const stops = Array.from({ length: 13 }, (_, k) => {
      const a = (-2 * Math.PI * k) / 12;
      const [r, g, b] = colourOf(Math.cos(a), Math.sin(a), 1);
      return `rgb(${r},${g},${b}) ${k * 30}deg`;
    });
    return `conic-gradient(from 90deg, ${stops.join(", ")})`;
  }, []);
  return (
    <Frame busy={comp.busy || sample.busy || zp.busy} error={sample.error} summary={summary}>
      {canCompile && <canvas ref={glCanvas} className="alg-canvas" aria-hidden style={{ display: useGl ? "block" : "none" }} />}
      <canvas ref={ref} className="alg-canvas" tabIndex={0} onKeyDown={onKey} aria-label={summary} role="img" />
      <div className="view-legend alg-legend">
        <LegendRow>
          <span style={{ width: 14, height: 14, borderRadius: "50%", background: wheel, display: "inline-block" }} aria-hidden />
          arg <i className="math">{name}</i>
        </LegendRow>
        <LegendRow>
          <Swatch kind="ring" colour="#f4f1ea" fill="#0b0c0f" /> zero
        </LegendRow>
        <LegendRow>
          <Swatch kind="cross" colour="#f4f1ea" /> pole
        </LegendRow>
        {!useGl && sample.data && <span className="faint">sampled</span>}
      </div>
    </Frame>
  );
}
