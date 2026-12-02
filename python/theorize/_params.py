"""Reactive params and read tracking.

The engine owns params; the host keeps their current values (pushed with ``param.values``)
and **reports every read**. Reads are collected into the innermost open *scope*:

- while a cell's top-level code runs, reads make the cell depend on the param (moving it
  re-runs the cell);
- while the host evaluates an object for a query, reads make the object depend on it
  (moving it bumps the object's version; nothing re-runs);
- while tracing a function into a native expression, params become symbols instead of
  being read.
"""

from __future__ import annotations

import operator

from . import _trace

_values: dict = {}
_scopes: list = []


class scope:
    """Collect param reads made inside a ``with`` block."""

    def __init__(self):
        self.reads: set = set()

    def __enter__(self):
        _scopes.append(self.reads)
        return self

    def __exit__(self, *exc):
        _scopes.pop()
        return False


def set_values(values: dict):
    _values.update(values)


def _read(name):
    if _trace.active():
        raise _trace.TraceError(f"the function uses the value of `{name}` in a way that can't be traced")
    if _scopes:
        _scopes[-1].add(name)
    try:
        return _values[name]
    except KeyError:
        raise RuntimeError(f"param `{name}` has no value yet") from None


def _plain(x):
    return x.value if isinstance(x, Param) else x


def _binary(op, swap=False):
    def f(self, other):
        if _trace.active() or isinstance(other, _trace.Sym):
            a, b = _trace.Sym.param(self.name), other
            return op(b, a) if swap else op(a, b)
        other = _plain(other)
        v = self.value
        return op(other, v) if swap else op(v, other)

    return f


def _unary(op):
    def f(self):
        if _trace.active():
            return op(_trace.Sym.param(self.name))
        return op(self.value)

    return f


class Param:
    """A number that follows the engine's slider. Use it like a float.

    ``mu.value`` reads the current value (and records the read); arithmetic, ``float()``,
    NumPy and torch functions all read through it.
    """

    __slots__ = ("name", "kind", "lo", "hi")

    def __init__(self, name, kind="real", lo=None, hi=None):
        self.name = name
        self.kind = kind
        self.lo = lo
        self.hi = hi

    @property
    def value(self):
        return _read(self.name)

    def __float__(self):
        return float(self.value)

    def __int__(self):
        return int(self.value)

    def __index__(self):
        v = self.value
        if isinstance(v, int):
            return v
        raise TypeError(f"param `{self.name}` is not an integer")

    def __complex__(self):
        return complex(self.value)

    def __bool__(self):
        return bool(self.value)

    def __round__(self, n=None):
        return round(self.value, n)

    def __hash__(self):
        return hash(("theorize.Param", self.name))

    def __repr__(self):
        v = _values.get(self.name, "?")
        return f"Param({self.name}={v})"

    def __format__(self, spec):
        return format(self.value, spec)

    __add__ = _binary(operator.add)
    __radd__ = _binary(operator.add, swap=True)
    __sub__ = _binary(operator.sub)
    __rsub__ = _binary(operator.sub, swap=True)
    __mul__ = _binary(operator.mul)
    __rmul__ = _binary(operator.mul, swap=True)
    __truediv__ = _binary(operator.truediv)
    __rtruediv__ = _binary(operator.truediv, swap=True)
    __pow__ = _binary(operator.pow)
    __rpow__ = _binary(operator.pow, swap=True)
    __floordiv__ = _binary(operator.floordiv)
    __rfloordiv__ = _binary(operator.floordiv, swap=True)
    __mod__ = _binary(operator.mod)
    __rmod__ = _binary(operator.mod, swap=True)
    __neg__ = _unary(operator.neg)
    __pos__ = _unary(operator.pos)
    __abs__ = _unary(abs)

    def __eq__(self, other):
        return self.value == _plain(other)

    def __ne__(self, other):
        return self.value != _plain(other)

    def __lt__(self, other):
        return self.value < _plain(other)

    def __le__(self, other):
        return self.value <= _plain(other)

    def __gt__(self, other):
        return self.value > _plain(other)

    def __ge__(self, other):
        return self.value >= _plain(other)

    # NumPy: np.sin(mu), arr * mu
    def __array_ufunc__(self, ufunc, method, *inputs, **kwargs):
        if _trace.active() or any(isinstance(x, _trace.Sym) for x in inputs):
            return _trace.ufunc_apply(ufunc.__name__, method, inputs, kwargs)
        inputs = tuple(_plain(x) for x in inputs)
        return getattr(ufunc, method)(*inputs, **kwargs)

    # torch: torch.sin(mu), tensor * mu
    @classmethod
    def __torch_function__(cls, func, types, args=(), kwargs=None):
        kwargs = kwargs or {}
        args = tuple(_plain(a) for a in args)
        kwargs = {k: _plain(v) for k, v in kwargs.items()}
        return func(*args, **kwargs)
