// Shared parts of the tree-ensemble view kinds (Ensemble objects from python/theorize/boost.py):
// payload types, the summary query, the header strip (tools and fact chips that wrap in
// narrow panels), the linked round / row, and the colours for signed values.

import { useRef, type ReactNode } from "react";
import { useQuery } from "../../engine/query";
import type { DataSource, ObjectMeta, SelectedItem } from "../types";
import { themeColours } from "../dynamics/lib";
import { useBottom } from "./ui";
import "./ml.css";

export interface EnsSummary {
  kind: string;
  library: string;
  task: string;
  trees: number;
  features: string[];
  classes: number;
  objective: string | null;
  learningRate: number | null;
  loss: string;
  hasData: boolean;
  hasValid: boolean;
}

export interface TreeNode {
  id: number;
  feature: number | null;
  threshold: number | null;
  op: string;
  left: number | null;
  right: number | null;
  value: number;
  cover: number | null;
  gain: number | null;
}

export interface Contrib {
  features: string[];
  x: number[];
  contributions: number[];
  bias: number;
  raw: number;
  method: string;
  space: string;
  probability?: number;
}

export function useSummary(source: DataSource) {
  return useQuery<EnsSummary>(source, "ensemble.summary", {}, {}, (a) => {
    const d = a.payload;
    return {
      kind: String(d.kind ?? "ensemble"),
      library: String(d.library ?? ""),
      task: String(d.task ?? ""),
      trees: Number(d.trees ?? 0),
      features: ((d.features ?? []) as unknown[]).map(String),
      classes: Number(d.classes ?? 1),
      objective: d.objective ?? null,
      learningRate: typeof d.learning_rate === "number" ? d.learning_rate : null,
      loss: String(d.loss ?? "loss"),
      hasData: !!d.has_data,
      hasValid: !!d.has_valid,
    };
  });
}

export function mapContrib(d: Record<string, unknown>): Contrib {
  return {
    features: ((d.features ?? []) as unknown[]).map(String),
    x: ((d.x ?? []) as unknown[]).map(Number),
    contributions: ((d.contributions ?? []) as unknown[]).map(Number),
    bias: Number(d.bias ?? 0),
    raw: Number(d.raw ?? 0),
    method: String(d.method ?? ""),
    space: String(d.space ?? "prediction"),
    probability: typeof d.probability === "number" ? d.probability : undefined,
  };
}

/** A fact of the object (from its description) by key. */
export function fact(object: ObjectMeta, key: string): unknown {
  return object.facts.find((f) => f.key === key)?.value;
}

/** An integer from view state (YAML may give strings), or the fallback. */
export function intState(v: unknown, fallback: number): number {
  const n = typeof v === "number" ? v : typeof v === "string" && v.trim() !== "" ? Number(v) : NaN;
  return Number.isFinite(n) ? Math.round(n) : fallback;
}

/** The round selected in another view of this object (the ensemble view's scrubber). */
export function linkedRound(linked: SelectedItem | null | undefined): number | null {
  const r = linked?.kind === "round" ? (linked.data as { round?: unknown } | undefined)?.round : undefined;
  return typeof r === "number" ? r : null;
}

/** The data row selected in another view of this object (the attribution view). */
export function linkedRow(linked: SelectedItem | null | undefined): number | null {
  const r = linked?.kind === "row" ? (linked.data as { row?: unknown } | undefined)?.row : undefined;
  return typeof r === "number" ? r : null;
}

/** Colour of a signed value: positive coral, negative sky. */
export function signColour(v: number): string {
  const t = themeColours();
  return v >= 0 ? t.s1 : t.s2;
}

/** Which rows contributions and paths are read from. */
export function rowSet(s: EnsSummary | null): string {
  return s?.hasValid ? "validation" : "training";
}

/**
 * The top of an ensemble view: the tool strip and a row of chips, in normal flow so they
 * wrap in narrow panels. Returns the element and the y (px) below which the plot may draw.
 */
export function useTop(tools: ReactNode, chips: ReactNode, min = 48): { top: number; el: ReactNode } {
  const ref = useRef<HTMLDivElement>(null);
  const bottom = useBottom(ref, min - 12);
  const el = (
    <div className="ens-top" ref={ref}>
      <div className="view-tools dyn-tools ens-tools" role="toolbar" aria-label="View tools" onPointerDown={(e) => e.stopPropagation()}>
        {tools}
      </div>
      {chips && <div className="ens-chips">{chips}</div>}
    </div>
  );
  return { top: Math.max(min, bottom + 12), el };
}

/** A chip: label and value. */
export function Chip(p: { label?: ReactNode; value: ReactNode; title?: string; className?: string }) {
  return (
    <span className={"ml-chip" + (p.className ? " " + p.className : "")} title={p.title}>
      {p.label}
      {p.label !== undefined ? " " : null}
      <b>{p.value}</b>
    </span>
  );
}

/** Prev / next buttons around a child (a number field). */
export function Stepper(p: { label: string; onPrev(): void; onNext(): void; prevDisabled?: boolean; nextDisabled?: boolean; children: ReactNode }) {
  return (
    <span className="ens-stepper">
      <button type="button" className="dyn-tool ens-step" aria-label={`Previous ${p.label}`} title={`Previous ${p.label} (←)`} disabled={p.prevDisabled} onClick={p.onPrev}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M6.5 1.5L3 5l3.5 3.5" stroke="currentColor" strokeWidth="1.5" fill="none" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </button>
      {p.children}
      <button type="button" className="dyn-tool ens-step" aria-label={`Next ${p.label}`} title={`Next ${p.label} (→)`} disabled={p.nextDisabled} onClick={p.onNext}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M3.5 1.5L7 5 3.5 8.5" stroke="currentColor" strokeWidth="1.5" fill="none" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </button>
    </span>
  );
}

/** Truncate text to fit `max` px in the context's current font (with an ellipsis). */
export function fitText(c: CanvasRenderingContext2D, s: string, max: number): string {
  if (c.measureText(s).width <= max) return s;
  let lo = 0,
    hi = s.length;
  while (lo < hi) {
    const m = (lo + hi + 1) >> 1;
    if (c.measureText(s.slice(0, m) + "…").width <= max) lo = m;
    else hi = m - 1;
  }
  return lo > 0 ? s.slice(0, lo) + "…" : "";
}
