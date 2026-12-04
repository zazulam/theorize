"""The host process: ``python -m theorize.host``.

The engine starts one host per document and speaks to it over the process's stdin and
stdout (see ``_wire``). Inside, user output goes to captured streams; anything written
straight to file descriptor 1 by C code lands on stderr, so it can't corrupt the channel.

Messages (engine → host): ``init``, ``param.values``, ``exec``, ``eval``, ``bind``,
``drop``, ``lib.exec``, ``lib.export``, ``shutdown``. Replies and requests (host → engine):
``hello``, ``exec.output``, ``exec.done``, ``lib.exec.done``, ``eval.result``, and, while a
cell runs, ``param.declare`` and ``query`` (the engine answers each before the cell
continues; it may call back with ``eval``).

``lib.exec`` runs a library's Python cell for ``from lib/x import f`` in a namespace of
that library's own; ``lib.export`` then puts what was imported where the importer sees it.
"""

from __future__ import annotations

import ast
import builtins
import itertools
import linecache
import os
import platform
import sys
import traceback
import types

from . import _host_api, _params
from ._wire import Wire

PROTOCOL = 1
_INTERNAL = os.path.dirname(os.path.abspath(__file__))


class _Stream:
    """A text stream that forwards writes to the engine as cell output."""

    def __init__(self, host, name):
        self.host = host
        self.name = name

    def write(self, s):
        if s:
            self.host.output({"kind": "text", "stream": self.name, "text": s})
        return len(s)

    def flush(self):
        pass

    def isatty(self):
        return False

    @property
    def encoding(self):
        return "utf-8"


