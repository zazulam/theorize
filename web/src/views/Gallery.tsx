// `?gallery` (and `?gallery=<kind>`): every view kind on sample objects, computed by the
// WebAssembly runtime, no engine needed. For developing views and for screenshot tests.

import { useEffect, useMemo, useState } from "react";
import { NativeSession, type WasmRun } from "../explore/wasm";
import { viewKinds } from "./registry";
import { ViewHost } from "./ViewHost";
import type { SelectedItem } from "./types";

/** Sample objects, one per view kind (name, kind, th source). */
export const SAMPLES: { name: string; kind: string; src: string }[] = [
  { name: "F", kind: "phase", src: "mu = param(0.3, -1, 1)\nF(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))" },
  { name: "f", kind: "plot", src: "a = param(1, 0.1, 3)\nf(x) = sin(a*x) * exp(-x^2/8)" },
  { name: "h", kind: "contour", src: "a = param(1, -2, 2)\nh(x, y) = x^4 + y^4 - a*(x^2 + y^2)" },
  { name: "g", kind: "domain-colouring", src: "g(z) = (z^2 - 1)/(z^2 + 1)" },
  { name: "c", kind: "curve", src: "c(t) = (cos(3t), sin(2t))" },
  { name: "m", kind: "cobweb", src: "r = param(3.7, 2.5, 4)\nm(x) := r*x*(1 - x)" },
  { name: "A", kind: "linear-map", src: "A = mat(1, 2; 0.5, 1.5)" },
  { name: "B", kind: "matrix", src: "B = mat(4, 1, 0; 1, 3, 1; 0, 1, 2)" },
  { name: "G", kind: "cayley", src: "G = D(4)" },
  { name: "S", kind: "table", src: "S = S(3)" },
  { name: "L", kind: "lattice", src: "L = S(4)" },
  { name: "R", kind: "table", src: "R = Zmod(12)" },
  { name: "X", kind: "character-table", src: "X = S(4)" },
  { name: "Y", kind: "character-table", src: "Y = Z(6)" },
  { name: "q", kind: "surface", src: "q(x, y) = sin(x) * cos(y)" },
  { name: "o", kind: "orbit", src: "o(x) := 3.5*x*(1 - x)" },
  { name: "M", kind: "spectrum", src: "M = mat(2, 1, 0, 0; 1, 2, 1, 0; 0, 1, 2, 1; 0, 0, 1, 2)" },
  { name: "W", kind: "spectrum", src: "W = randn(1500, 300)" },
  { name: "H", kind: "spectrum", src: "H = goe(400)" },
  { name: "P", kind: "projection", src: "P = randn(400, 30)" },
];

function Sample({ s }: { s: (typeof SAMPLES)[number] }) {
  const [sess, setSess] = useState<NativeSession | null>(null);
  const [run, setRun] = useState<WasmRun | null>(null);
  const [state, setState] = useState<Record<string, unknown>>({});
  const [sel, setSel] = useState<SelectedItem | null>(null);
  const [cursor, setCursor] = useState<string | null>(null);
  useEffect(() => {
    void NativeSession.create().then((x) => {
      setRun(x.run(s.src));
      setSess(x);
    });
  }, [s.src]);
  const obj = run?.objects.find((o) => o.name === s.name);
  const source = useMemo(() => (sess && run ? sess.source(s.name) : null), [sess, run, s.name]);
  return (
    <div className="gallery-item" data-sample={s.name} data-kind={s.kind}>
      <div style={{ height: 380 }}>
        <ViewHost
          kind={s.kind}
          name={s.name}
          object={obj}
          source={source}
          state={state}
          setState={(p) => setState((x) => ({ ...x, ...p }))}
          select={setSel}
          setCursor={setCursor}
        />
      </div>
      <div className="gallery-meta mono">
        {run?.params.map((p) => (
          <label key={p.name}>
            {p.name}{" "}
            <input
              type="range"
              min={p.domain.lo}
              max={p.domain.hi}
              step={((p.domain.hi ?? 1) - (p.domain.lo ?? 0)) / 200}
              value={p.value}
              onChange={(e) => sess && setRun(sess.setParam(p.name, Number(e.target.value)))}
            />{" "}
            {p.value.toFixed(3)}
          </label>
        ))}
        <span className="faint">{cursor ?? ""}</span>
        {sel && (
          <span>
            selected <b>{sel.title}</b>: {sel.facts.map((f) => `${f.label} ${f.approx ? "≈" : "="} ${f.value}`).join("; ")}
          </span>
        )}
        {run?.error && <span className="fail">{run.error.message}</span>}
      </div>
    </div>
  );
}

export function Gallery() {
  const only = new URLSearchParams(location.search).get("gallery");
  const registered = new Set(viewKinds().map((v) => v.kind));
  const list = SAMPLES.filter((s) => (!only || only === s.kind || only === s.name) && registered.has(s.kind));
  return (
    <div className="gallery">
      <h1 className="math">View gallery</h1>
      <p className="muted">
        Registered: {[...registered].join(", ") || "none yet"}. Missing samples: {SAMPLES.filter((s) => !registered.has(s.kind)).map((s) => s.kind).join(", ") || "none"}.
      </p>
      <div className="gallery-grid">
        {list.map((s) => (
          <Sample key={s.name} s={s} />
        ))}
      </div>
    </div>
  );
}
