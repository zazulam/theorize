"""The engine ↔ host wire format.

Each message is self-delimiting, the same framing the engine uses on its socket:

    [u32 header_len][JSON header][u32 n][u64 len, bytes] * n      (little-endian)

Frames of 1 MB or more travel through shared memory instead: the bytes go to a file in
the workspace's ``.theorize/shm/`` folder, the frame is sent empty, and the header lists
``"_shm": [[index, path, length], ...]``. The reader takes the bytes and deletes the file.
"""

from __future__ import annotations

import json
import math
import os
import struct
import uuid

SHM_MIN = 1 << 20


def clean(v):
    """JSON-safe copy: non-finite floats become None (the engine's JSON has no NaN)."""
    if isinstance(v, float):
        return v if math.isfinite(v) else None
    if isinstance(v, dict):
        return {str(k): clean(x) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [clean(x) for x in v]
    return v


class Wire:
    def __init__(self, rfile, wfile, shm_dir=None):
        self.r = rfile
        self.w = wfile
        self.shm_dir = shm_dir

    def send(self, header: dict, frames=()):
        frames = [bytes(f) if not isinstance(f, (bytes, bytearray, memoryview)) else f for f in frames]
        shm = []
        if self.shm_dir:
            for i, f in enumerate(frames):
                if len(f) >= SHM_MIN:
                    os.makedirs(self.shm_dir, exist_ok=True)
                    path = os.path.join(self.shm_dir, f"h-{uuid.uuid4().hex}.bin")
                    with open(path, "wb") as out:
                        out.write(f)
                    shm.append([i, path, len(f)])
                    frames[i] = b""
        if shm:
            header = dict(header, _shm=shm)
        h = json.dumps(clean(header), separators=(",", ":"), allow_nan=False).encode()
        parts = [struct.pack("<I", len(h)), h, struct.pack("<I", len(frames))]
        for f in frames:
            parts.append(struct.pack("<Q", len(f)))
            parts.append(f)
        self.w.write(b"".join(parts))
        self.w.flush()

    def _read(self, n):
        buf = self.r.read(n)
        if buf is None or len(buf) < n:
            raise EOFError("engine closed the connection")
        return buf

    def recv(self):
        (hl,) = struct.unpack("<I", self._read(4))
        header = json.loads(self._read(hl))
        (n,) = struct.unpack("<I", self._read(4))
        frames = []
        for _ in range(n):
            (ln,) = struct.unpack("<Q", self._read(8))
            frames.append(self._read(ln) if ln else b"")
        for i, path, ln in header.pop("_shm", []):
            with open(path, "rb") as f:
                frames[i] = f.read(ln)
            try:
                os.unlink(path)
            except OSError:
                pass
        return header, frames
