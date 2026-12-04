// Help while writing native (`th`) cells: completions for the built-in functions and
// constants (from the engine's reference table, `reference.json`) and for the names this
// scratchpad defines, and a tooltip on a built-in's name with its signature and summary.

import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { hoverTooltip, type EditorView } from "@codemirror/view";
import { useApp } from "../engine/store";
import { cellAt } from "./blocks";
import reference from "./reference.json";
import { blocksField, liveField } from "./state";

interface Entry {
  name: string;
  aliases: string[];
  signature: string;
  category: string;
  summary: string;
  example: string;
}
const ENTRIES = reference.entries as Entry[];
const BY_NAME = new Map<string, Entry>();
for (const e of ENTRIES) for (const n of [e.name, ...e.aliases]) BY_NAME.set(n, e);

/** The entry for a built-in name, if it is one. */
export const builtin = (name: string): Entry | undefined => BY_NAME.get(name);

const WORD = /[A-Za-z_][A-Za-z0-9_]*/;

/** Whether `pos` is in a th cell's code, not in a comment or a string. */
function inThCode(view: { state: EditorView["state"] }, pos: number): boolean {
  const cell = cellAt(view.state.field(blocksField), pos);
  if (!cell || cell.lang !== "th") return false;
  const line = view.state.doc.lineAt(pos);
  if (line.from <= cell.from) return false; // the fence line
  const before = line.text.slice(0, pos - line.from);
  return !before.includes("#") && (before.split('"').length - 1) % 2 === 0;
}

const builtinOptions: Completion[] = ENTRIES.map((e) => ({
  label: e.name,
  detail: e.signature === e.name ? e.category.toLowerCase() : e.signature,
  info: e.summary,
  type: e.category === "Constants" ? "constant" : "function",
}));

export function thCompletion(ctx: CompletionContext): CompletionResult | null {
  if (!inThCode(ctx, ctx.pos)) return null;
  const word = ctx.matchBefore(WORD);
  if (!word || (word.from === word.to && !ctx.explicit)) return null;
  // After a dot or a digit (`1e3`, `x.y`) it isn't a name.
  const prev = ctx.state.sliceDoc(word.from - 1, word.from);
  if (/[\w.]/.test(prev)) return null;
  const doc = ctx.state.field(liveField).doc;
  const mine: Completion[] = [];
  const seen = new Set<string>();
  for (const o of Object.values(useApp.getState().open[doc]?.objects ?? {}))
    for (const n of o.names)
      if (!seen.has(n)) {
        seen.add(n);
        mine.push({ label: n, detail: o.type.name, info: o.summary || undefined, type: "variable", boost: 5 });
      }
  for (const p of Object.values(useApp.getState().open[doc]?.params ?? {}))
    if (!seen.has(p.name)) {
      seen.add(p.name);
      mine.push({ label: p.name, detail: p.from ? `slider from ${p.from}` : "slider", type: "variable", boost: 5 });
    }
  return { from: word.from, options: [...mine, ...builtinOptions.filter((b) => !seen.has(b.label))], validFor: /^\w*$/ };
}

/** A built-in's signature and summary when the pointer rests on its name in a th cell. */
export const thHover = hoverTooltip((view, pos) => {
  if (!inThCode(view, pos)) return null;
  const line = view.state.doc.lineAt(pos);
  const at = pos - line.from;
  let from = at;
  let to = at;
  while (from > 0 && /\w/.test(line.text[from - 1])) from--;
  while (to < line.text.length && /\w/.test(line.text[to])) to++;
  const name = line.text.slice(from, to);
  const e = builtin(name);
  // A name you defined yourself hides a constant's meaning, not a call's.
  const called = line.text.slice(to).trimStart().startsWith("(");
  if (!e || (!called && e.category !== "Constants")) return null;
  return {
    pos: line.from + from,
    end: line.from + to,
    above: true,
    create() {
      const dom = document.createElement("div");
      dom.className = "th-hover";
      const sig = document.createElement("code");
      sig.textContent = e.signature;
      const sum = document.createElement("div");
      sum.textContent = e.summary;
      dom.append(sig, sum);
      return { dom };
    },
  };
});
