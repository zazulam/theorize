"""Theorize: the Python side of a Theorize workspace (``import theorize as th``).

Inside a Theorize document ``th`` is already bound. The pieces:

- ``th.param(name, value, lo, hi)``: a slider the engine owns; use it like a number.
- ``th.VectorField(f)``, ``th.Function(f)``, ``th.ComplexFunction(f)``, ``th.Curve(f)``,
  ``th.Map(f)``: declare what a callable is, so views and analyses know how to show it.
- ``th.check(...)``, ``th.check.approx(a, b, tol=...)``: claims, re-checked on every run.
- ``th.grad``, ``th.jacobian``, ``th.hessian``, ``th.hvp``: derivatives (symbolic in the
  engine when the function traces; ``torch.func`` otherwise).
- ``th.query(obj, kind, **args)`` and helpers such as ``th.fixed_points(F)`` and
  ``th.limit_cycle(F, near=...)``: ask the engine's analyses from Python.
- ``th.sin``, ``th.exp``, …: maths functions that work on numbers, arrays, tensors and
  traced symbols alike.
"""

from __future__ import annotations

import math as _math

from . import _host_api
from ._params import Param
from .objects import (
    ComplexFunction,
    Curve,
    Function,
    HostFunction,
    Map,
    VectorField,
    grad,
    hessian,
    hvp,
    jacobian,
)

from .algebra import Representation, actions, equivariance, symmetrize
from .ml import Dataset, Model, OptimizerRun, load, optimize
from .boost import Ensemble

__version__ = "0.0.1"


def load_ipython_extension(ip):
    """``%load_ext theorize``: Jupyter host mode (see ``theorize.jupyter``)."""
    from .jupyter import load_ipython_extension as load

    load(ip)


def unload_ipython_extension(ip):
    from .jupyter import unload_ipython_extension as unload

    unload(ip)

param = _host_api.param
check = _host_api.check
query = _host_api.query
fixed_points = _host_api.fixed_points
limit_cycle = _host_api.limit_cycle
NoLimitCycle = _host_api.NoLimitCycle


def _mathfn(name, py):
    def f(x, *rest):
        from . import _trace

        if _trace.active() or isinstance(x, (_trace.Sym, Param)):
            if isinstance(x, Param) and not _trace.active():
                x = x.value
            else:
                return _trace.call(name, x, *rest)
        mod = type(x).__module__ or ""
        if mod.startswith("torch"):
            import torch

            return getattr(torch, name)(x, *rest)
        if mod.startswith("numpy") or isinstance(x, (list, tuple)):
            import numpy as np

            return getattr(np, name)(x, *rest)
        if isinstance(x, complex):
            import cmath

            return getattr(cmath, py)(x, *rest)
        return getattr(_math, py)(x, *rest)

    f.__name__ = name
    return f


sin = _mathfn("sin", "sin")
cos = _mathfn("cos", "cos")
tan = _mathfn("tan", "tan")
exp = _mathfn("exp", "exp")
log = _mathfn("log", "log")
sqrt = _mathfn("sqrt", "sqrt")
sinh = _mathfn("sinh", "sinh")
cosh = _mathfn("cosh", "cosh")
tanh = _mathfn("tanh", "tanh")
arctan = _mathfn("arctan", "atan")
pi = _math.pi
e = _math.e

__all__ = [
    "param", "check", "query", "fixed_points", "limit_cycle", "NoLimitCycle", "Param",
    "VectorField", "Function", "ComplexFunction", "Curve", "Map", "HostFunction",
    "grad", "jacobian", "hessian", "hvp",
    "Dataset", "Model", "OptimizerRun", "optimize", "load", "Ensemble",
    "Representation", "actions", "equivariance", "symmetrize",
    "sin", "cos", "tan", "exp", "log", "sqrt", "sinh", "cosh", "tanh", "arctan", "pi", "e",
]
