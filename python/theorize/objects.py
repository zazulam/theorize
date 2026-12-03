"""Object constructors and the description of Python values for the engine.

``describe(name, value)`` turns a value bound by a cell into an object record for the
engine: type, one-line summary, facts, and when possible a **native form** (``th``
source) so the engine can analyse the object with its own maths. Functions whose native
form can't be found stay host functions: the engine samples them through ``eval``.
"""

from __future__ import annotations

import inspect
import math
import numbers
import random

from . import _params, _trace
from ._trace import TraceError

# ── function objects ────────────────────────────────────────────────────────


class HostFunction:
    """A Python callable with a declared shape. Call it like the function it wraps."""

    kind = "real"  # real | field | complex | curve | map
    type_name = "RealFunction"

    def __init__(self, f, nvars=None, dim=None, label=None):
        if not callable(f):
            raise TypeError(f"{type(self).__name__} needs a callable, got {type(f).__name__}")
        self.f = f
        self.nvars = nvars if nvars is not None else _arity(f, default=self._default_nvars())
        self.dim = dim
        self.label = label
        self._native = None  # cached (sources, params) or TraceError
        self._strategy = None  # how batched evaluation worked last time

    def _default_nvars(self):
        return 1

    def __call__(self, *args, **kwargs):
        return self.f(*args, **kwargs)

    def __repr__(self):
        return f"{type(self).__name__}({_fname(self.f)})"

    # canonical variable names for the native form
    def vars(self):
        if self.kind == "complex":
            return ["z"]
        if self.kind == "curve":
            return ["t"]
        return ["x", "y", "z", "w"][: self.nvars] if self.nvars <= 4 else [f"x{i}" for i in range(1, self.nvars + 1)]

    def trace(self):
        """Native component sources and params, or raise TraceError."""
        if self._native is None:
            try:
                self._native = _trace.trace(self.f, self.vars())
            except TraceError as e:
                self._native = e
            except Exception as e:  # the function failed on symbols in some other way
                self._native = TraceError(f"{type(e).__name__}: {e}")
        if isinstance(self._native, TraceError):
            raise self._native
        return self._native


class Function(HostFunction):
    """A real function ℝⁿ → ℝ, e.g. ``th.Function(lambda x, y: x**2 - y**2)``."""


class VectorField(HostFunction):
    """A vector field ℝⁿ → ℝⁿ, e.g. ``th.VectorField(lambda x, y: (-y, x))``."""

    kind = "field"
    type_name = "VectorField"

    def _default_nvars(self):
        return 2


class ComplexFunction(HostFunction):
    """A complex function ℂ → ℂ, e.g. ``th.ComplexFunction(lambda z: (z**2 - 1) / (z**2 + 1))``."""

    kind = "complex"
    type_name = "ComplexFunction"

    def __init__(self, f, label=None):
        super().__init__(f, nvars=1, dim=1, label=label)


class Curve(HostFunction):
    """A parametrised curve t ↦ (x(t), y(t), …)."""

    kind = "curve"
    type_name = "Curve"

    def __init__(self, f, dim=None, label=None):
        super().__init__(f, nvars=1, dim=dim, label=label)


class Map(HostFunction):
    """An iterated map x ↦ f(x) (one variable per component)."""

    kind = "map"
    type_name = "Map"


def _arity(f, default=1):
    try:
        sig = inspect.signature(f)
    except (TypeError, ValueError):
        return default
    ps = [
        p
        for p in sig.parameters.values()
        if p.kind in (p.POSITIONAL_ONLY, p.POSITIONAL_OR_KEYWORD) and p.default is p.empty
    ]
    if any(p.kind == p.VAR_POSITIONAL for p in sig.parameters.values()):
        return default
    return len(ps) or default


def _fname(f):
    n = getattr(f, "__name__", None) or type(f).__name__
    return "λ" if n == "<lambda>" else n


# ── derived functions (autodiff) ────────────────────────────────────────────


