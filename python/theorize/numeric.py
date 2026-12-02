"""Vectorised evaluation of user callables for the engine's ``eval`` requests.

Strategies, tried in order and remembered per function:
1. call once with whole NumPy arrays (works for arithmetic and NumPy functions);
2. call once with float64 torch tensors (works for torch code that broadcasts);
3. call point by point with Python numbers (always works, slowest).
"""

from __future__ import annotations

import numpy as np

from .objects import HostFunction, _as_tuple


def _to_numpy(x):
    if hasattr(x, "detach"):
        x = x.detach().cpu().numpy()
    return np.asarray(x)


def _shape_out(out, n, dim, complex_out):
    """Normalise a batched result to an (n, dim) array, or None if it isn't one."""
    comps = list(out) if isinstance(out, (tuple, list)) else None
    if comps is not None:
        if len(comps) != dim:
            return None
        cols = [np.broadcast_to(_to_numpy(c), (n,)) for c in comps]
        arr = np.stack(cols, axis=1)
    else:
        arr = _to_numpy(out)
        if arr.shape == (n,) and dim == 1:
            arr = arr.reshape(n, 1)
        elif arr.shape == (n, dim):
            pass
        elif arr.shape == (dim, n):
            arr = arr.T
        elif arr.ndim == 0 and dim == 1:
            arr = np.full((n, 1), arr.item())
        else:
            return None
    return arr.astype(complex if complex_out else float)


def evaluate(fn: HostFunction, pts: np.ndarray):
    """Evaluate ``fn`` at ``pts`` (shape (n, nvars); complex functions get (n,) complex).

    Returns (values of shape (n, dim), strategy name)."""
    complex_mode = fn.kind == "complex"
    n = pts.shape[0]
    dim = fn.dim or (1 if fn.kind in ("real", "complex") else fn.nvars)
    args = [pts] if complex_mode else [pts[:, k] for k in range(fn.nvars)]
    order = [fn._strategy] if fn._strategy else []
    order += [s for s in ("numpy", "torch", "loop") if s not in order]
    last_err = None
    for s in order:
        try:
            if s == "numpy":
                with np.errstate(all="ignore"):
                    out = _shape_out(fn.f(*args), n, dim, complex_mode)
            elif s == "torch":
                try:
                    import torch
                except ImportError:
                    continue
                out = _shape_out(fn.f(*[torch.from_numpy(np.ascontiguousarray(a)) for a in args]), n, dim, complex_mode)
            else:
                out = np.empty((n, dim), dtype=complex if complex_mode else float)
                for i in range(n):
                    a = [complex(pts[i])] if complex_mode else [float(v) for v in pts[i]]
                    try:
                        r = _as_tuple(fn.f(*a))
                        out[i] = [complex(_item(c)) if complex_mode else float(_item(c)) for c in r]
                    except (ZeroDivisionError, OverflowError, ValueError):
                        out[i] = np.nan
        except Exception as e:  # this strategy doesn't fit the function; try the next
            last_err = e
            continue
        if out is not None:
            fn._strategy = s
            return out, s
    raise RuntimeError(f"could not evaluate {fn!r}: {last_err}")


def _item(c):
    return c.item() if hasattr(c, "item") else c
