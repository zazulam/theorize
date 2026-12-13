// Settings (product design §6.11). Tabs; so far Add-ons (§14.6.1): each add-on with its
// state, the space it uses, its parts, and Add / Remove. Removing deletes the add-on's
// own folder in the app data and nothing in any workspace.

import { useEffect, useState } from "react";
import { create } from "zustand";
import { engine } from "../engine/client";
import { toast } from "../engine/store";
import type { AddonInfo } from "../schema/generated/ts/AddonInfo";
import { formatBytes, setAddons, useAddons } from "./addons";
import "./settings.css";

const TABS = [{ id: "addons", label: "Add-ons" }] as const;
type Tab = (typeof TABS)[number]["id"];

const useSettings = create<{ open: boolean; tab: Tab }>(() => ({ open: false, tab: "addons" }));

export function openSettings(tab: Tab = "addons") {
  useSettings.setState({ open: true, tab });
}

export function SettingsSheet() {
  const open = useSettings((s) => s.open);
  const tab = useSettings((s) => s.tab);
  const close = () => useSettings.setState({ open: false });
  useEffect(() => {
    if (!open) return;
    const h = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [open]);
  if (!open) return null;
  return (
    <div className="sheet-backdrop" onMouseDown={close}>
      <div className="sheet card settings-sheet" role="dialog" aria-label="Settings" onMouseDown={(e) => e.stopPropagation()}>
        <div className="sheet-head">
          <b>Settings</b>
          <span className="grow" />
          <button type="button" className="icon-btn" onClick={close} aria-label="Close">
            ×
          </button>
        </div>
        <div className="settings-tabs" role="tablist">
          {TABS.map((t) => (
            <button key={t.id} type="button" role="tab" aria-selected={tab === t.id} className={tab === t.id ? "on" : ""} onClick={() => useSettings.setState({ tab: t.id })}>
              {t.label}
            </button>
          ))}
        </div>
        <div className="sheet-body" role="tabpanel">
          {tab === "addons" && <AddonsTab />}
        </div>
      </div>
    </div>
  );
}

function AddonsTab() {
  const addons = useAddons((s) => s.addons);
  const loaded = useAddons((s) => s.loaded);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const run = async (label: string, msg: Parameters<ReturnType<typeof engine>["ask"]>[0]) => {
    setBusy(label);
    setError(null);
    try {
      const r = await engine().ask(msg, "addons");
      setAddons(r.addons);
      return r;
    } catch (e) {
      setError((e as Error).message);
      return null;
    } finally {
      setBusy(null);
    }
  };
  useEffect(() => {
    void run("Loading…", { type: "addons.list" });
  }, []);
  return (
    <>
      <p className="muted small">
        Add-ons are parts of Theorize you add when you want them. Each keeps everything in its own folder on this computer, and removing one never changes your workspaces.
      </p>
      {!loaded && busy && <p className="faint small">{busy}</p>}
      {addons.map((a) => (
        <Addon
          key={a.id}
          a={a}
          busy={!!busy}
          onAdd={() => void run("Adding…", { type: "addons.add", addon: a.id })}
          onRemove={async () => {
            if (!confirm(`Remove the ${a.name} add-on? This deletes its folder (${formatBytes(a.bytes)}). Your workspaces keep their companions and links.`)) return;
            const r = await run("Removing…", { type: "addons.remove", addon: a.id });
            if (r) toast(`${a.name} add-on removed${r.freed ? `: ${formatBytes(r.freed)} freed` : ""}`, "info");
          }}
        />
      ))}
      {error && (
        <p className="small fail" role="alert">
          {error}
        </p>
      )}
    </>
  );
}

function Addon({ a, busy, onAdd, onRemove }: { a: AddonInfo; busy: boolean; onAdd(): void; onRemove(): void }) {
  const added = a.state !== "not_added";
  return (
    <section className="addon" aria-label={`${a.name} add-on`}>
      <div className="addon-head">
        <b>{a.name}</b>
        <span className={`addon-state ${added ? "on" : ""}`}>{added ? "Added" : "Not added"}</span>
        {added && <span className="faint small">{formatBytes(a.bytes)} used</span>}
        <span className="grow" />
        {added ? (
          <button type="button" className="btn ghost" disabled={busy} onClick={onRemove}>
            Remove
          </button>
        ) : (
          <button type="button" className="btn primary" disabled={busy} onClick={onAdd}>
            Add
          </button>
        )}
      </div>
      <p className="small">{a.summary}</p>
      <table className="addon-parts small">
        <tbody>
          {a.parts.map((p) => (
            <tr key={p.id}>
              <th scope="row">{p.name}</th>
              <td>
                <div>{p.gives}</div>
                <div className="faint">Downloads: {p.downloads}</div>
              </td>
              <td className="addon-part-state">{!p.available ? <span className="faint">Not available yet</span> : p.installed ? "Added" : <span className="faint">Not added</span>}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {added && (
        <p className="faint small">
          Folder: <span className="mono">{a.folder}</span>
          {a.added ? ` · added ${a.added}` : ""}
        </p>
      )}
    </section>
  );
}