class Derived(HostFunction):
    """A function derived from another by differentiation."""

    def __init__(self, op, base, kind, type_name, nvars, dim, f):
        self.op = op
        self.base = base
        self.kind = kind
        self.type_name = type_name
        super().__init__(f, nvars=nvars, dim=dim)

    def native_source(self, name):
        """Native source for ``name``: the base function's form, then the operator."""
        srcs, params = self.base.trace()
        tmp = f"{name}__base"
        head = f"{tmp}({', '.join(self.base.vars())})"
        body = srcs[0] if len(srcs) == 1 else "(" + ", ".join(srcs) + ")"
        return f"{head} = {body}\n{name} = {self.op}({tmp})", params


def _torch():
    try:
        import torch

        return torch
    except ImportError:
        return None


def grad(f):
    """∇f for a real function f(x, y, …): a vector field.

    Exact (symbolic) in the engine when f traces to a native expression; otherwise
    computed with ``torch.func.grad``.
    """
    base = f if isinstance(f, HostFunction) else Function(f)
    n = base.nvars

    def g(*xs):
        torch = _torch()
        if torch is None:
            return _fd_grad(base.f, xs)
        from torch.func import grad as tgrad

        args = [torch.as_tensor(x, dtype=torch.float64) for x in xs]
        out = tgrad(lambda *a: torch.as_tensor(base.f(*a)), argnums=tuple(range(n)))(*args)
        return tuple(float(o) for o in out)

    return Derived("grad", base, "field", "VectorField", n, n, g)


def _fd_grad(f, xs, h=1e-6):
    xs = [float(x) for x in xs]
    out = []
    for i in range(len(xs)):
        a = list(xs)
        b = list(xs)
        s = h * max(1.0, abs(xs[i]))
        a[i] += s
        b[i] -= s
        out.append((float(f(*a)) - float(f(*b))) / (2 * s))
    return tuple(out)


def jacobian(f, at=None):
    """The Jacobian of a vector field, as a NumPy matrix at ``at`` (or a function of the point)."""
    import numpy as np

    base = f if isinstance(f, HostFunction) else VectorField(f)

    def J(*xs):
        torch = _torch()
        if torch is not None:
            from torch.func import jacrev

            x = torch.tensor([float(v) for v in xs], dtype=torch.float64)
            fn = lambda v: torch.stack([torch.as_tensor(c, dtype=torch.float64) for c in _as_tuple(base.f(*v))])
            return jacrev(fn)(x).numpy()
        rows = []
        for i in range(len(xs)):
            a = [float(v) for v in xs]
            b = list(a)
            s = 1e-6 * max(1.0, abs(a[i]))
            a[i] += s
            b[i] -= s
            fa, fb = _as_tuple(base.f(*a)), _as_tuple(base.f(*b))
            rows.append([(float(p) - float(q)) / (2 * s) for p, q in zip(fa, fb)])
        return np.array(rows).T

    return J(*at) if at is not None else J


def hessian(f, at):
    """The Hessian matrix of a real function at a point."""
    import numpy as np

    base = f if isinstance(f, HostFunction) else Function(f)
    torch = _torch()
    if torch is not None:
        from torch.func import hessian as th_h

        x = torch.tensor([float(v) for v in at], dtype=torch.float64)
        return th_h(lambda v: torch.as_tensor(base.f(*v), dtype=torch.float64))(x).numpy()
    n = len(at)
    H = np.zeros((n, n))
    g = grad(base)
    for i in range(n):
        a = [float(v) for v in at]
        b = list(a)
        s = 1e-4 * max(1.0, abs(a[i]))
        a[i] += s
        b[i] -= s
        H[i] = (np.array(g(*a)) - np.array(g(*b))) / (2 * s)
    return (H + H.T) / 2


def hvp(loss, params, v):
    """Hessian–vector product of ``loss()`` w.r.t. ``params`` (tensors) along ``v``."""
    torch = _torch()
    if torch is None:
        raise RuntimeError("hvp needs torch (add the torch pack to the workspace environment)")
    params = list(params)
    grads = torch.autograd.grad(loss(), params, create_graph=True)
    dot = sum((g * u).sum() for g, u in zip(grads, v))
    return torch.autograd.grad(dot, params)


