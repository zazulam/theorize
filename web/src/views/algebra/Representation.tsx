// A representation ρ (`rep.character`): its decomposition into irreducibles as the
// headline (ρ ≅ χ₁ ⊕ χ₄, 4 = 1 + 3), its character χ_ρ as a highlighted row under the
// group's character table, and the multiplicities ⟨χ_ρ, χᵢ⟩ as bars. Warns when the
// matrices don't define a homomorphism or the multiplicities aren't integers.

import { useMemo, useRef } from "react";
import { katexHtml } from "../../editor/math";
import { useQuery } from "../../engine/query";
import type { SelectedItem, ViewProps } from "../types";
import { Legend, ToolStrip, ViewFrame } from "../dynamics/ui";
import { fmt } from "../dynamics/lib";
import { Choice, Sep, Toggles, useBottom } from "../ml/ui";
import { sci, asInt, charNameLatex, charNameText, cx, cxText, inner, parseTable, type CharTable, type Cx } from "./characters";
import { characterItem, colourLegend, IndicatorLegend, methodLine } from "./CharacterTable";
import { CharTableGrid } from "./CharTableGrid";
import "../ml/ml.css";
import "./symmetry.css";

interface RepData {
  degree: number;
  order: number;
  homomorphism: boolean;
  homError: number;
  character: Cx[];
  mult: Cx[];
  decomposition: string | null;
  integral: boolean;
  table: CharTable | null;
}

function parse(d: Record<string, unknown>): RepData {
  const table = parseTable(d.table as Record<string, unknown>);
  return {
    degree: Number(d.degree ?? 0),
    order: Number(d.order ?? table?.order ?? 0),
    homomorphism: d.homomorphism !== false,
    homError: Number(d.hom_error ?? 0),
    character: ((d.character as unknown[]) ?? []).map(cx),
    mult: ((d.multiplicities as unknown[]) ?? []).map(cx),
    decomposition: typeof d.decomposition === "string" ? d.decomposition : null,
    integral: d.integral !== false,
    table,
  };
}

