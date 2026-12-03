"""Models, datasets and optimizer runs (P5: the ML views).

- ``th.Dataset(X, labels=None)``: rows are samples. Views: projection (PCA), spectrum
  (covariance vs Marchenko–Pastur).
- ``th.Model(net, loss=None, data=None)``: a torch module with a loss. Probes: layers and
  their weight spectra, loss-landscape slices, the Hessian's spectral density (Lanczos with
  Hessian–vector products here, the density in the engine), sharpness.
- ``th.optimize(target, lr=…, steps=…)``: runs an optimizer and records loss, sharpness
  (the top Hessian eigenvalue) and the path, for the optimizer lab and the edge of
  stability (sharpness against 2/lr).
- ``th.load(path)``: .npy / .npz / .csv / .pt / .safetensors.

Objects answer the engine through ``_th_query(kind, args) -> (payload, frames)``; arrays
travel as binary frames referenced by ``{"buffer": i, "dtype": "f64", "shape": [...]}``.
"""

from __future__ import annotations

import copy
import math

import numpy as np

# ── helpers ─────────────────────────────────────────────────────────────────


class Frames:
    """Collects arrays for a reply; ``ref(a)`` returns the payload reference."""

    def __init__(self):
        self.frames = []

    def ref(self, a):
        a = np.ascontiguousarray(to_numpy(a), dtype=np.float64)
        self.frames.append(a.tobytes())
        return {"buffer": len(self.frames) - 1, "dtype": "f64", "shape": list(a.shape), "byteOffset": 0}


def to_numpy(a):
    if hasattr(a, "detach"):
        a = a.detach().cpu()
        if hasattr(a, "is_complex") and a.is_complex():
            a = a.real
        return a.double().numpy()
    return np.asarray(a)


def _torch():
    try:
        import torch

        return torch
    except ImportError:
        return None


def _need_torch(what):
    t = _torch()
    if t is None:
        raise RuntimeError(f"{what} needs torch: add the torch pack ([python] packs = [\"core\", \"torch\"])")
    return t


# ── datasets ────────────────────────────────────────────────────────────────


class Dataset:
    """A data matrix (rows are samples) with optional labels and feature names."""

    def __init__(self, X, labels=None, names=None, label_names=None):
        X = to_numpy(X)
        if X.ndim == 1:
            X = X[:, None]
        if X.ndim != 2:
            X = X.reshape(X.shape[0], -1)
        self.X = X.astype(np.float64, copy=False)
        self.labels = None if labels is None else to_numpy(labels).reshape(-1)
        if self.labels is not None and len(self.labels) != len(self.X):
            raise ValueError(f"{len(self.labels)} labels for {len(self.X)} rows")
        self.names = list(names) if names is not None else None
        self.label_names = label_names

    @property
    def n(self):
        return self.X.shape[0]

    @property
    def d(self):
        return self.X.shape[1]

    def __len__(self):
        return self.n

    def __repr__(self):
        return f"Dataset(n={self.n}, d={self.d}{', labelled' if self.labels is not None else ''})"

    def _th_describe(self, name):
        from .objects import fact

        facts = [fact("n", "samples", self.n), fact("d", "features", self.d)]
        if self.labels is not None:
            classes = np.unique(self.labels)
            facts.append(fact("classes", "label values", len(classes) if len(classes) <= 1000 else "continuous"))
        return {
            "type": {"name": "Dataset", "params": {"n": self.n, "d": self.d}},
            "summary": f"Dataset · {self.n} × {self.d}{' · labelled' if self.labels is not None else ''}",
            "facts": facts,
            "views": ["projection", "spectrum"],
            "queries": ["data.matrix", "data.labels", "data.row", "project.pca", "spectrum.density"],
            "materialize": "data.matrix",
        }

    def _th_query(self, kind, args):
        f = Frames()
        if kind == "data.matrix":
            return {"matrix": f.ref(self.X), "rows": self.n, "cols": self.d}, f.frames
        if kind == "data.labels":
            if self.labels is None:
                return {"labels": None}, []
            lab = self.labels
            if lab.dtype.kind in "iub" or (lab.dtype.kind == "f" and np.all(lab == np.round(lab)) and len(np.unique(lab)) <= 64):
                classes = [int(c) for c in np.unique(lab)]
                return {"labels": f.ref(lab.astype(np.float64)), "kind": "classes", "classes": classes,
                        "names": self.label_names}, f.frames
            if lab.dtype.kind in "OUS":
                classes = sorted(set(map(str, lab)))
                idx = np.array([classes.index(str(v)) for v in lab], dtype=np.float64)
                return {"labels": f.ref(idx), "kind": "classes", "classes": list(range(len(classes))), "names": classes}, f.frames
            return {"labels": f.ref(lab.astype(np.float64)), "kind": "continuous"}, f.frames
        if kind == "data.row":
            i = int(args.get("index", 0))
            return {"index": i, "values": self.X[i].tolist()[:200], "label": None if self.labels is None else self.labels[i].item(),
                    "names": (self.names or [])[:200]}, []
        raise ValueError(f"a Dataset can't answer {kind}")


