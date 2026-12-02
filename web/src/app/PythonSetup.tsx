// First-run environment setup (product design §6.2), in the desktop app: shown when a
// scratchpad has Python cells and the workspace's environment doesn't exist yet.

import { useEffect, useState } from "react";
import { inTauri } from "../engine/transport";
import { useApp } from "../engine/store";

interface Status {
  state: "ready" | "missing" | "no-uv";
  python: string | null;
  packs: string[];
  requirements: string[];
  dir: string | null;
}

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export function PythonSetup() {
  const doc = useApp((s) => (s.active ? s.open[s.active] : undefined));
  const hasPython = !!doc?.doc.blocks.some((b) => b.kind === "cell" && b.lang === "python");
  const [status, setStatus] = useState<Status | null>(null);
  const [root, setRoot] = useState<string | null>(null);
  const [dismissed, setDismissed] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!inTauri() || !hasPython || status) return;
    void invoke<{ root: string } | null>("engine_current").then(async (cur) => {
      if (!cur) return;
      setRoot(cur.root);
      setStatus(await invoke<Status>("python_status", { root: cur.root }));
    });
  }, [hasPython, status]);
  if (!status || status.state === "ready" || dismissed) return null;
  return (
    <div className="sheet-backdrop">
      <div className="sheet card setup" role="dialog" aria-label="Set up Python">
        <div className="sheet-head">
          <b className="math">Set up Python for Theorize</b>
        </div>
        <div className="sheet-body">
          {status.state === "no-uv" ? (
            <p className="muted">
              Python cells need an environment, and <span className="mono">uv</span> wasn’t found to create one. Install uv (docs.astral.sh/uv), or set{" "}
              <span className="mono">[python] executable</span> in theorize.toml to a Python that has NumPy. Native cells run without Python.
            </p>
          ) : (
            <>
              <p className="muted">
                Theorize keeps its own Python, private to its folder; nothing touches your system Python. Packs for this workspace:
              </p>
              <ul className="setup-packs">
                {status.packs.map((p) => (
                  <li key={p}>
                    <span className="pass">✓</span> <b>{p}</b> <span className="faint">{PACKS[p] ?? ""}</span>
                  </li>
                ))}
              </ul>
              <div className="faint small mono">installs {status.requirements.join(", ")}</div>
              <div className="faint small">Add torch, jax or sage under [python] packs in theorize.toml.</div>
            </>
          )}
          {error && <pre className="fail small">{error}</pre>}
          <div className="setup-actions">
            <button className="btn ghost" onClick={() => setDismissed(true)}>
              Later
            </button>
            {status.state === "missing" && (
              <button
                className="btn primary"
                disabled={installing}
                onClick={async () => {
                  setInstalling(true);
                  setError(null);
                  try {
                    setStatus(await invoke<Status>("python_install", { root }));
                  } catch (e) {
                    setError(String(e));
                  } finally {
                    setInstalling(false);
                  }
                }}
              >
                {installing ? "Installing… (about a minute the first time)" : "Install"}
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

const PACKS: Record<string, string> = {
  core: "numbers, symbols, the Theorize host",
  torch: "models, autodiff, Apple GPU (MPS)",
  jax: "JAX",
  sage: "groups, rings, number theory (passagemath)",
  umap: "UMAP / t-SNE",
};
