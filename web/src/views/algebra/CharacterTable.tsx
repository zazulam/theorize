// The character table of a finite group (`structure.characters`): class representatives,
// sizes and element orders; one row per irreducible character with its Frobenius–Schur
// indicator; exact values typeset (KaTeX), numeric ones with ≈. Rows select characters
// (kernel, degree, indicator, faithfulness, ⟨χ,χ⟩) and columns select classes.

import { useQuery } from "../../engine/query";
import type { SelectedItem, ViewProps } from "../types";
import { Legend, ToolStrip, ViewFrame, type LegendItem } from "../dynamics/ui";
import { fmt } from "../dynamics/lib";
import { Choice, Sep, Toggles } from "../ml/ui";
import { sci, centreClasses, charNameText, cxText, heatGradient, inner, INDICATOR, parseTable, phaseGradient, type CharTable, type Character } from "./characters";
import { CharTableGrid, IndicatorGlyph } from "./CharTableGrid";
import "../ml/ml.css";
import "./symmetry.css";

/** The method line: where the table came from and how exact it is. */
export function methodLine(t: CharTable): string {
  if (t.gap) return "GAP (exact)";
  const res = t.residual > 0 ? `; orthogonality residual ${sci(t.residual)}` : "";
  if (/burnside/i.test(t.method)) return t.exact ? `Burnside, numeric, values recognised exactly${res}` : `Burnside, numeric; values without a recognised exact form shown with ≈${res}`;
  return `${t.method}${t.exact ? " (exact)" : ""}${res}`;
}

/** Σ χ(1)² = |G| as text (terms listed for small tables). */
export function degreeCheck(t: CharTable): { text: string; ok: boolean } {
  const ds = t.characters.map((c) => c.degree);
  const s = ds.reduce((a, d) => a + d * d, 0);
  const ok = Math.abs(s - t.order) < 1e-6;
  const terms = ds.length <= 8 ? ds.map((d) => String(d * d)).join(" + ") + " = " : "";
  return { text: `Σ χ(1)² = ${terms}${s} ${ok ? "=" : "≠"} |G| = ${t.order}`, ok };
}

const kernelText = (t: CharTable, ks: number[]) => {
  const order = ks.reduce((a, k) => a + (t.classes[k]?.size ?? 0), 0);
  const reps = ks.map((k) => t.classes[k]?.rep ?? "?");
  return { order, text: ks.length > 6 ? `${reps.slice(0, 6).join(", ")}, … (${ks.length} classes)` : reps.join(", ") };
};

export function characterItem(t: CharTable, i: number, extra: SelectedItem["facts"] = []): SelectedItem {
  const ch: Character = t.characters[i];
  const ker = kernelText(t, ch.kernel);
  const nn = inner(t, ch.values, ch.values);
  const Z = centreClasses(t, ch);
  const z = kernelText(t, Z);
  const faithful = ch.kernel.length <= 1;
  const vals = ch.values.map((v) => v.text ?? cxText(v));
  return {
    kind: "character",
    title: `Character ${charNameText(ch.name)} (degree ${ch.degree})`,
    facts: [
      { label: "degree χ(1)", value: String(ch.degree) },
      { label: "Frobenius–Schur indicator", value: ch.indicator === null ? "unknown" : `${ch.indicator === -1 ? "−1" : ch.indicator} (${INDICATOR[String(ch.indicator)].word})${ch.indicatorDerived ? ", from the power map" : ""}` },
      { label: "kernel", value: `{${ker.text}}, order ${ker.order}` },
      { label: "faithful", value: faithful ? "yes" : "no" },
      { label: "centre Z(χ)", value: `order ${z.order}` },
      { label: "linear", value: ch.degree === 1 ? "yes" : "no" },
      { label: "⟨χ, χ⟩", value: cxText(nn, 6), approx: Math.abs(nn.re - 1) > 1e-12 || Math.abs(nn.im) > 1e-12 },
      { label: "irreducible (⟨χ, χ⟩ = 1)", value: Math.abs(nn.re - 1) < 1e-6 && Math.abs(nn.im) < 1e-6 ? "yes" : "no" },
      { label: "values", value: vals.join(", "), approx: !t.exact },
      ...extra,
    ],
    data: { character: i, name: ch.name, kernelClasses: ch.kernel, degree: ch.degree },
  };
}

export function classItem(t: CharTable, k: number): SelectedItem {
  const c = t.classes[k];
  let col = 0;
  let realClass = true;
  for (const ch of t.characters) {
    const v = ch.values[k];
    col += v.re * v.re + v.im * v.im;
    if (Math.abs(v.im) > 1e-9) realClass = false;
  }
  return {
    kind: "conjugacy class",
    title: `Class of ${c.rep}`,
    facts: [
      { label: "representative g", value: c.rep },
      { label: "size |gᴳ|", value: String(c.size) },
      { label: "element order", value: String(c.order) },
      { label: "centraliser order |C(g)|", value: String(c.centralizer) },
      ...(c.square >= 0 ? [{ label: "g² in the class of", value: t.classes[c.square].rep }] : []),
      { label: "real class (every χ(g) real)", value: realClass ? "yes" : "no" },
      { label: "Σ |χ(g)|² (column orthogonality = |C(g)|)", value: fmt(col, 8), approx: Math.abs(col - Math.round(col)) > 1e-9 },
    ],
    data: { class: k, rep: c.rep },
  };
}

