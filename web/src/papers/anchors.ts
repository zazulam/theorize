// Anchors in the editor: `{@lemma-2.1}` in prose renders as a chip that opens the paper
// pane at the statement; `@lemma-2.1` after a claim is marked, and ⌘-click (Ctrl-click)
// opens it.

import { EditorView, WidgetType } from "@codemirror/view";
import { openAnchor } from "./papers";

export class AnchorWidget extends WidgetType {
  constructor(readonly key: string) {
    super();
  }
  eq(o: AnchorWidget) {
    return o.key === this.key;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = "anchor-chip";
    el.dataset.anchor = this.key;
    el.setAttribute("role", "link");
    el.title = "Open the statement in the paper";
    el.textContent = this.key;
    el.addEventListener("mousedown", (e) => e.preventDefault());
    el.addEventListener("click", (e) => {
      e.preventDefault();
      void openAnchor(this.key);
    });
    return el;
  }
}

/** ⌘-click (Ctrl-click) on an anchor in a cell opens it. */
export const anchorClicks = EditorView.domEventHandlers({
  mousedown(e) {
    if (!(e.metaKey || e.ctrlKey)) return false;
    const el = (e.target as HTMLElement | null)?.closest?.(".cm-anchor[data-anchor]");
    if (!el) return false;
    e.preventDefault();
    void openAnchor(el.getAttribute("data-anchor") ?? "");
    return true;
  },
});
