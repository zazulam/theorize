// Parameters of the active scratchpad (product design §6.4): sliders with a value field
// and ▷ play (bounce); integer steppers; ⋯ menu with reset and sweep.

import { Pause, Play } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Param } from "../schema/generated/ts/Param";
import { fmtParam, setParam, useApp } from "../engine/store";
import { Sweep } from "./Sweep";
import "./params.css";

export function Params() {
  const doc = useApp((s) => (s.active ? s.open[s.active] : undefined));
  const params = doc ? Object.values(doc.params).sort((a, b) => a.name.localeCompare(b.name)) : [];
  const [sweep, setSweep] = useState<Param | null>(null);
  return (
    <div className="params">
      <div className="section-label">Parameters</div>
      {params.length === 0 && <div className="faint small">Params your code declares appear here.</div>}
      {params.map((p) => (
        <ParamRow key={p.id} p={p} onSweep={() => setSweep(p)} />
      ))}
      {sweep && doc && <Sweep param={sweep} doc={doc.doc.id} onClose={() => setSweep(null)} />}
    </div>
  );
}

const GREEK: Record<string, string> = { alpha: "α", beta: "β", gamma: "γ", delta: "δ", epsilon: "ε", eta: "η", theta: "θ", kappa: "κ", lambda: "λ", lam: "λ", mu: "μ", nu: "ν", xi: "ξ", rho: "ρ", sigma: "σ", tau: "τ", phi: "φ", omega: "ω" };
export const pretty = (n: string) => GREEK[n] ?? n;

function ParamRow({ p, onSweep }: { p: Param; onSweep(): void }) {
  const d = p.domain as { kind: string; lo?: number; hi?: number; scale?: string };
  const lo = d.lo ?? 0;
  const hi = d.hi ?? 1;
  const log = d.scale === "log";
  const int = d.kind === "integers";
  const v = typeof p.value === "number" ? p.value : 0;
  const toPos = (x: number) => (log ? Math.log(x / lo) / Math.log(hi / lo) : (x - lo) / (hi - lo));
  const fromPos = (t: number) => {
    const x = log ? lo * Math.pow(hi / lo, t) : lo + t * (hi - lo);
    return int ? Math.round(x) : x;
  };
  const [playing, setPlaying] = useState(false);
  const dir = useRef(1);
  const pos = useRef(toPos(v));
  pos.current = toPos(v);
  useEffect(() => {
    if (!playing) return;
    let raf = 0;
    let last = performance.now();
    const tick = (now: number) => {
      const dt = (now - last) / 1000;
      last = now;
      let t = pos.current + dir.current * dt * 0.15; // ~7 s end to end
      if (t > 1) [t, dir.current] = [1, -1];
      if (t < 0) [t, dir.current] = [0, 1];
      pos.current = t;
      setParam(p.id, fromPos(t));
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [playing]); // eslint-disable-line react-hooks/exhaustive-deps
  const [text, setText] = useState<string | null>(null);
  const menu = useRef<HTMLDetailsElement>(null);
  const closeMenu = () => menu.current?.removeAttribute("open");
  return (
    <div className="param" data-param={p.name}>
      <span className="param-name math" title={p.from ? `${p.name}, from ${p.from}` : p.name}>
        {pretty(p.name)}
      </span>
      <input
        type="range"
        className="slider"
        aria-label={p.name}
        min={0}
        max={1}
        step={int ? 1 / Math.max(1, hi - lo) : 0.001}
        value={toPos(v)}
        onChange={(e) => setParam(p.id, fromPos(Number(e.target.value)))}
      />
      <input
        className="field param-value mono"
        value={text ?? fmtParam(p.value)}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => setText(null)}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            const x = Number(text);
            if (Number.isFinite(x) && x >= lo && x <= hi) setParam(p.id, int ? Math.round(x) : x);
            setText(null);
          }
        }}
        aria-label={`${p.name} value`}
      />
      <button className="icon-btn" title={playing ? "Pause" : "Animate"} onClick={() => setPlaying((x) => !x)}>
        {playing ? <Pause size={13} /> : <Play size={13} />}
      </button>
      <details className="param-menu" ref={menu}>
        <summary className="icon-btn" title="More">
          ⋯
        </summary>
        <div className="menu card">
          <button onClick={() => { closeMenu(); setParam(p.id, p.default); }}>
            {p.from ? `Reset to library value (${fmtParam(p.default)})` : `Reset to ${fmtParam(p.default)}`}
          </button>
          <button onClick={() => { closeMenu(); onSweep(); }}>Sweep…</button>
          <div className="faint small">
            range [{lo}, {hi}]
            {log ? " · log" : ""}
            {int ? " · integers" : ""}
          </div>
        </div>
      </details>
      {p.from && (
        <div className="param-from faint" title="This scratchpad's own copy: moving it changes nothing elsewhere">
          from {p.from}
        </div>
      )}
    </div>
  );
}
