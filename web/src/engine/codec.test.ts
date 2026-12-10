import { describe, expect, it } from "vitest";
import { array, decode, isArrayRef } from "./codec";

/** Frame a message the way the engine does: [u32 hl][header][u32 n]([u64 len][bytes])*. */
function encode(header: object, frames: ArrayBuffer[]): ArrayBuffer {
  const h = new TextEncoder().encode(JSON.stringify(header));
  const size = 4 + h.length + 4 + frames.reduce((s, f) => s + 8 + f.byteLength, 0);
  const buf = new ArrayBuffer(size);
  const view = new DataView(buf);
  const bytes = new Uint8Array(buf);
  let at = 0;
  view.setUint32(at, h.length, true);
  at += 4;
  bytes.set(h, at);
  at += h.length;
  view.setUint32(at, frames.length, true);
  at += 4;
  for (const f of frames) {
    view.setBigUint64(at, BigInt(f.byteLength), true);
    at += 8;
    bytes.set(new Uint8Array(f), at);
    at += f.byteLength;
  }
  return buf;
}

describe("decode", () => {
  it("reads a text message as plain JSON with no frames", () => {
    expect(decode('{"type":"ok","id":"1"}')).toEqual({ header: { type: "ok", id: "1" }, frames: [] });
  });

  it("reads the header and every binary frame, in order", () => {
    const a = new Float64Array([1, 2.5, -3]).buffer;
    const b = new Float64Array([42]).buffer;
    const m = decode(encode({ type: "query.result", re: "q1", label: "μ" }, [a, b]));
    expect(m.header).toEqual({ type: "query.result", re: "q1", label: "μ" });
    expect(m.frames.map((f) => [...new Float64Array(f)])).toEqual([[1, 2.5, -3], [42]]);
  });

  it("handles a framed message with no arrays", () => {
    expect(decode(encode({ type: "ok" }, [])).frames).toEqual([]);
  });
});

describe("array", () => {
  const frames = [new Float64Array([1, 2, 3, 4]).buffer];

  it("resolves a frame index or an array reference", () => {
    expect([...array(0, frames)]).toEqual([1, 2, 3, 4]);
    expect([...array({ buffer: 0, dtype: "f64", shape: [2], byteOffset: 16 } as never, frames)]).toEqual([3, 4]);
  });

  it("gives an empty array for a missing reference or frame", () => {
    expect(array(undefined, frames).length).toBe(0);
    expect(array(7, frames).length).toBe(0);
    expect(array({ buffer: 3, dtype: "f64", shape: [1] } as never, frames).length).toBe(0);
  });

  it("recognises array references", () => {
    expect(isArrayRef({ buffer: 0, shape: [2] })).toBe(true);
    expect(isArrayRef({ buffer: 0 })).toBe(false);
    expect(isArrayRef(null)).toBe(false);
  });
});
