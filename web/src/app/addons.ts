// Add-ons (product design §14.6.1): optional parts of Theorize, kept in their own folder
// in the app data. The app asks the engine for their state; Settings › Add-ons adds and
// removes them, and wherever an add-on would help the UI offers to add it.

import { create } from "zustand";
import { engine } from "../engine/client";
import { toast } from "../engine/store";
import type { AddonInfo } from "../schema/generated/ts/AddonInfo";

export const useAddons = create<{ addons: AddonInfo[]; loaded: boolean }>(() => ({ addons: [], loaded: false }));

export function setAddons(addons: AddonInfo[]) {
  useAddons.setState({ addons, loaded: true });
}

let pending: Promise<AddonInfo[]> | null = null;

/** Ask for the add-ons' state (one request at a time, however many ask). */
export function refreshAddons(): Promise<AddonInfo[]> {
  pending ??= engine()
    .ask({ type: "addons.list" }, "addons")
    .then((r) => {
      setAddons(r.addons);
      return r.addons;
    })
    .finally(() => {
      pending = null;
    });
  return pending;
}

/** Add an add-on's first part (Lean: L0, which downloads nothing). */
export async function addAddon(id: string): Promise<boolean> {
  try {
    const r = await engine().ask({ type: "addons.add", addon: id }, "addons");
    setAddons(r.addons);
    const a = r.addons.find((x) => x.id === id);
    toast(`${a?.name ?? id} add-on added`, "info");
    return true;
  } catch (e) {
    toast((e as Error).message, "error");
    return false;
  }
}

export function isAdded(addons: AddonInfo[], id: string): boolean {
  return addons.some((a) => a.id === id && a.state !== "not_added");
}

/** Whether the add-on is on this computer (false until the state has loaded). */
export function useAddon(id: string): boolean {
  return useAddons((s) => isAdded(s.addons, id));
}

/** The add-on's display name, for notices. */
export function addonName(addons: AddonInfo[], id: string): string {
  return addons.find((a) => a.id === id)?.name ?? id;
}

/** `12.3 MB`, `640 KB`, `0 bytes`. */
export function formatBytes(n: number): string {
  if (n < 1024) return `${n} byte${n === 1 ? "" : "s"}`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let u = 0;
  while (v >= 1024 && u < units.length - 1) {
    v /= 1024;
    u++;
  }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${units[u]}`;
}
