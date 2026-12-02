// The character table as an HTML table (KaTeX values, sticky headers, scrolls past ~10
// classes): class representatives, sizes and element orders on top, one row per
// irreducible with its Frobenius–Schur indicator, optional extra rows (a representation's
// character) and an extra column (multiplicities). Hover lights the row and column and
// shows a card; clicks go to the caller.

import { katexHtml } from "../../editor/math";
import { useMemo, useRef, useState, type ReactNode } from "react";
import { cellColour, charNameHtml, charNameText, cxIsInt, cxText, INDICATOR, valueHtml, type CharTable, type Cx } from "./characters";
import { MathSpan } from "./ui";
import "./symmetry.css";

export interface ExtraRow {
  key: string;
  nameHtml: string;
  label: string;
  values: Cx[];
  title?: string;
  selected?: boolean;
  onClick?(): void;
  /** Shown in the extra column on this row. */
  extra?: ReactNode;
}

export interface ExtraCol {
  header: ReactNode;
  title: string;
  cell(i: number): ReactNode;
}

type Hover = { r: number | string; k: number } | null; // r: character index, -1 = header, or an extra row key; k: class (-1 = name)

/** The indicator glyph: ring (real), half disc (complex), diamond (quaternionic). */
export function IndicatorGlyph({ nu, derived }: { nu: 1 | 0 | -1 | null; derived?: boolean }) {
  const title = nu === null ? "Frobenius–Schur indicator unknown" : INDICATOR[String(nu)].long + (derived ? " (from the power map)" : "");
  return (
    <svg className="ct-glyph" width="14" height="14" viewBox="-7 -7 14 14" role="img" aria-label={title}>
      <title>{title}</title>
      {nu === 1 && <circle r="4.6" fill="none" stroke="currentColor" strokeWidth="1.5" />}
      {nu === 0 && (
        <>
          <circle r="4.6" fill="none" stroke="currentColor" strokeWidth="1.5" />
          <path d="M0 -4.6A4.6 4.6 0 0 1 0 4.6Z" fill="currentColor" />
        </>
      )}
      {nu === -1 && <path d="M0 -5.4L5.4 0L0 5.4L-5.4 0Z" fill="currentColor" />}
      {nu === null && <text y="4" textAnchor="middle" fontSize="11" fill="currentColor">?</text>}
    </svg>
  );
}

