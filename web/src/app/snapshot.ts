// Snapshot: the active view's picture, copied to the clipboard (and kept for the session).

import { toast, useApp } from "../engine/store";

export async function snapshotActiveView() {
  const s = useApp.getState();
  const id = s.activeView;
  const el = id ? document.querySelector(`[data-view-id="${id}"] canvas`) : document.querySelector(".view canvas");
  if (!(el instanceof HTMLCanvasElement)) {
    toast("Open a view to snapshot it.");
    return;
  }
  const blob = await new Promise<Blob | null>((r) => el.toBlob(r, "image/png"));
  if (!blob) return;
  try {
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
    toast("Snapshot copied to the clipboard.");
  } catch {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = "snapshot.png";
    a.click();
  }
}
