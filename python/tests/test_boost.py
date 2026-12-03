"""th.Ensemble: hand-built ensembles always; library models when installed."""

import importlib.util
import sys
import unittest
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from theorize.boost import Ensemble, is_tree_model  # noqa: E402

HAVE = {m: importlib.util.find_spec(m) is not None for m in ("sklearn", "xgboost", "lightgbm")}


def data(n=300, seed=0):
    rng = np.random.default_rng(seed)
    X = rng.normal(size=(n, 3))
    y = 2 * X[:, 0] + np.sin(3 * X[:, 1]) + 0.1 * rng.normal(size=n)
    return X, y


class HandBuilt(unittest.TestCase):
    def setUp(self):
        t1 = {"feature": 0, "threshold": 0.0, "left": {"value": -1.0}, "right": {"value": 1.0}}
        t2 = {"feature": 1, "threshold": 0.5, "left": {"value": -0.2}, "right": {"value": 0.3}}
        X, y = data()
        self.e = Ensemble(trees=[t1, t2], base=0.5, learning_rate=0.5, data=(X, y))

    def test_predict_is_base_plus_scaled_trees(self):
        self.assertAlmostEqual(self.e.predict(np.array([[1.0, 1.0, 0.0]]))[0], 0.5 + 0.5 * (1.0 + 0.3))
        self.assertAlmostEqual(self.e.predict(np.array([[-1.0, 0.0, 0.0]]))[0], 0.5 + 0.5 * (-1.0 - 0.2))

    def test_contributions_add_up(self):
        c = self.e.contrib([1.0, 1.0, 0.0])
        self.assertAlmostEqual(c["bias"] + sum(c["contributions"]), c["raw"])
        self.assertAlmostEqual(c["raw"], 1.15)

    def test_staged_loss_and_views(self):
        st, _ = self.e._th_query("ensemble.staged", {})
        self.assertEqual(st["rounds"], [1, 2])
        self.assertEqual(len(st["train"]), 2)
        d = self.e._th_describe("E")
        self.assertIn("partial-dependence", d["views"])
        tree, _ = self.e._th_query("ensemble.tree", {"index": 1})
        self.assertEqual(tree["nodes"][0]["feature"], 1)


@unittest.skipUnless(HAVE["sklearn"], "scikit-learn not installed")
class ScikitLearn(unittest.TestCase):
    def test_gradient_boosting(self):
        from sklearn.ensemble import GradientBoostingRegressor

        X, y = data()
        m = GradientBoostingRegressor(n_estimators=40, max_depth=2, random_state=0).fit(X[:200], y[:200])
        self.assertTrue(is_tree_model(m))
        e = Ensemble(m, data=(X[:200], y[:200]), valid=(X[200:], y[200:]))
        st, _ = e._th_query("ensemble.staged", {"points": 40})
        self.assertLess(st["train"][-1], st["train"][0], "training loss falls")
        imp, _ = e._th_query("ensemble.importance", {})
        self.assertEqual(int(np.argmax(imp["importance"])), 0, "x0 matters most")
        c = e.contrib(X[205])
        self.assertAlmostEqual(c["bias"] + sum(c["contributions"]), float(m.predict(X[205:206])[0]))

    def test_forest_classifier(self):
        from sklearn.ensemble import RandomForestClassifier

        X, y = data()
        yc = (y > 0).astype(int)
        m = RandomForestClassifier(n_estimators=15, max_depth=4, random_state=0).fit(X, yc)
        e = Ensemble(m, data=(X, yc))
        self.assertEqual((e.kind, e.task), ("random forest", "classification"))
        c = e.contrib(X[0])
        self.assertAlmostEqual(c["probability"], float(m.predict_proba(X[:1])[0, 1]), places=9)
        pdp = e.pdp(0, n=8)
        self.assertGreater(pdp["mean"][-1], pdp["mean"][0], "more x0, more positive")


@unittest.skipUnless(HAVE["xgboost"] and HAVE["lightgbm"], "xgboost/lightgbm not installed")
class Boosters(unittest.TestCase):
    def test_xgboost_and_lightgbm_shap_add_up(self):
        import lightgbm
        import xgboost

        X, y = data()
        for m in (xgboost.XGBRegressor(n_estimators=20, max_depth=3).fit(X, y),
                  lightgbm.LGBMRegressor(n_estimators=20, verbose=-1).fit(X, y)):
            e = Ensemble(m, data=(X, y))
            c = e.contrib(X[7])
            self.assertAlmostEqual(c["bias"] + sum(c["contributions"]), float(m.predict(X[7:8])[0]), places=5)
            self.assertEqual(len(e.trees()), 20)
            self.assertEqual(len(e.staged(X, 5)), 5)


if __name__ == "__main__":
    unittest.main()
