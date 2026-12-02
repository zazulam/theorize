// The engine's message framing (technical design §6.4):
//   [u32 header_len][JSON header][u32 n][u64 len, bytes] * n      little-endian
// Text messages are plain JSON with no frames.

import type { ArrayRef } from "../schema/generated/ts/ArrayRef";

export interface Frame {
  /** The JSON header: `{ type, id, re?, ...body }`. */
  header: Record<string, unknown> & { type: string; id?: string; re?: string };
  /** Binary arrays referenced from the payload by index. */
  frames: ArrayBuffer[];
}

export function decode(data: ArrayBuffer | string): Frame {
  if (typeof data === "string") return { header: JSON.parse(data), frames: [] };
  const view = new DataView(data);
  let at = 0;
  const hl = view.getUint32(at, true);
  at += 4;
  const header = JSON.parse(new TextDecoder().decode(new Uint8Array(data, at, hl)));
  at += hl;
  const n = view.getUint32(at, true);
  at += 4;
  const frames: ArrayBuffer[] = [];
  for (let i = 0; i < n; i++) {
    const len = Number(view.getBigUint64(at, true));
    at += 8;
    frames.push(data.slice(at, at + len));
    at += len;
  }
  return { header, frames };
}

/** A typed view of an array the payload references (`{ buffer, dtype, shape, byteOffset }`). */
export function array(ref: ArrayRef | number | undefined, frames: ArrayBuffer[]): Float64Array {
  if (ref === undefined) return new Float64Array(0);
  if (typeof ref === "number") return new Float64Array(frames[ref] ?? new ArrayBuffer(0));
  const buf = frames[ref.buffer];
  if (!buf) return new Float64Array(0);
  return new Float64Array(buf, ref.byteOffset ?? 0);
}

export function isArrayRef(v: unknown): v is ArrayRef {
  return typeof v === "object" && v !== null && "buffer" in v && "shape" in v;
}
