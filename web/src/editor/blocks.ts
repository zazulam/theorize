// The scratchpad's block structure (data model §3.3), scanned from the editor's text in
// UTF-16 positions. Mirrors the engine's line scanner (crates/theorize-engine/src/docs.rs)
// so the editor agrees with the engine about where cells and views are, between edits.

import type { Text } from "@codemirror/state";

export interface CellInfo {
  kind: "cell";
  /** `c_…`, or null until the engine writes one. */
  id: string | null;
  lang: string;
  runnable: boolean;
  name: string | null;
  /** `by="agent:…"`: written by an agent and not yet edited. */
  by: string | null;
  /** `answer=name`: the learner's answer to an exercise (lessons). */
  answerFor: string | null;
  /** `check=name`: claims that decide an exercise. */
  checkFor: string | null;
  /** `hide=code`: the source stays out of sight (only the outputs show). */
  hideCode: boolean;
  /** Whole block, fences included: start of the opening line to end of the closing line (no newline). */
  from: number;
  to: number;
  /** Opening and closing fence lines (line numbers, 1-based); `close` is null when unclosed. */
  open: number;
  close: number | null;
  /** The source between the fences, as the engine sees it (trailing newline included). */
  sourceFrom: number;
  sourceTo: number;
  /** Span of the `{…}` attributes on the opening line, if any. */
  attrs: { from: number; to: number } | null;
  /** Span of the opening fence characters. */
  fence: { from: number; to: number };
}

export type DirectiveKind = "view" | "figure" | "exercise" | "hint" | "solution" | "ink";

export interface DirectiveInfo {
  kind: DirectiveKind;
  id: string | null;
  attrs: Record<string, string>;
  from: number;
  to: number;
  open: number;
  close: number | null;
  body: string;
}

export interface Blocks {
  /** Front matter span (`---` … `---`), if present. */
  front: { from: number; to: number } | null;
  cells: CellInfo[];
  directives: DirectiveInfo[];
}