def load(path, **kw):
    """Load data: .npy, .npz (first array or `key=`), .csv (numeric; `label=` a column
    name or index to use as labels), .pt (a tensor or state dict), .safetensors."""
    p = str(path)
    low = p.lower()
    if low.endswith(".npy"):
        return np.load(p)
    if low.endswith(".npz"):
        z = np.load(p)
        return z[kw.get("key", z.files[0])]
    if low.endswith(".csv"):
        import csv

        with open(p, newline="") as fh:
            rows = list(csv.reader(fh))
        header = None
        if rows and any(not _is_float(c) for c in rows[0]):
            header, rows = rows[0], rows[1:]
        label = kw.get("label")
        li = None
        if label is not None:
            li = header.index(label) if isinstance(label, str) else int(label)
        cols = [j for j in range(len(rows[0])) if j != li]
        X = np.array([[float(r[j]) for j in cols] for r in rows])
        labels = [r[li] for r in rows] if li is not None else None
        if labels is not None and all(_is_float(v) for v in labels):
            labels = np.array([float(v) for v in labels])
        names = [header[j] for j in cols] if header else None
        return Dataset(X, labels=labels, names=names)
    if low.endswith(".pt") or low.endswith(".pth"):
        torch = _need_torch("loading .pt files")
        return torch.load(p, map_location="cpu", weights_only=True)
    if low.endswith(".safetensors"):
        try:
            from safetensors.numpy import load_file
        except ImportError:
            raise RuntimeError("loading .safetensors needs the safetensors package") from None
        return load_file(p)
    raise ValueError(f"don't know how to load {p}")


def _is_float(s):
    try:
        float(s)
        return True
    except ValueError:
        return False


# ── models ──────────────────────────────────────────────────────────────────


