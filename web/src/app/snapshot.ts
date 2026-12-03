// Snapshot: the active view's picture, copied to the clipboard.

import { toast, useApp } from "../engine/store";
import { copyViewImage } from "./figures";

export async function snapshotActiveView() {
  const id = useApp.getState().activeView;
  const el = (id ? document.querySelector<HTMLElement>(`[data-view-id="${id}"] .view`) : null) ?? document.querySelector<HTMLElement>(".view-area .view");
  if (!el) {
    toast("Open a view to snapshot it.");
    return;
  }
  await copyViewImage(el);
}
