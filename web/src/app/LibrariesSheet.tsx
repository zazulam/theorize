// Libraries: scratchpads to import from beyond this workspace's own. Installed ones come
// from a GitHub repository or a folder (`from <name>/… import F`); yours is a folder every
// workspace imports from (`from my/… import F`). An installed library's Python definitions
// run here only once it is allowed to; native ones never run code on this computer.

import { useEffect, useState } from "react";
import { create } from "zustand";
import { engine } from "../engine/client";
import { toast, useApp } from "../engine/store";
import { inTauri } from "../engine/transport";
import type { Libraries } from "../schema/generated/ts/Libraries";
import type { LibraryPad } from "../schema/generated/ts/LibraryPad";
import { AddonNotice } from "./AddonNotice";

const useLibraries = create<{ open: boolean }>(() => ({ open: false }));

export function openLibraries() {
  useLibraries.setState({ open: true });
}

/** Copy the active scratchpad into your library (asks before replacing one). */
export async function addToMyLibrary() {
  const doc = useApp.getState().active;
  if (!doc) return;
  const send = (overwrite: boolean) =>
    engine().ask(
      { type: "libraries.add_personal", doc, overwrite },
      "libraries",
    );
  try {
    await send(false);
  } catch (e) {
    const msg = (e as Error).message;
    if (!msg.includes("replace it?") || !confirm(msg)) {
      if (!msg.includes("replace it?")) toast(msg, "error");
      return;
    }
    await send(true);
  }
  const path = useApp.getState().open[doc]?.doc.path ?? "";
  const name = path.split("/").pop()?.replace(/\.md$/, "") ?? "";
  toast(
    `Added to your library: import it anywhere with from my/${name} import …`,
    "info",
  );
}

const short = (c: string | null) => (c ? c.slice(0, 12) : "");

function Pads({ pads }: { pads: LibraryPad[] }) {
  if (pads.length === 0)
    return <div className="faint small">No scratchpads yet.</div>;
  return (
    <ul className="library-pads small">
      {pads.map((p) => {
        const line = p.names.length
          ? `from ${p.path} import ${p.names.join(", ")}`
          : null;
        return (
          <li key={p.path}>
            {line ? (
              <button
                type="button"
                className="library-import mono"
                title="Copy this import line"
                onClick={() => {
                  void navigator.clipboard?.writeText(line);
                  toast("Import line copied", "info");
                }}
              >
                {line}
              </button>
            ) : (
              <span className="mono">{p.path}</span>
            )}
            {!line && <span className="faint"> · no definitions</span>}
          </li>
        );
      })}
    </ul>
  );
}

