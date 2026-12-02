// View kinds register here; the view area looks them up by the engine's view-kind id.

import type { ViewKindDef } from "./types";

const kinds = new Map<string, ViewKindDef>();

export function registerView(def: ViewKindDef) {
  kinds.set(def.kind, def);
}

export function viewKind(kind: string): ViewKindDef | undefined {
  return kinds.get(kind);
}

export function viewKinds(): ViewKindDef[] {
  return [...kinds.values()];
}

/** Display title of a view: "Phase plane: F". */
export function viewTitle(kind: string, name: string): string {
  return `${kinds.get(kind)?.title ?? kind}: ${name}`;
}
