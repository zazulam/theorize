// Inspector (product design §6.6): the selected item, or the active object; exact facts
// plain, numeric facts with ≈.

import katex from "katex";
import type { Fact } from "../schema/generated/ts/Fact";
import type { ObjectRecord } from "../schema/generated/ts/ObjectRecord";
import { useApp } from "../engine/store";
import { FAMILY_GLYPH } from "../explorer/glyphs";
import "./inspector.css";

export function Inspector() {
  const sel = useApp((s) => s.selection);
  const doc = useApp((s) => (s.active ? s.open[s.active] : undefined));
  const views = useApp((s) => s.views);
  const activeView = useApp((s) => s.activeView);
  let obj: ObjectRecord | undefined;
  if (sel) obj = useApp.getState().open[sel.doc]?.objects[sel.oid];
  if (!obj && doc) {
    const v = views.find((x) => x.id === activeView && x.doc === doc.doc.id);
    obj = v ? Object.values(doc.objects).find((o) => o.names.includes(v.name)) : undefined;
  }
  return (
    <div className="inspector">
      <div className="section-label">
        Inspector <span className="faint" style={{ textTransform: "none", letterSpacing: 0, fontWeight: 400 }}>· exact · numeric shown with ≈</span>
      </div>
      {!obj && <div className="faint small">Select something in a view, or click an object.</div>}
      {sel?.item && obj && (
        <div className="insp-card card">
          <div className="insp-title math">
            {sel.item.title}
            {!new RegExp(`\\b${obj.names[0]}\\b`).test(sel.item.title) && (
              <>
                {" "}
                <span className="faint">of</span> <i>{obj.names[0]}</i>
              </>
            )}
          </div>
          <dl className="facts">
            {sel.item.facts.map((f) => (
              <FactRow key={f.label} label={f.label} value={f.value} approx={f.approx} />
            ))}
          </dl>
        </div>
      )}
      {obj && <ObjectCard o={obj} />}
    </div>
  );
}

function ObjectCard({ o }: { o: ObjectRecord }) {
  const glyph = FAMILY_GLYPH(o.type.name);
  return (
    <div className="insp-card card">
      <div className="insp-title">
        <span className="glyph">{glyph}</span> <i className="math">{o.names[0]}</i> <span className="muted">{o.type.name}</span>
      </div>
      <div className="muted small">{o.summary}</div>
      <dl className="facts">
        {o.facts.map((f) => (
          <FactRow key={f.key} label={f.label} value={factText(f)} approx={f.confidence !== "exact"} latex={f.key === "formula" ? String(f.value) : f.latex} tol={f.tol} />
        ))}
      </dl>
      <div className="faint small">
        {o.backend} · version {o.version}
        {o.deps.length > 0 && ` · depends on ${o.deps.length}`}
      </div>
    </div>
  );
}

export function factText(f: Fact): string {
  const v = f.value;
  if (typeof v === "string") return v;
  if (typeof v === "number") return Number.isInteger(v) ? String(v) : v.toPrecision(6).replace(/\.?0+$/, "");
  if (typeof v === "boolean") return v ? "yes" : "no";
  return JSON.stringify(v);
}

export function FactRow({ label, value, approx, latex, tol }: { label: string; value: string; approx?: boolean; latex?: string | null; tol?: number | null }) {
  let html: string | null = null;
  if (latex) {
    try {
      html = katex.renderToString(latex, { throwOnError: true, displayMode: false });
    } catch {
      html = null;
    }
  }
  return (
    <>
      <dt>{label}</dt>
      <dd className={html ? "" : "mono"} title={approx && tol ? `± ${tol}` : undefined}>
        {approx && !html && <span className="faint">≈ </span>}
        {html ? <span dangerouslySetInnerHTML={{ __html: html }} /> : value}
      </dd>
    </>
  );
}
