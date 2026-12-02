// A small Markdown renderer for agent messages: paragraphs, headings, lists, quotes,
// fenced code, inline code, emphasis, links, and maths ($…$, $$…$$, \(…\), \[…\]) set
// with KaTeX. Agents stream partial text, so everything must render half-finished.

import katex from "katex";
import { Fragment, memo, type ReactNode } from "react";

function tex(src: string, display: boolean, key: number): ReactNode {
  try {
    const html = katex.renderToString(src, { displayMode: display, throwOnError: false, output: "html" });
    return <span key={key} className={display ? "md-math display" : "md-math"} dangerouslySetInnerHTML={{ __html: html }} />;
  } catch {
    return <code key={key}>{src}</code>;
  }
}

// Inline spans, tried in order at each position.
const INLINE =
  /(`+)([\s\S]*?[^`])\1(?!`)|\$\$([\s\S]+?)\$\$|\\\(([\s\S]+?)\\\)|\$(?!\s)([^$\n]+?)(?<!\s)\$(?!\d)|\*\*([\s\S]+?)\*\*|__([\s\S]+?)__|(?<![\w*])\*(?!\s)([^*\n]+?)\*(?!\w)|(?<![\w_])_(?!\s)([^_\n]+?)_(?!\w)|\[([^\]\n]+)\]\(([^)\s]+)\)|(https?:\/\/[^\s<>()]+[^\s<>().,;:!?'"])/g;

export function inline(text: string, onLink?: (href: string) => void): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  let k = 0;
  for (const m of text.matchAll(INLINE)) {
    const i = m.index ?? 0;
    if (i > last) out.push(text.slice(last, i));
    last = i + m[0].length;
    if (m[2] != null) out.push(<code key={k++}>{m[2].replace(/^ (.*) $/, "$1")}</code>);
    else if (m[3] != null) out.push(tex(m[3], true, k++));
    else if (m[4] != null) out.push(tex(m[4], false, k++));
    else if (m[5] != null) out.push(tex(m[5], false, k++));
    else if (m[6] != null || m[7] != null) out.push(<strong key={k++}>{inline(m[6] ?? m[7], onLink)}</strong>);
    else if (m[8] != null || m[9] != null) out.push(<em key={k++}>{inline(m[8] ?? m[9], onLink)}</em>);
    else if (m[10] != null) out.push(link(m[11], inline(m[10], onLink), k++, onLink));
    else if (m[12] != null) out.push(link(m[12], m[12], k++, onLink));
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

function link(href: string, body: ReactNode, key: number, onLink?: (href: string) => void) {
  const external = /^https?:/.test(href);
  return (
    <a
      key={key}
      href={external ? href : "#"}
      target={external ? "_blank" : undefined}
      rel="noreferrer"
      onClick={(e) => {
        if (!external) {
          e.preventDefault();
          onLink?.(href);
        }
      }}
    >
      {body}
    </a>
  );
}

type Node =
  | { t: "p"; text: string }
  | { t: "h"; level: number; text: string }
  | { t: "code"; lang: string; text: string }
  | { t: "math"; text: string }
  | { t: "quote"; text: string }
  | { t: "list"; ordered: boolean; start: number; items: string[] }
  | { t: "hr" };

function parse(src: string): Node[] {
  const lines = src.replace(/\r\n?/g, "\n").split("\n");
  const out: Node[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    const fence = line.match(/^\s*(```+|~~~+)\s*([\w+-]*)/);
    if (fence) {
      const body: string[] = [];
      i++;
      while (i < lines.length && !lines[i].trimStart().startsWith(fence[1])) body.push(lines[i++]);
      i++;
      out.push({ t: "code", lang: fence[2], text: body.join("\n") });
      continue;
    }
    if (/^\s*(\$\$|\\\[)\s*$/.test(line)) {
      const close = line.trim() === "$$" ? "$$" : "\\]";
      const body: string[] = [];
      i++;
      while (i < lines.length && lines[i].trim() !== close) body.push(lines[i++]);
      i++;
      out.push({ t: "math", text: body.join("\n") });
      continue;
    }
    const h = line.match(/^(#{1,6})\s+(.*)$/);
    if (h) {
      out.push({ t: "h", level: h[1].length, text: h[2] });
      i++;
      continue;
    }
    if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
      out.push({ t: "hr" });
      i++;
      continue;
    }
    if (/^\s*>/.test(line)) {
      const body: string[] = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) body.push(lines[i++].replace(/^\s*> ?/, ""));
      out.push({ t: "quote", text: body.join("\n") });
      continue;
    }
    const li = line.match(/^\s*([-*+]|(\d+)[.)])\s+/);
    if (li) {
      const ordered = li[2] != null;
      const items: string[] = [];
      while (i < lines.length) {
        const m = lines[i].match(/^\s*([-*+]|(\d+)[.)])\s+(.*)$/);
        if (m && (m[2] != null) === ordered) items.push(m[3]);
        else if (lines[i].trim() && /^\s{2,}/.test(lines[i]) && items.length) items[items.length - 1] += "\n" + lines[i].trim();
        else break;
        i++;
      }
      out.push({ t: "list", ordered, start: ordered ? Number(li[2]) : 1, items });
      continue;
    }
    const body: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() &&
      !/^\s*(```|~~~|#{1,6}\s|>|[-*+]\s|\d+[.)]\s|\$\$\s*$|\\\[\s*$)/.test(lines[i])
    )
      body.push(lines[i++]);
    if (!body.length) body.push(lines[i++]);
    out.push({ t: "p", text: body.join("\n") });
  }
  return out;
}

export const Markdown = memo(function Markdown({ text, onLink }: { text: string; onLink?: (href: string) => void }) {
  const nodes = parse(text);
  return (
    <div className="md">
      {nodes.map((n, i) => {
        switch (n.t) {
          case "p":
            return <p key={i}>{inline(n.text, onLink)}</p>;
          case "h":
            return <div key={i} className={`md-h md-h${Math.min(n.level, 3)}`}>{inline(n.text, onLink)}</div>;
          case "code":
            return (
              <pre key={i} className="md-code" data-lang={n.lang || undefined}>
                <code>{n.text}</code>
              </pre>
            );
          case "math":
            return <Fragment key={i}>{tex(n.text, true, i)}</Fragment>;
          case "quote":
            return <blockquote key={i}>{inline(n.text, onLink)}</blockquote>;
          case "hr":
            return <hr key={i} />;
          case "list": {
            const items = n.items.map((it, j) => <li key={j}>{inline(it, onLink)}</li>);
            return n.ordered ? (
              <ol key={i} start={n.start}>
                {items}
              </ol>
            ) : (
              <ul key={i}>{items}</ul>
            );
          }
        }
      })}
    </div>
  );
});
