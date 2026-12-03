// Launcher (product design §6.1): new workspace, open folder, Explore, recents, examples.

import { useEffect, useState } from "react";
import "./launcher.css";

interface Recent {
  name: string;
  root: string;
  opened: string;
}

const EXAMPLES = [
  { id: "hopf", title: "Hopf bifurcation", blurb: "a Python vector field, a limit cycle, a claim across μ" },
  { id: "ml", title: "Edge of stability and spectra", blurb: "an MLP at 2/η, Marchenko–Pastur, a Hessian density (installs torch)" },
  { id: "algebra", title: "Characters and equivariance", blurb: "S₄'s character table, representations, a CNN under rotations (installs torch and Sage)" },
  { id: "native-tour", title: "A tour of native maths", blurb: "fields, matrices, complex functions, groups, rings — no Python" },
];

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

async function pickFolder(title: string): Promise<string | null> {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const r = await open({ directory: true, multiple: false, title });
  return typeof r === "string" ? r : null;
}

export function Launcher({ onOpen, onExplore }: { onOpen(root: string): Promise<void>; onExplore(): void }) {
  const [recent, setRecent] = useState<Recent[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    void invoke<Recent[]>("recent_workspaces").then(setRecent).catch(() => setRecent([]));
  }, []);
  const go = async (f: () => Promise<string | null>) => {
    setError(null);
    setBusy(true);
    try {
      const root = await f();
      if (root) await onOpen(root);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="launcher" data-tauri-drag-region>
      <div className="launcher-inner">
        <h1 className="math launcher-title">
          <svg className="launcher-mark" viewBox="200 170 624 584" aria-hidden="true">
            <circle cx="512" cy="302" r="104" fill="#ece8df" />
            <circle cx="332" cy="614" r="104" fill="#ff7b6b" />
            <circle cx="692" cy="614" r="104" fill="#8cc8ff" />
          </svg>
          Theorize
        </h1>
        <p className="muted">Write ideas, see every object, test claims, work with your agent.</p>
        <div className="launcher-actions">
          <button className="btn primary" disabled={busy} onClick={() => go(async () => {
            const dir = await pickFolder("Choose a folder for the new workspace");
            return dir ? invoke<string>("create_workspace", { dir, name: null }) : null;
          })}>
            New workspace…
          </button>
          <button className="btn" disabled={busy} onClick={() => go(async () => {
            const dir = await pickFolder("Open a workspace folder");
            if (!dir) return null;
            try {
              await onOpen(dir);
              return null;
            } catch (e) {
              if (String(e).includes("theorize.toml") && confirm(`${dir} is not a Theorize workspace yet. Make it one?`)) return invoke<string>("create_workspace", { dir, name: null });
              throw e;
            }
          })}>
            Open folder…
          </button>
          <button className="btn" onClick={onExplore}>
            Explore (no code)
          </button>
        </div>
        {error && <div className="fail launcher-error">{error}</div>}
        <div className="section-label">Recent</div>
        {recent.length === 0 ? (
          <div className="faint">Workspaces you open appear here.</div>
        ) : (
          <ul className="launcher-list">
            {recent.map((r) => (
              <li key={r.root}>
                <button onClick={() => go(async () => r.root)}>
                  <span>{r.name}</span>
                  <span className="faint mono">{r.root.replace(/^\/Users\/[^/]+/, "~")}</span>
                  <span className="faint">{ago(r.opened)}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
        <div className="section-label">Lessons</div>
        <ul className="launcher-list">
          <li>
            <button disabled={busy} onClick={() => go(async () => {
              const dest = await pickFolder("Where should the Lessons workspace go?");
              return dest ? invoke<string>("create_lessons", { dest }) : null;
            })}>
              <span className="math">Lessons</span>
              <span className="faint">courses with exercises: linear algebra, calculus, algebra, probability, machine learning</span>
            </button>
          </li>
        </ul>
        <div className="faint small launcher-note">
          Makes a “lessons” folder there. Choosing the same place again adds new lessons and leaves the ones you’ve worked in as they are.
        </div>
        <div className="section-label">Examples</div>
        <ul className="launcher-list">
          {EXAMPLES.map((x) => (
            <li key={x.id}>
              <button disabled={busy} onClick={() => go(async () => {
                const dest = await pickFolder(`Where should “${x.title}” go?`);
                return dest ? invoke<string>("create_example", { id: x.id, dest }) : null;
              })}>
                <span className="math">{x.title}</span>
                <span className="faint">{x.blurb}</span>
              </button>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}

function ago(iso: string): string {
  const s = (Date.now() - new Date(iso).getTime()) / 1000;
  if (s < 3600) return `${Math.max(1, Math.round(s / 60))} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} hours ago`;
  if (s < 2 * 86400) return "yesterday";
  return `${Math.round(s / 86400)} days ago`;
}
