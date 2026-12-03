// The view interface (technical design §9.3). A view kind renders one object from its
// query answers. The same component serves engine objects (workspace) and Explore mode
// (WebAssembly session), through `DataSource`.

import type { ComponentType } from "react";
import type { Fact } from "../schema/generated/ts/Fact";
import type { TypeRef } from "../schema/generated/ts/TypeRef";

/** What a view knows about its object. */
export interface ObjectMeta {
  name: string;
  type: TypeRef;
  summary: string;
  latex?: string | null;
  facts: Fact[];
  views: string[];
  queries: string[];
}

export interface QueryOpts {
  /** `{ lo: [xmin, ymin], hi: [xmax, ymax] }` */
  region?: { lo: number[]; hi: number[] } | null;
  resolution?: number[] | null;
}

export interface Answer {
  /** The JSON payload (shape depends on the query kind; see the engine's native queries). */
  payload: any; // eslint-disable-line @typescript-eslint/no-explicit-any
  /** Binary frames; payload fields like `{ buffer, dtype, shape, byteOffset }` index into them. */
  frames: ArrayBuffer[];
}

/** Where a view's data comes from. */
export interface DataSource {
  /** Changes whenever the object's value changes; views re-query when it does. */
  readonly version: string;
  query(kind: string, args?: Record<string, unknown>, opts?: QueryOpts): Promise<Answer>;
}

/** An item a view can select; the inspector shows it. */
export interface SelectedItem {
  kind: string;
  title: string;
  facts: { label: string; value: string; approx?: boolean }[];
  data?: unknown;
}

/** Another object of the same document (for views that draw several, e.g. plot overlays). */
export interface Sibling {
  name: string;
  meta: ObjectMeta;
  source: DataSource;
}

export interface ViewProps {
  object: ObjectMeta;
  source: DataSource;
  /** Persisted view state (camera, trajectories, mode, …). */
  state: Record<string, unknown>;
  setState(patch: Record<string, unknown>): void;
  /** Select an item (or clear with null): the inspector shows it. */
  select(item: SelectedItem | null): void;
  /** Report hover coordinates for the status bar, e.g. "(0.31, 0.12)"; null on leave. */
  setCursor(text: string | null): void;
  width: number;
  height: number;
  /**
   * The shared selection for this object, made in another view of it (§8.1 linking):
   * e.g. a subgroup picked in the lattice, to highlight in the Cayley graph. `data` is
   * whatever the selecting view put in its `SelectedItem.data`.
   */
  linked?: SelectedItem | null;
  /** The document's other objects, when the view lives in a document. */
  others?: Sibling[];
}

export interface ViewKindDef {
  /** Engine view-kind id, e.g. "phase", "plot", "domain-colouring", "cayley". */
  kind: string;
  /** Title prefix: "Phase plane". */
  title: string;
  /** Display modes shown as a segmented control in the header (state.mode). */
  modes?: string[];
  Component: ComponentType<ViewProps>;
}