def _as_tuple(out):
    if isinstance(out, (tuple, list)):
        return tuple(out)
    try:
        import numpy as np

        if isinstance(out, np.ndarray):
            return tuple(out.ravel())
    except ImportError:
        pass
    if hasattr(out, "detach") and getattr(out, "ndim", 0) >= 1:
        return tuple(out.detach().reshape(-1))
    return (out,)


# ── describing values ───────────────────────────────────────────────────────

MAX_NATIVE_ENTRIES = 4096


def fact(key, label, value, confidence="exact"):
    return {"key": key, "label": label, "value": value, "latex": None, "confidence": confidence, "tol": None}


def _native_number(x):
    try:
        return _trace._num(x)
    except TraceError:
        return None


def _is_number(v):
    return isinstance(v, numbers.Number) and not isinstance(v, bool)


def describe(name, value, private=False):
    """An object record for the engine, or None for values that aren't objects.

    Names starting with ``_`` are private to the cell unless ``private`` is set."""
    import types

    if isinstance(value, (types.ModuleType, type)) or (name.startswith("_") and not private):
        return None
    if isinstance(value, _params.Param):
        return None  # params are reported separately
    d = {"name": name, "backend": "python", "facts": [], "native": None, "callable": None}

    # Objects that describe themselves (th.Model, th.Dataset, OptimizerRun, …).
    own = getattr(value, "_th_describe", None)
    if callable(own) and not isinstance(value, type):
        d["backend"] = "torch" if type(value).__name__ == "Model" else "python"
        d.update(own(name))
        return d

    # Fitted tree models (scikit-learn, XGBoost, LightGBM): structure views without data.
    from .boost import is_tree_model, wrap

    if is_tree_model(value):
        d.update(wrap(value)._th_describe(name))
        return d

    if _is_number(value):
        d["type"] = {"name": "Complex" if isinstance(value, complex) else ("Integer" if isinstance(value, numbers.Integral) else "Real"), "params": {}}
        d["summary"] = f"{type(value).__name__} · {value!r}"
        src = _native_number(value)
        if src is not None:
            d["native"] = {"source": f"{name} = {src}"}
        return d

    if isinstance(value, HostFunction):
        return _describe_function(name, value, d)

    mod = type(value).__module__ or ""
    if mod.startswith("numpy") or mod.startswith("torch"):
        r = _describe_array(name, value, d)
        if r is not None:
            return r
    if mod.startswith("sympy"):
        r = _describe_sympy(name, value, d)
        if r is not None:
            return r
    if mod.startswith("sage"):
        from .algebra import describe_sage_group, is_sage_group

        if is_sage_group(value):
            return describe_sage_group(name, value, d)
        return _describe_sage(name, value, d)

    if isinstance(value, (tuple, list)) and value and all(_is_number(v) for v in value) and len(value) <= MAX_NATIVE_ENTRIES:
        d["type"] = {"name": "Vector", "params": {"dim": len(value)}}
        d["summary"] = f"{type(value).__name__} of {len(value)} numbers"
        d["native"] = {"source": f"{name} = ({', '.join(_trace._num(v) for v in value)}{',' if len(value) == 1 else ''})"}
        return d

    if callable(value) and not isinstance(value, type):
        if isinstance(value, (types.FunctionType, types.LambdaType)):
            guess = _guess_function(value)
            if guess is not None:
                return _describe_function(name, guess, d, guessed=True)
        d["type"] = {"name": "Callable", "params": {}}
        d["summary"] = f"callable · {_fname(value)}"
        return d

    d["type"] = {"name": "PythonObject", "params": {"class": type(value).__name__}}
    r = repr(value)
    d["summary"] = f"{type(value).__name__} · {r[:80]}{'…' if len(r) > 80 else ''}"
    return d