class Host:
    def __init__(self, wire: Wire):
        self.wire = wire
        import theorize

        self.ns = {"__name__": "__theorize__", "__builtins__": builtins, "th": theorize}
        self.cell = None
        self.checks = []
        self.temps = {}
        self._temp_ids = itertools.count(1)
        self.doc = None
        self.out_buffer = []
        # Libraries' Python cells, run for `from lib/x import f`: one namespace per
        # library, and what each cell reported last (reused while nothing it used changed).
        self.libs = {}
        self.lib_done = {}
        self._lib_ids = itertools.count(1)
        self.declared = None  # while a library cell runs: the sliders it declares

    # ── sending ──────────────────────────────────────────────────────────────

    def send(self, header, frames=()):
        self.wire.send(header, frames)

    def output(self, out):
        self.send({"type": "exec.output", "cell": self.cell, "output": out})

    def request(self, header):
        reply, _ = self.request_with_frames(header)
        return reply

    def request_with_frames(self, header):
        """Send a request and wait for its reply, serving engine callbacks meanwhile."""
        if header.get("type") == "param.declare" and self.declared is not None:
            self.declared.append(header)
        self.send(header)
        want = header["type"] + ".reply"
        while True:
            msg, frames = self.wire.recv()
            t = msg.get("type")
            if t == want:
                return msg, frames
            self.dispatch(msg, frames)

    def target(self, obj):
        """How to name ``obj`` to the engine in a query."""
        if isinstance(obj, str):
            return {"name": obj}
        from .objects import describe

        name = f"__q{next(self._temp_ids)}"
        self.temps[name] = obj
        with _params.scope() as sc:
            d = describe(name, obj, private=True)
        if d is None:
            raise TypeError(f"can't query a {type(obj).__name__}")
        d["paramReads"] = sorted(sc.reads)
        return {"inline": d}

    # ── main loop ────────────────────────────────────────────────────────────

    def serve(self):
        self.send(
            {
                "type": "hello",
                "protocol": PROTOCOL,
                "language": "python",
                "version": platform.python_version(),
                "executable": sys.executable,
                # Not always the pid the engine started: on Windows a venv's python.exe is
                # a launcher that runs the real interpreter as a child process.
                "pid": os.getpid(),
                "capabilities": {"backends": backends()},
            }
        )
        while True:
            try:
                msg, frames = self.wire.recv()
            except EOFError:
                return
            except KeyboardInterrupt:
                continue  # an interrupt that arrived between cells
            if msg.get("type") == "shutdown":
                return
            try:
                self.dispatch(msg, frames)
            except KeyboardInterrupt:
                continue

    def dispatch(self, msg, frames):
        t = msg.get("type")
        if t == "init":
            self.doc = msg.get("doc")
            root = msg.get("root")
            if root:
                os.chdir(root)
                if root not in sys.path:
                    sys.path.insert(0, root)
            self.wire.shm_dir = msg.get("shm")
            _params.set_values(msg.get("params") or {})
        elif t == "param.values":
            _params.set_values(msg.get("values") or {})
        elif t == "exec":
            self.exec_cell(msg)
        elif t == "eval":
            self.eval(msg, frames)
        elif t == "bind":
            self.bind(msg.get("values") or {}, frames)
        elif t == "lib.exec":
            self.lib_exec(msg)
        elif t == "lib.export":
            src = self.lib_ns(msg["key"])
            dst = self.ns if msg.get("into") is None else self.lib_ns(msg["into"])
            for name, local in msg.get("names") or []:
                if name in src:
                    dst[local] = src[name]
        elif t == "drop":
            for n in msg.get("names") or []:
                self.ns.pop(n, None)
        else:
            self.send({"type": "error", "message": f"unknown message type {t!r}"})

    # ── exec ─────────────────────────────────────────────────────────────────

    def exec_cell(self, msg):
        done = self.run_source(msg["cell"], msg["source"], self.ns, msg.get("defines"))
        self.send({"type": "exec.done", **done})

    def run_source(self, cell, src, ns, defines):
        """Run a cell's source in ``ns``; what it defined, claimed and read."""
        from .objects import describe

        filename = f"<cell {cell}>"
        linecache.cache[filename] = (len(src), None, src.splitlines(True), filename)
        self.cell = cell
        self.checks = []
        self.temps = {}
        _host_api.conn = self
        before = dict(ns)
        status, error, value = "ok", None, None
        old = sys.stdout, sys.stderr
        sys.stdout, sys.stderr = _Stream(self, "stdout"), _Stream(self, "stderr")
        top = _params.scope()
        try:
            with top:
                tree = ast.parse(src, filename=filename)
                last = None
                if tree.body and isinstance(tree.body[-1], ast.Expr):
                    last = ast.Expression(tree.body.pop().value)
                exec(compile(tree, filename, "exec"), ns)
                if last is not None:
                    v = eval(compile(last, filename, "eval"), ns)
                    if v is not None and not isinstance(v, _host_api.ClaimResult):
                        value = self.show(v)
        except BaseException as e:  # noqa: BLE001 — user code may raise anything, incl. KeyboardInterrupt
            if isinstance(e, SystemExit):
                e = RuntimeError("the cell called exit(); the host keeps running")
            status, error = "error", error_info(e, filename)
        finally:
            sys.stdout, sys.stderr = old

        # Objects: the names the cell defines (static analysis), plus anything it rebound.
        names = list(defines or [])
        for k, v in ns.items():
            if k not in before or before[k] is not v:
                if k not in names and not isinstance(v, types.ModuleType):
                    names.append(k)
        objects = []
        for n in names:
            if n not in ns or n in ("th", "__builtins__", "__name__"):
                continue
            try:
                with _params.scope() as sc:
                    d = describe(n, ns[n])
            except Exception as e:  # describing must never fail the cell
                d = {"name": n, "type": {"name": "PythonObject", "params": {}}, "summary": f"(describe failed: {e})", "facts": [], "backend": "python"}
                sc = _params.scope()
            if d is not None:
                d["paramReads"] = sorted(sc.reads)
                objects.append(d)
        params = sorted(k for k, v in ns.items() if isinstance(v, _params.Param) and (k not in before or before[k] is not v))
        self.cell = None
        return {
            "cell": cell,
            "status": status,
            "error": error,
            "value": value,
            "objects": objects,
            "checks": self.checks,
            "paramReads": sorted(top.reads),
            "params": params,
        }

    # ── libraries ────────────────────────────────────────────────────────────

    def lib_ns(self, key):
        ns = self.libs.get(key)
        if ns is None:
            import theorize

            ns = {"__name__": f"__theorize_lib__{key}", "__builtins__": builtins, "th": theorize}
            self.libs[key] = ns
        return ns

    def lib_exec(self, msg):
        """Run one of a library's Python cells for an import, in the library's namespace.

        Reuses the last result while the source, the values bound into it and the params
        its top-level code read are unchanged (``force`` says an earlier cell re-ran).
        Each object is also kept in the main namespace under a private name, so the
        engine can call it like any host function.
        """
        key, cell = msg["key"], msg["cell"]
        memo = self.lib_done.get((key, cell))
        if (
            memo is not None
            and not msg.get("force")
            and memo["fp"] == msg.get("fp")
            and all(_params._values.get(n) == v for n, v in memo["reads"].items())
        ):
            self.send({**memo["reply"], "cached": True})
            return
        import numpy as np

        ns = self.lib_ns(key)
        for name, v in (msg.get("bind") or {}).items():
            ns[name] = from_native(v, [], np)
        self.declared = []
        try:
            done = self.run_source(cell, msg["source"], ns, msg.get("defines"))
        finally:
            declared, self.declared = self.declared, None
        tag = next(self._lib_ids)
        for d in done["objects"]:
            private = f"__th_lib{tag}_{d['name']}"
            self.ns[private] = ns[d["name"]]
            d["hostName"] = private
        reply = {"type": "lib.exec.done", **done, "declared": declared, "cached": False}
        if done["status"] == "ok":
            reads = {n: _params._values.get(n) for n in done["paramReads"]}
            self.lib_done[(key, cell)] = {"fp": msg.get("fp"), "reads": reads, "reply": reply}
        else:
            self.lib_done.pop((key, cell), None)
        self.send(reply)

    def show(self, v):
        r = repr(v)
        if len(r) > 2000:
            r = r[:2000] + "…"
        latex = None
        mod = type(v).__module__ or ""
        if mod.startswith("sympy"):
            try:
                import sympy

                latex = sympy.latex(v)
            except Exception:
                pass
        elif hasattr(v, "_latex_"):
            try:
                latex = v._latex_()
            except Exception:
                pass
        return {"repr": r, "latex": latex}

    # ── eval (the host half of a query) ──────────────────────────────────────

    def lookup(self, name):
        if name in self.temps:
            return self.temps[name]
        if name in self.ns:
            return self.ns[name]
        raise KeyError(f"`{name}` is not defined in the host")

    def eval(self, msg, frames):
        import numpy as np

        from . import numeric
        from .objects import HostFunction, describe, _guess_function

        rid = msg.get("id")
        with _params.scope() as sc:
            try:
                obj = self.lookup(msg["name"])
                kind = msg.get("kind")
                if kind == "call":
                    fn = obj
                    if not isinstance(fn, HostFunction):
                        fn = _guess_function(obj) or describe_callable(obj, msg)
                    n = int(msg["n"])
                    data = np.frombuffer(frames[0], dtype=np.float64)
                    if fn.kind == "complex":
                        pts = data.reshape(n, 2)
                        pts = pts[:, 0] + 1j * pts[:, 1]
                    else:
                        pts = data.reshape(n, fn.nvars)
                    out, strategy = numeric.evaluate(fn, pts)
                    if fn.kind == "complex":
                        out = np.stack([out[:, 0].real, out[:, 0].imag], axis=1)
                    out = np.ascontiguousarray(out, dtype=np.float64)
                    reply = {"type": "eval.result", "id": rid, "ok": True, "shape": list(out.shape), "strategy": strategy}
                    frames_out = [out.tobytes()]
                elif kind == "structure.characters" and (type(obj).__module__ or "").startswith("sage"):
                    from .algebra import sage_character_table

                    reply = {"type": "eval.result", "id": rid, "ok": True, "payload": sage_character_table(obj)}
                    frames_out = []
                elif _tree_model(obj):
                    from .boost import wrap

                    payload, frames_out = wrap(obj)._th_query(kind, msg.get("args") or {})
                    reply = {"type": "eval.result", "id": rid, "ok": True, "payload": payload}
                elif hasattr(obj, "_th_query") and not isinstance(obj, type):
                    payload, frames_out = obj._th_query(kind, msg.get("args") or {})
                    reply = {"type": "eval.result", "id": rid, "ok": True, "payload": payload}
                elif kind == "data.matrix":
                    from .ml import Frames

                    fr = Frames()
                    a = obj.reshape(obj.shape[0], -1) if hasattr(obj, "reshape") else np.asarray(obj)
                    reply = {"type": "eval.result", "id": rid, "ok": True, "payload": {"matrix": fr.ref(a)}}
                    frames_out = fr.frames
                elif kind == "model.summary":
                    reply = {"type": "eval.result", "id": rid, "ok": True, "payload": model_summary(obj)}
                    frames_out = []
                elif kind == "describe":
                    reply = {"type": "eval.result", "id": rid, "ok": True, "payload": describe(msg["name"], obj)}
                    frames_out = []
                elif kind == "repr":
                    reply = {"type": "eval.result", "id": rid, "ok": True, "payload": {"repr": repr(obj)}}
                    frames_out = []
                else:
                    raise ValueError(f"the host can't answer `{kind}` for {type(obj).__name__}")
            except Exception as e:
                reply = {"type": "eval.result", "id": rid, "ok": False, "error": f"{type(e).__name__}: {e}"}
                frames_out = []
        reply["paramReads"] = sorted(sc.reads)
        self.send(reply, frames_out)

    def bind(self, values, frames):
        """Native values pushed by the engine for names a Python cell reads."""
        import numpy as np

        for name, v in values.items():
            self.ns[name] = from_native(v, frames, np)


