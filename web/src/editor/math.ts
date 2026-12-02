// Maths in prose (data model §3.6): `$…$` / `$$…$$`, LaTeX when the source has a
// backslash command (or starts with `!`), Theorize shorthand otherwise (or with `~`).

import katex from "katex";
import { loadWasm, toLatexSync } from "../explore/wasm";

let wasmReady = false;
const readyListeners = new Set<() => void>();

/** Start loading the shorthand compiler; listeners run once it is ready. */
export function ensureShorthand(onReady?: () => void) {
  if (wasmReady) return;
  if (onReady) readyListeners.add(onReady);
  void loadWasm().then(
    () => {
      if (wasmReady) return;
      wasmReady = true;
      cache.clear();
      for (const l of readyListeners) l();
      readyListeners.clear();
    },
    (e) => console.warn("[editor] shorthand compiler unavailable", e),
  );
}

export function shorthandReady() {
  return wasmReady;
}

/** The LaTeX for a maths span's inner source (between the dollars). */
export function mathLatex(src: string): string {
  let s = src.trim();
  if (s.startsWith("!")) return s.slice(1).trim();
  let force = false;
  if (s.startsWith("~")) {
    s = s.slice(1).trim();
    force = true;
  }
  if (!force && s.includes("\\")) return s;
  return wasmReady ? toLatexSync(s) : s;
}

const cache = new Map<string, string>();

/** KaTeX HTML for LaTeX (cached; errors render in place, never throw). */
export function katexHtml(latex: string, display: boolean): string {
  const key = (display ? "D" : "I") + latex;
  let h = cache.get(key);
  if (h === undefined) {
    try {
      h = katex.renderToString(latex, { displayMode: display, throwOnError: false, strict: "ignore", output: "html" });
    } catch {
      h = `<span class="md-math-bad">${escapeHtml(latex)}</span>`;
    }
    if (cache.size > 2000) cache.clear();
    cache.set(key, h);
  }
  return h;
}

export function escapeHtml(s: string): string {
  return s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);
}

/** Prose with `$…$` maths, `**bold**`, `*em*` and `` `code` `` as HTML (for table cells). */
export function inlineHtml(src: string): string {
  const out: string[] = [];
  const re = /\$\$([^$]+)\$\$|\$([^$]+)\$|`([^`]+)`|\*\*([^*]+)\*\*|\*([^*]+)\*/g;
  let at = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(src))) {
    out.push(escapeHtml(src.slice(at, m.index)));
    if (m[1] !== undefined) out.push(katexHtml(mathLatex(m[1]), false));
    else if (m[2] !== undefined) out.push(katexHtml(mathLatex(m[2]), false));
    else if (m[3] !== undefined) out.push(`<code>${escapeHtml(m[3])}</code>`);
    else if (m[4] !== undefined) out.push(`<strong>${escapeHtml(m[4])}</strong>`);
    else if (m[5] !== undefined) out.push(`<em>${escapeHtml(m[5])}</em>`);
    at = re.lastIndex;
  }
  out.push(escapeHtml(src.slice(at)));
  return out.join("");
}
