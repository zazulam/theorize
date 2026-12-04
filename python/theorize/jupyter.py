"""Jupyter host mode: a notebook's kernel acts as a Theorize document's Python host.

In a notebook (with the Theorize app, or ``theorize serve``, open on the workspace)::

    %load_ext theorize
    %theorize attach scratch/notebook.md

From then on every cell the notebook runs is mirrored into ``scratch/notebook.md`` as a
Python cell and recorded as a run: its objects appear in Theorize's object list with their
views, ``th.param`` sliders show in the app (and moving them updates the notebook's
values), and ``th.check`` claims are recorded. The engine uses the kernel as the
document's host, so running the scratchpad in the app executes its cells in the notebook's
namespace, and views evaluate the notebook's own functions and models.

``%theorize detach`` stops; ``%theorize status`` shows the connection.

Two connections to the workspace's host socket (``.theorize/host.socket`` names it):

- the **host** channel, served on a background thread: the engine sends ``exec``,
  ``eval``, ``bind``, … exactly as to a host process it started;
- the **kernel** channel, used from the notebook's own thread: ``kernel.cell`` after each
  cell, and ``param.declare`` / ``query`` while one runs.
"""

from __future__ import annotations

import os
import secrets
import socket
import threading
import time
import types

from . import _host_api, _params
from ._wire import Wire

_CROCKFORD = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"
_HIDDEN = {"In", "Out", "exit", "quit", "get_ipython", "th", "__builtins__", "__name__", "__doc__",
           "__package__", "__loader__", "__spec__", "__builtin__"}


def new_cell_id():
    """A cell ID in the engine's format: ``c_`` + a ULID (48-bit ms time, 80 random bits)."""
    n = (int(time.time() * 1000) << 80) | secrets.randbits(80)
    s = "".join(_CROCKFORD[(n >> (5 * i)) & 31] for i in range(25, -1, -1))
    return "c_" + s


def find_workspace(start=None):
    if start is None and os.environ.get("THEORIZE_WORKSPACE"):
        return os.environ["THEORIZE_WORKSPACE"]  # a kernel registered for one workspace
    d = os.path.abspath(start or os.getcwd())
    while True:
        if os.path.exists(os.path.join(d, "theorize.toml")):
            return d
        parent = os.path.dirname(d)
        if parent == d:
            raise FileNotFoundError("no theorize.toml in this folder or above; pass --workspace")
        d = parent


def _connect(state):
    try:
        with open(os.path.join(state, "host.socket")) as f:
            path = f.read().strip()
        with open(os.path.join(state, "engine.token")) as f:
            token = f.read().strip()
    except FileNotFoundError:
        raise ConnectionError("the Theorize engine isn't running on this workspace: open it in the app, or run `theorize serve` there") from None
    try:
        if path.startswith("tcp:"):
            # Windows: a loopback port, guarded by the token like the Unix socket.
            host, _, port = path[4:].rpartition(":")
            s = socket.create_connection((host, int(port)))
        else:
            s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            s.connect(path)
    except OSError as e:
        raise ConnectionError(f"can't reach the Theorize engine ({e}); is the app open on this workspace?") from None
    return s, token


def _wire(s):
    return Wire(s.makefile("rb"), s.makefile("wb"))


class KernelHost:
    """The host channel: answers the engine in the notebook's namespace (background thread)."""

    def __init__(self, wire, ns, temps):
        from .host import Host

        self.host = Host(wire)
        self.host.ns = ns
        self.host.temps = temps
        self.thread = None

    def start(self, hello_extra):
        h = self.host
        from .host import PROTOCOL, backends
        import platform
        import sys

        h.send({"type": "hello", "protocol": PROTOCOL, "language": "python", "version": platform.python_version(),
                "executable": sys.executable, "pid": os.getpid(), "capabilities": {"backends": backends()},
                **hello_extra})
        self.thread = threading.Thread(target=self._serve, name="theorize-host", daemon=True)
        self.thread.start()

    def _serve(self):
        h = self.host
        while True:
            try:
                msg, frames = h.wire.recv()
            except (EOFError, OSError, ValueError):
                return
            t = msg.get("type")
            if t in ("shutdown", "detach"):
                return
            if t == "error":
                print(f"[theorize] {msg.get('error')}")
                return
            try:
                if t == "init":
                    # The notebook keeps its own working directory.
                    h.doc = msg.get("doc")
                    h.wire.shm_dir = msg.get("shm")
                    _params.set_values(msg.get("params") or {})
                else:
                    h.dispatch(msg, frames)
            except Exception as e:  # never let the channel die on one request
                print(f"[theorize] host request {t} failed: {e}")