def describe_callable(obj, msg):
    from .objects import ComplexFunction, Function, VectorField

    kind = msg.get("fkind", "real")
    if kind == "complex":
        return ComplexFunction(obj)
    cls = VectorField if kind == "field" else Function
    return cls(obj, nvars=int(msg.get("nvars", 1)))


def from_native(v, frames, np):
    if not isinstance(v, dict):
        return v
    k = v.get("kind")
    if k == "complex":
        return complex(v["re"], v["im"])
    if k == "tuple":
        return tuple(from_native(x, frames, np) for x in v["items"])
    if k == "matrix":
        return np.array(v["rows"], dtype=float)
    if k == "opaque":
        return NativeObject(v["name"], v.get("summary", ""))
    return v


class NativeObject:
    """A native engine object seen from Python: ``th.query(obj, kind)`` works on it."""

    def __init__(self, name, summary):
        self.name = name
        self.summary = summary

    def __repr__(self):
        return f"<native {self.name}: {self.summary}>"


def model_summary(m):
    rows = []
    for n, p in m.named_parameters():
        rows.append({"name": n, "shape": list(p.shape), "numel": p.numel(), "requires_grad": p.requires_grad})
    return {"class": type(m).__name__, "parameters": rows, "repr": repr(m)[:4000]}