export function CharTableGrid(p: {
  table: CharTable;
  colour: boolean;
  numeric: boolean;
  selRow: number | null;
  selCol: number | null;
  onRow(i: number): void;
  onCol(k: number): void;
  /** Rows lit as part of something (e.g. constituents of a representation). */
  lit?: Set<number>;
  extraRows?: ExtraRow[];
  extraCol?: ExtraCol;
  setCursor(s: string | null): void;
  top: number;
  bottom: number;
}) {
  const { table: t, colour, numeric } = p;
  const [hover, setHover] = useState<Hover>(null);
  const [tip, setTip] = useState<{ x: number; y: number; below: boolean; lines: string[] } | null>(null);
  const wrap = useRef<HTMLDivElement>(null);
  const complex = !t.real;
  const cells = useMemo(() => t.characters.map((ch) => ch.values.map((v) => valueHtml(v, numeric))), [t, numeric]);
  const repName = (k: number) => t.classes[k]?.rep ?? "?";

  const classLines = (k: number): string[] => {
    const c = t.classes[k];
    const sq = c.square >= 0 ? ` · g² ∈ class of ${repName(c.square)}` : "";
    return [`class of ${c.rep}: ${c.size} element${c.size === 1 ? "" : "s"} of order ${c.order}`, `|C(g)| = ${c.centralizer}${sq}`];
  };
  const describe = (r: number | string, k: number): string[] => {
    if (r === -1) return classLines(k);
    if (typeof r === "string") {
      const x = p.extraRows?.find((e) => e.key === r);
      if (!x) return [];
      if (k < 0) return [x.title ?? x.label];
      const v = x.values[k];
      return [`${x.label}(${repName(k)}) ${cxIsInt(v) ? "=" : "≈"} ${cxText(v, 6)}`, ...classLines(k)];
    }
    const ch = t.characters[r];
    if (k < 0)
      return [
        `${charNameText(ch.name)}: degree ${ch.degree}`,
        ch.indicator === null ? "indicator unknown" : INDICATOR[String(ch.indicator)].long,
        ch.kernel.length <= 1 ? "faithful" : `kernel: ${ch.kernel.length} classes`,
      ];
    const v = ch.values[k];
    const exactTxt = v.text && !numeric ? v.text : null;
    const head = `${charNameText(ch.name)}(${repName(k)}) ${exactTxt || cxIsInt(v) ? "=" : "≈"} ${exactTxt ?? cxText(v, 6)}`;
    const lines = [head];
    if (exactTxt && !cxIsInt(v)) lines.push(`≈ ${cxText(v, 6)}`);
    return [...lines, ...classLines(k)];
  };

  const enter = (r: number | string, k: number, e: React.PointerEvent) => {
    setHover({ r, k });
    const lines = describe(r, k);
    p.setCursor(lines.join(" · ") || null);
    const box = wrap.current?.getBoundingClientRect();
    const cb = (e.currentTarget as HTMLElement).getBoundingClientRect();
    if (!box) return;
    const below = cb.top - box.top < 24 + 17 * lines.length;
    const x = Math.max(120, Math.min(box.width - 120, cb.left - box.left + cb.width / 2));
    setTip({ x, y: below ? cb.bottom - box.top : cb.top - box.top, below, lines });
  };
  const leave = () => {
    setHover(null);
    setTip(null);
    p.setCursor(null);
  };
  const hr = hover?.r;
  const hk = hover?.k ?? -2;

  const colCls = (k: number) => (k === hk ? " hcol" : "") + (k === p.selCol ? " scol" : "");

  const nameCell = (i: number) => {
    const ch = t.characters[i];
    return (
      <>
        <th className="ct-name" scope="row" onPointerEnter={(e) => enter(i, -1, e)} onClick={() => p.onRow(i)}>
          <span dangerouslySetInnerHTML={{ __html: charNameHtml(ch.name) }} />
        </th>
        <td className={"ct-ind nu" + String(ch.indicator)} onPointerEnter={(e) => enter(i, -1, e)} onClick={() => p.onRow(i)}>
          <IndicatorGlyph nu={ch.indicator} derived={ch.indicatorDerived} />
        </td>
      </>
    );
  };

  const head = (label: string, title: string, get: (k: number) => ReactNode, cls: string) => (
    <tr className={cls}>
      <th className="ct-rowlabel" scope="row" title={title}>
        {label}
      </th>
      <th className="ct-ind" />
      {t.classes.map((_, k) => (
        <th key={k} className={"ct-colhead" + colCls(k)} scope="col" onPointerEnter={(e) => enter(-1, k, e)} onClick={() => p.onCol(k)}>
          {get(k)}
        </th>
      ))}
      {p.extraCol && <th className="ct-extra" />}
    </tr>
  );

  return (
    <div className="ct-wrap" ref={wrap} style={{ top: p.top, bottom: p.bottom }} onPointerLeave={leave}>
      <div className="ct-scroll">
        <table className={"ct" + (colour ? " coloured" : "")}>
          <thead>
            <tr className="ct-reps">
              <th className="ct-rowlabel" scope="row">
                class
              </th>
              <th className="ct-ind" />
              {t.classes.map((c, k) => (
                <th key={k} className={"ct-colhead ct-rep" + colCls(k)} scope="col" onPointerEnter={(e) => enter(-1, k, e)} onClick={() => p.onCol(k)}>
                  <MathSpan text={c.rep} />
                </th>
              ))}
              {p.extraCol && (
                <th className="ct-extra ct-rep" title={p.extraCol.title}>
                  {p.extraCol.header}
                </th>
              )}
            </tr>
            {head("size", "Class size |gᴳ|", (k) => t.classes[k].size, "ct-meta")}
            {head("order", "Order of the class's elements (hover a column for |C(g)|)", (k) => t.classes[k].order, "ct-meta last")}
          </thead>
          <tbody>
            {t.characters.map((ch, i) => {
              const rowCls = (i === p.selRow ? " srow" : "") + (hr === i ? " hrow" : "") + (p.lit?.has(i) ? " lit" : "");
              return (
                <tr key={i} className={"ct-char" + rowCls}>
                  {nameCell(i)}
                  {ch.values.map((v, k) => (
                    <td
                      key={k}
                      className={"ct-val" + colCls(k) + (cells[i][k].approx ? " approx" : "") + (hr === i && hk === k ? " hcell" : "")}
                      style={colour ? { background: cellColour(v, ch.degree, complex) } : undefined}
                      onPointerEnter={(e) => enter(i, k, e)}
                      onClick={() => p.onRow(i)}
                    >
                      {cells[i][k].approx && <span className="ct-approx">≈</span>}
                      <span className={cells[i][k].frac ? "frac" : undefined} dangerouslySetInnerHTML={{ __html: cells[i][k].html }} />
                    </td>
                  ))}
                  {p.extraCol && <td className="ct-extra">{p.extraCol.cell(i)}</td>}
                </tr>
              );
            })}
            {p.extraRows?.map((x, j) => (
              <tr key={x.key} className={"ct-xrow" + (j === 0 ? " first" : "") + (x.selected ? " srow" : "") + (hr === x.key ? " hrow" : "")}>
                <th className="ct-name" scope="row" onPointerEnter={(e) => enter(x.key, -1, e)} onClick={x.onClick}>
                  <span dangerouslySetInnerHTML={{ __html: x.nameHtml }} />
                </th>
                <td className="ct-ind" onClick={x.onClick} />
                {x.values.map((v, k) => {
                  const exact = cxIsInt(v);
                  return (
                    <td
                      key={k}
                      className={"ct-val" + colCls(k) + (exact ? "" : " approx") + (hr === x.key && hk === k ? " hcell" : "")}
                      style={colour ? { background: cellColour(v, x.values[0]?.re || 1, complex) } : undefined}
                      onPointerEnter={(e) => enter(x.key, k, e)}
                      onClick={x.onClick}
                    >
                      {!exact && <span className="ct-approx">≈</span>}
                      {exact ? <span dangerouslySetInnerHTML={{ __html: katexHtml(cxText(v).replace("−", "-"), false) }} /> : cxText(v, 3)}
                    </td>
                  );
                })}
                {p.extraCol && <td className="ct-extra">{x.extra}</td>}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {tip && tip.lines.length > 0 && (
        <div className={"ct-tip" + (tip.below ? " below" : "")} style={{ left: tip.x, top: tip.y }}>
          {tip.lines.map((l, i) => (
            <div key={i} className={i ? "sub" : ""}>
              {l}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
