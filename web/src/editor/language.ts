// The scratchpad's language: GFM Markdown with `$…$` / `$$…$$` maths, Python cells and
// native (`th`) cells, plus the code colours from the mockup.

import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { pythonLanguage } from "@codemirror/lang-python";
import { HighlightStyle, StreamLanguage, syntaxHighlighting, type Language } from "@codemirror/language";
import { tags as t } from "@lezer/highlight";
import type { MarkdownConfig } from "@lezer/markdown";
import { leanLanguage } from "./lean";

const DOLLAR = 36;
const BACKSLASH = 92;

/** Inline maths: `$…$` (no blank line inside) and `$$…$$`, as the engine's indexer reads them. */
export const mathSyntax: MarkdownConfig = {
  defineNodes: [{ name: "InlineMath" }, { name: "DisplayMath" }, { name: "MathMark" }],
  parseInline: [
    {
      name: "Math",
      before: "Escape",
      parse(cx, next, pos) {
        if (next !== DOLLAR) return -1;
        const display = cx.char(pos + 1) === DOLLAR;
        const open = display ? 2 : 1;
        for (let i = pos + open; i < cx.end; i++) {
          const c = cx.char(i);
          if (c === BACKSLASH) {
            i++;
            continue;
          }
          if (!display && c === 10 && cx.char(i + 1) === 10) return -1;
          if (c === DOLLAR && (!display || cx.char(i + 1) === DOLLAR)) {
            if (i === pos + open) return -1;
            const end = i + open;
            return cx.addElement(
              cx.elt(display ? "DisplayMath" : "InlineMath", pos, end, [cx.elt("MathMark", pos, pos + open), cx.elt("MathMark", i, end)]),
            );
          }
        }
        return -1;
      },
    },
  ],
};

const TH_KEYWORDS = new Set(["check", "forall", "exists", "in", "and", "or", "not", "if", "else", "then", "let", "over", "where", "true", "false", "from", "import", "as"]);

/** Native cells: a small tokenizer for highlighting (the grammar lives in the engine). */
export const thLanguage = StreamLanguage.define<{ _: null }>({
  name: "th",
  startState: () => ({ _: null }),
  token(stream) {
    if (stream.eatSpace()) return null;
    if (stream.match(/^#.*/)) return "comment";
    if (stream.match(/^"(?:[^"\\]|\\.)*"?/)) return "string";
    if (stream.match(/^\d+(?:\.\d*)?(?:e[-+]?\d+)?/i)) return "number";
    const w = stream.match(/^[A-Za-z_Ͱ-Ͽ][\wͰ-Ͽ']*/) as RegExpMatchArray | null;
    if (w) {
      if (TH_KEYWORDS.has(w[0])) return "keyword";
      if (stream.peek() === "(") return "function";
      return "variableName";
    }
    if (stream.match(/^(?:~=|==|!=|<=|>=|->|=>|\*\*|[-+*/^=<>×·|&!~])/)) return "operator";
    stream.next();
    return null;
  },
  languageData: { commentTokens: { line: "#" } },
  tokenTable: { function: t.function(t.variableName) },
});

export function codeLanguage(info: string): Language | null {
  const lang = info.trim().split(/[\s{]/)[0];
  if (lang === "python" || lang === "py") return pythonLanguage;
  if (lang === "th") return thLanguage;
  if (lang === "lean" || lang === "lean4") return leanLanguage;
  return null;
}

export function scratchpadLanguage() {
  return markdown({ base: markdownLanguage, codeLanguages: codeLanguage, extensions: [mathSyntax], addKeymap: true });
}

/** Code colours (mockup): operators/keywords violet, calls sky, strings green, numbers peach. */
export const codeStyle = HighlightStyle.define([
    { tag: [t.keyword, t.operator, t.controlKeyword, t.definitionKeyword, t.moduleKeyword, t.operatorKeyword], color: "#c4b5ff" },
    { tag: [t.function(t.variableName), t.function(t.propertyName)], color: "#8cc8ff" },
    { tag: [t.string, t.special(t.string)], color: "#9be3b0" },
    { tag: [t.number, t.bool, t.null], color: "#ffb59e" },
    { tag: t.comment, color: "#7d818a", fontStyle: "italic" },
    { tag: [t.className, t.typeName], color: "#f2c46b" },
    { tag: t.self, color: "#c4b5ff" },
]);
export const codeHighlight = syntaxHighlighting(codeStyle);
