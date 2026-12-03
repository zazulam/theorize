"""Tree ensembles: decision trees, random forests and gradient boosting as objects.

``th.Ensemble(model, data=(X, y), valid=(Xv, yv), features=[...])`` wraps a fitted
scikit-learn tree model (DecisionTree*, RandomForest*, ExtraTrees*,
GradientBoosting*, HistGradientBoosting*), an XGBoost or a LightGBM model. Fitted models
in a cell are wrapped automatically (without data, so only their structure).

A hand-built ensemble works too, so lessons can view what they build in NumPy::

    th.Ensemble(trees=[tree1, tree2], base=y.mean(), learning_rate=0.1, data=(X, y))

where a tree is nested dicts: ``{"feature": 0, "threshold": 1.5, "left": {...},
"right": {...}}`` with leaves ``{"value": 0.3}`` (left means ``x[feature] <= threshold``).

Queries (``_th_query``):
- ``ensemble.summary``: kind, library, task, trees, depth, features, objective;
- ``ensemble.staged {points}``: training (and validation) loss after each round;
- ``ensemble.importance {method: "gain" | "permutation"}``;
- ``ensemble.tree {index, class}``: one tree's nodes;
- ``ensemble.pdp {feature, n, ice}``: partial dependence (and ICE curves);
- ``ensemble.contrib {row | x}``: per-feature contributions to one prediction.

Classifiers are explained in raw-score space (log-odds) for contributions and in
probability for partial dependence; regressors in their own units.
"""

from __future__ import annotations

import math

import numpy as np

_LIBS = ("sklearn.tree", "sklearn.ensemble", "xgboost", "lightgbm")


def is_tree_model(value) -> bool:
    """A fitted tree model from a library we know."""
    mod = type(value).__module__ or ""
    if not mod.startswith(_LIBS):
        return False
    name = type(value).__name__
    if mod.startswith("sklearn"):
        if not any(k in name for k in ("Tree", "Forest", "Boosting", "Trees")):
            return False
        return any(hasattr(value, a) for a in ("tree_", "estimators_", "_predictors"))
    if mod.startswith("xgboost"):
        try:
            (value.get_booster() if hasattr(value, "get_booster") else value).num_boosted_rounds()
            return True
        except Exception:
            return False
    if mod.startswith("lightgbm"):
        try:
            (value.booster_ if hasattr(value, "booster_") else value).num_trees()
            return True
        except Exception:
            return False
    return False


_wrapped: dict[int, "Ensemble"] = {}


def wrap(value) -> "Ensemble":
    """The Ensemble for a fitted library model (cached per object)."""
    e = _wrapped.get(id(value))
    if e is None or e.model is not value:
        e = _wrapped[id(value)] = Ensemble(value)
    return e


def _arr(a):
    if a is None:
        return None
    if hasattr(a, "to_numpy"):
        a = a.to_numpy()
    return np.asarray(a)