/** Indicator glyphs for the legend (as `extra`, since the swatch kinds are fixed). */
export function IndicatorLegend({ t }: { t: CharTable | null }) {
  if (!t) return null;
  const has = new Set(t.characters.map((c) => c.indicator));
  return (
    <>
      {([1, 0, -1] as const)
        .filter((nu) => has.has(nu))
        .map((nu) => (
          <span key={nu} className={"dyn-legend-item ct-ind nu" + nu} title={INDICATOR[String(nu)].long}>
            <IndicatorGlyph nu={nu} />
            <span style={{ color: "var(--muted)" }}>{INDICATOR[String(nu)].word}</span>
          </span>
        ))}
    </>
  );
}

/** The colour legend: heat for real tables, phase for complex ones. */
export function colourLegend(t: CharTable | null, colour: boolean): LegendItem[] {
  if (!t || !colour) return [];
  return [
    t.real
      ? { swatch: { kind: "ramp", gradient: heatGradient(), lo: "−χ(1)", hi: "χ(1)" }, label: "χ(g)" }
      : { swatch: { kind: "ramp", gradient: phaseGradient(), lo: "−π", hi: "π" }, label: "arg χ(g)" },
  ];
}

export function CharacterTableView(p: ViewProps) {
  const { state, setState, source, object, select, setCursor } = p;
  const colour = state.colour === true;
  const numeric = state.numeric === true;
  const q = useQuery<CharTable | null>(source, "structure.characters", {}, {}, (a) => parseTable(a.payload));
  const T = q.data;
  const n = T?.characters.length ?? 0;
  const m = T?.classes.length ?? 0;
  const selRow = typeof state.row === "number" && state.row < n ? state.row : null;
  const selCol = typeof state.col === "number" && state.col < m ? state.col : null;
  const top = 50;

  const pickRow = (i: number | null) => {
    setState({ row: i, col: null });
    select(i === null || !T ? null : characterItem(T, i));
  };
  const pickCol = (k: number | null) => {
    setState({ col: k, row: null });
    select(k === null || !T ? null : classItem(T, k));
  };
  const step = (d: number, axis: "row" | "col") => {
    if (!T) return;
    const len = axis === "row" ? n : m;
    const cur = axis === "row" ? selRow : selCol;
    const next = Math.max(0, Math.min(len - 1, cur === null ? (d > 0 ? 0 : len - 1) : cur + d));
    if (axis === "row") pickRow(next);
    else pickCol(next);
  };

  const check = T ? degreeCheck(T) : null;
  const nu = T ? [1, 0, -1].map((v) => T.characters.filter((c) => c.indicator === v).length) : [0, 0, 0];
  const summary = T
    ? `Character table of ${object.name}: order ${T.order}, ${m} classes, ${n} irreducible characters of degrees ${T.characters.map((c) => c.degree).join(", ")}. ${methodLine(T)}.`
    : `Character table of ${object.name}: computing.`;

  return (
    <ViewFrame
      busy={q.busy}
      error={q.error}
      label={summary}
      keys={{
        c: () => setState({ colour: !colour }),
        n: () => setState({ numeric: !numeric }),
        arrowdown: () => step(1, "row"),
        arrowup: () => step(-1, "row"),
        arrowright: () => step(1, "col"),
        arrowleft: () => step(-1, "col"),
        escape: () => {
          setState({ row: null, col: null });
          select(null);
        },
      }}
    >
      <ToolStrip>
        <Choice
          label="Values"
          value={numeric ? "numeric" : "exact"}
          set={(v) => setState({ numeric: v === "numeric" })}
          options={[
            { id: "exact", label: "Exact", key: "n" },
            { id: "numeric", label: "Numeric", key: "n" },
          ]}
        />
        <Sep />
        <Toggles items={[{ id: "colour", label: "Colour", key: "c", icon: "plane", on: colour, set: (v) => setState({ colour: v }) }]} />
      </ToolStrip>
      {T && (
        <CharTableGrid
          table={T}
          colour={colour}
          numeric={numeric}
          selRow={selRow}
          selCol={selCol}
          onRow={(i) => pickRow(i === selRow ? null : i)}
          onCol={(k) => pickCol(k === selCol ? null : k)}
          setCursor={setCursor}
          top={top}
          bottom={46}
        />
      )}
      {T && check && (
        <div className="sym-foot">
          <div className={check.ok ? "" : "bad"} title="The squares of the degrees add up to the group order; there are as many irreducible characters as classes">
            {check.text} {check.ok ? "✓" : "✗"} · {n} irreducibles {n === m ? "=" : "≠"} {m} classes {n === m ? "✓" : "✗"} · {nu[0]} real, {nu[1]} complex, {nu[2]} quaternionic
          </div>
          <div className="faint" title={T.method}>
            {methodLine(T)}
          </div>
        </div>
      )}
      <div className="ml-legend-top">
        <Legend items={colourLegend(T, colour)} extra={<IndicatorLegend t={T} />} />
      </div>
      {!T && !q.error && <div className="view-empty">Computing the character table of {object.name}…</div>}
    </ViewFrame>
  );
}
