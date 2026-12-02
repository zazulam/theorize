// The panel's input (product design §6.12): "Ask your agent…", with `@object` and
// `#cell` mentions that attach the object's card and facts, or the cell's source, as
// context blocks.

import { Send, Square, X } from "lucide-react";
import { useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useApp, type DocState } from "../engine/store";
import type { ObjectRecord } from "../schema/generated/ts/ObjectRecord";

interface Mention {
  token: string; // "@F" or "#c_01…"
  label: string;
  detail: string;
  block: Record<string, unknown>;
}

function factValue(v: unknown): string {
  return typeof v === "string" ? v : JSON.stringify(v);
}

function objectMention(o: ObjectRecord, d: DocState): Mention {
  const name = o.names[0] ?? o.id;
  const lines = [
    `Context: @${name} — ${o.type.name} in ${d.doc.path} (object ${o.id})`,
    o.summary,
    ...(o.latex ? [`LaTeX: ${o.latex}`] : []),
    ...(o.facts.length ? ["Facts:", ...o.facts.map((f) => `- ${f.label}: ${factValue(f.value)}`)] : []),
    ...(o.error ? [`Error: ${o.error.message}`] : []),
  ];
  return { token: `@${name}`, label: name, detail: `${o.type.name} · ${d.doc.path}`, block: { type: "text", text: lines.filter(Boolean).join("\n") } };
}

function cellMentions(d: DocState): Mention[] {
  return d.doc.blocks.flatMap((b) => {
    if (b.kind !== "cell") return [];
    const first = b.source.split("\n").find((l) => l.trim()) ?? "";
    const label = b.name ?? (b.defines.length ? b.defines.join(", ") : first.slice(0, 40));
    return [
      {
        token: `#${b.id}`,
        label,
        detail: `${b.lang} cell · ${d.doc.path}`,
        block: { type: "text", text: `Context: #${b.id} — ${b.lang} cell in ${d.doc.path}\n\`\`\`${b.lang}\n${b.source}\n\`\`\`` },
      },
    ];
  });
}

