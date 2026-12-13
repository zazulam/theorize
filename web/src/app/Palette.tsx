// Command palette (⌘K) and go-to-file (⌘P).

import { openCourses } from "./CoursesSheet";
import { addToMyLibrary, openLibraries } from "./LibrariesSheet";
import { useEffect, useMemo, useRef, useState } from "react";
import { openExport } from "./ExportSheet";
import { openSettings } from "./SettingsSheet";
import { openPaperPane, openPapersSheet } from "../papers/papers";
import { closeDoc, createDoc, openDoc, restartHost, runDoc, toast, useApp } from "../engine/store";
import { focusLessonsPanel, useLessons } from "../engine/lessons";

export interface Command {
  title: string;
  hint?: string;
  run(): void | Promise<void>;
}

export function usePalette() {
  const [mode, setMode] = useState<"commands" | "files" | null>(null);
  return { mode, open: () => setMode("commands"), openFiles: () => setMode("files"), close: () => setMode(null), setMode };
}

export function commands(): Command[] {
  const s = useApp.getState();
  const active = s.active;
  const list: Command[] = [
    { title: "New scratchpad…", hint: "⌘N", run: () => newScratchpad() },
  ];
  if (active) {
    list.push(
      { title: "Run scratchpad", hint: "⌘⇧↵", run: () => runDoc(active) },
      { title: "Restart Python", run: () => restartHost(active) },
      { title: "Restart Python and run all", run: async () => { await restartHost(active); await runDoc(active); } },
      { title: "Export as HTML…", hint: "⌘⇧E", run: () => openExport() },
      { title: "Add this scratchpad to your library", run: () => addToMyLibrary() },
      { title: "Close scratchpad", hint: "⌘W", run: () => closeDoc(active) },
    );
  }
  if (useLessons.getState().courses.length) list.push({ title: "Open Lessons panel", run: () => focusLessonsPanel() });
  list.push({ title: "Add courses from GitHub or a folder…", run: () => openCourses() });
  list.push({ title: "Libraries: import from GitHub, a folder or your own…", run: () => openLibraries() });
  list.push({ title: "Papers: add a PDF, an arXiv paper or a link…", run: () => openPapersSheet() });
  list.push({ title: "Show the paper pane", run: () => openPaperPane() });
  list.push({ title: "Settings: Add-ons (Lean)…", hint: "⌘,", run: () => openSettings("addons") });
  list.push({ title: "Explore (no code)", run: () => useApp.setState({ exploring: true }) });
  return list;
}

export async function newScratchpad() {
  const name = prompt("New scratchpad (e.g. scratch/idea.md)", "scratch/untitled.md");
  if (!name) return;
  const path = name.endsWith(".md") ? name : `${name}.md`;
  try {
    await createDoc(path);
  } catch (e) {
    toast((e as Error).message, "error");
  }
}

export function Palette({ mode, close, setMode }: ReturnType<typeof usePalette>) {
  const [q, setQ] = useState("");
  const [i, setI] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const docs = useApp((s) => s.docs);
  useEffect(() => {
    if (mode) {
      setQ("");
      setI(0);
      setTimeout(() => input.current?.focus(), 0);
    }
  }, [mode]);
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "p") {
        e.preventDefault();
        setMode("files");
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [setMode]);
  const items: Command[] = useMemo(() => {
    const all: Command[] =
      mode === "files"
        ? docs.map((d) => ({ title: d.path, hint: d.title, run: () => void openDoc(d.id) }))
        : [...commands(), ...docs.map((d) => ({ title: `Open ${d.path}`, hint: d.title, run: () => void openDoc(d.id) }))];
    const needle = q.toLowerCase();
    return all.filter((c) => fuzzy(c.title.toLowerCase(), needle)).slice(0, 30);
  }, [mode, q, docs]);
  if (!mode) return null;
  const pick = (c?: Command) => {
    close();
    if (c) void c.run();
  };
  return (
    <div className="palette-backdrop" onMouseDown={close}>
      <div className="palette card" onMouseDown={(e) => e.stopPropagation()} role="dialog" aria-label="Command palette">
        <input
          ref={input}
          className="palette-input"
          placeholder={mode === "files" ? "Go to scratchpad…" : "Search or run a command…"}
          value={q}
          onChange={(e) => {
            setQ(e.target.value);
            setI(0);
          }}
          onKeyDown={(e) => {
            if (e.key === "Escape") close();
            else if (e.key === "ArrowDown") setI((x) => Math.min(items.length - 1, x + 1));
            else if (e.key === "ArrowUp") setI((x) => Math.max(0, x - 1));
            else if (e.key === "Enter") pick(items[i]);
          }}
        />
        <ul className="palette-list" role="listbox">
          {items.map((c, k) => (
            <li key={c.title} role="option" aria-selected={k === i} className={k === i ? "on" : ""} onMouseEnter={() => setI(k)} onClick={() => pick(c)}>
              <span>{c.title}</span>
              {c.hint && <span className="faint">{c.hint}</span>}
            </li>
          ))}
          {items.length === 0 && <li className="faint">Nothing matches.</li>}
        </ul>
      </div>
    </div>
  );
}

function fuzzy(hay: string, needle: string): boolean {
  let j = 0;
  for (let k = 0; k < hay.length && j < needle.length; k++) if (hay[k] === needle[j]) j++;
  return j === needle.length;
}
