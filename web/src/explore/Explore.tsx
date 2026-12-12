// Explore mode (product design §6.10, F7): the v1 modules as views with a formula box
// and presets, computed by the WebAssembly runtime; no workspace, no Python.
// "Open as scratchpad" writes the equivalent `th` cell and an embedded view.

import { ArrowLeft, FileDown } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { ViewHost } from "../views/ViewHost";
import type { SelectedItem } from "../views/types";
import { viewKind } from "../views/registry";
import { FactRow, factText } from "../inspector/Inspector";
import { NativeSession, type WasmRun } from "./wasm";
import "./explore.css";

interface Preset {
  title: string;
  src: string;
}
interface Module {
  id: string;
  title: string;
  glyph: string;
  /** The object the view shows, and the view kinds to offer. */
  name: string;
  kinds: string[];
  presets: Preset[];
}

export const MODULES: Module[] = [
  {
    id: "complex",
    title: "Complex plane",
    glyph: "ℂ",
    name: "f",
    kinds: ["domain-colouring"],
    presets: [
      { title: "Möbius-like", src: "f(z) = (z^2 - 1)/(z^2 + 1)" },
      { title: "Roots of unity", src: "f(z) = z^3 - 1" },
      { title: "Essential singularity", src: "f(z) = exp(1/z)" },
      { title: "sinc", src: "f(z) = sin(z)/z" },
    ],
  },
  {
    id: "phase",
    title: "Phase plane",
    glyph: "⌁",
    name: "F",
    kinds: ["phase"],
    presets: [
      { title: "Hopf normal form", src: "mu = param(0.3, -1, 1)\nF(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))" },
      { title: "Van der Pol", src: "mu = param(1, 0, 4)\nF(x, y) = (y, mu*(1 - x^2)*y - x)" },
      { title: "Damped pendulum", src: "b = param(0.25, 0, 2)\nF(x, y) = (y, -sin(x) - b*y)" },
      { title: "Lotka–Volterra", src: "a = param(1, 0.1, 2)\nF(x, y) = (a*x - x*y, x*y - y)" },
    ],
  },
  {
    id: "matrix",
    title: "Matrix",
    glyph: "▦",
    name: "A",
    kinds: ["linear-map", "matrix"],
    presets: [
      { title: "Shear", src: "A = mat(1, 1; 0, 1)" },
      { title: "Rotation and scale", src: "t = param(0.5, -3.1416, 3.1416)\ns = param(1.2, 0.2, 2)\nA = mat(s*cos(t), -s*sin(t); s*sin(t), s*cos(t))" },
      { title: "Symmetric", src: "A = mat(2, 1; 1, 3)" },
      { title: "Singular", src: "A = mat(1, 2; 2, 4)" },
    ],
  },
  {
    id: "surface",
    title: "Surface",
    glyph: "⛰",
    name: "f",
    kinds: ["contour", "surface"],
    presets: [
      { title: "Double well", src: "a = param(1, -2, 2)\nf(x, y) = x^4 + y^4 - a*(x^2 + y^2)" },
      { title: "Saddle", src: "f(x, y) = x^2 - y^2" },
      { title: "Egg crate", src: "f(x, y) = sin(x) * cos(y)" },
      { title: "Rosenbrock", src: "f(x, y) = (1 - x)^2 + 10*(y - x^2)^2" },
    ],
  },
  {
    id: "group",
    title: "Group",
    glyph: "✳",
    name: "G",
    kinds: ["cayley", "table", "lattice"],
    presets: [
      { title: "Dihedral D₄", src: "G = D(4)" },
      { title: "Symmetric S₄", src: "G = S(4)" },
      { title: "Quaternions Q₈", src: "G = Q8" },
      { title: "ℤ₆ × ℤ₂", src: "G = Z(6) × Z(2)" },
    ],
  },
  {
    id: "ring",
    title: "Ring",
    glyph: "◇",
    name: "R",
    kinds: ["table"],
    presets: [
      { title: "ℤ/12", src: "R = Zmod(12)" },
      { title: "ℤ/7 (a field)", src: "R = Zmod(7)" },
      { title: "GF(9)", src: "R = GF(9)" },
    ],
  },
];

export interface ExploreProps {
  onBack?(): void;
  /** When a workspace is open: write a scratchpad with this cell and view. */
  onOpenAsScratchpad?(x: { title: string; src: string; name: string; kind: string; state: Record<string, unknown> }): void;
}