class KernelLink:
    """The kernel channel, used from the notebook's thread (``_host_api.conn`` there)."""

    def __init__(self, wire, temps):
        self.wire = wire
        self.temps = temps
        self.checks = []
        self.cell = None
        self.lock = threading.Lock()
        from itertools import count

        self._temp_ids = count(1)
        self._ids = count(1)

    def request_with_frames(self, header):
        with self.lock:
            header = dict(header, id=next(self._ids))
            if self.cell and "cell" not in header:
                header["cell"] = self.cell
            self.wire.send(header)
            msg, frames = self.wire.recv()
        if msg.get("type") == "error":
            raise RuntimeError(msg.get("error"))
        return msg, frames

    def request(self, header):
        return self.request_with_frames(header)[0]

    def target(self, obj):
        from .host import Host

        return Host.target(self, obj)


class _Router:
    """``_host_api.conn``: the host channel on its own thread, the kernel channel elsewhere."""

    def __init__(self, kernel_host, link):
        self.kh = kernel_host
        self.link = link

    def _pick(self):
        return self.kh.host if threading.current_thread() is self.kh.thread else self.link

    def __getattr__(self, name):
        return getattr(self._pick(), name)


class Attachment:
    def __init__(self, ip, doc, workspace=None):
        self.ip = ip
        self.root = find_workspace(workspace)
        state = os.path.join(self.root, ".theorize")
        self.doc_path = os.path.relpath(os.path.abspath(os.path.join(self.root, doc)), self.root) if not os.path.isabs(doc) else os.path.relpath(doc, self.root)
        import theorize

        ns = ip.user_ns
        ns.setdefault("th", theorize)
        self.temps = {}
        hs, token = _connect(state)
        ks, _ = _connect(state)
        self.sockets = (hs, ks)
        self.kernel_host = KernelHost(_wire(hs), ns, self.temps)
        self.kernel_host.start({"attach": {"role": "host", "doc": self.doc_path, "token": token}})
        kw = _wire(ks)
        kw.send({"type": "attach", "attach": {"role": "kernel", "doc": self.doc_path, "token": token}})
        reply, _ = kw.recv()
        if reply.get("type") != "attached":
            self.close()
            raise ConnectionError(reply.get("error") or f"unexpected reply {reply}")
        kw.shm_dir = os.path.join(state, "shm")
        self.link = KernelLink(kw, self.temps)
        self.doc = reply.get("doc")
        self.cells = {}  # Jupyter cell id (or source) → Theorize cell id
        self._before = None
        self.previous_conn = _host_api.conn
        _host_api.conn = _Router(self.kernel_host, self.link)
        ip.events.register("pre_run_cell", self.pre)
        ip.events.register("post_run_cell", self.post)

    # ── per notebook cell ────────────────────────────────────────────────────

    def pre(self, info):
        key = getattr(info, "cell_id", None) or info.raw_cell
        cid = self.cells.get(key)
        if cid is None:
            cid = self.cells[key] = new_cell_id()
        self.link.cell = cid
        self.link.checks = []
        self._before = dict(self.ip.user_ns)
        self._scope = _params.scope()
        self._scope.__enter__()
        self._declared_before = {k for k, v in self.ip.user_ns.items() if isinstance(v, _params.Param)}
        self._t0 = time.time()
        self._source = info.raw_cell

    def post(self, result):
        from .host import error_info
        from .objects import describe

        if self._before is None:
            return
        try:
            self._scope.__exit__(None, None, None)
        except Exception:
            pass
        ns = self.ip.user_ns
        names = [k for k, v in ns.items()
                 if not k.startswith("_") and k not in _HIDDEN and not isinstance(v, types.ModuleType)
                 and (k not in self._before or self._before[k] is not v)]
        objects = []
        for n in names:
            try:
                with _params.scope() as sc:
                    d = describe(n, ns[n])
            except Exception as e:
                d = {"name": n, "type": {"name": "PythonObject", "params": {}}, "summary": f"(describe failed: {e})", "facts": [], "backend": "python"}
                sc = _params.scope()
            if d is not None:
                d["paramReads"] = sorted(sc.reads)
                objects.append(d)
        err = result.error_in_exec or result.error_before_exec
        error = error_info(err, "<ipython>") if err is not None else None
        if error:
            error["cell"] = self.link.cell
        declared = sorted(k for k, v in ns.items() if isinstance(v, _params.Param) and k in names)
        outputs = []
        if result.result is not None and not isinstance(result.result, _host_api.ClaimResult):
            r = repr(result.result)
            outputs.append({"kind": "value", "repr": r[:2000], "latex": None, "oid": None})
        if error:
            outputs.append({"kind": "error", "error": error})
        done = {"type": "exec.done", "cell": self.link.cell, "status": "error" if error else "ok", "error": error,
                "objects": objects, "checks": self.link.checks, "paramReads": sorted(self._scope.reads),
                "params": declared}
        try:
            reply = self.link.request({"type": "kernel.cell", "cell": self.link.cell, "source": self._source,
                                       "done": done, "outputs": outputs, "declared": declared,
                                       "duration_ms": (time.time() - self._t0) * 1e3})
            if reply.get("type") == "error":
                print(f"[theorize] {reply.get('error')}")
        except Exception as e:
            print(f"[theorize] couldn't record this cell ({e}); `%theorize attach` again to reconnect")
        finally:
            self._before = None
            self.link.cell = None

    def close(self):
        try:
            self.ip.events.unregister("pre_run_cell", self.pre)
            self.ip.events.unregister("post_run_cell", self.post)
        except Exception:
            pass
        if isinstance(_host_api.conn, _Router):
            _host_api.conn = None
        for s in self.sockets:
            try:
                s.close()
            except OSError:
                pass

    def status(self):
        return f"attached to {self.doc_path} in {self.root} ({len(self.cells)} cells mirrored)"


