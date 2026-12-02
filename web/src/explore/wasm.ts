// The native maths in the browser (theorize-wasm): Explore mode runs `th` sources here
// with no engine and no Python. Built by `just wasm` into src/wasm/pkg.

import init, { Session, shorthandToLatex } from "../wasm/pkg/theorize_wasm.js";
import type { Fact } from "../schema/generated/ts/Fact";
import type { TypeRef } from "../schema/generated/ts/TypeRef";
import type { Answer, DataSource, ObjectMeta, QueryOpts } from "../views/types";

let ready: Promise<unknown> | null = null;
export function loadWasm(): Promise<unknown> {
  ready ??= init();
  return ready;
}

export interface WasmObject extends ObjectMeta {
  line: number;
  repr: string;
}

export interface WasmParam {
  name: string;
  kind: string;
  domain: { kind: string; lo?: number; hi?: number; scale?: string };
  value: number;
  default: number;
}

export interface WasmRun {
  objects: WasmObject[];
  params: WasmParam[];
  checks: { label: string; expr: string; status: string; lhs: string | null; rhs: string | null; message: string | null }[];
  error: { message: string; line: number | null } | null;
}

/** A native session: run `th` source, move params, answer queries. */
export class NativeSession {
  private s: Session;
  private src = "";
  private gen = 0;
  last: WasmRun = { objects: [], params: [], checks: [], error: null };

  private constructor() {
    this.s = new Session();
  }

  static async create(): Promise<NativeSession> {
    await loadWasm();
    return new NativeSession();
  }

  /** Run a whole source (a fresh session each time, keeping moved param values). */
  run(src: string): WasmRun {
    const keep = Object.fromEntries(this.last.params.map((p) => [p.name, p.value]));
    this.s.free();
    this.s = new Session();
    for (const [n, v] of Object.entries(keep)) this.s.setParam(n, JSON.stringify(v));
    this.src = src;
    const raw = JSON.parse(this.s.run(src)) as {
      objects: { name: string; line: number; type: TypeRef; summary: string; latex: string | null; facts: Fact[]; views: string[]; queries: string[]; repr: string }[];
      params: WasmParam[];
      checks: WasmRun["checks"];
      error: WasmRun["error"];
    };
    this.gen++;
    this.last = { ...raw, objects: raw.objects.map((o) => ({ ...o })) };
    return this.last;
  }

  /** Move a param and re-run (native evaluation is instant). */
  setParam(name: string, value: number): WasmRun {
    this.s.setParam(name, JSON.stringify(value));
    const p = this.last.params.find((x) => x.name === name);
    if (p) p.value = value;
    return this.run(this.src);
  }

  /** A data source for the object `name`, re-queried after every run. */
  source(name: string): DataSource {
    const self = this;
    return {
      get version() {
        return `${name}#${self.gen}`;
      },
      async query(kind: string, args: Record<string, unknown> = {}, opts: QueryOpts = {}): Promise<Answer> {
        const r = opts.region;
        const region = r ? new Float64Array([r.lo[0], r.lo[1], r.hi[0], r.hi[1]]) : new Float64Array(0);
        const res = new Uint32Array(opts.resolution ?? []);
        const out = self.s.query(name, kind, JSON.stringify(args), region, res);
        const frames: ArrayBuffer[] = [];
        for (let i = 0; i < out.bufferCount; i++) frames.push((out.buffer(i) as Float64Array).slice().buffer);
        const payload = JSON.parse(out.payload);
        out.free();
        return { payload, frames };
      },
    };
  }
}

/** Shorthand (`x^2 + 1 over GF(5)`, `mu +- i`) to LaTeX; LaTeX passes through. */
export async function toLatex(src: string): Promise<string> {
  await loadWasm();
  try {
    return shorthandToLatex(src);
  } catch {
    return src;
  }
}

/** Synchronous version once `loadWasm()` has resolved. */
export function toLatexSync(src: string): string {
  try {
    return shorthandToLatex(src);
  } catch {
    return src;
  }
}