class Model:
    """A torch module plus how to compute its loss.

    ``loss`` is either ``loss(net) -> scalar`` or a criterion ``loss(pred, y)`` used with
    ``data = (X, y)`` (full batch). Without a loss, only structure probes work.
    """

    def __init__(self, net, loss=None, data=None):
        torch = _need_torch("th.Model")
        if not isinstance(net, torch.nn.Module):
            raise TypeError("th.Model takes a torch.nn.Module")
        self.net = net
        self.data = data
        self._loss = loss

    def loss_fn(self):
        """A closure computing the current loss (requires `loss`)."""
        if self._loss is None:
            raise RuntimeError("this model has no loss: th.Model(net, loss=…, data=(X, y))")
        if self.data is None:
            return lambda: self._loss(self.net)
        X, y = self.data
        return lambda: self._loss(self.net(X), y)

    def params(self):
        return [p for p in self.net.parameters() if p.requires_grad]

    @property
    def n_params(self):
        return sum(p.numel() for p in self.params())

    def __repr__(self):
        return f"Model({type(self.net).__name__}, {self.n_params:,} parameters)"

    def _th_describe(self, name):
        from .objects import fact

        facts = [fact("parameters", "parameters", self.n_params), fact("layers", "layers with weights", len(self._layers()))]
        if self._loss is not None:
            try:
                with _no_grad():
                    facts.append(fact("loss", "loss", round(float(self.loss_fn()()), 8), "numeric"))
            except Exception as e:  # a loss that fails now will fail in the probes too
                facts.append(fact("loss", "loss", f"error: {e}", "numeric"))
        return {
            "type": {"name": "Model", "params": {"class": type(self.net).__name__, "parameters": self.n_params}},
            "summary": f"Model · {type(self.net).__name__} · {self.n_params:,} parameters" + ("" if self._loss is not None else " · no loss"),
            "facts": facts,
            "views": ["model", "hessian"] if self._loss is not None else ["model"],
            "queries": ["model.summary", "model.layers", "model.weights"] + (
                ["model.loss_slice", "model.lanczos", "model.sharpness", "spectrum.hessian"] if self._loss is not None else []) + ["spectrum.layer"],
        }

    def _layers(self):
        out = []
        for n, p in self.net.named_parameters():
            if p.ndim >= 2:
                out.append((n, p))
        return out

    def _th_query(self, kind, args):
        torch = _need_torch("model probes")
        f = Frames()
        if kind == "model.layers":
            rows = []
            for n, p in self.net.named_parameters():
                w = p.detach()
                rows.append({"name": n, "shape": list(w.shape), "numel": w.numel(), "norm": float(w.double().norm()),
                             "kind": "matrix" if w.ndim >= 2 else "vector"})
            return {"layers": rows, "parameters": self.n_params}, []
        if kind == "model.weights":
            name = args.get("layer")
            layers = dict(self._layers())
            if name not in layers:
                raise ValueError(f"no weight matrix {name!r}; layers: {list(layers)}")
            w = layers[name].detach()
            w = w.reshape(w.shape[0], -1)
            return {"layer": name, "matrix": f.ref(w)}, f.frames
        if kind == "model.loss_slice":
            return self._loss_slice(args, f), f.frames
        if kind == "model.lanczos":
            return self._lanczos(args), []
        if kind == "model.sharpness":
            lam, it = sharpness(self, iters=int(args.get("iters", 50)), seed=int(args.get("seed", 0)))
            return {"lambda_max": lam, "iters": it, "method": "power iteration on Hessian–vector products"}, []
        if kind == "model.summary":
            rows = [{"name": n, "shape": list(p.shape), "numel": p.numel(), "requires_grad": p.requires_grad} for n, p in self.net.named_parameters()]
            return {"class": type(self.net).__name__, "parameters": rows, "repr": repr(self.net)[:4000]}, []
        raise ValueError(f"a Model can't answer {kind}")

    def _loss_slice(self, args, f):
        """Loss along 1 or 2 random directions, filter-normalised (Li et al. 2018)."""
        torch = _torch()
        dims = int(args.get("dims", 2))
        n = int(args.get("n", 41 if dims == 2 else 201))
        n = max(3, min(n, 121 if dims == 2 else 2001))
        span = float(args.get("span", 1.0))
        gen = torch.Generator().manual_seed(int(args.get("seed", 0)))
        params = self.params()
        base = [p.detach().clone() for p in params]

        def direction():
            d = []
            for p in base:
                r = torch.randn(p.shape, generator=gen, dtype=p.dtype).to(p.device)
                if p.ndim >= 2:  # per filter (row): match the norm of the weights
                    r = r * (p.flatten(1).norm(dim=1) / r.flatten(1).norm(dim=1).clamp_min(1e-12)).reshape(-1, *([1] * (p.ndim - 1)))
                else:  # biases and norms stay put, as in the paper
                    r = torch.zeros_like(p)
                d.append(r)
            return d

        d1 = direction()
        d2 = direction() if dims == 2 else None
        loss = self.loss_fn()
        ts = np.linspace(-span, span, n)
        out = np.empty((n, n) if dims == 2 else (n,))
        try:
            with _no_grad():
                for i, a in enumerate(ts):
                    if dims == 1:
                        for p, b0, u in zip(params, base, d1):
                            p.copy_(b0 + a * u)
                        out[i] = float(loss())
                        continue
                    for j, b in enumerate(ts):
                        for p, b0, u, v in zip(params, base, d1, d2):
                            p.copy_(b0 + b * u + a * v)
                        out[i, j] = float(loss())
        finally:
            with _no_grad():
                for p, b0 in zip(params, base):
                    p.copy_(b0)
        payload = {"dims": dims, "values": f.ref(out), "axis": ts.tolist(), "span": span,
                   "center": float(out[n // 2, n // 2] if dims == 2 else out[n // 2]),
                   "method": "random directions, filter-normalised"}
        return payload

    def _lanczos(self, args):
        """Lanczos on the loss Hessian from Rademacher probes; returns the tridiagonals."""
        probes = max(1, min(int(args.get("probes", 4)), 32))
        steps = max(2, min(int(args.get("steps", 60)), 200))
        seed = int(args.get("seed", 0))
        runs, trace = lanczos_tridiagonals(self, probes, steps, seed)
        return {"runs": runs, "n": self.n_params, "probes": probes, "steps": steps, "trace": trace,
                "method": "stochastic Lanczos quadrature with Hessian–vector products"}


class _no_grad:
    def __enter__(self):
        torch = _torch()
        self._c = torch.no_grad() if torch else None
        if self._c:
            self._c.__enter__()

    def __exit__(self, *a):
        if self._c:
            self._c.__exit__(*a)


def _hvp_fn(model):
    """v (flat tensor) -> H v (flat tensor) for the model's loss at its current weights."""
    torch = _torch()
    params = model.params()
    loss_fn = model.loss_fn()

    def hvp(v):
        loss = loss_fn()
        grads = torch.autograd.grad(loss, params, create_graph=True)
        vs = _unflatten(v, params)
        dot = sum((g * u).sum() for g, u in zip(grads, vs))
        hv = torch.autograd.grad(dot, params)
        return torch.cat([h.reshape(-1) for h in hv]).detach()

    return hvp


def _unflatten(v, params):
    out, i = [], 0
    for p in params:
        out.append(v[i : i + p.numel()].reshape(p.shape))
        i += p.numel()
    return out


def lanczos_tridiagonals(model, probes, steps, seed=0):
    torch = _torch()
    hvp = _hvp_fn(model)
    p0 = model.params()[0]
    n = model.n_params
    gen = torch.Generator().manual_seed(seed)
    runs, traces = [], []
    for _ in range(probes):
        v = (torch.randint(0, 2, (n,), generator=gen) * 2 - 1).to(dtype=p0.dtype, device=p0.device)
        traces.append(float(v @ hvp(v)))  # Hutchinson
        q = v / v.norm()
        Q = [q]
        alpha, beta = [], []
        b_prev, q_prev = 0.0, torch.zeros_like(q)
        for k in range(min(steps, n)):
            w = hvp(q) - b_prev * q_prev
            a = float(q @ w)
            w = w - a * q
            for u in Q:  # full reorthogonalisation (twice is enough)
                w = w - (u @ w) * u
            for u in Q:
                w = w - (u @ w) * u
            alpha.append(a)
            b = float(w.norm())
            if k == min(steps, n) - 1 or b < 1e-10:
                break
            beta.append(b)
            q_prev, q = q, w / b
            b_prev = b
            Q.append(q)
        runs.append({"alpha": alpha, "beta": beta[: len(alpha) - 1]})
    return runs, {"mean": float(np.mean(traces)), "std_error": float(np.std(traces) / math.sqrt(len(traces)))}


def sharpness(model, iters=50, seed=0, v0=None):
    """The top eigenvalue of the loss Hessian by power iteration; returns (λ, iterations)."""
    torch = _torch()
    hvp = _hvp_fn(model)
    p0 = model.params()[0]
    gen = torch.Generator().manual_seed(seed)
    v = v0 if v0 is not None else torch.randn(model.n_params, generator=gen, dtype=p0.dtype).to(p0.device)
    v = v / v.norm()
    lam = 0.0
    for i in range(iters):
        w = hvp(v)
        new = float(v @ w)
        nw = w.norm()
        if nw < 1e-30:
            return 0.0, i + 1
        v = w / nw
        if i > 3 and abs(new - lam) <= 1e-6 * max(1.0, abs(new)):
            return new, i + 1
        lam = new
    model._sharp_v = v
    return lam, iters


# ── optimizer runs ──────────────────────────────────────────────────────────


class OptimizerRun:
    """What an optimizer did: loss (and sharpness, gradient norm) per step, and the path
    for low-dimensional problems."""

    def __init__(self, optimizer, lr, hyper, history, path=None, target_kind="model", result=None, landscape=None):
        self.optimizer = optimizer
        self.lr = lr
        self.hyper = hyper
        self.history = history
        self.path = path
        self.target_kind = target_kind
        self.result = result  # the trained model copy, or the final x
        self.landscape = landscape  # a function to draw under 2-D paths

    @property
    def final_loss(self):
        return self.history["loss"][-1] if self.history["loss"] else float("nan")

    @property
    def diverged(self):
        return not math.isfinite(self.final_loss) or self.final_loss > 1e6 * max(1.0, abs(self.history["loss"][0]))

    def __repr__(self):
        return f"OptimizerRun({self.optimizer}, lr={self.lr}, {len(self.history['loss'])} steps, final loss {self.final_loss:.4g})"

    def _th_describe(self, name):
        from .objects import fact

        h = self.history
        facts = [fact("steps", "steps", len(h["loss"]) - 1), fact("lr", "learning rate η", self.lr),
                 fact("final_loss", "final loss", _round(self.final_loss), "numeric")]
        sh = [s for s in h.get("sharpness", []) if s is not None]
        if sh:
            facts.append(fact("sharpness", "final sharpness λ_max", _round(sh[-1]), "numeric"))
            facts.append(fact("eos", "2/η", _round(2 / self.lr), "exact"))
        if self.diverged:
            facts.append(fact("diverged", "diverged", True))
        return {
            "type": {"name": "OptimizerRun", "params": {"optimizer": self.optimizer, "lr": self.lr}},
            "summary": f"OptimizerRun · {self.optimizer} · η = {self.lr:g} · {len(h['loss']) - 1} steps · loss {self.final_loss:.4g}",
            "facts": facts,
            "views": ["optimizer"],
            "queries": ["run.history", "run.path"],
        }

    def _th_query(self, kind, args):
        f = Frames()
        if kind == "run.history":
            h = self.history
            out = {"optimizer": self.optimizer, "lr": self.lr, "hyper": self.hyper, "eos": 2 / self.lr,
                   "step": f.ref(np.array(h["step"], dtype=float)), "loss": f.ref(np.array(h["loss"], dtype=float)),
                   "diverged": self.diverged}
            if any(s is not None for s in h.get("sharpness", [])):
                steps = [st for st, s in zip(h["sharpness_step"], h["sharpness"]) if s is not None]
                vals = [s for s in h["sharpness"] if s is not None]
                out["sharpness_step"] = f.ref(np.array(steps, dtype=float))
                out["sharpness"] = f.ref(np.array(vals, dtype=float))
            if h.get("grad_norm"):
                out["grad_norm"] = f.ref(np.array(h["grad_norm"], dtype=float))
            return out, f.frames
        if kind == "run.path":
            if self.path is None:
                return {"path": None}, []
            P = np.array(self.path, dtype=float)
            out = {"path": f.ref(P), "dim": P.shape[1], "clipped": False}
            if self.landscape is not None and P.shape[1] == 2:
                # Frame where the path is sensible: a diverging run's last points would
                # stretch the picture to nothing.
                scale = max(1.0, float(np.linalg.norm(P[0])))
                keep = np.all(np.isfinite(P), axis=1) & (np.linalg.norm(P, axis=1) <= 20 * scale)
                V = P[keep] if keep.any() else P[:1]
                lo, hi = V.min(axis=0), V.max(axis=0)
                pad = np.maximum((hi - lo) * 0.25, 0.5)
                lo, hi = lo - pad, hi + pad
                n = int(args.get("n", 80))
                xs, ys = np.linspace(lo[0], hi[0], n), np.linspace(lo[1], hi[1], n)
                Z = np.array([[_safe(self.landscape, x, y) for x in xs] for y in ys])
                out["landscape"] = {"values": f.ref(Z), "region": {"lo": lo.tolist(), "hi": hi.tolist()}}
                out["clipped"] = bool((~keep).any())
            return out, f.frames
        raise ValueError(f"an OptimizerRun can't answer {kind}")


def _safe(fn, x, y):
    try:
        v = float(fn(x, y))
        return v if math.isfinite(v) else np.nan
    except Exception:
        return np.nan


def _round(x):
    return float(f"{x:.6g}") if isinstance(x, float) and math.isfinite(x) else x


def optimize(target, lr=0.1, steps=500, optimizer="gd", momentum=0.9, betas=(0.9, 0.999), eps=1e-8,
             x0=None, sharpness_every=None, sharpness_iters=20, record_every=1, seed=0):
    """Run an optimizer and return an OptimizerRun.

    ``target``: a ``th.Model`` (trains a copy; the original is untouched), or a function of
    several numbers with ``x0`` (e.g. ``th.Function(lambda x, y: …)``), or a function of one
    vector with ``x0`` a list/array. ``optimizer``: "gd", "momentum", "nesterov" or "adam".
    ``sharpness_every``: also track the top Hessian eigenvalue every so many steps (the
    edge of stability: GD's sharpness rises to about 2/lr and hovers there).
    """
    from .objects import HostFunction

    lr = float(lr)
    steps = int(steps)
    hyper = {"momentum": momentum} if optimizer in ("momentum", "nesterov") else ({"betas": list(betas), "eps": eps} if optimizer == "adam" else {})
    if isinstance(target, Model):
        return _optimize_model(target, lr, steps, optimizer, momentum, betas, eps, sharpness_every, sharpness_iters, record_every, hyper)
    if x0 is None:
        raise TypeError("give x0 = the starting point for a function")
    f = target.f if isinstance(target, HostFunction) else target
    x0 = np.atleast_1d(np.array([float(v) for v in np.ravel(x0)]))
    n = len(x0)
    nvars = target.nvars if isinstance(target, HostFunction) else _arity_or_vector(f, n)
    call = (lambda x: f(*x)) if nvars == n and n > 1 else (lambda x: f(x) if nvars == 1 and n > 1 else f(*x))
    return _optimize_vector(call, x0, lr, steps, optimizer, momentum, betas, eps, sharpness_every, record_every, hyper,
                            landscape=(lambda x, y: call(np.array([x, y]))) if n == 2 else None)


def _arity_or_vector(f, n):
    from .objects import _arity

    return _arity(f, default=1)


def _grad_and_hess(call, x, want_hess):
    """Gradient (and Hessian) of `call` at x: torch autograd when the function works on
    tensors, else central differences."""
    torch = _torch()
    if torch is not None:
        try:
            xt = torch.tensor(x, dtype=torch.float64, requires_grad=True)
            from torch.func import grad, hessian

            fn = lambda v: torch.as_tensor(call(v), dtype=torch.float64)
            g = grad(fn)(xt.detach()).numpy()
            h = hessian(fn)(xt.detach()).numpy() if want_hess else None
            return float(fn(xt.detach())), g, h
        except Exception:
            pass
    f0 = float(call(x))
    n = len(x)
    g = np.zeros(n)
    for i in range(n):
        e = np.zeros(n)
        s = 1e-6 * max(1.0, abs(x[i]))
        e[i] = s
        g[i] = (float(call(x + e)) - float(call(x - e))) / (2 * s)
    h = None
    if want_hess:
        h = np.zeros((n, n))
        for i in range(n):
            e = np.zeros(n)
            s = 1e-4 * max(1.0, abs(x[i]))
            e[i] = s
            h[i] = (_fd_grad(call, x + e) - _fd_grad(call, x - e)) / (2 * s)
        h = (h + h.T) / 2
    return f0, g, h


def _fd_grad(call, x):
    n = len(x)
    g = np.zeros(n)
    for i in range(n):
        e = np.zeros(n)
        s = 1e-6 * max(1.0, abs(x[i]))
        e[i] = s
        g[i] = (float(call(x + e)) - float(call(x - e))) / (2 * s)
    return g


def _step(state, g, lr, optimizer, momentum, betas, eps, t, xlike):
    if optimizer == "gd":
        return -lr * g
    if optimizer in ("momentum", "nesterov"):
        v = state.get("v")
        v = momentum * v + g if v is not None else g
        state["v"] = v
        return -lr * (g + momentum * v) if optimizer == "nesterov" else -lr * v
    if optimizer == "adam":
        b1, b2 = betas
        m = state.get("m", 0 * g)
        s = state.get("s", 0 * g)
        m = b1 * m + (1 - b1) * g
        s = b2 * s + (1 - b2) * g * g
        state["m"], state["s"] = m, s
        mh, sh = m / (1 - b1**t), s / (1 - b2**t)
        return -lr * mh / ((sh ** 0.5) + eps)
    raise ValueError(f"unknown optimizer {optimizer!r}: gd, momentum, nesterov or adam")


def _optimize_vector(call, x, lr, steps, optimizer, momentum, betas, eps, sharpness_every, record_every, hyper, landscape):
    hist = {"step": [], "loss": [], "grad_norm": [], "sharpness": [], "sharpness_step": []}
    path = [x.tolist()]
    state = {}
    for t in range(steps + 1):
        want_h = bool(sharpness_every) and t % int(sharpness_every) == 0
        f0, g, h = _grad_and_hess(call, x, want_h)
        if t % record_every == 0 or t == steps:
            hist["step"].append(t)
            hist["loss"].append(f0)
            hist["grad_norm"].append(float(np.linalg.norm(g)))
        if want_h and h is not None:
            hist["sharpness"].append(float(np.max(np.linalg.eigvalsh(h))))
            hist["sharpness_step"].append(t)
        if t == steps or not math.isfinite(f0) or abs(f0) > 1e12:
            break
        x = x + _step(state, g, lr, optimizer, momentum, betas, eps, t + 1, x)
        path.append(x.tolist())
    return OptimizerRun(optimizer, lr, hyper, hist, path=path, target_kind="function", result=x, landscape=landscape)


def _optimize_model(model, lr, steps, optimizer, momentum, betas, eps, sharpness_every, sharpness_iters, record_every, hyper):
    torch = _torch()
    m = Model(copy.deepcopy(model.net), model._loss, model.data)
    params = m.params()
    loss_fn = m.loss_fn()
    hist = {"step": [], "loss": [], "grad_norm": [], "sharpness": [], "sharpness_step": []}
    state = {}
    v0 = None
    for t in range(steps + 1):
        loss = loss_fn()
        lv = float(loss.detach())
        # Parameters the loss doesn't use (a disabled layer) get zero gradient.
        grads = torch.autograd.grad(loss, params, allow_unused=True)
        g = torch.cat([(torch.zeros_like(p) if x is None else x).reshape(-1) for x, p in zip(grads, params)])
        if t % record_every == 0 or t == steps:
            hist["step"].append(t)
            hist["loss"].append(lv)
            hist["grad_norm"].append(float(g.norm()))
        if sharpness_every and t % int(sharpness_every) == 0:
            lam, _ = sharpness(m, iters=sharpness_iters, v0=v0)
            v0 = getattr(m, "_sharp_v", None)
            hist["sharpness"].append(lam)
            hist["sharpness_step"].append(t)
        if t == steps or not math.isfinite(lv) or abs(lv) > 1e12:
            break
        d = _step(state, g.detach(), lr, optimizer, momentum, betas, eps, t + 1, g)
        with torch.no_grad():
            for p, u in zip(params, _unflatten(d, params)):
                p.add_(u)
    return OptimizerRun(optimizer, lr, hyper, hist, target_kind="model", result=m)
