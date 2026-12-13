// Lean 4 highlighting: a small tokenizer (keywords, nested `/- -/` comments, docstrings,
// strings, numbers, `@[attributes]`), enough to read a declaration's source. Used for a
// Lean companion's source beside the paper and for `lean` code blocks in scratchpads.

import { StreamLanguage } from "@codemirror/language";

const KEYWORDS = new Set([
  "theorem", "lemma", "def", "abbrev", "structure", "class", "inductive", "instance", "axiom", "opaque", "example",
  "namespace", "section", "end", "open", "variable", "universe", "import", "mutual", "where", "deriving", "extends",
  "private", "protected", "noncomputable", "partial", "unsafe", "nonrec", "scoped", "local", "public",
  "fun", "λ", "let", "have", "show", "from", "by", "at", "with", "match", "if", "then", "else", "do", "return",
  "calc", "suffices", "obtain", "termination_by", "decreasing_by", "set_option", "attribute", "notation", "macro", "syntax",
  "Type", "Prop", "Sort", "sorry",
]);

interface LeanState {
  /** Depth of nested block comments (docstrings included). */
  depth: number;
}

export const leanLanguage = StreamLanguage.define<LeanState>({
  name: "lean",
  startState: () => ({ depth: 0 }),
  copyState: (s) => ({ ...s }),
  token(stream, state) {
    if (state.depth > 0) {
      while (!stream.eol()) {
        if (stream.match("/-")) state.depth++;
        else if (stream.match("-/")) {
          state.depth--;
          if (state.depth === 0) break;
        } else stream.next();
      }
      return "comment";
    }
    if (stream.eatSpace()) return null;
    if (stream.match("/-")) {
      state.depth = 1;
      return "comment";
    }
    if (stream.match(/^--.*/)) return "comment";
    if (stream.match(/^"(?:[^"\\]|\\.)*"?/)) return "string";
    if (stream.match(/^@\[[^\]]*\]?/)) return "meta";
    if (stream.match(/^\d+(?:\.\d+)?/)) return "number";
    const w = stream.match(/^[A-Za-z_À-῿℀-⅏«][\w.'!?À-῿₀-ₜ℀-⅏»]*/) as RegExpMatchArray | null;
    if (w) {
      if (KEYWORDS.has(w[0])) return "keyword";
      if (/^[A-Z]/.test(w[0])) return "typeName";
      return "variableName";
    }
    if (stream.match(/^(?::=|=>|->|←|→|↔|∀|∃|λ|≤|≥|≠|∧|∨|¬|[-+*/^=<>|&:])/)) return "operator";
    stream.next();
    return null;
  },
  languageData: { commentTokens: { line: "--", block: { open: "/-", close: "-/" } } },
});