class Ensemble:
    def __init__(self, model=None, data=None, valid=None, features=None, task=None, *, trees=None,
                 base=0.0, learning_rate=1.0, kind=None):
        if model is None and trees is None:
            raise TypeError("th.Ensemble needs a fitted model, or trees=[...] for a hand-built ensemble")
        self.model = model
        self.data = None if data is None else (_arr(data[0]).astype(float), _arr(data[1]))
        self.valid = None if valid is None else (_arr(valid[0]).astype(float), _arr(valid[1]))
        if features is None and data is not None and hasattr(data[0], "columns"):
            features = [str(c) for c in data[0].columns]
        if features is None and model is not None:
            names = getattr(model, "feature_names_in_", None)
            if names is None and hasattr(model, "feature_name_"):
                names = model.feature_name_
            if names is not None:
                features = [str(n) for n in names]
        self._features = features
        self._hand = None
        if trees is not None:
            self._hand = {"trees": [_flatten(t) for t in trees], "base": float(base),
                          "lr": float(learning_rate),
                          "kind": {"tree": "decision tree", "forest": "random forest"}.get(kind, kind)
                          or ("boosting" if len(trees) > 1 else "decision tree")}
        self.task = task or self._guess_task()
        if self._hand is not None and self.data is not None:
            self._fill_from_data()

    # ── what it is ──────────────────────────────────────────────────────────

    @property
    def library(self):
        if self._hand is not None:
            return "hand-built"
        mod = type(self.model).__module__ or ""
        return "scikit-learn" if mod.startswith("sklearn") else mod.split(".")[0]

    @property
    def kind(self):
        if self._hand is not None:
            return self._hand["kind"]
        name = type(self.model).__name__
        if "Forest" in name or "ExtraTrees" in name:
            return "random forest"
        if "DecisionTree" in name:
            return "decision tree"
        return "gradient boosting"

    def _guess_task(self):
        m = self.model
        if m is not None:
            if hasattr(m, "predict_proba") or hasattr(m, "classes_"):
                return "classification"
            obj = self._objective() or ""
            if obj.startswith(("binary", "multi")):
                return "classification"
            return "regression"
        if self.data is not None:
            y = self.data[1]
            if y.dtype.kind in "biu" and len(np.unique(y)) <= 2:
                return "classification"
        return "regression"

    def _objective(self):
        m = self.model
        try:
            if (type(m).__module__ or "").startswith("xgboost"):
                b = m.get_booster() if hasattr(m, "get_booster") else m
                import json

                return json.loads(b.save_config())["learner"]["objective"]["name"]
            if (type(m).__module__ or "").startswith("lightgbm"):
                b = m.booster_ if hasattr(m, "booster_") else m
                return str(b.params.get("objective", "")) or None
        except Exception:
            return None
        return getattr(m, "loss", None) if isinstance(getattr(m, "loss", None), str) else None

    @property
    def n_classes(self):
        c = getattr(self.model, "classes_", None)
        if c is not None:
            return len(c)
        if self.task == "classification" and self.data is not None:
            return max(2, len(np.unique(self.data[1])))
        return 1

    def n_features(self):
        if self._features:
            return len(self._features)
        for a in ("n_features_in_", "n_features_"):
            v = getattr(self.model, a, None)
            if isinstance(v, (int, np.integer)):
                return int(v)
        if self.data is not None:
            return self.data[0].shape[1]
        trees = self.trees()
        return 1 + max((n["feature"] for t in trees for n in t if n["feature"] is not None), default=-1)

    def features(self):
        return self._features or [f"x{j}" for j in range(self.n_features())]

    # ── trees in one format ─────────────────────────────────────────────────

    def trees(self, cls=0):
        """Each tree as a flat node list: {id, feature, threshold, op, left, right, value, cover, gain}."""
        if self._hand is not None:
            return self._hand["trees"]
        m = self.model
        mod = type(m).__module__ or ""
        if mod.startswith("sklearn"):
            if hasattr(m, "tree_"):
                return [_sk_tree(m.tree_, cls, classifier=self.task == "classification")]
            if hasattr(m, "estimators_"):
                est = m.estimators_
                if isinstance(est, np.ndarray) and est.ndim == 2:  # GradientBoosting: (rounds, K)
                    k = min(cls, est.shape[1] - 1)
                    return [_sk_tree(e.tree_, 0, classifier=False) for e in est[:, k]]
                return [_sk_tree(e.tree_, cls, classifier=self.task == "classification") for e in est]
            if hasattr(m, "_predictors"):
                return [_hist_tree(p[min(cls, len(p) - 1)]) for p in m._predictors]
        if mod.startswith("xgboost"):
            return _xgb_trees(m, cls, self.n_classes)
        if mod.startswith("lightgbm"):
            return _lgb_trees(m, cls, self.n_classes)
        raise ValueError(f"can't read the trees of {type(m).__name__}")

    def n_trees(self):
        try:
            return len(self.trees())
        except Exception:
            return 0

    # ── predictions ─────────────────────────────────────────────────────────

    def predict(self, X, upto=None):
        """Predictions (probability of the positive class, or class probabilities, for
        classifiers) using the first `upto` rounds (all when None)."""
        X = np.asarray(X, dtype=float)
        if self._hand is not None:
            h = self._hand
            trees = h["trees"][:upto] if upto is not None else h["trees"]
            if h["kind"] in ("random forest", "decision tree"):
                # Tree and forest leaves hold predictions (probabilities, for classifiers).
                return np.mean([_predict_tree(t, X) for t in trees], axis=0) if trees else np.zeros(len(X))
            out = h["base"] + h["lr"] * sum((_predict_tree(t, X) for t in trees), np.zeros(len(X)))
            return 1 / (1 + np.exp(-out)) if self.task == "classification" else out
        m = self.model
        mod = type(m).__module__ or ""
        clf = self.task == "classification"
        if upto is None:
            if clf:
                p = m.predict_proba(X) if hasattr(m, "predict_proba") else self._raw_predict(X)
                return _binary(p)
            return np.asarray(m.predict(X), dtype=float)
        if mod.startswith("xgboost"):
            if hasattr(m, "predict_proba") and clf:
                return _binary(m.predict_proba(X, iteration_range=(0, upto)))
            if hasattr(m, "get_booster"):
                return np.asarray(m.predict(X, iteration_range=(0, upto)), dtype=float)
            import xgboost

            return _binary(m.predict(xgboost.DMatrix(X), iteration_range=(0, upto)))
        if mod.startswith("lightgbm"):
            if hasattr(m, "predict_proba") and clf:
                return _binary(m.predict_proba(X, num_iteration=upto))
            return _binary(np.asarray(m.predict(X, num_iteration=upto), dtype=float))
        raise ValueError("staged predictions go through staged()")

    def _fill_from_data(self):
        """Hand-built trees: count the training rows reaching each node, and give
        question nodes the count-weighted average of their leaves (what the tree predicts
        on average there), so covers and contributions' bias mean what they should."""
        X = self.data[0]
        for t in self._hand["trees"]:
            counts = np.bincount(_route(t, X), minlength=len(t)).astype(float)

            def fill(i):
                n = t[i]
                if n["feature"] is None:
                    n["cover"] = n["cover"] if n["cover"] is not None else counts[i]
                    return n["cover"], n["value"] * n["cover"]
                cl, sl = fill(n["left"])
                cr, sr = fill(n["right"])
                c = cl + cr
                if n["cover"] is None:
                    n["cover"] = c
                if not n.get("_given_value"):
                    n["value"] = sr / c + sl / c if c else n["value"]
                return c, sl + sr

            fill(0)

    def _raw_predict(self, X):
        m = self.model
        if hasattr(m, "decision_function"):
            return m.decision_function(X)
        return m.predict(X)

    def staged(self, X, points=60):
        """[(round, prediction)] at up to `points` rounds."""
        X = np.asarray(X, dtype=float)
        m = self.model
        n = self.n_trees() if self._hand is not None else self._rounds()
        if n <= 0:
            return []
        ks = sorted(set(int(round(k)) for k in np.linspace(1, n, min(points, n))))
        clf = self.task == "classification"
        if self._hand is None and (type(m).__module__ or "").startswith("sklearn"):
            if hasattr(m, "staged_predict_proba") and clf:
                out = [(i + 1, _binary(p)) for i, p in enumerate(m.staged_predict_proba(X))]
                return [o for o in out if o[0] in ks]
            if hasattr(m, "staged_predict") and not clf:
                out = [(i + 1, np.asarray(p, dtype=float)) for i, p in enumerate(m.staged_predict(X))]
                return [o for o in out if o[0] in ks]
            if hasattr(m, "estimators_"):  # forests: the average of the first k trees
                per = [(_binary(e.predict_proba(X)) if clf else e.predict(X)) for e in m.estimators_]
                csum = np.cumsum(per, axis=0)
                return [(k, csum[k - 1] / k) for k in ks]
            return [(1, self.predict(X))]
        return [(k, self.predict(X, upto=k)) for k in ks]

    def _rounds(self):
        m = self.model
        mod = type(m).__module__ or ""
        if mod.startswith("xgboost"):
            return (m.get_booster() if hasattr(m, "get_booster") else m).num_boosted_rounds()
        if mod.startswith("lightgbm"):
            b = m.booster_ if hasattr(m, "booster_") else m
            return b.current_iteration()
        if hasattr(m, "n_estimators_"):
            return int(m.n_estimators_)
        if hasattr(m, "n_iter_"):
            return int(m.n_iter_)
        if hasattr(m, "estimators_"):
            return len(m.estimators_)
        return 1

    def loss(self, y, p):
        y = np.asarray(y)
        p = np.asarray(p, dtype=float)
        if self.task == "classification":
            if p.ndim == 2:  # multiclass: cross-entropy of the true class
                idx = np.searchsorted(np.asarray(getattr(self.model, "classes_", np.arange(p.shape[1]))), y)
                return float(-np.mean(np.log(np.clip(p[np.arange(len(y)), idx], 1e-15, 1))))
            yb = (y == (getattr(self.model, "classes_", [0, 1])[-1])).astype(float) if y.dtype.kind not in "f" else y
            p = np.clip(p, 1e-15, 1 - 1e-15)
            return float(-np.mean(yb * np.log(p) + (1 - yb) * np.log(1 - p)))
        return float(np.mean((y.astype(float) - p) ** 2))

    def loss_name(self):
        return "log-loss" if self.task == "classification" else "mean squared error"

    # ── analyses ────────────────────────────────────────────────────────────

    def importance(self, method="gain", repeats=3, seed=0):
        names = self.features()
        if method == "permutation":
            X, y = self.valid or self.data or (None, None)
            if X is None:
                raise ValueError("permutation importance needs data: th.Ensemble(model, data=(X, y))")
            rng = np.random.default_rng(seed)
            base = self.loss(y, self.predict(X))
            out = []
            for j in range(X.shape[1]):
                inc = []
                for _ in range(repeats):
                    Xp = X.copy()
                    Xp[:, j] = rng.permutation(Xp[:, j])
                    inc.append(self.loss(y, self.predict(Xp)) - base)
                out.append(float(np.mean(inc)))
            return {"method": "permutation", "importance": out, "features": names,
                    "baseline": base, "on": "validation" if self.valid else "training",
                    "meaning": f"increase in {self.loss_name()} when the feature is shuffled"}
        m = self.model
        mod = type(m).__module__ or ""
        vals = None
        try:
            if mod.startswith("xgboost"):
                b = m.get_booster() if hasattr(m, "get_booster") else m
                score = b.get_score(importance_type="total_gain")
                fn = b.feature_names or [f"f{j}" for j in range(len(names))]
                vals = [float(score.get(f, 0.0)) for f in fn]
            elif mod.startswith("lightgbm"):
                b = m.booster_ if hasattr(m, "booster_") else m
                vals = [float(v) for v in b.feature_importance(importance_type="gain")]
            elif hasattr(m, "feature_importances_"):
                vals = [float(v) for v in m.feature_importances_]
        except Exception:
            vals = None
        if vals is None:  # hand-built, or HistGradientBoosting: total gain from our trees
            vals = [0.0] * len(names)
            for t in self.trees():
                for n in t:
                    if n["feature"] is not None and n["feature"] < len(vals):
                        vals[n["feature"]] += n.get("gain") or n.get("cover") or 1.0
        total = sum(vals) or 1.0
        return {"method": "gain", "importance": [v / total for v in vals], "features": names,
                "meaning": "share of the total split gain"}

    def pdp(self, feature, n=30, ice=20, seed=0):
        X = (self.data or self.valid or (None,))[0]
        if X is None:
            raise ValueError("partial dependence needs data: th.Ensemble(model, data=(X, y))")
        j = feature if isinstance(feature, int) else self.features().index(feature)
        rng = np.random.default_rng(seed)
        rows = X if len(X) <= 300 else X[rng.choice(len(X), 300, replace=False)]
        lo, hi = np.percentile(X[:, j], [2, 98])
        grid = np.linspace(lo, hi, int(n))
        curves = []
        for g in grid:
            Xg = rows.copy()
            Xg[:, j] = g
            p = self.predict(Xg)
            curves.append(p if p.ndim == 1 else p[:, -1])
        curves = np.array(curves)  # (grid, rows)
        k = min(int(ice), rows.shape[0])
        return {"feature": self.features()[j], "index": j, "grid": grid.tolist(),
                "mean": curves.mean(axis=1).tolist(),
                "ice": curves[:, :k].T.tolist(),
                "values": np.sort(X[:, j])[:: max(1, len(X) // 200)].tolist(),
                "output": "probability" if self.task == "classification" else "prediction"}

    def contrib(self, x):
        """Per-feature contributions to one prediction, in raw-score space, with the bias."""
        x = np.asarray(x, dtype=float).reshape(1, -1)
        m = self.model
        mod = type(m).__module__ or ""
        names = self.features()
        method = "tree paths (Saabas)"
        if mod.startswith("xgboost"):
            import xgboost

            b = m.get_booster() if hasattr(m, "get_booster") else m
            # Early stopping: predict() stops at the best round, so contributions must too.
            best = getattr(m, "best_iteration", None)
            rng = (0, int(best) + 1) if best is not None else (0, 0)
            c = np.asarray(b.predict(xgboost.DMatrix(x), pred_contribs=True, iteration_range=rng))
            c = c.reshape(-1, c.shape[-1]) if c.ndim > 2 else c
            row = c[-1] if c.shape[0] > 1 and self.n_classes > 2 else c[0]
            method = "TreeSHAP (XGBoost)"
            vals, bias = row[:-1], row[-1]
        elif mod.startswith("lightgbm"):
            b = m.booster_ if hasattr(m, "booster_") else m
            c = np.asarray(b.predict(x, pred_contrib=True)).reshape(-1)
            k = len(names) + 1
            row = c[-k:] if len(c) > k else c
            method = "TreeSHAP (LightGBM)"
            vals, bias = row[:-1], row[-1]
        else:
            vals, bias = self._path_contrib(x[0])
        raw = float(bias + np.sum(vals))
        out = {"features": names, "x": x[0].tolist(), "contributions": [float(v) for v in vals],
               "bias": float(bias), "raw": raw, "method": method,
               "space": "log-odds" if self.task == "classification" else "prediction"}
        if self.task == "classification":
            out["probability"] = 1 / (1 + math.exp(-raw))
        return out

    def _path_contrib(self, x):
        nf = self.n_features()
        kind = self.kind
        trees = self.trees(cls=self.n_classes - 1 if self.n_classes > 2 else 0)
        vals = np.zeros(nf)
        bias = 0.0
        for t in trees:
            node = t[0]
            bias_t = node["value"]
            while node["feature"] is not None:
                j = node["feature"]
                go_left = x[j] <= node["threshold"] if node.get("op", "<=") == "<=" else x[j] < node["threshold"]
                child = t[node["left"] if go_left else node["right"]]
                vals[j] += child["value"] - node["value"]
                node = child
            bias += bias_t
        if kind in ("random forest", "decision tree"):
            vals /= max(1, len(trees))
            bias /= max(1, len(trees))
            if self.task == "classification":  # tree values are probabilities: move to log-odds
                p_leaf = float(np.clip(bias + vals.sum(), 1e-12, 1 - 1e-12))
                p_bias = float(np.clip(bias, 1e-12, 1 - 1e-12))
                logit = lambda p: math.log(p / (1 - p))
                scale = (logit(p_leaf) - logit(p_bias)) / (vals.sum() or 1.0)
                return vals * scale, logit(p_bias)
            return vals, bias
        lr = self._hand["lr"] if self._hand is not None else float(getattr(self.model, "learning_rate", 1.0))
        vals *= lr
        # The constant start (mean, log-odds of the base rate) is what's left of the raw score.
        raw = self._raw_score(x)
        if raw is None:
            return vals, bias * lr
        return vals, raw - vals.sum()

    def _raw_score(self, x):
        X = x.reshape(1, -1)
        if self._hand is not None:
            h = self._hand
            return h["base"] + h["lr"] * sum(_predict_tree(t, X)[0] for t in h["trees"])
        m = self.model
        try:
            if self.task == "classification" and hasattr(m, "decision_function"):
                r = np.asarray(m.decision_function(X)).reshape(-1)
                return float(r[-1])
            if self.task == "regression":
                return float(np.asarray(m.predict(X)).reshape(-1)[0])
        except Exception:
            return None
        return None

    # ── Theorize ────────────────────────────────────────────────────────────

    def __repr__(self):
        return f"Ensemble({self.kind}, {self.library}, {self.n_trees()} trees)"

    def _th_describe(self, name):
        from .objects import fact

        n = self.n_trees()
        depth = max((_depth(t) for t in self.trees()), default=0) if n else 0
        facts = [fact("kind", "kind", self.kind), fact("library", "library", self.library),
                 fact("task", "task", self.task), fact("trees", "trees", n),
                 fact("depth", "max depth", depth), fact("features", "features", self.n_features())]
        for label, d in (("training", self.data), ("validation", self.valid)):
            if d is not None:
                try:
                    facts.append(fact(f"loss_{label}", f"{label} {self.loss_name()}",
                                      round(self.loss(d[1], self.predict(d[0])), 6), "numeric"))
                except Exception as e:
                    facts.append(fact(f"loss_{label}", f"{label} loss", f"error: {e}", "numeric"))
        has_data = self.data is not None or self.valid is not None
        views = ["ensemble", "tree"] + (["partial-dependence", "attribution"] if has_data else [])
        return {
            "type": {"name": "Ensemble", "params": {"kind": self.kind, "library": self.library, "trees": n}},
            "summary": f"{self.kind.capitalize()} · {self.library} · {n} trees · {self.task}" + ("" if has_data else " · no data"),
            "facts": facts,
            "views": views,
            "queries": ["ensemble.summary", "ensemble.staged", "ensemble.importance", "ensemble.tree"]
            + (["ensemble.pdp", "ensemble.contrib"] if has_data else []),
        }

    def _th_query(self, kind, args):
        if kind == "ensemble.summary":
            return {"kind": self.kind, "library": self.library, "task": self.task, "trees": self.n_trees(),
                    "features": self.features(), "classes": self.n_classes, "objective": self._objective(),
                    "learning_rate": self._hand["lr"] if self._hand else getattr(self.model, "learning_rate", None),
                    "loss": self.loss_name(), "has_data": self.data is not None, "has_valid": self.valid is not None,
                    "depth": max((_depth(t) for t in self.trees()), default=0)}, []
        if kind == "ensemble.staged":
            pts = int(args.get("points", 60))
            out = {"loss": self.loss_name(), "rounds": [], "train": [], "valid": []}
            for label, d in (("train", self.data), ("valid", self.valid)):
                if d is None:
                    continue
                st = self.staged(d[0], pts)
                out["rounds"] = [k for k, _ in st]
                out[label] = [self.loss(d[1], p) for _, p in st]
            if out["valid"]:
                i = int(np.argmin(out["valid"]))
                out["best"] = {"round": out["rounds"][i], "loss": out["valid"][i]}
            return out, []
        if kind == "ensemble.importance":
            return self.importance(args.get("method", "gain"), int(args.get("repeats", 3))), []
        if kind == "ensemble.tree":
            i = int(args.get("index", 0))
            trees = self.trees(int(args.get("class", 0)))
            if not trees:
                raise ValueError("no trees")
            i = max(0, min(i, len(trees) - 1))
            return {"index": i, "count": len(trees), "nodes": trees[i], "features": self.features(),
                    "value": "raw score (log-odds)" if self.task == "classification" and self.kind in ("gradient boosting", "boosting")
                    else ("probability" if self.task == "classification" else "prediction")}, []
        if kind == "ensemble.pdp":
            return self.pdp(args.get("feature", 0), int(args.get("n", 30)), int(args.get("ice", 20))), []
        if kind == "ensemble.contrib":
            if "x" in args:
                x = args["x"]
            else:
                X = (self.valid or self.data or (None,))[0]
                if X is None:
                    raise ValueError("contributions need a row: x=[…], or data")
                row = int(args.get("row", 0)) % len(X)
                out = self.contrib(X[row])
                out.update(row=row, rows=len(X), on="validation" if self.valid is not None else "training")
                return out, []
            return self.contrib(x), []
        raise ValueError(f"an Ensemble can't answer {kind}")


# ── tree readers ────────────────────────────────────────────────────────────


def _node(i, feature=None, threshold=None, left=None, right=None, value=0.0, cover=None, gain=None, op="<="):
    return {"id": int(i), "feature": None if feature is None else int(feature),
            "threshold": None if threshold is None else float(threshold), "op": op,
            "left": None if left is None else int(left), "right": None if right is None else int(right),
            "value": float(value), "cover": None if cover is None else float(cover),
            "gain": None if gain is None else float(gain)}


def _sk_tree(t, cls, classifier):
    nodes = []
    val = t.value  # (n_nodes, n_outputs, n_classes)
    for i in range(t.node_count):
        leaf = t.children_left[i] == -1
        if classifier and val.shape[2] > 1:
            row = val[i, 0]
            frac = row / (row.sum() or 1.0)
            v = frac[-1] if val.shape[2] == 2 else frac[min(cls, len(frac) - 1)]
        else:
            v = val[i, 0, 0]
        gain = None
        if not leaf:
            l, r = t.children_left[i], t.children_right[i]
            n, nl, nr = t.weighted_n_node_samples[i], t.weighted_n_node_samples[l], t.weighted_n_node_samples[r]
            gain = n * t.impurity[i] - nl * t.impurity[l] - nr * t.impurity[r]
        nodes.append(_node(i, None if leaf else t.feature[i], None if leaf else t.threshold[i],
                           None if leaf else t.children_left[i], None if leaf else t.children_right[i],
                           v, t.n_node_samples[i], gain))
    return nodes


def _hist_tree(pred):
    arr = pred.nodes
    out = []
    for i, n in enumerate(arr):
        leaf = bool(n["is_leaf"])
        out.append(_node(i, None if leaf else n["feature_idx"], None if leaf else n["num_threshold"],
                         None if leaf else n["left"], None if leaf else n["right"], n["value"], n["count"],
                         None if leaf else n["gain"]))
    return out


def _xgb_trees(m, cls, k):
    import json

    b = m.get_booster() if hasattr(m, "get_booster") else m
    names = b.feature_names
    dumps = b.get_dump(dump_format="json", with_stats=True)
    per = max(1, k if k > 2 else 1)
    out = []
    for i, d in enumerate(dumps):
        if i % per != (cls % per):
            continue
        flat = []

        def walk(n, value_hint=0.0):
            nid = len(flat)
            flat.append(None)
            if "leaf" in n:
                flat[nid] = _node(nid, value=n["leaf"], cover=n.get("cover"))
                return nid, n["leaf"], n.get("cover", 1.0)
            kids = {c["nodeid"]: c for c in n["children"]}
            li, lv, lc = walk(kids[n["yes"]])
            ri, rv, rc = walk(kids[n["no"]])
            f = n["split"]
            j = names.index(f) if names and f in names else int(str(f).lstrip("f"))
            v = (lv * lc + rv * rc) / ((lc + rc) or 1.0)
            flat[nid] = _node(nid, j, n["split_condition"], li, ri, v, n.get("cover"), n.get("gain"), op="<")
            return nid, v, n.get("cover", lc + rc)

        walk(json.loads(d))
        out.append(flat)
    return out


def _lgb_trees(m, cls, k):
    b = m.booster_ if hasattr(m, "booster_") else m
    info = b.dump_model()["tree_info"]
    per = max(1, k if k > 2 else 1)
    out = []
    for i, t in enumerate(info):
        if i % per != (cls % per):
            continue
        flat = []

        def walk(n):
            nid = len(flat)
            flat.append(None)
            if "leaf_value" in n:
                flat[nid] = _node(nid, value=n["leaf_value"], cover=n.get("leaf_count"))
                return nid
            li = walk(n["left_child"])
            ri = walk(n["right_child"])
            flat[nid] = _node(nid, n["split_feature"], n["threshold"], li, ri, n.get("internal_value", 0.0),
                              n.get("internal_count"), n.get("split_gain"),
                              op="<=" if n.get("decision_type", "<=") == "<=" else "<")
            return nid

        walk(t["tree_structure"])
        out.append(flat)
    return out


def _flatten(tree):
    """Nested {feature, threshold, left, right} / {value} dicts → flat nodes. Internal
    nodes without a value get the average of their children's."""
    if isinstance(tree, list):
        return tree
    flat = []

    def walk(n):
        nid = len(flat)
        flat.append(None)
        if "feature" not in n or n.get("feature") is None:
            flat[nid] = _node(nid, value=float(n["value"]), cover=n.get("cover"))
            return nid, float(n["value"])
        li, lv = walk(n["left"])
        ri, rv = walk(n["right"])
        v = float(n["value"]) if "value" in n else (lv + rv) / 2
        flat[nid] = _node(nid, n["feature"], n["threshold"], li, ri, v, n.get("cover"), n.get("gain"))
        flat[nid]["_given_value"] = "value" in n
        return nid, v

    walk(tree)
    return flat


def _route(t, X):
    """The leaf each row of X lands in."""
    leaf = np.zeros(len(X), dtype=int)
    stack = [(0, np.arange(len(X)))]
    while stack:
        i, rows = stack.pop()
        n = t[i]
        if n["feature"] is None or len(rows) == 0:
            leaf[rows] = i
            continue
        col = X[rows, n["feature"]]
        go = col <= n["threshold"] if n.get("op", "<=") == "<=" else col < n["threshold"]
        stack.append((n["left"], rows[go]))
        stack.append((n["right"], rows[~go]))
    return leaf


def _predict_tree(t, X):
    values = np.array([n["value"] for n in t])
    return values[_route(t, np.asarray(X, dtype=float))]


def _depth(t):
    def d(i):
        n = t[i]
        if n["feature"] is None:
            return 0
        return 1 + max(d(n["left"]), d(n["right"]))

    return d(0) if t else 0


def _binary(p):
    p = np.asarray(p, dtype=float)
    if p.ndim == 2 and p.shape[1] == 2:
        return p[:, 1]
    return p
