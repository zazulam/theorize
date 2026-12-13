// The paper pane's Lean parts (product design §14.6, L0; needs the Lean add-on, which
// downloads nothing): the paper's Lean companion (a GitHub repository or a folder,
// pinned to a commit), a statement's link to a declaration, and the declaration's source
// read beside the paper. Without the add-on, links stay and show as formalized (not
// opened).

import { lineNumbers, Decoration, EditorView, type DecorationSet } from "@codemirror/view";
import { EditorState, StateField } from "@codemirror/state";
import { ExternalLink, Link2, Unlink, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { engine } from "../engine/client";
import { inTauri } from "../engine/transport";
import type { LeanDecl } from "../schema/generated/ts/LeanDecl";
import type { LeanSource } from "../schema/generated/ts/LeanSource";
import type { PaperInfo } from "../schema/generated/ts/PaperInfo";
import type { StatementInfo } from "../schema/generated/ts/StatementInfo";
import { addAddon, refreshAddons, useAddon, useAddons } from "../app/addons";
import { openSettings } from "../app/SettingsSheet";
import { codeHighlight } from "../editor/language";
import { leanLanguage } from "../editor/lean";
import { closeLeanSource, companionChanged, linkStatement, loadDeclarations, openCompanionSheet, openLeanSource, searchDecls, shortCommit, useLean } from "./lean";
import "./lean.css";

/** The Lean add-on's state, loaded once. */
function useLeanAddon(): { added: boolean; loaded: boolean } {
  const added = useAddon("lean");
  const loaded = useAddons((s) => s.loaded);
  useEffect(() => {
    if (!loaded) void refreshAddons().catch(() => undefined);
  }, [loaded]);
  return { added, loaded };
}

/** Whether a statement's formalized status can open its source here. */
export function useFormalizedOpens(): boolean {
  return useLeanAddon().added;
}

/** The header's button: the paper's companion, or a way to add one. */
export function LeanButton({ paper }: { paper: PaperInfo }) {
  const c = paper.lean;
  return (
    <button className="btn ghost" title={c ? `Lean companion: ${c.source}` : "Link this paper to its Lean formalization"} onClick={openCompanionSheet}>
      Lean…
    </button>
  );
}

// ── the companion sheet ──────────────────────────────────────────────────────

export function LeanCompanionSheet({ paper }: { paper: PaperInfo }) {
  const open = useLean((s) => s.sheet);
  const { added } = useLeanAddon();
  const [spec, setSpec] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const close = () => useLean.setState({ sheet: false });
  useEffect(() => {
    if (!open) return;
    setSpec("");
    setError(null);
    const h = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [open]);
  if (!open) return null;
  const c = paper.lean;

  const run = async (label: string, f: () => Promise<void>) => {
    setBusy(label);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(null);
    }
  };
  const add = () =>
    run("Fetching…", async () => {
      const r = await engine().ask({ type: "lean.companion_add", paper: paper.slug, source: spec.trim() }, "lean.companion");
      companionChanged(paper.slug, r.papers, r.linked);
      setSpec("");
    });
  const update = (locked: boolean) =>
    run(locked ? "Downloading…" : "Updating…", async () => {
      const r = await engine().ask({ type: "lean.companion_update", paper: paper.slug, locked }, "lean.companion");
      companionChanged(paper.slug, r.papers, r.linked);
    });
  const remove = () => {
    if (!confirm("Unlink this paper's Lean companion? Statements keep their links to declarations.")) return;
    void run("Removing…", async () => {
      const r = await engine().ask({ type: "lean.companion_remove", paper: paper.slug }, "papers");
      companionChanged(paper.slug, r.papers, []);
    });
  };
  const chooseFolder = async () => {
    const { open: pick } = await import("@tauri-apps/plugin-dialog");
    const r = await pick({ directory: true, multiple: false, title: "A Lean project or folder of .lean files" });
    if (typeof r === "string") setSpec(r);
  };

  return (
    <div className="sheet-backdrop" onMouseDown={close}>
      <div className="sheet card lean-sheet" role="dialog" aria-label="Lean companion" onMouseDown={(e) => e.stopPropagation()}>
        <div className="sheet-head">
          <b>Lean companion</b>
          <span className="faint small trunc">{paper.meta.title}</span>
          <span className="grow" />
          <button type="button" className="icon-btn" onClick={close} aria-label="Close">
            ×
          </button>
        </div>
        <div className="sheet-body">
          <p className="muted small">
            A paper's Lean companion is the repository or folder with its formalization. Theorize reads its <span className="mono">.lean</span> files as text and lists their declarations, so you can link statements to them; nothing is built or run. It is pinned to a commit
            in <span className="mono">lean.lock</span>, like a library.
          </p>
          {!added && (
            <p className="small addon-notice" role="note">
              <span>Lean companions need the Lean add-on. Adding it downloads nothing.</span>
              <button type="button" className="btn ghost" onClick={() => void addAddon("lean")}>
                Add
              </button>
              <button type="button" className="btn ghost" onClick={() => openSettings("addons")}>
                Settings…
              </button>
            </p>
          )}
          {c && (
            <div className="courses-source lean-companion">
              <div className="trunc small">
                <span className="mono">{c.source}</span>
                {c.commit && <span className="faint mono"> at {shortCommit(c.commit)}</span>}
                <div className="faint">
                  {c.downloaded ? `${c.declarations} declaration${c.declarations === 1 ? "" : "s"} in ${c.files} file${c.files === 1 ? "" : "s"}${c.skipped ? ` (${c.skipped} too large or too many to read)` : ""}` : "Not downloaded on this computer yet"}
                </div>
              </div>
              <span className="grow" />
              {c.url && (
                <a className="btn ghost" href={c.url} target="_blank" rel="noreferrer" title="The repository at this commit">
                  <ExternalLink size={13} /> GitHub
                </a>
              )}
              {added &&
                (c.downloaded ? (
                  <button type="button" className="btn ghost" disabled={!!busy} onClick={() => void update(false)}>
                    Update
                  </button>
                ) : (
                  <button type="button" className="btn" disabled={!!busy} onClick={() => void update(true)}>
                    Download
                  </button>
                ))}
              <button type="button" className="btn ghost" disabled={!!busy} onClick={remove}>
                Remove
              </button>
            </div>
          )}
          {!c && added && (
            <form
              className="export-opt"
              onSubmit={(e) => {
                e.preventDefault();
                if (spec.trim()) void add();
              }}
            >
              <input className="field mono" value={spec} placeholder="github:owner/repo, a github.com link, or a folder" aria-label="Lean companion source" onChange={(e) => setSpec(e.target.value)} />
              {inTauri() && (
                <button type="button" className="btn ghost" onClick={() => void chooseFolder()}>
                  Folder…
                </button>
              )}
              <button type="submit" className="btn" disabled={!spec.trim() || !!busy}>
                Link
              </button>
            </form>
          )}
          <p className="faint small">
            Statements are linked by hand (open one and choose Link to a Lean declaration), or by the companion: a line <span className="mono">-- paper: lemma-2.1</span> before a declaration, a line <span className="mono">paper: lemma-2.1</span> in its docstring, or a
            Markdown table row naming <span className="mono">Lemma 2.1</span> and <span className="mono">`Full.name`</span>.
          </p>
          {busy && <p className="faint small">{busy}</p>}
          {error && (
            <p className="small fail" role="alert">
              {error}
            </p>
          )}
        </div>
      </div>
    </div>
  );
}

// ── a statement's link ───────────────────────────────────────────────────────

export function StatementLean({ paper, st }: { paper: PaperInfo; st: StatementInfo }) {
  const s = st.statement;
  const { added, loaded } = useLeanAddon();
  const [picking, setPicking] = useState(false);
  if (s.lean) {
    return (
      <div className="lean-link small" aria-label="Lean declaration">
        <span className="section-label">Lean</span>
        {added ? (
          <button className="chip lean-chip mono" title="Open its source beside the paper" onClick={() => void openLeanSource(paper.slug, s.lean!)}>
            {s.lean}
          </button>
        ) : (
          <span className="mono">{s.lean}</span>
        )}
        <span className="grow" />
        {!added && loaded && (
          <span className="addon-notice">
            Not opened: needs the Lean add-on
            <button type="button" className="btn ghost" onClick={() => void addAddon("lean")}>
              Add
            </button>
          </span>
        )}
        <button className="icon-btn" title="Unlink" aria-label="Unlink the Lean declaration" onClick={() => void linkStatement(paper.slug, s.id, null)}>
          <Unlink size={13} />
        </button>
      </div>
    );
  }
  if (!added) return null;
  if (!paper.lean?.downloaded) {
    return (
      <div className="lean-link small faint">
        <button className="btn ghost" onClick={openCompanionSheet}>
          <Link2 size={13} /> {paper.lean ? "Download the Lean companion…" : "Link a Lean companion…"}
        </button>
      </div>
    );
  }
  return picking ? (
    <DeclPicker paper={paper} onPick={(d) => void linkStatement(paper.slug, s.id, d.name).then(() => setPicking(false))} onClose={() => setPicking(false)} />
  ) : (
    <div className="lean-link small">
      <button className="btn ghost" onClick={() => setPicking(true)}>
        <Link2 size={13} /> Link to a Lean declaration…
      </button>
    </div>
  );
}

function DeclPicker({ paper, onPick, onClose }: { paper: PaperInfo; onPick(d: LeanDecl): void; onClose(): void }) {
  const decls = useLean((s) => s.decls[paper.slug]);
  const [q, setQ] = useState("");
  const [i, setI] = useState(0);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    loadDeclarations(paper.slug).catch((e: Error) => setError(e.message));
  }, [paper.slug]);
  const hits = useMemo(() => searchDecls(decls ?? [], q), [decls, q]);
  return (
    <div className="lean-picker" role="dialog" aria-label="Link to a Lean declaration">
      <input
        className="field mono"
        autoFocus
        value={q}
        placeholder="Search the companion's declarations"
        aria-label="Search declarations"
        onChange={(e) => {
          setQ(e.target.value);
          setI(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") onClose();
          else if (e.key === "ArrowDown") setI((x) => Math.min(hits.length - 1, x + 1));
          else if (e.key === "ArrowUp") setI((x) => Math.max(0, x - 1));
          else if (e.key === "Enter" && hits[i]) {
            e.preventDefault();
            onPick(hits[i]);
          }
        }}
      />
      {error && <div className="small fail">{error}</div>}
      <ul role="listbox" aria-label="Declarations">
        {!decls && !error && <li className="faint small">Reading…</li>}
        {decls && hits.length === 0 && <li className="faint small">Nothing matches.</li>}
        {hits.map((d, k) => (
          <li key={`${d.file}:${d.line}`} role="option" aria-selected={k === i} className={k === i ? "on" : ""} onMouseEnter={() => setI(k)} onMouseDown={(e) => e.preventDefault()} onClick={() => onPick(d)}>
            <span className="faint lean-kind">{d.kind}</span>
            <span className="mono trunc">{d.name}</span>
            <span className="grow" />
            <span className="faint small trunc">
              {d.file}:{d.line}
            </span>
          </li>
        ))}
      </ul>
      <div className="export-actions">
        <span className="grow" />
        <button className="btn ghost" onClick={onClose}>
          Cancel
        </button>
      </div>
    </div>
  );
}

