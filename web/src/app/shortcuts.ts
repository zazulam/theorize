// Global shortcuts (product design §8.3). Editor-local keys (⇧↵, ⌘↵) live in the editor.

import { useEffect } from "react";
import { interrupt, runDoc, saveDoc, useApp } from "../engine/store";
import { openExport } from "./ExportSheet";
import { newScratchpad } from "./Palette";
import { openSettings } from "./SettingsSheet";
import { snapshotActiveView } from "./snapshot";

export function useShortcuts(openPalette: () => void) {
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      if (!mod) return;
      const active = useApp.getState().active;
      const k = e.key.toLowerCase();
      if (k === "k") {
        e.preventDefault();
        openPalette();
      } else if (k === "enter" && e.shiftKey && active) {
        e.preventDefault();
        void runDoc(active);
      } else if (k === "." && active) {
        e.preventDefault();
        void interrupt(active);
      } else if (k === "e" && e.shiftKey && active) {
        e.preventDefault();
        openExport();
      } else if (k === "s" && e.shiftKey) {
        e.preventDefault();
        void snapshotActiveView();
      } else if (k === "s" && active) {
        e.preventDefault();
        void saveDoc(active);
      } else if (k === ",") {
        e.preventDefault();
        openSettings();
      } else if (k === "n") {
        e.preventDefault();
        void newScratchpad();
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [openPalette]);
}
