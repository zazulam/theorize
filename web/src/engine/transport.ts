// How the UI reaches the engine:
// - in the desktop app, Tauri commands (the engine runs in-process);
// - in a browser during development, WebSocket to `theorize serve --http 127.0.0.1:7357`.

import { decode, type Frame } from "./codec";

export interface Transport {
  /** Send a client message (`{ type, id, ...body }`); resolves with the reply frame. */
  request(msg: Record<string, unknown> & { id: string }): Promise<Frame>;
  /** Engine events (messages without `re`). */
  onEvent(cb: (f: Frame) => void): void;
  /** Interrupt a document's running cell without waiting for the engine. */
  interrupt(doc: string): Promise<void>;
  readonly kind: "tauri" | "ws";
}

export function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export class TauriTransport implements Transport {
  readonly kind = "tauri" as const;
  private listeners: ((f: Frame) => void)[] = [];

  static async connect(): Promise<TauriTransport> {
    const t = new TauriTransport();
    const { invoke, Channel } = await import("@tauri-apps/api/core");
    const ch = new Channel<ArrayBuffer | number[]>();
    ch.onmessage = (data) => {
      const buf = data instanceof ArrayBuffer ? data : new Uint8Array(data).buffer;
      const f = decode(buf);
      for (const l of t.listeners) l(f);
    };
    await invoke("engine_subscribe", { channel: ch });
    return t;
  }

  async request(msg: Record<string, unknown> & { id: string }): Promise<Frame> {
    const { invoke } = await import("@tauri-apps/api/core");
    const data = await invoke<ArrayBuffer>("engine_request", { msg });
    return decode(data);
  }

  onEvent(cb: (f: Frame) => void) {
    this.listeners.push(cb);
  }

  async interrupt(doc: string) {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("engine_interrupt", { doc });
  }
}

export class WsTransport implements Transport {
  readonly kind = "ws" as const;
  private ws!: WebSocket;
  private pending = new Map<string, (f: Frame) => void>();
  private listeners: ((f: Frame) => void)[] = [];

  static connect(url: string): Promise<WsTransport> {
    const t = new WsTransport();
    return new Promise((resolve, reject) => {
      const ws = new WebSocket(url);
      ws.binaryType = "arraybuffer";
      ws.onopen = () => resolve(t);
      ws.onerror = () => reject(new Error(`can't reach the engine at ${url}; run \`theorize serve --http\``));
      ws.onmessage = (ev) => {
        const f = decode(ev.data);
        const re = f.header.re;
        if (re && t.pending.has(re)) {
          const cb = t.pending.get(re)!;
          t.pending.delete(re);
          cb(f);
        } else {
          for (const l of t.listeners) l(f);
        }
      };
      t.ws = ws;
    });
  }

  request(msg: Record<string, unknown> & { id: string }): Promise<Frame> {
    return new Promise((resolve) => {
      this.pending.set(msg.id, resolve);
      this.ws.send(JSON.stringify(msg));
    });
  }

  onEvent(cb: (f: Frame) => void) {
    this.listeners.push(cb);
  }

  async interrupt(doc: string) {
    await this.request({ id: `i${Date.now()}`, type: "host.interrupt", doc });
  }
}
