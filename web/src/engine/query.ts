// Data sources for views, and the hook that runs a query and keeps it current.

import { useEffect, useRef, useState } from "react";
import type { ObjectRecord } from "../schema/generated/ts/ObjectRecord";
import type { Answer, DataSource, QueryOpts, Sibling } from "../views/types";
import { engine } from "./client";

/** An engine object as a data source (re-queries when its version changes). */
export function engineSource(o: ObjectRecord): DataSource {
  return {
    version: `${o.id}@${o.version}`,
    async query(kind, args = {}, opts: QueryOpts = {}): Promise<Answer> {
      const { result, frames } = await engine().query({
        oid: o.id,
        atVersion: 0,
        kind,
        args: args as never,
        region: (opts.region ?? null) as never,
        resolution: opts.resolution ?? null,
      });
      if (result.status === "error") throw new Error(String((result.payload as { message?: string })?.message ?? "query failed"));
      return { payload: result.payload, frames };
    },
  };
}

export interface QueryState<T> {
  data: T | null;
  error: string | null;
  /** True while a newer answer is on its way (the previous data stays shown). */
  busy: boolean;
}

/**
 * Run `kind` on `source` whenever the source's version or the arguments change.
 * Late answers to superseded requests are dropped.
 */
export function useQuery<T = Answer>(
  source: DataSource | null,
  kind: string | null,
  args: Record<string, unknown> = {},
  opts: QueryOpts = {},
  map?: (a: Answer) => T,
): QueryState<T> {
  const [st, setSt] = useState<QueryState<T>>({ data: null, error: null, busy: false });
  const seq = useRef(0);
  const key = JSON.stringify([source?.version, kind, args, opts]);
  useEffect(() => {
    if (!source || !kind) return;
    const n = ++seq.current;
    setSt((s) => ({ ...s, busy: true }));
    source
      .query(kind, args, opts)
      .then((a) => {
        if (n !== seq.current) return;
        setSt({ data: map ? map(a) : (a as unknown as T), error: null, busy: false });
      })
      .catch((e: Error) => {
        if (n !== seq.current) return;
        setSt((s) => ({ data: s.data, error: e.message, busy: false }));
      });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return st;
}

/** A document's objects as views see them (for overlays), by first name. */
export function siblingsOf(objects: Record<string, ObjectRecord>): Sibling[] {
  return Object.values(objects)
    .filter((o) => o.names[0] && !o.names[0].startsWith("_") && o.status !== "error")
    .map((o) => ({
      name: o.names[0],
      meta: { name: o.names[0], type: o.type, summary: o.summary, latex: o.latex, facts: o.facts, views: o.views, queries: o.queries },
      source: engineSource(o),
    }));
}
