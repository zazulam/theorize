"""Tracing Python functions into native expressions.

A function such as ``lambda x, y: (mu*x - y, x + mu*y)`` is called once with symbolic
arguments. Arithmetic, NumPy ufuncs, ``torch`` functions and the ``th`` maths helpers build
an expression tree; params become named symbols. The result is written in the native
``th`` syntax, so the engine can analyse the function with its own maths (exact
derivatives, fixed points, …) and re-evaluate it when a param moves, with no host round
trip and no cell re-run.

Anything the tracer cannot follow (branching on a value, ``math.sin``, a neural network)
raises ``TraceError``, and the function stays a host function evaluated through the host.
"""

from __future__ import annotations

import contextlib
import math
import numbers

_depth = 0


class TraceError(Exception):
    pass


def active():
    return _depth > 0


@contextlib.contextmanager
def tracing():
    global _depth
    _depth += 1
    try:
        yield
    finally:
        _depth -= 1


def _num(x):
    """Format a constant in native syntax."""
    if isinstance(x, bool):
        raise TraceError("booleans have no native form")
    if isinstance(x, numbers.Integral):
        s = str(int(x))
        return f"({s})" if int(x) < 0 else s
    if isinstance(x, numbers.Real):
        x = float(x)
        if not math.isfinite(x):
            raise TraceError("non-finite constant")
        if x == math.pi:
            return "pi"
        if x == math.e:
            return "e"
        s = repr(x)
        if "e" in s:
            m, ex = s.split("e")
            s = f"{m}*10^({int(ex)})"
        return f"({s})" if x < 0 else s
    if isinstance(x, numbers.Complex):
        z = complex(x)
        return f"({_num(z.real)} + {_num(z.imag)}*i)"
    # NumPy / torch scalars
    try:
        import numpy as np

        if isinstance(x, np.generic):
            return _num(x.item())
        if isinstance(x, np.ndarray) and x.ndim == 0:
            return _num(x.item())
    except ImportError:
        pass
    t = type(x).__module__
    if t.startswith("torch") and getattr(x, "ndim", None) == 0:
        return _num(x.item())
    raise TraceError(f"can't trace a value of type {type(x).__name__}")


# native names of the functions we understand
_FUNCS = {
    "sin": "sin", "cos": "cos", "tan": "tan", "exp": "exp", "log": "log", "sqrt": "sqrt",
    "sinh": "sinh", "cosh": "cosh", "tanh": "tanh", "arcsin": "asin", "arccos": "acos",
    "arctan": "atan", "asin": "asin", "acos": "acos", "atan": "atan", "absolute": "abs",
    "abs": "abs", "fabs": "abs", "sign": "sign", "floor": "floor", "ceil": "ceil",
    "conjugate": "conj", "conj": "conj", "real": "re", "imag": "im", "angle": "arg",
    "square": None, "negative": None, "positive": None, "reciprocal": None,
    "add": None, "subtract": None, "multiply": None, "divide": None, "true_divide": None,
    "power": None, "arctan2": "atan2", "atan2": "atan2", "log1p": None, "expm1": None,
    "sigmoid": None, "neg": None, "pow": None, "mul": None, "sub": None, "div": None,
    "exp2": None, "hypot": None,
}