// ── the source beside the paper ──────────────────────────────────────────────

export function useLeanSourceOpen(slug: string): boolean {
  return useLean((s) => s.source !== null && s.slug === slug);
}

export function LeanSourcePanel({ paper }: { paper: PaperInfo }) {
  const source = useLean((s) => (s.slug === paper.slug ? s.source : null));
  if (!source) return null;
  const d = source.decl;
  return (
    <section className="lean-source" aria-label="Lean source">
      <div className="lean-source-head">
        <span className="faint lean-kind">{d.kind}</span>
        <b className="mono trunc" title={d.name}>
          {d.name}
        </b>
        <span className="grow" />
        <span className="faint small mono trunc">
          {d.file}:{d.line}
        </span>
        {source.url && (
          <a className="icon-btn" href={source.url} target="_blank" rel="noreferrer" title="On GitHub, at the pinned commit" aria-label="Open on GitHub">
            <ExternalLink size={13} />
          </a>
        )}
        <button className="icon-btn" title="Close the Lean source" aria-label="Close the Lean source" onClick={closeLeanSource}>
          <X size={14} />
        </button>
      </div>
      <LeanCode source={source} />
    </section>
  );
}

const marked = Decoration.line({ class: "lean-decl-line" });

function LeanCode({ source }: { source: LeanSource }) {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!host.current) return;
    const { start, end, line } = source.decl;
    const doc = source.text;
    const range = StateField.define<DecorationSet>({
      create(state) {
        const marks = [];
        for (let n = Math.max(1, start); n <= Math.min(end, state.doc.lines); n++) marks.push(marked.range(state.doc.line(n).from));
        return Decoration.set(marks);
      },
      update: (v) => v,
      provide: (f) => EditorView.decorations.from(f),
    });
    const view = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc,
        extensions: [EditorState.readOnly.of(true), EditorView.editable.of(false), lineNumbers(), leanLanguage, codeHighlight, range, EditorView.lineWrapping],
      }),
    });
    const at = view.state.doc.line(Math.min(Math.max(1, line), view.state.doc.lines)).from;
    view.dispatch({ effects: EditorView.scrollIntoView(at, { y: "start", yMargin: 24 }) });
    return () => view.destroy();
  }, [source]);
  return <div className="lean-code" ref={host} />;
}