export function RepresentationView(p: ViewProps) {
  const { state, setState, source, object, select, setCursor } = p;
  const colour = state.colour === true;
  const numeric = state.numeric === true;
  const q = useQuery<RepData>(source, "rep.character", {}, {}, (a) => parse(a.payload ?? {}));
  const R = q.data;
  const T = R?.table ?? null;
  const n = T?.characters.length ?? 0;
  const sel = state.row === "rho" ? "rho" : typeof state.row === "number" && state.row < n ? state.row : null;
  const selCol = typeof state.col === "number" && state.col < (T?.classes.length ?? 0) ? state.col : null;
  const headRef = useRef<HTMLDivElement>(null);
  const top = Math.max(96, useBottom(headRef, 0) + 10);

  // integer multiplicities (when they are), and the decomposition built from them
  const ints = useMemo(() => R?.mult.map((m) => (Math.abs(m.im) < 1e-6 ? asInt(m.re) : null)) ?? [], [R]);
  const integral = !!R && R.integral && ints.every((m) => m !== null && m >= 0);
  const terms = useMemo(() => {
    if (!R || !T || !integral) return [];
    return T.characters.map((ch, i) => ({ i, m: ints[i] ?? 0, ch })).filter((x) => x.m > 0);
  }, [R, T, integral, ints]);
  const maxM = Math.max(1, ...(R?.mult.map((m) => Math.abs(m.re)) ?? [1]));
  const irreducible = integral && terms.length === 1 && terms[0].m === 1;
  const lit = useMemo(() => new Set(terms.map((t) => t.i)), [terms]);

  const decompLatex = terms.length ? terms.map((t) => (t.m > 1 ? `${t.m}\\,` : "") + charNameLatex(t.ch.name)).join(" \\oplus ") : "";
  const degreeEq = terms.length ? `${R!.degree} = ${terms.map((t) => (t.m > 1 ? `${t.m}·${t.ch.degree}` : String(t.ch.degree))).join(" + ")}` : "";
  const degreeOk = terms.length ? Math.abs(terms.reduce((a, t) => a + t.m * t.ch.degree, 0) - (R?.degree ?? 0)) < 1e-9 : false;

  const rhoItem = (): SelectedItem | null => {
    if (!R || !T) return null;
    const nn = inner(T, R.character, R.character);
    return {
      kind: "representation",
      title: `Representation ${object.name} (degree ${R.degree})`,
      facts: [
        { label: "degree", value: String(R.degree) },
        { label: "group order", value: String(R.order) },
        { label: "homomorphism", value: R.homomorphism ? "yes" : "no" },
        { label: "homomorphism error", value: fmt(R.homError, 3), approx: true },
        { label: "decomposition", value: terms.length ? terms.map((t) => (t.m > 1 ? `${t.m}` : "") + charNameText(t.ch.name)).join(" ⊕ ") : "none (multiplicities not integral)" },
        { label: "⟨χ_ρ, χ_ρ⟩ (= Σ mᵢ²)", value: cxText(nn, 6), approx: true },
        { label: "irreducible", value: irreducible ? "yes" : "no" },
        { label: "χ_ρ", value: R.character.map((v) => cxText(v, 4)).join(", "), approx: true },
      ],
      data: { representation: object.name },
    };
  };
  const pickRow = (i: number | "rho" | null) => {
    setState({ row: i, col: null });
    if (i === null || !T || !R) return select(null);
    if (i === "rho") return select(rhoItem());
    const m = R.mult[i];
    select(characterItem(T, i, [{ label: "multiplicity ⟨χ_ρ, χ⟩ in ρ", value: cxText(m, 6), approx: ints[i] === null || Math.abs(m.re - (ints[i] ?? 0)) > 1e-12 }]));
  };
  const step = (d: number) => {
    if (!T) return;
    const order: (number | "rho")[] = [...T.characters.map((_, i) => i), "rho"];
    const cur = sel === null ? -1 : order.indexOf(sel);
    const next = cur < 0 ? (d > 0 ? 0 : order.length - 1) : Math.max(0, Math.min(order.length - 1, cur + d));
    pickRow(order[next]);
  };

  const hasNeg = !!R?.mult.some((m) => m.re < -1e-6);
  const multCell = (i: number) => {
    if (!R) return null;
    const m = R.mult[i] ?? { re: 0, im: 0 };
    const k = ints[i];
    const exact = k !== null;
    const v = m.re;
    const frac = Math.min(1, Math.abs(v) / maxM);
    const zero = exact && k === 0;
    return (
      <span className={"mult" + (zero ? " none" : "")} title={`⟨χ_ρ, ${charNameText(T!.characters[i].name)}⟩ = ${cxText(m, 8)}`}>
        <span className="bar">
          {!zero && <i className={v < 0 ? "neg" : exact ? "" : "frac"} style={v < 0 ? { right: "50%", width: `${50 * frac}%` } : { left: hasNeg ? "50%" : 0, width: `${(hasNeg ? 50 : 100) * frac}%` }} />}
          {hasNeg && <span className="zero" style={{ left: "50%" }} />}
        </span>
        <b>{exact ? String(k) : `≈ ${cxText(m, 3)}`}</b>
      </span>
    );
  };

  const summary =
    R && T
      ? `Representation ${object.name} of degree ${R.degree} of a group of order ${R.order}: ${terms.length ? "decomposes as " + terms.map((t) => (t.m > 1 ? `${t.m} ` : "") + charNameText(t.ch.name)).join(" plus ") : "multiplicities are not integers"}${R.homomorphism ? "" : "; the matrices do not define a homomorphism"}.`
      : `Representation ${object.name}: computing.`;

  return (
    <ViewFrame
      busy={q.busy}
      error={q.error}
      label={summary}
      keys={{
        c: () => setState({ colour: !colour }),
        n: () => setState({ numeric: !numeric }),
        arrowdown: () => step(1),
        arrowup: () => step(-1),
        r: () => pickRow("rho"),
        escape: () => pickRow(null),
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
      <div ref={headRef} className="sym-headbox">
        {R && T && (
          <>
            <div className={"sym-head" + (terms.length ? "" : " bad")}>
              {terms.length ? (
                <div className="big" dangerouslySetInnerHTML={{ __html: katexHtml(`\\rho \\;\\cong\\; ${decompLatex}`, false) }} />
              ) : (
                <div className="big">no decomposition into irreducibles</div>
              )}
              <div className="sub">
                {terms.length > 0 && (
                  <span title="The degree is the sum of the constituents' degrees, with multiplicity">
                    dim {degreeEq} <span className={degreeOk ? "ok" : "bad"}>{degreeOk ? "✓" : "✗"}</span>
                    {irreducible && " · irreducible"}
                    {" · "}
                  </span>
                )}
                <span title="Largest error of ρ(g)ρ(h) = ρ(gh) over the group">
                  homomorphism <span className={R.homomorphism ? "ok" : "bad"}>{R.homomorphism ? "✓" : "✗"}</span> <span className="faint">(error {sci(R.homError)})</span>
                </span>
                {" · "}
                <span title="The multiplicities ⟨χ_ρ, χᵢ⟩ are non-negative integers">
                  multiplicities <span className={integral ? "ok" : "bad"}>{integral ? "integral ✓" : "not integral ✗"}</span>
                </span>
              </div>
            </div>
            {(!R.homomorphism || !integral) && (
              <div className={"sym-warn" + (R.homomorphism ? " soft" : "")}>
                {!R.homomorphism ? (
                  <>
                    <b>Not a homomorphism:</b> the matrices break the group's relations (error {sci(R.homError, 3)}), so χ_ρ is not a character and the multiplicities mean nothing.
                  </>
                ) : (
                  <>
                    <b>Multiplicities not integral:</b> χ_ρ is not a sum of irreducible characters. Check the matrices.
                  </>
                )}
              </div>
            )}
          </>
        )}
      </div>
      {R && T && (
        <CharTableGrid
          table={T}
          colour={colour}
          numeric={numeric}
          selRow={typeof sel === "number" ? sel : null}
          selCol={selCol}
          onRow={(i) => pickRow(i === sel ? null : i)}
          onCol={(k) => setState({ col: k === selCol ? null : k })}
          lit={lit}
          extraRows={[
            {
              key: "rho",
              nameHtml: katexHtml("\\chi_\\rho", false),
              label: "χ_ρ",
              title: `χ_ρ: the character of ${object.name} (trace of ρ(g))`,
              values: R.character,
              selected: sel === "rho",
              onClick: () => pickRow(sel === "rho" ? null : "rho"),
              extra: <span className="mult" style={{ color: "var(--accent)" }} title="Σ mᵢ χᵢ(1): the degrees of the constituents add up to dim ρ">Σ = {terms.reduce((a, t) => a + t.m * t.ch.degree, 0) || "—"}</span>,
            },
          ]}
          extraCol={{ header: <span dangerouslySetInnerHTML={{ __html: katexHtml("m_i", false) }} />, title: "Multiplicity mᵢ = ⟨χ_ρ, χᵢ⟩ of each irreducible in ρ", cell: multCell }}
          setCursor={setCursor}
          top={top}
          bottom={30}
        />
      )}
      {T && (
        <div className="ml-method" title={T.method}>
          {methodLine(T)} · χ_ρ by traces of the matrices
        </div>
      )}
      <div className="ml-legend-top">
        <Legend items={colourLegend(T, colour)} extra={<IndicatorLegend t={T} />} />
      </div>
      {!R && !q.error && <div className="view-empty">Computing the character of {object.name}…</div>}
    </ViewFrame>
  );
}