export function Explore({ onBack, onOpenAsScratchpad }: ExploreProps) {
  const [mod, setMod] = useState<Module>(MODULES[1]);
  const [src, setSrc] = useState(mod.presets[0].src);
  const [kind, setKind] = useState(mod.kinds[0]);
  const [sess, setSess] = useState<NativeSession | null>(null);
  const [run, setRun] = useState<WasmRun | null>(null);
  const [state, setState] = useState<Record<string, unknown>>({});
  const [sel, setSel] = useState<SelectedItem | null>(null);
  const [cursor, setCursor] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  useEffect(() => {
    NativeSession.create()
      .then(setSess)
      .catch((e: Error) => setLoadError(`The maths engine for Explore didn't load (${e.message}).`));
  }, []);
  useEffect(() => {
    if (!sess) return;
    const t = setTimeout(() => setRun(sess.run(src)), 120);
    return () => clearTimeout(t);
  }, [sess, src]);
  const pick = (m: Module, p: Preset) => {
    setMod(m);
    setKind(m.kinds[0]);
    setSrc(p.src);
    setState({});
    setSel(null);
  };
  const obj = run?.objects.find((o) => o.name === mod.name) ?? run?.objects[run.objects.length - 1];
  const source = useMemo(() => (sess && run && obj ? sess.source(obj.name) : null), [sess, run, obj?.name]); // eslint-disable-line react-hooks/exhaustive-deps
  const kinds = obj ? obj.views.filter((k) => viewKind(k)) : mod.kinds;
  const shownKind = kinds.includes(kind) ? kind : (kinds[0] ?? kind);
  return (
    <div className="explore">
      <header className="titlebar" data-tauri-drag-region>
        <div className="traffic-space" data-tauri-drag-region />
        {onBack && (
          <button className="icon-btn" onClick={onBack} title="Back">
            <ArrowLeft size={15} />
          </button>
        )}
        <span className="ws-name">Explore</span>
        <span className="faint">· no code, no Python: the engine’s maths in the page</span>
        <span className="grow" data-tauri-drag-region />
        {onOpenAsScratchpad && obj && (
          <button className="btn primary" onClick={() => onOpenAsScratchpad({ title: mod.title, src, name: obj.name, kind: shownKind, state })}>
            <FileDown size={13} /> Open as scratchpad
          </button>
        )}
      </header>
      <div className="explore-main">
        <nav className="explore-modules" aria-label="Modules">
          {MODULES.map((m) => (
            <div key={m.id} className="explore-module">
              <div className={`explore-mod-title ${m.id === mod.id ? "on" : ""}`}>
                <span className="glyph">{m.glyph}</span> {m.title}
              </div>
              {m.presets.map((p) => (
                <button key={p.title} className={`ex-row indent ${src === p.src ? "on" : ""}`} onClick={() => pick(m, p)}>
                  {p.title}
                </button>
              ))}
            </div>
          ))}
        </nav>
        <section className="explore-work">
          <div className="explore-formula card">
            <textarea className="mono" spellCheck={false} value={src} onChange={(e) => setSrc(e.target.value)} aria-label="Formula" rows={Math.max(2, src.split("\n").length)} />
            {loadError ? <div className="fail small">{loadError}</div> : !sess ? <div className="faint small">Loading the maths engine…</div> : run?.error ? <div className="fail small">{run.error.message}</div> : <div className="faint small">{obj ? obj.summary : "Define something, e.g. f(z) = z^2 - 1"}</div>}
          </div>
          {run && run.params.length > 0 && (
            <div className="explore-params">
              {run.params.map((p) => (
                <label key={p.name} className="param">
                  <span className="param-name math">{p.name}</span>
                  <input
                    className="slider"
                    type="range"
                    min={p.domain.lo}
                    max={p.domain.hi}
                    step={((p.domain.hi ?? 1) - (p.domain.lo ?? 0)) / 400}
                    value={p.value}
                    onChange={(e) => sess && setRun(sess.setParam(p.name, Number(e.target.value)))}
                  />
                  <span className="mono">{p.value.toFixed(3)}</span>
                </label>
              ))}
            </div>
          )}
          <div className="explore-view">
            <ViewHost
              kind={shownKind}
              name={obj?.name ?? mod.name}
              object={obj}
              source={source}
              state={state}
              setState={(p) => setState((x) => ({ ...x, ...p }))}
              select={setSel}
              setCursor={setCursor}
              actions={
                kinds.length > 1 ? (
                  <div className="seg">
                    {kinds.map((k) => (
                      <button key={k} className={k === shownKind ? "on" : ""} onClick={() => setKind(k)}>
                        {viewKind(k)?.title ?? k}
                      </button>
                    ))}
                  </div>
                ) : null
              }
            />
          </div>
        </section>
        <aside className="explore-side">
          <div className="section-label">Inspector</div>
          {sel && (
            <div className="insp-card card">
              <div className="insp-title math">{sel.title}</div>
              <dl className="facts">
                {sel.facts.map((f) => (
                  <FactPair key={f.label} label={f.label} value={f.value} approx={f.approx} />
                ))}
              </dl>
            </div>
          )}
          {obj && (
            <div className="insp-card card">
              <div className="insp-title">
                <i className="math">{obj.name}</i> <span className="muted">{obj.type.name}</span>
              </div>
              <dl className="facts">
                {obj.facts.map((f) => (
                  <FactRow key={f.key} label={f.label} value={factText(f)} approx={f.confidence !== "exact"} latex={f.key === "formula" ? String(f.value) : f.latex} tol={f.tol} />
                ))}
              </dl>
            </div>
          )}
          {run && run.checks.length > 0 && (
            <div className="insp-card card">
              {run.checks.map((c) => (
                <div key={c.label} className={c.status === "pass" ? "pass" : c.status === "unmet" ? "faint" : "fail"}>
                  {c.status === "pass" ? "✓" : c.status === "unmet" ? "–" : "✗"} {c.label}
                </div>
              ))}
            </div>
          )}
          <div className="mono faint small">{cursor ?? ""}</div>
        </aside>
      </div>
    </div>
  );
}

function FactPair({ label, value, approx }: { label: string; value: string; approx?: boolean }) {
  return (
    <>
      <dt>{label}</dt>
      <dd className="mono">
        {approx && <span className="faint">≈ </span>}
        {value}
      </dd>
    </>
  );
}

/** The scratchpad text "Open as scratchpad" writes. */
export function scratchpadFor(x: { title: string; src: string; name: string; kind: string; state: Record<string, unknown> }): string {
  const state = Object.entries(x.state)
    .filter(([k, v]) => v !== undefined && k !== "selection")
    .map(([k, v]) => `${k}: ${JSON.stringify(v)}`)
    .join("\n");
  return `# ${x.title}\n\nFrom Explore.\n\n\`\`\`th\n${x.src}\n\`\`\`\n\n::: view {of="${x.name}" kind="${x.kind}" height=360}\n${state ? `${state}\n` : ""}:::\n`;
}