export function LibrariesSheet() {
  const open = useLibraries((s) => s.open);
  const active = useApp((s) => s.active);
  const [libs, setLibs] = useState<Libraries | null>(null);
  const [spec, setSpec] = useState("");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const close = () => useLibraries.setState({ open: false });

  const run = async (
    label: string,
    msg: Parameters<ReturnType<typeof engine>["ask"]>[0],
  ) => {
    setBusy(label);
    setError(null);
    try {
      const r = await engine().ask(msg, "libraries");
      setLibs(r.libraries);
      return true;
    } catch (e) {
      setError((e as Error).message);
      return false;
    } finally {
      setBusy(null);
    }
  };
  useEffect(() => {
    if (!open) return;
    setSpec("");
    setName("");
    setError(null);
    void run("Loading…", { type: "libraries.list" });
    const h = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [open]);
  if (!open) return null;

  const add = async () => {
    if (!spec.trim()) return;
    const ok = await run("Fetching…", {
      type: "libraries.add",
      source: spec.trim(),
      name: name.trim() || null,
    });
    if (ok) {
      setSpec("");
      setName("");
    }
  };
  const chooseFolder = async () => {
    const { open: pick } = await import("@tauri-apps/plugin-dialog");
    const r = await pick({
      directory: true,
      multiple: false,
      title: "A folder of scratchpads",
    });
    if (typeof r === "string") setSpec(r);
  };
  const missing = libs?.installed.some((l) => !l.downloaded);

  return (
    <div className="sheet-backdrop" onMouseDown={close}>
      <div
        className="sheet card courses-sheet"
        role="dialog"
        aria-label="Libraries"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="sheet-head">
          <b>Libraries</b>
          <span className="grow" />
          <button
            type="button"
            className="icon-btn"
            onClick={close}
            aria-label="Close"
          >
            ×
          </button>
        </div>
        <div className="sheet-body">
          <p className="muted small">
            Import definitions from a library with{" "}
            <span className="mono">from name/scratchpad import F</span>. Click
            an import line to copy it. Importing Python definitions runs that
            Python on this computer: from an installed library, only once you
            allow it.
          </p>

          <div className="section-label">Your library</div>
          <p className="faint small">
            <span className="mono">{libs?.personal_path}</span>: shared by all
            your workspaces as <span className="mono">my/…</span>. Open that
            folder as a workspace to edit it; saved changes re-run the
            scratchpads that import them.
          </p>
          {libs && <Pads pads={libs.personal} />}
          {active && (
            <div className="export-actions">
              <span className="grow" />
              <button
                type="button"
                className="btn ghost"
                disabled={!!busy}
                onClick={async () => {
                  await addToMyLibrary();
                  await run("Loading…", { type: "libraries.list" });
                }}
              >
                Add this scratchpad to your library
              </button>
            </div>
          )}

          <div className="export-actions">
            <span className="section-label">Installed in this workspace</span>
            <span className="grow" />
            {missing && (
              <button
                type="button"
                className="btn"
                disabled={!!busy}
                onClick={() =>
                  void run("Downloading…", {
                    type: "libraries.update",
                    name: null,
                    locked: true,
                  })
                }
              >
                Download missing
              </button>
            )}
          </div>
          {libs?.installed.length === 0 && (
            <p className="faint small">None yet.</p>
          )}
          {libs?.installed.map((l) => (
            <div key={l.name} className="library">
              <div className="courses-source">
                <div className="trunc small">
                  <b className="mono">{l.name}</b>{" "}
                  <span className="faint mono">{l.source}</span>
                  {l.commit && (
                    <span className="faint mono"> at {short(l.commit)}</span>
                  )}
                  {!l.downloaded && (
                    <div className="warn">
                      Not downloaded on this computer yet
                    </div>
                  )}
                </div>
                <span className="grow" />
                <label
                  className="library-python small"
                  title="Let this library's Python definitions run on this computer when imported"
                >
                  <input
                    type="checkbox"
                    checked={l.python}
                    disabled={!!busy}
                    onChange={(e) => {
                      const allow = e.target.checked;
                      if (
                        allow &&
                        !confirm(
                          `Allow ${l.name} to run Python on this computer? Its Python definitions run when you import them, and like any Python they can read and change your files. Only allow code you trust.`,
                        )
                      )
                        return;
                      void run(allow ? "Allowing…" : "Saving…", {
                        type: "libraries.allow_python",
                        name: l.name,
                        allow,
                      });
                    }}
                  />
                  Allow Python
                </label>
                <button
                  type="button"
                  className="btn ghost"
                  disabled={!!busy}
                  onClick={() =>
                    void run("Updating…", {
                      type: "libraries.update",
                      name: l.name,
                      locked: false,
                    })
                  }
                >
                  Update
                </button>
                <button
                  type="button"
                  className="btn ghost"
                  disabled={!!busy}
                  onClick={() => {
                    if (
                      confirm(
                        `Stop using ${l.name}? Scratchpads that import from it will show an error.`,
                      )
                    )
                      void run("Removing…", {
                        type: "libraries.remove",
                        name: l.name,
                      });
                  }}
                >
                  Remove
                </button>
              </div>
              <AddonNotice ids={l.requires} what={`The library ${l.name}`} />
              <Pads pads={l.scratchpads} />
            </div>
          ))}

          <form
            className="export-opt"
            onSubmit={(e) => {
              e.preventDefault();
              void add();
            }}
          >
            <input
              className="field mono"
              value={spec}
              placeholder="github:owner/repo, a github.com link, or a folder"
              aria-label="Library source"
              onChange={(e) => setSpec(e.target.value)}
            />
            <input
              className="field mono library-name"
              value={name}
              placeholder="name"
              aria-label="Library name"
              onChange={(e) => setName(e.target.value)}
            />
            {inTauri() && (
              <button
                type="button"
                className="btn ghost"
                onClick={() => void chooseFolder()}
              >
                Folder…
              </button>
            )}
            <button
              type="submit"
              className="btn"
              disabled={!spec.trim() || !!busy}
            >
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