/** Parse `#c_01 name="setup" height=360 run=manual`. */
export function parseAttrs(src: string): { id: string | null; pairs: Record<string, string> } {
  let id: string | null = null;
  const pairs: Record<string, string> = {};
  const re = /\s*(?:#(\S+)|([^\s=]+)(?:=(?:"([^"]*)"?|(\S*)))?)/gy;
  let m: RegExpExecArray | null;
  while (re.lastIndex < src.length && (m = re.exec(src))) {
    if (m[0] === "") break;
    if (m[1] !== undefined) id = m[1];
    else if (m[2] !== undefined) pairs[m[2]] = m[3] ?? m[4] ?? "true";
  }
  return { id, pairs };
}

interface FenceOpen {
  ch: string;
  len: number;
  lang: string;
  attrs: string | null;
  indent: number;
  infoStart: number;
}

function parseFenceOpen(line: string): FenceOpen | null {
  const indent = line.length - line.replace(/^ +/, "").length;
  if (indent > 3) return null;
  const l = line.slice(indent);
  const ch = l[0];
  if (ch !== "`" && ch !== "~") return null;
  let len = 0;
  while (l[len] === ch) len++;
  if (len < 3) return null;
  const info = l.slice(len).trim();
  if (ch === "`" && info.includes("`")) return null;
  const i = info.indexOf("{");
  let lang: string;
  let attrs: string | null = null;
  if (i >= 0 && info.endsWith("}")) {
    lang = info.slice(0, i).trim();
    attrs = info.slice(i + 1, -1);
  } else lang = info.split(/\s+/)[0] ?? "";
  return { ch, len, lang, attrs, indent, infoStart: indent + len };
}

function isFenceClose(line: string, ch: string, len: number): boolean {
  const t = line.replace(/^ +/, "");
  if (line.length - t.length > 3) return false;
  let n = 0;
  while (t[n] === ch) n++;
  return n >= len && t.slice(n).trim() === "";
}

const DIRECTIVES: readonly string[] = ["view", "figure", "exercise", "hint", "solution", "ink"];

function parseDirectiveOpen(line: string): { kind: DirectiveKind; attrs: string } | null {
  if (!line.startsWith(":::")) return null;
  const rest = line.slice(3).trimStart();
  const m = /^([^\s{]*)(.*)$/.exec(rest)!;
  const kind = m[1] as DirectiveKind;
  if (!DIRECTIVES.includes(kind)) return null;
  const after = m[2].trim();
  const attrs = after.startsWith("{") && after.endsWith("}") ? after.slice(1, -1) : "";
  return { kind, attrs };
}

/** Scan the document's blocks. */
export function scanBlocks(doc: Text): Blocks {
  let front: Blocks["front"] = null;
  let startLine = 1;
  if (doc.lines > 1 && doc.line(1).text === "---") {
    for (let k = 2; k <= doc.lines; k++) {
      if (doc.line(k).text === "---") {
        front = { from: 0, to: doc.line(k).to };
        startLine = k + 1;
        break;
      }
    }
  }
  const cells: CellInfo[] = [];
  const directives: DirectiveInfo[] = [];
  let n = startLine;
  const last = doc.lines;
  while (n <= last) {
    const line = doc.line(n);
    const trimmed = line.text.replace(/\s+$/, "");
    const open = parseFenceOpen(trimmed);
    if (open) {
      let close: number | null = null;
      for (let k = n + 1; k <= last; k++) {
        if (isFenceClose(doc.line(k).text.replace(/\s+$/, ""), open.ch, open.len)) {
          close = k;
          break;
        }
      }
      const runnable = open.lang === "th" || open.lang === "python" || open.lang === "py";
      const attrs = open.attrs !== null ? parseAttrs(open.attrs) : { id: null, pairs: {} as Record<string, string> };
      const braceAt = open.attrs !== null ? trimmed.lastIndexOf("{" + open.attrs + "}") : -1;
      const sourceFrom = n < last ? doc.line(n + 1).from : line.to;
      const closeLine = close !== null ? doc.line(close) : null;
      cells.push({
        kind: "cell",
        id: attrs.id && /^c_/.test(attrs.id) ? attrs.id : null,
        lang: open.lang,
        runnable,
        name: attrs.pairs.name ?? null,
        by: attrs.pairs.by ?? null,
        answerFor: attrs.pairs.answer ?? null,
        checkFor: attrs.pairs.check ?? null,
        hideCode: attrs.pairs.hide === "code",
        from: line.from,
        to: closeLine ? closeLine.to : doc.length,
        open: n,
        close,
        sourceFrom: Math.min(sourceFrom, closeLine ? closeLine.from : doc.length),
        sourceTo: closeLine ? closeLine.from : doc.length,
        attrs: braceAt >= 0 ? { from: line.from + braceAt, to: line.from + braceAt + open.attrs!.length + 2 } : null,
        fence: { from: line.from + open.indent, to: line.from + open.infoStart },
      });
      n = close !== null ? close + 1 : last + 1;
      continue;
    }
    const dir = parseDirectiveOpen(trimmed);
    if (dir) {
      let close: number | null = null;
      for (let k = n + 1; k <= last; k++) {
        if (doc.line(k).text.replace(/\s+$/, "") === ":::") {
          close = k;
          break;
        }
      }
      const a = parseAttrs(dir.attrs);
      const bodyFrom = n < last ? doc.line(n + 1).from : line.to;
      const bodyTo = close !== null ? doc.line(close).from : doc.length;
      directives.push({
        kind: dir.kind,
        id: a.id,
        attrs: a.pairs,
        from: line.from,
        to: close !== null ? doc.line(close).to : doc.length,
        open: n,
        close,
        body: bodyFrom < bodyTo ? doc.sliceString(bodyFrom, bodyTo) : "",
      });
      n = close !== null ? close + 1 : last + 1;
      continue;
    }
    n++;
  }
  return { front, cells, directives };
}

/** The cell containing `pos`, if any. */
export function cellAt(b: Blocks, pos: number): CellInfo | undefined {
  return b.cells.find((c) => c.runnable && pos >= c.from && pos <= c.to);
}
