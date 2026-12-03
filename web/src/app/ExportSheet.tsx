// File → Export as HTML… (product design F9): one self-contained page with the prose,
// maths, figures and (optionally) the code with its outputs. Live views on screen go in
// as pictures of what they show; the engine draws the others where it can.

import { useEffect, useRef, useState } from "react";
import { useApp } from "../engine/store";
import { exportHtml } from "./figures";

export function openExport() {
  if (useApp.getState().active) useApp.setState({ exportOpen: true });
}

export function ExportSheet() {
  const open = useApp((s) => s.exportOpen);
  const doc = useApp((s) => (s.active ? s.open[s.active] : undefined));
  const [code, setCode] = useState(() => localStorage.getItem("theorize.export.code") === "1");
  const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false);
  const submit = useRef<HTMLButtonElement>(null);
  const close = () => useApp.setState({ exportOpen: false });
  useEffect(() => {
    if (!open) return;
    setPath("");
    // Focus Export after the key that opened the dialog (Enter in the palette) is done,
    // so its keypress doesn't press the button.
    const t = setTimeout(() => submit.current?.focus(), 50);
    return () => clearTimeout(t);
  }, [open]);
  useEffect(() => {
    if (!open) return;
    const h = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [open]);
  if (!open || !doc) return null;
  const name = doc.doc.path.split("/").pop()!.replace(/\.md$/, "");
  const fallback = `export/${name}.html`;
  const go = async () => {
    setBusy(true);
    localStorage.setItem("theorize.export.code", code ? "1" : "0");
    // The dialog closes first so it isn't over the views being pictured.
    close();
    await exportHtml(doc.doc.id, { code, path: path.trim() || null });
    setBusy(false);
  };
  return (
    <div className="sheet-backdrop" onMouseDown={close}>
      <form
        className="sheet card export-sheet"
        role="dialog"
        aria-label="Export as HTML"
        onMouseDown={(e) => e.stopPropagation()}
        onSubmit={(e) => {
          e.preventDefault();
          void go();
        }}
      >
        <div className="sheet-head">
          <b>Export as HTML</b>
          <span className="faint small mono">{doc.doc.path}</span>
          <span className="grow" />
          <button type="button" className="icon-btn" onClick={close} aria-label="Close">
            ×
          </button>
        </div>
        <div className="sheet-body">
          <p className="muted small">
            One self-contained file: the prose and maths, figures, claims and outputs. Live views become pictures of what they show now; views not on screen are drawn by the engine
            where it can.
          </p>
          <label className="export-opt">
            <input type="checkbox" checked={code} onChange={(e) => setCode(e.target.checked)} /> Include code
          </label>
          <label className="export-opt">
            <span className="muted small">Save to</span>
            <input className="field mono" value={path} placeholder={fallback} onChange={(e) => setPath(e.target.value)} aria-label="Path in the workspace" />
          </label>
          <div className="export-actions">
            <span className="grow" />
            <button type="button" className="btn ghost" onClick={close}>
              Cancel
            </button>
            <button type="submit" className="btn primary" disabled={busy} ref={submit}>
              Export
            </button>
          </div>
        </div>
      </form>
    </div>
  );
}