export function Composer({
  busy,
  disabled,
  placeholder,
  onSend,
  onStop,
}: {
  busy: boolean;
  disabled?: boolean;
  placeholder?: string;
  onSend: (text: string, context: Record<string, unknown>[]) => void;
  onStop: () => void;
}) {
  const [text, setText] = useState("");
  const [attached, setAttached] = useState<Mention[]>([]);
  const [query, setQuery] = useState<{ sigil: "@" | "#"; q: string; at: number } | null>(null);
  const [sel, setSel] = useState(0);
  const ta = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const el = ta.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 180)}px`;
  }, [text]);
  const open = useApp((s) => s.open);
  const active = useApp((s) => s.active);

  const candidates = useMemo(() => {
    if (!query) return [];
    // The active scratchpad first, then the other open ones.
    const docs = Object.values(open).sort((a, b) => (a.doc.id === active ? -1 : b.doc.id === active ? 1 : 0));
    const all = query.sigil === "@" ? docs.flatMap((d) => Object.values(d.objects).filter((o) => o.names.length).map((o) => objectMention(o, d))) : docs.flatMap(cellMentions);
    const q = query.q.toLowerCase();
    return all.filter((m) => m.label.toLowerCase().includes(q) || m.token.toLowerCase().includes(q)).slice(0, 8);
  }, [query, open, active]);

  const updateQuery = (value: string, caret: number) => {
    const m = value.slice(0, caret).match(/(^|\s)([@#])([\w.]*)$/);
    setQuery(m ? { sigil: m[2] as "@" | "#", q: m[3], at: caret - m[3].length - 1 } : null);
    setSel(0);
  };

  const pick = (m: Mention) => {
    if (!query) return;
    const caret = ta.current?.selectionStart ?? text.length;
    const shown = m.token.startsWith("#") ? `#${m.label.replace(/\s+/g, "_")}` : m.token;
    const next = text.slice(0, query.at) + shown + " " + text.slice(caret);
    setText(next);
    if (!attached.some((a) => a.token === m.token)) setAttached([...attached, m]);
    setQuery(null);
    requestAnimationFrame(() => {
      const p = query.at + shown.length + 1;
      ta.current?.focus();
      ta.current?.setSelectionRange(p, p);
    });
  };

  const send = () => {
    const t = text.trim();
    if (!t || disabled || busy) return;
    onSend(t, attached.map((a) => a.block));
    setText("");
    setAttached([]);
    setQuery(null);
  };

  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (query && candidates.length) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        setSel((s) => (s + (e.key === "ArrowDown" ? 1 : candidates.length - 1)) % candidates.length);
        return;
      }
      if (e.key === "Enter" || e.key === "Tab") {
        e.preventDefault();
        pick(candidates[sel]);
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        setQuery(null);
        return;
      }
    }
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault();
      send();
    } else if (e.key === "Escape" && busy) {
      e.preventDefault();
      onStop();
    }
  };

  const insertSigil = (s: "@" | "#") => {
    const el = ta.current;
    const caret = el?.selectionStart ?? text.length;
    const pre = text.slice(0, caret);
    const ins = (pre && !/\s$/.test(pre) ? " " : "") + s;
    const next = pre + ins + text.slice(caret);
    setText(next);
    updateQuery(next, caret + ins.length);
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(caret + ins.length, caret + ins.length);
    });
  };

  return (
    <div className={`composer${disabled ? " disabled" : ""}`}>
      {query && (
        <div className="mention-pop" role="listbox">
          <div className="mention-head">{query.sigil === "@" ? "Attach an object" : "Attach a cell"}</div>
          {candidates.length === 0 ? (
            <div className="mention-empty">{query.sigil === "@" ? "No objects in the open scratchpads yet" : "No cells in the open scratchpads"}</div>
          ) : (
            candidates.map((m, i) => (
              <button
                key={m.token}
                role="option"
                aria-selected={i === sel}
                className={i === sel ? "on" : ""}
                onMouseDown={(e) => {
                  e.preventDefault();
                  pick(m);
                }}
                onMouseEnter={() => setSel(i)}
              >
                <span className="mention-label">
                  {m.token.startsWith("@") ? "@" : "#"}
                  {m.label}
                </span>
                <span className="mention-detail">{m.detail}</span>
              </button>
            ))
          )}
        </div>
      )}
      {attached.length > 0 && (
        <div className="composer-ctx">
          {attached.map((a) => (
            <span key={a.token} className="ctx-chip" title={String(a.block.text)}>
              {a.token.startsWith("@") ? a.token : `#${a.label}`}
              <button aria-label={`Remove ${a.label}`} onClick={() => setAttached(attached.filter((x) => x !== a))}>
                <X size={10} />
              </button>
            </span>
          ))}
        </div>
      )}
      <div className="composer-box">
        <textarea
          ref={ta}
          rows={1}
          value={text}
          placeholder={placeholder ?? "Ask your agent…"}
          disabled={disabled}
          onChange={(e) => {
            setText(e.target.value);
            updateQuery(e.target.value, e.target.selectionStart);
          }}
          onKeyDown={onKey}
          onBlur={() => setTimeout(() => setQuery(null), 100)}
          aria-label="Ask your agent"
        />
        <span className="composer-hints" hidden={!!text}>
          <button onClick={() => insertSigil("@")} title="Attach an object">
            @ object
          </button>
          <button onClick={() => insertSigil("#")} title="Attach a cell">
            # cell
          </button>
        </span>
        {busy ? (
          <button className="composer-send stop" onClick={onStop} title="Stop (Esc)" aria-label="Stop">
            <Square size={11} fill="currentColor" />
          </button>
        ) : (
          <button className="composer-send" onClick={send} disabled={!text.trim() || disabled} title="Send (⏎)" aria-label="Send">
            <Send size={14} />
          </button>
        )}
      </div>
    </div>
  );
}