def error_info(e, filename):
    tb = traceback.extract_tb(e.__traceback__)
    frames = [
        {"file": fr.filename, "line": fr.lineno or 0, "function": fr.name}
        for fr in tb
        if not os.path.abspath(fr.filename).startswith(_INTERNAL) or fr.filename == filename
    ]
    line = None
    for fr in tb:
        if fr.filename == filename:
            line = fr.lineno
    if isinstance(e, SyntaxError) and e.filename == filename:
        line = e.lineno
    hint = None
    if isinstance(e, NameError):
        hint = "names come from cells above; is the defining cell run, and is the name spelled the same?"
    elif isinstance(e, KeyboardInterrupt):
        hint = "interrupted"
    return {
        "name": type(e).__name__,
        "message": str(e) if not isinstance(e, SyntaxError) else e.msg,
        "traceback": frames,
        "cell": None,
        "line": line,
        "hint": hint,
    }


def backends():
    """What's installed, without importing it (torch alone takes a second to import)."""
    import importlib.metadata as md
    import importlib.util

    out = []
    for name, dist in (("numpy", "numpy"), ("torch", "torch"), ("jax", "jax"), ("sympy", "sympy"), ("sage", "passagemath-categories"),
                       ("sklearn", "scikit-learn"), ("xgboost", "xgboost"), ("lightgbm", "lightgbm")):
        mod = name
        ok = importlib.util.find_spec(mod) is not None
        ver = None
        if ok:
            try:
                ver = md.version(dist)
            except md.PackageNotFoundError:
                pass
        out.append({"name": name, "available": ok, "version": ver, "devices": None, "reason": None if ok else "not installed"})
    return out



def _tree_model(obj):
    if hasattr(obj, "_th_query"):
        return False
    from .boost import is_tree_model

    return is_tree_model(obj)


def _windows_interrupts():
    """Windows: the engine can't send SIGINT to a process without a console, so it sets
    the named event ``Local\\theorize-interrupt-<pid>`` instead; a thread waits on it and
    raises KeyboardInterrupt in the main thread (between bytecodes, like SIGINT)."""
    import _thread
    import ctypes
    import threading

    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    k32.CreateEventW.restype = ctypes.c_void_p
    k32.CreateEventW.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_wchar_p]
    k32.WaitForSingleObject.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
    # Auto-reset, so each SetEvent is one interrupt.
    event = k32.CreateEventW(None, 0, 0, f"Local\\theorize-interrupt-{os.getpid()}")
    if not event:
        return

    def wait():
        while k32.WaitForSingleObject(event, 0xFFFFFFFF) == 0:
            _thread.interrupt_main()

    threading.Thread(target=wait, name="theorize-interrupts", daemon=True).start()


def main():
    if sys.platform == "win32":
        _windows_interrupts()
    rfile = os.fdopen(os.dup(0), "rb")
    wfile = os.fdopen(os.dup(1), "wb")
    # Keep the channel private: stray reads see EOF, stray writes go to stderr.
    devnull = os.open(os.devnull, os.O_RDONLY)
    os.dup2(devnull, 0)
    os.dup2(2, 1)
    sys.stdin = open(os.devnull)
    Host(Wire(rfile, wfile)).serve()


if __name__ == "__main__":
    main()
