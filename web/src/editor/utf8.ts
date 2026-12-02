// The engine counts text positions in UTF-8 bytes; CodeMirror and JS strings count
// UTF-16 code units. These convert between the two for one text.

/** UTF-8 length of a JS string. */
export function utf8Len(s: string): number {
  let n = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c < 0x80) n += 1;
    else if (c < 0x800) n += 2;
    else if (c >= 0xd800 && c <= 0xdbff && i + 1 < s.length) {
      // surrogate pair: one 4-byte code point
      n += 4;
      i++;
    } else n += 3;
  }
  return n;
}

/**
 * Convert many UTF-16 positions in `text` to byte offsets in one pass.
 * Positions may be in any order; the result is in the same order.
 */
export function toBytes(text: string, positions: number[]): number[] {
  const order = positions.map((p, i) => [p, i] as const).sort((a, b) => a[0] - b[0]);
  const out = new Array<number>(positions.length);
  let i = 0;
  let bytes = 0;
  for (const [p, k] of order) {
    if (p - i > 0) {
      bytes += utf8Len(text.slice(i, p));
      i = p;
    }
    out[k] = bytes;
  }
  return out;
}

/**
 * Convert many byte offsets in `text` to UTF-16 positions in one pass.
 * An offset inside a multi-byte character snaps to that character's start.
 */
export function fromBytes(text: string, offsets: number[]): number[] {
  const order = offsets.map((b, i) => [b, i] as const).sort((a, b) => a[0] - b[0]);
  const out = new Array<number>(offsets.length);
  let pos = 0;
  let bytes = 0;
  for (const [b, k] of order) {
    while (pos < text.length) {
      const c = text.charCodeAt(pos);
      const w = c < 0x80 ? 1 : c < 0x800 ? 2 : c >= 0xd800 && c <= 0xdbff ? 4 : 3;
      if (bytes + w > b) break;
      bytes += w;
      pos += w === 4 ? 2 : 1;
    }
    out[k] = pos;
  }
  return out;
}

/** Hex SHA-256 of a string's UTF-8 bytes. */
export async function sha256Hex(s: string): Promise<string> {
  const buf = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s));
  return Array.from(new Uint8Array(buf), (b) => b.toString(16).padStart(2, "0")).join("");
}
