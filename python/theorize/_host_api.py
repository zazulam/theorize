"""The parts of ``th`` that talk to the engine: params, claims and queries.

Outside a Theorize host (plain ``python``), params keep their default values, claims are
printed, and queries are unavailable.
"""

from __future__ import annotations

import linecache
import math
import re
import sys

from . import _params

# Set by theorize.host when running inside the engine.
conn = None

_ASSIGN = re.compile(r"^\s*([A-Za-z_]\w*)\s*=\s*(?:[A-Za-z_]\w*\.)?param\s*\(")


def _caller_line(depth=2):
    f = sys._getframe(depth)
    line = linecache.getline(f.f_code.co_filename, f.f_lineno)
    return line, f.f_lineno, f.f_code.co_filename


def param(*args, log=False, int=False, name=None):
    """A reactive param: ``mu = th.param("mu", 0.3, -1, 1)`` or ``mu = th.param(0.3, -1, 1)``.

    The value lives in the engine; dragging its slider (or an agent's ``set_param``)
    updates every reader. ``log=True`` makes a log-scale slider (lo > 0); ``int=True``
    an integer one.
    """
    if args and isinstance(args[0], str):
        name, args = args[0], args[1:]
    if name is None:
        line, _, _ = _caller_line()
        m = _ASSIGN.match(line or "")
        if not m:
            raise TypeError('give the param a name: th.param("mu", 0.3, -1, 1)')
        name = m.group(1)
    nums = [float(a) for a in args]
    if len(nums) == 1:
        v = nums[0]
        lo, hi = v - max(1.0, abs(v)), v + max(1.0, abs(v))
    elif len(nums) == 3:
        v, lo, hi = nums
    else:
        raise TypeError("write th.param(name, value, lo, hi)")
    kind = "int" if int else "real"
    if conn is None:
        _params.set_values({name: round(v) if int else v})
    else:
        reply = conn.request(
            {"type": "param.declare", "name": name, "value": v, "lo": lo, "hi": hi, "log": bool(log), "int": bool(int)}
        )
        if reply.get("error"):
            raise ValueError(reply["error"])
        val = reply["value"]
        _params.set_values({name: round(val) if int else val})
    return _params.Param(name, kind, lo, hi)


# ── claims ──────────────────────────────────────────────────────────────────


def _num(x):
    if hasattr(x, "item") and getattr(x, "ndim", 0) == 0:
        x = x.item()
    if isinstance(x, _params.Param):
        x = x.value
    return x


def _fmt(x):
    x = _num(x)
    if isinstance(x, float):
        return f"{x:.6g}"
    s = repr(x)
    return s if len(s) <= 120 else s[:117] + "…"


def _claim_text(depth=3):
    line, lineno, _ = _caller_line(depth)
    text = (line or "").strip()
    return text, lineno


class ClaimResult:
    """What a claim call returns: truthy when it passed; not echoed as a cell's value."""

    __slots__ = ("status", "label")

    def __init__(self, status, label):
        self.status = status
        self.label = label

    def __bool__(self):
        return self.status == "pass"

    def __repr__(self):
        return f"<claim {self.label!r}: {self.status}>"


