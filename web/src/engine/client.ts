// The engine client: typed requests, query helper, event fan-out.

import type { ClientMsg } from "../schema/generated/ts/ClientMsg";
import type { EngineMsg } from "../schema/generated/ts/EngineMsg";
import type { Query } from "../schema/generated/ts/Query";
import type { QueryResult } from "../schema/generated/ts/QueryResult";
import type { Frame } from "./codec";
import type { Transport } from "./transport";

export type Msg<T extends EngineMsg["type"]> = Extract<EngineMsg, { type: T }>;

export class EngineError extends Error {
  constructor(
    message: string,
    readonly code: string,
  ) {
    super(message);
  }
}

let seq = 0;
const nextId = () => `c${++seq}`;

export interface QueryAnswer {
  result: QueryResult;
  frames: ArrayBuffer[];
}

export class EngineClient {
  private listeners = new Set<(m: EngineMsg, frames: ArrayBuffer[]) => void>();

  constructor(readonly transport: Transport) {
    transport.onEvent((f) => this.dispatch(f));
  }

  private dispatch(f: Frame) {
    for (const l of this.listeners) l(f.header as unknown as EngineMsg, f.frames);
  }

  /** Subscribe to engine events; returns an unsubscribe function. */
  on(cb: (m: EngineMsg, frames: ArrayBuffer[]) => void): () => void {
    this.listeners.add(cb);
    return () => this.listeners.delete(cb);
  }

  /** Send a message; resolves with the reply (rejects with EngineError on `error`). */
  async request(msg: ClientMsg): Promise<{ msg: EngineMsg; frames: ArrayBuffer[] }> {
    const f = await this.transport.request({ ...(msg as Record<string, unknown>), id: nextId() } as Record<string, unknown> & { id: string });
    const m = f.header as unknown as EngineMsg;
    if (m.type === "error") throw new EngineError(m.message, m.code);
    return { msg: m, frames: f.frames };
  }

  /** Typed request: asserts the reply's type. */
  async ask<T extends EngineMsg["type"]>(msg: ClientMsg, want: T): Promise<Msg<T>> {
    const r = await this.request(msg);
    if (r.msg.type !== want) throw new EngineError(`expected ${want}, got ${r.msg.type}`, "protocol");
    return r.msg as Msg<T>;
  }

  /** Run a query on an engine object. */
  async query(q: Omit<Query, "id" | "priority" | "progressive" | "coalesceKey"> & Partial<Query>): Promise<QueryAnswer> {
    const query: Query = {
      id: `q_${Date.now().toString(36)}${(++seq).toString(36)}` as Query["id"],
      priority: "interactive",
      progressive: false,
      coalesceKey: null,
      ...q,
    } as Query;
    const r = await this.request({ type: "query", query });
    if (r.msg.type !== "result") throw new EngineError(`expected a result, got ${r.msg.type}`, "protocol");
    const result = r.msg as unknown as QueryResult;
    return { result, frames: r.frames };
  }

  interrupt(doc: string) {
    return this.transport.interrupt(doc);
  }
}

let current: EngineClient | null = null;

export function setEngine(c: EngineClient) {
  current = c;
}

/** The connected engine (throws before connection). */
export function engine(): EngineClient {
  if (!current) throw new Error("not connected to an engine");
  return current;
}

export function hasEngine(): boolean {
  return current !== null;
}