class Sym:
    """A node of a traced expression: native source text, fully parenthesised."""

    __slots__ = ("src", "params")
    __array_priority__ = 1000  # numpy defers to us in mixed arithmetic

    def __init__(self, src, params=frozenset()):
        self.src = src
        self.params = frozenset(params)

    @staticmethod
    def var(name):
        return Sym(name)

    @staticmethod
    def param(name):
        return Sym(name, {name})

    @staticmethod
    def lift(x):
        if isinstance(x, Sym):
            return x
        from ._params import Param

        if isinstance(x, Param):
            return Sym.param(x.name)
        return Sym(_num(x))

    def _bin(self, op, other, swap=False):
        try:
            o = Sym.lift(other)
        except TraceError:
            return NotImplemented
        a, b = (o, self) if swap else (self, o)
        return Sym(f"({a.src} {op} {b.src})", a.params | b.params)

    def __add__(self, o): return self._bin("+", o)
    def __radd__(self, o): return self._bin("+", o, True)
    def __sub__(self, o): return self._bin("-", o)
    def __rsub__(self, o): return self._bin("-", o, True)
    def __mul__(self, o): return self._bin("*", o)
    def __rmul__(self, o): return self._bin("*", o, True)
    def __truediv__(self, o): return self._bin("/", o)
    def __rtruediv__(self, o): return self._bin("/", o, True)
    def __pow__(self, o): return self._bin("^", o)
    def __rpow__(self, o): return self._bin("^", o, True)

    def __neg__(self):
        return Sym(f"(-{self.src})", self.params)

    def __pos__(self):
        return self

    def __abs__(self):
        return Sym(f"abs({self.src})", self.params)

    def __bool__(self):
        raise TraceError("the function branches on its input")

    def __float__(self):
        raise TraceError("the function converts its input to a plain float (math.* functions do this; use numpy or th.sin, …)")

    __int__ = __index__ = __complex__ = __float__

    def __lt__(self, o): raise TraceError("the function compares its input")
    __le__ = __gt__ = __ge__ = __lt__

    def __eq__(self, o):
        raise TraceError("the function compares its input")

    __hash__ = object.__hash__

    def __floordiv__(self, o): raise TraceError("// has no native form")
    __rfloordiv__ = __mod__ = __rmod__ = __floordiv__

    # attribute-style helpers some code uses: z.conjugate(), z.real, x.exp()
    def conjugate(self): return Sym(f"conj({self.src})", self.params)
    @property
    def real(self): return Sym(f"re({self.src})", self.params)
    @property
    def imag(self): return Sym(f"im({self.src})", self.params)

    def __array_ufunc__(self, ufunc, method, *inputs, **kwargs):
        return ufunc_apply(ufunc.__name__, method, inputs, kwargs)

    @classmethod
    def __torch_function__(cls, func, types, args=(), kwargs=None):
        name = getattr(func, "__name__", "")
        # Tensor methods arrive as e.g. "__mul__"
        if name.startswith("__") and name.endswith("__"):
            m = getattr(Sym, name, None)
            if m is None:
                raise TraceError(f"torch.{name} has no native form")
            return m(Sym.lift(args[0]), *args[1:])
        return ufunc_apply(name, "__call__", args, kwargs or {})


def call(name, *args):
    """Apply the function ``name`` (numpy-style name) to traced arguments."""
    return ufunc_apply(name, "__call__", args, {})


def ufunc_apply(name, method, inputs, kwargs):
    if method != "__call__" or kwargs.get("out") is not None:
        raise TraceError(f"numpy.{name}.{method} has no native form")
    xs = [Sym.lift(x) for x in inputs]
    if name in ("add",):
        return xs[0] + xs[1]
    if name in ("subtract", "sub"):
        return xs[0] - xs[1]
    if name in ("multiply", "mul"):
        return xs[0] * xs[1]
    if name in ("divide", "true_divide", "div"):
        return xs[0] / xs[1]
    if name in ("power", "pow"):
        return xs[0] ** xs[1]
    if name in ("negative", "neg"):
        return -xs[0]
    if name == "positive":
        return xs[0]
    if name == "square":
        return xs[0] ** 2
    if name == "reciprocal":
        return 1 / xs[0]
    if name == "log1p":
        return call("log", 1 + xs[0])
    if name == "expm1":
        return call("exp", xs[0]) - 1
    if name == "exp2":
        return Sym.lift(2) ** xs[0]
    if name == "hypot":
        return call("sqrt", xs[0] ** 2 + xs[1] ** 2)
    if name == "sigmoid":
        return 1 / (1 + call("exp", -xs[0]))
    native = _FUNCS.get(name)
    if native is None:
        raise TraceError(f"{name} has no native form")
    params = frozenset().union(*(x.params for x in xs))
    return Sym(f"{native}({', '.join(x.src for x in xs)})", params)


def components(out):
    """Split a traced result into a list of component expressions."""
    if isinstance(out, Sym):
        return [out]
    try:
        import numpy as np

        if isinstance(out, np.ndarray):
            out = out.tolist() if out.dtype == object else [Sym.lift(v) for v in out.ravel()]
    except ImportError:
        pass
    if isinstance(out, (list, tuple)):
        res = []
        for c in out:
            res.extend(components(c))
        return res
    return [Sym.lift(out)]


def trace(f, vars):
    """Trace ``f(*vars)``; returns (component sources, params used)."""
    with tracing():
        out = f(*[Sym.var(v) for v in vars])
    comps = components(out)
    params = frozenset().union(*(c.params for c in comps)) if comps else frozenset()
    return [c.src for c in comps], params