class _Check:
    """Claims. Each call records one claim for the current cell.

    - ``th.check(cond, label)``: passes when ``cond`` is true;
    - ``th.check.approx(a, b, tol=1e-9, label=...)``: passes when |a − b| ≤ tol·max(1, |b|);
    - ``th.check.equal(a, b, label=...)``: exact equality (arrays compare elementwise).
    """

    def _record(self, status, label, lhs=None, rhs=None, err=None, tol=None, message=None):
        text, line = _claim_text(4)
        c = {
            "label": label or text,
            "expr": text,
            "status": status,
            "lhs": None if lhs is None else _fmt(lhs),
            "rhs": None if rhs is None else _fmt(rhs),
            "err": err,
            "tol": tol,
            "message": message,
            "line": line,
        }
        if conn is None:
            print(f"[{status}] {c['label']}")
        else:
            conn.checks.append(c)
        return ClaimResult(status, c["label"])

    def __call__(self, cond, label=None):
        try:
            ok = bool(_num(cond)) if not hasattr(cond, "all") else bool(cond.all())
        except Exception as e:
            return self._record("error", label, message=f"{type(e).__name__}: {e}")
        return self._record("pass" if ok else "fail", label, lhs=cond)

    def approx(self, a, b, tol=1e-9, label=None):
        a, b = _num(a), _num(b)
        try:
            err = abs(a - b)
            if hasattr(err, "max"):
                err = float(err.max())
            scale = max(1.0, float(abs(b)) if not hasattr(b, "max") else float(abs(b).max()))
            err = float(err)
        except Exception as e:
            return self._record("error", label, a, b, message=f"{type(e).__name__}: {e}")
        ok = math.isfinite(err) and err <= tol * scale
        return self._record("pass" if ok else "fail", label, a, b, err=err, tol=tol)

    def equal(self, a, b, label=None):
        a, b = _num(a), _num(b)
        try:
            eq = a == b
            ok = bool(eq.all()) if hasattr(eq, "all") else bool(eq)
        except Exception as e:
            return self._record("error", label, a, b, message=f"{type(e).__name__}: {e}")
        return self._record("pass" if ok else "fail", label, a, b)

    def true(self, cond, label=None):
        return self(cond, label)


check = _Check()


# ── queries ─────────────────────────────────────────────────────────────────


class QueryError(RuntimeError):
    pass


def query(obj, kind, **args):
    """Ask the engine a question about ``obj`` (a function, field, matrix, or a name)."""
    if conn is None:
        raise RuntimeError("th.query needs the Theorize engine (run this in a Theorize document)")
    reply, frames = conn.request_with_frames({"type": "query", "target": conn.target(obj), "kind": kind, "args": args})
    if reply.get("error"):
        raise QueryError(reply["error"])
    return _attach(reply.get("payload"), frames, reply.get("buffers", []))


def _attach(payload, frames, refs):
    """Replace buffer indices in the payload by NumPy arrays."""
    if not frames:
        return payload
    import numpy as np

    arrays = {}
    for r in refs:
        i = r.get("frame")
        if i is not None and i < len(frames):
            a = np.frombuffer(frames[i], dtype=np.float64)
            arrays[i] = a.reshape(r.get("shape") or [-1])

    def walk(v):
        if isinstance(v, dict):
            if set(v) >= {"frame", "shape"} and v.get("frame") in arrays:
                return arrays[v["frame"]]
            return {k: walk(x) for k, x in v.items()}
        if isinstance(v, list):
            return [walk(x) for x in v]
        return v

    return walk(payload)


def fixed_points(F, lo=(-3, -3), hi=(3, 3)):
    """Equilibria of a 2-D field: list of dicts with ``point``, ``kind``, ``eigenvalues``."""
    r = query(F, "analysis.fixedPoints", region={"lo": list(lo), "hi": list(hi)})
    return r.get("items", r)


class NoLimitCycle(Exception):
    pass


class LimitCycle:
    def __init__(self, d, origin):
        self.raw = d
        self.point = tuple(d["point"])
        self.period = d["period"]
        self.multiplier = d["multiplier"]
        self.stability = d["stability"]
        self._origin = origin

    def radius(self):
        """Distance from the section's origin (the enclosed equilibrium) to the cycle."""
        return math.hypot(self.point[0] - self._origin[0], self.point[1] - self._origin[1])

    def __repr__(self):
        return f"LimitCycle(radius={self.radius():.6g}, period={self.period:.6g}, {self.stability})"


def limit_cycle(F, near, origin=(0.0, 0.0)):
    """The limit cycle of a 2-D field crossing the ray from ``origin`` through ``near``."""
    dx, dy = near[0] - origin[0], near[1] - origin[1]
    n = math.hypot(dx, dy) or 1.0
    r = query(F, "analysis.limitCycles", origin=list(origin), direction=[dx / n, dy / n])
    items = r.get("items", []) if isinstance(r, dict) else []
    if not items:
        raise NoLimitCycle(f"no limit cycle crosses the ray from {tuple(origin)} towards {tuple(near)}")
    best = min(items, key=lambda c: math.hypot(c["point"][0] - near[0], c["point"][1] - near[1]))
    return LimitCycle(best, origin)