_attachment = None


def theorize_magic(line):
    """%theorize attach [doc.md] [--workspace DIR] | detach | status"""
    global _attachment
    from IPython import get_ipython

    ip = get_ipython()
    parts = line.split()
    cmd = parts[0] if parts else "status"
    if cmd == "attach":
        args = parts[1:]
        ws = None
        if "--workspace" in args:
            i = args.index("--workspace")
            ws = args[i + 1]
            del args[i:i + 2]
        doc = args[0] if args else "scratch/notebook.md"
        if not doc.endswith(".md"):
            doc += ".md"
        if _attachment is not None:
            _attachment.close()
        _attachment = Attachment(ip, doc, ws)
        print(f"Theorize: {_attachment.status()}. Cells you run now appear there.")
    elif cmd == "detach":
        if _attachment is not None:
            _attachment.close()
            _attachment = None
        print("Theorize: detached")
    elif cmd == "status":
        print(f"Theorize: {_attachment.status()}" if _attachment else "Theorize: not attached (%theorize attach scratch/notebook.md)")
    else:
        print(theorize_magic.__doc__)


def load_ipython_extension(ip):
    ip.register_magic_function(theorize_magic, "line", "theorize")
    import theorize

    ip.user_ns.setdefault("th", theorize)
    print("Theorize loaded: `%theorize attach scratch/notebook.md` to work with the app.")


def unload_ipython_extension(ip):
    global _attachment
    if _attachment is not None:
        _attachment.close()
        _attachment = None