def _guess_function(f):
    """Classify a plain Python function by tracing it: scalar → Function, n-tuple in n vars → VectorField."""
    n = _arity(f, default=0)
    if not 1 <= n <= 4:
        return None
    probe = Function(f, nvars=n)
    try:
        srcs, _ = probe.trace()
    except TraceError:
        return None
    if len(srcs) == 1:
        return probe
    if len(srcs) == n and n >= 2:
        return VectorField(f, nvars=n)
    if n == 1:
        return Curve(f, dim=len(srcs))
    return None


def _describe_function(name, fn, d, guessed=False):
    n = fn.nvars
    d["backend"] = "python"
    d["callable"] = {"kind": fn.kind, "nvars": n, "dim": fn.dim, "vars": fn.vars()}
    try:
        if isinstance(fn, Derived):
            source, params = fn.native_source(name)
            # the engine evaluates the derived form itself; check against the base function
            check_fn, check_n = fn.base, fn.base.nvars
            check_name = f"{name}__base"
        else:
            srcs, params = fn.trace()
            head = f"{name}({', '.join(fn.vars())}{': CC' if fn.kind == 'complex' else ''})"
            op = ":=" if fn.kind == "map" else "="
            body = srcs[0] if len(srcs) == 1 else "(" + ", ".join(srcs) + ")"
            source = f"{head} {op} {body}"
            check_fn, check_n, check_name = fn, n, name
            if fn.dim is None:
                fn.dim = len(srcs)
                d["callable"]["dim"] = len(srcs)
        d["native"] = {
            "source": source,
            "params": sorted(params),
            "check": _check_points(check_fn, check_n),
            "check_name": check_name,
        }
    except TraceError as e:
        d["traceError"] = str(e)
    dim = fn.dim
    tp = {"dim": n}
    if fn.kind == "field":
        tp = {"dim": n}
    elif fn.kind == "curve":
        tp = {"dim": dim or 2}
    d["type"] = {"name": fn.type_name if fn.kind != "real" else "RealFunction", "params": tp}
    how = "traced to a native expression" if d["native"] else "evaluated in Python"
    d["summary"] = f"{d['type']['name']} · {_fname(fn.f)} · {how}"
    return d


def _check_points(fn, n, k=4):
    """A few sample values of the real function, to validate the traced form engine-side."""
    rnd = random.Random(1234)
    pts, vals = [], []
    with _params.scope():
        for _ in range(k * 3):
            if len(pts) >= k:
                break
            if fn.kind == "complex":
                p = [rnd.uniform(-1.5, 1.5), rnd.uniform(-1.5, 1.5)]
                args = [complex(p[0], p[1])]
            else:
                p = [rnd.uniform(-1.5, 1.5) for _ in range(n)]
                args = p
            try:
                out = _as_tuple(fn.f(*args))
                vs = []
                for c in out:
                    c = c.item() if hasattr(c, "item") else c
                    if isinstance(c, complex) or fn.kind == "complex":
                        c = complex(c)
                        vs.extend([c.real, c.imag])
                    else:
                        vs.append(float(c))
            except Exception:
                continue
            if all(math.isfinite(v) for v in vs):
                pts.append(p)
                vals.append(vs)
    return {"points": pts, "values": vals}


