// Give a paper its LaTeX source: a .tex, a .zip or .tar.gz of the source, a folder, or
// (for an arXiv paper) its e-print. The statements are then read from it and merged
// with the ones the reader added by hand, by kind and number.

import { useEffect, useState } from "react";
import { inTauri } from "../engine/transport";
import { toast } from "../engine/store";
import type { PaperInfo } from "../schema/generated/ts/PaperInfo";
import { askPapers, reportText } from "./papers";

export function SourceSheet({ paper, onClose }: { paper: PaperInfo; onClose(): void }) {
  const [spec, setSpec] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const h = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [onClose]);

  const add = async (source: string | null) => {
    setBusy(source === null || !/[/\\.]/.test(source) ? "Downloading the source from arXiv…" : "Reading the source…");
    setError(null);
    try {
      const r = await askPapers({ type: "papers.add_source", slug: paper.slug, source }, true);
      if (r?.report) toast(reportText(r.report), r.report.removed.length ? "error" : "info");
      onClose();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(null);
    }
  };
  const choose = async () => {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const r = await open({ multiple: false, directory: false, title: "The paper’s LaTeX source", filters: [{ name: "LaTeX source", extensions: ["tex", "zip", "gz", "tgz", "tar"] }] });
    if (typeof r === "string") setSpec(r);
  };

  return (
    <div className="sheet-backdrop" onMouseDown={onClose}>
      <form
        className="sheet card paper-form"
        role="dialog"
        aria-label="Add LaTeX source"
        onMouseDown={(e) => e.stopPropagation()}
        onSubmit={(e) => {
          e.preventDefault();
          if (spec.trim()) void add(spec.trim());
        }}
      >
        <div className="sheet-head">
          <b>{paper.has_source ? "Replace the LaTeX source" : "Add LaTeX source"}</b>
          <span className="grow" />
          <button type="button" className="icon-btn" onClick={onClose} aria-label="Close">
            ×
          </button>
        </div>
        <div className="sheet-body">
          <p className="muted small">
            With the paper’s LaTeX, its theorems, lemmas, definitions and equations are listed from the source, with what each depends on. Statements you added keep their anchors, read
            marks and pages: each is matched with the source’s by kind and number. The source is kept in <span className="mono">papers/{paper.slug}/source/</span>.
          </p>
          {paper.meta.arxiv && (
            <div className="export-opt">
              <span className="small grow">
                arXiv:{paper.meta.arxiv} <span className="faint">(downloads its source now)</span>
              </span>
              <button type="button" className="btn" disabled={!!busy} onClick={() => void add(null)}>
                From arXiv
              </button>
            </div>
          )}
          <div className="export-opt">
            <input className="field mono" value={spec} placeholder="A .tex, .zip or .tar.gz on this computer, a folder, or an arXiv identifier" aria-label="LaTeX source" onChange={(e) => setSpec(e.target.value)} autoFocus />
            {inTauri() && (
              <button type="button" className="btn ghost" onClick={() => void choose()}>
                File…
              </button>
            )}
            <button type="submit" className="btn primary" disabled={!spec.trim() || !!busy}>
              Add
            </button>
          </div>
          {busy && <p className="faint small">{busy}</p>}
          {error && (
            <p className="small fail" role="alert">
              {error}
            </p>
          )}
        </div>
      </form>
    </div>
  );
}
