// Papers: add one from a PDF on this computer, an arXiv identifier or a link to a PDF.
// It is kept in this workspace (papers/) and never uploaded; arXiv papers and links are
// downloaded only when you press Add, as libraries are.

import { useEffect, useState } from "react";
import { engine } from "../engine/client";
import { inTauri } from "../engine/transport";
import { openPaperPane, setPapers, usePapers } from "./papers";
import "./papers.css";

export function PapersSheet() {
  const open = usePapers((s) => s.sheet);
  const papers = usePapers((s) => s.papers);
  const [spec, setSpec] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const close = () => usePapers.setState({ sheet: false });

  const run = async (label: string, msg: Parameters<ReturnType<typeof engine>["ask"]>[0]) => {
    setBusy(label);
    setError(null);
    try {
      const r = await engine().ask(msg, "papers");
      setPapers(r.papers);
      return r;
    } catch (e) {
      setError((e as Error).message);
      return null;
    } finally {
      setBusy(null);
    }
  };
  useEffect(() => {
    if (!open) return;
    setSpec("");
    setError(null);
    void run("Loading…", { type: "papers.list" });
    const h = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [open]);
  if (!open) return null;

  const add = async () => {
    const source = spec.trim();
    if (!source) return;
    const local = !/^(https?:|arxiv:)/i.test(source) && !/^\d{4}\.\d{4,5}(v\d+)?$/.test(source);
    const r = await run(local ? "Copying…" : "Downloading…", { type: "papers.add", source });
    if (r?.added) {
      setSpec("");
      close();
      await openPaperPane(r.added);
    }
  };
  const choosePdf = async () => {
    const { open: pick } = await import("@tauri-apps/plugin-dialog");
    const r = await pick({ multiple: false, directory: false, title: "A paper (PDF)", filters: [{ name: "PDF", extensions: ["pdf"] }] });
    if (typeof r === "string") setSpec(r);
  };

  return (
    <div className="sheet-backdrop" onMouseDown={close}>
      <div className="sheet card courses-sheet" role="dialog" aria-label="Papers" onMouseDown={(e) => e.stopPropagation()}>
        <div className="sheet-head">
          <b>Papers</b>
          <span className="grow" />
          <button type="button" className="icon-btn" onClick={close} aria-label="Close">
            ×
          </button>
        </div>
        <div className="sheet-body">
          <p className="muted small">
            Read a paper beside your scratchpads, and cite its statements from claims: <span className="mono">check … @lemma-2.1</span>. Papers are kept in this workspace’s{" "}
            <span className="mono">papers/</span> folder and are never uploaded. An arXiv paper or a link is downloaded only when you press Add; from arXiv, its LaTeX source comes too, and
            the paper’s theorems, lemmas, definitions and equations are listed from it.
          </p>

          <div className="section-label">In this workspace</div>
          {papers.length === 0 && <p className="faint small">None yet.</p>}
          {papers.map((p) => (
            <div key={p.slug} className="library">
              <div className="courses-source">
                <div className="trunc small">
                  <b>{p.meta.title}</b>
                  {p.meta.authors.length > 0 && <span className="faint"> · {p.meta.authors.join(", ")}</span>}
                  <div className="faint mono">
                    @{p.slug}: · {p.meta.arxiv ? `arXiv:${p.meta.arxiv}` : p.meta.url ? p.meta.url : (p.meta.file ?? "")} · {p.statements.length} statement{p.statements.length === 1 ? "" : "s"}
                    {p.has_source ? " · LaTeX source" : ""}
                  </div>
                </div>
                <span className="grow" />
                <button
                  type="button"
                  className="btn ghost"
                  onClick={() => {
                    close();
                    void openPaperPane(p.slug);
                  }}
                >
                  Open
                </button>
                <button
                  type="button"
                  className="btn ghost"
                  disabled={!!busy}
                  onClick={() => {
                    if (confirm(`Remove “${p.meta.title}” and its folder papers/${p.slug}? Anchors citing it will name nothing.`)) void run("Removing…", { type: "papers.remove", slug: p.slug });
                  }}
                >
                  Remove
                </button>
              </div>
            </div>
          ))}

          <form
            className="export-opt"
            onSubmit={(e) => {
              e.preventDefault();
              void add();
            }}
          >
            <input className="field mono" value={spec} placeholder="A PDF on this computer, an arXiv identifier, or a link to a PDF" aria-label="Paper source" onChange={(e) => setSpec(e.target.value)} />
            {inTauri() && (
              <button type="button" className="btn ghost" onClick={() => void choosePdf()}>
                PDF…
              </button>
            )}
            <button type="submit" className="btn" disabled={!spec.trim() || !!busy}>
              Add
            </button>
          </form>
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