def _describe_array(name, value, d):
    try:
        import numpy as np
    except ImportError:
        return None
    is_torch = type(value).__module__.startswith("torch")
    if is_torch:
        import torch

        if isinstance(value, torch.nn.Module):
            return _describe_module(name, value, d)
        if not isinstance(value, torch.Tensor):
            return None
        d["backend"] = "torch"
        d["device"] = str(value.device)
        d["dtype"] = str(value.dtype).replace("torch.", "")
        shape = tuple(value.shape)
        arr = value.detach().cpu().numpy() if value.numel() <= MAX_NATIVE_ENTRIES else None
    else:
        if isinstance(value, np.generic):
            v = value.item()
            return describe(name, v) if _is_number(v) else None
        if not isinstance(value, np.ndarray):
            return None
        d["backend"] = "numpy"
        d["dtype"] = str(value.dtype)
        shape = value.shape
        arr = value if value.size <= MAX_NATIVE_ENTRIES else None
    kind = "Matrix" if len(shape) == 2 else ("Vector" if len(shape) == 1 else "Tensor")
    d["type"] = {"name": kind, "params": {"shape": list(shape)}}
    d["summary"] = f"{kind} · {'×'.join(map(str, shape)) or 'scalar'} · {d.get('dtype')}"
    if is_torch:
        d["summary"] += f" · {d['device']}"
    d["facts"].append(fact("shape", "shape", list(shape)))
    if arr is not None and arr.dtype.kind in "iufc" and len(shape) in (1, 2) and arr.size > 0:
        try:
            if len(shape) == 2:
                rows = "; ".join(", ".join(_trace._num(x) for x in row) for row in arr.tolist())
                d["native"] = {"source": f"{name} = mat({rows})"}
            else:
                xs = ", ".join(_trace._num(x) for x in arr.tolist())
                d["native"] = {"source": f"{name} = ({xs}{',' if shape[0] == 1 else ''})"}
        except TraceError:
            pass
    if d["native"] is None and len(shape) == 2 and 0 < shape[0] * shape[1] <= 50_000_000:
        # Too big to copy as text: the engine fetches it in binary when a query needs it.
        r, c = shape
        d["materialize"] = "data.matrix"
        d["views"] = ["projection", "spectrum", "matrix"] if (r != c and r >= 20) else ["spectrum", "matrix"]
        d["queries"] = ["data.matrix", "spectrum.density", "project.pca", "structure.entries"]
    if arr is None or arr.dtype.kind in "iuf":
        try:
            a = value.detach().double() if is_torch else value.astype(float)
            norm = float((a**2).sum() ** 0.5)
            d["facts"].append(fact("norm", "Frobenius norm", round(norm, 6), "numeric"))
        except Exception:
            pass
    return d


def _describe_module(name, m, d):
    n_params = sum(p.numel() for p in m.parameters())
    n_train = sum(p.numel() for p in m.parameters() if p.requires_grad)
    layers = [type(c).__name__ for c in m.modules()][1:]
    p0 = next(m.parameters(), None)
    d["backend"] = "torch"
    if p0 is not None:
        d["device"] = str(p0.device)
        d["dtype"] = str(p0.dtype).replace("torch.", "")
    d["type"] = {"name": "Model", "params": {"class": type(m).__name__}}
    d["summary"] = f"Model · {type(m).__name__} · {n_params:,} parameters"
    d["facts"] = [
        fact("parameters", "parameters", n_params),
        fact("trainable", "trainable parameters", n_train),
        fact("layers", "layers", len(layers)),
    ]
    d["queries"] = ["model.summary"]
    return d


def _describe_sympy(name, e, d):
    try:
        import sympy
    except ImportError:
        return None
    if not isinstance(e, sympy.Expr):
        return None
    syms = sorted(e.free_symbols, key=lambda s: s.name)
    d["backend"] = "sympy"
    d["latex"] = sympy.latex(e)
    if not syms:
        d["type"] = {"name": "Real", "params": {}}
        d["summary"] = f"sympy · {e}"
        try:
            d["native"] = {"source": f"{name} = {_trace._num(complex(e) if not e.is_real else float(e))}"}
        except Exception:
            pass
        return d
    vars_ = [s.name for s in syms]
    body = str(e.subs({sympy.I: sympy.Symbol("i"), sympy.E: sympy.Symbol("e")}))
    d["type"] = {"name": "RealFunction", "params": {"dim": len(vars_)}}
    d["summary"] = f"sympy expression in {', '.join(vars_)}"
    d["native"] = {"source": f"{name}({', '.join(vars_)}) = {body}"}
    return d


def _describe_sage(name, v, d):
    d["backend"] = "sage"
    cls = type(v).__name__
    d["type"] = {"name": "SageObject", "params": {"class": cls}}
    r = repr(v)
    d["summary"] = f"Sage · {r[:80]}{'…' if len(r) > 80 else ''}"
    try:
        if hasattr(v, "order") and callable(v.order) and hasattr(v, "gens"):
            d["facts"].append(fact("order", "order", int(v.order())))
    except Exception:
        pass
    return d
