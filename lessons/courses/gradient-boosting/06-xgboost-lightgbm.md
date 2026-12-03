---
theorize: 1
---
# XGBoost and LightGBM

Lessons 4 and 5 built gradient boosting from scratch. The libraries people actually use,
**XGBoost** and **LightGBM**, are the same idea with three refinements:

1. **Second-order steps**: every tree is built from both the gradient and the second
   derivative of the loss, for splits as well as leaf values (lesson 5's Newton step,
   everywhere);
2. **Regularisation** written into the objective: a penalty $\lambda$ on large leaf values
   and a price $\gamma$ for each extra leaf;
3. **Speed**: histograms of the features instead of every possible threshold, and many
   other engineering tricks.

This lesson derives the formulas, checks them against XGBoost number for number, rebuilds
XGBoost's trees by hand, and ends with the most useful practical tool: early stopping.

## A second-order step for one leaf

Near the current prediction $F$, approximate each point's loss by its Taylor polynomial of
degree 2 (from the calculus course):

$$\ell(y, F + w) \approx \ell(y, F) + g\,w + \tfrac12 h\,w^2, \qquad g = \frac{\partial \ell}{\partial F},\quad h = \frac{\partial^2 \ell}{\partial F^2}.$$

For squared error $\tfrac12(y - F)^2$: $g = F - y$ and $h = 1$. For the log-loss: $g = p - y$
and $h = p(1 - p)$ (lesson 5).

A leaf adds the same $w$ to all its points. Sum over the leaf, write
$G = \sum g_i$ and $H = \sum h_i$, and add XGBoost's penalty $\tfrac12 \lambda w^2$ on large
leaf values:

$$\text{obj}(w) = G\,w + \tfrac12 (H + \lambda)\, w^2 + \text{const}.$$

A parabola, with its minimum where the derivative $G + (H + \lambda) w$ is zero:

$$w^* = -\frac{G}{H + \lambda}, \qquad \text{obj}(w^*) = -\frac12\,\frac{G^2}{H + \lambda} + \text{const}.$$

With $\lambda = 0$ and squared error, $w^* = \sum (y_i - F_i) / n$: the mean residual of
lesson 4. With $\lambda = 0$ and log-loss it's lesson 5's Newton leaf. A positive $\lambda$
**shrinks** every leaf towards $0$, and shrinks leaves with few points (small $H$) the most.

```python
import numpy as np

def leaf_value(g, h, lam):
    return -np.sum(g) / (np.sum(h) + lam)

_y, _F = np.array([3.0, 5.0, 10.0]), np.full(3, 5.0)
th.check.approx(leaf_value(_F - _y, np.ones(3), 0.0), np.mean(_y - _F), tol=1e-12, label="λ = 0, squared error: the leaf value is the mean residual")
th.check(abs(leaf_value(_F - _y, np.ones(3), 5.0)) < abs(leaf_value(_F - _y, np.ones(3), 0.0)), "λ > 0 shrinks the leaf value")
```

## The gain of a split

Splitting a leaf into a left and right part, each with its own best value, changes the
objective by

$$\tfrac12\left[\frac{G_L^2}{H_L + \lambda} + \frac{G_R^2}{H_R + \lambda} - \frac{(G_L + G_R)^2}{H_L + H_R + \lambda}\right],$$

the parent's $-\frac12 G^2/(H+\lambda)$ minus the two children's. XGBoost reports the
bracket (without the $\tfrac12$) as the split's **gain**, and its parameter $\gamma$
(`gamma`, also called `min_split_loss`) is a price per split: a split is kept only if its
gain exceeds $\gamma$. Trees are grown greedily (lesson 1) using this gain instead of the
variance reduction.

With squared error, $\lambda = 0$ and $h = 1$, the gain is $n_L \bar r_L^2 + n_R \bar r_R^2 - n \bar r^2$: the
drop in the sum of squared residuals. Same splits as before. The new parts are $\lambda$,
$\gamma$ and, for other losses, the $h$ weights.

### Checking against XGBoost

Lesson 1's eight points, starting from the mean, with $\lambda = 1$ and a learning rate
(`eta`) of $1$ so the leaves aren't scaled. Our formulas predict leaves of $\mp 3.5$ and a
gain of $122.5$ for the split at $4.5$:

```python
import json
import xgboost as xgb

x_toy = np.array([1, 2, 3, 4, 5, 6, 7, 8], dtype=float)
y_toy = np.array([5, 6, 5, 7, 14, 15, 13, 16], dtype=float)
g_toy = y_toy.mean() - y_toy                   # g = F − y at F = mean
h_toy = np.ones(8)
left = x_toy <= 4.5

def split_gain(gL, hL, gR, hR, lam):
    GL, HL, GR, HR = np.sum(gL), np.sum(hL), np.sum(gR), np.sum(hR)
    return GL**2 / (HL + lam) + GR**2 / (HR + lam) - (GL + GR)**2 / (HL + HR + lam)

print("our leaves:", leaf_value(g_toy[left], h_toy[left], 1.0), leaf_value(g_toy[~left], h_toy[~left], 1.0),
      "  our gain:", split_gain(g_toy[left], h_toy[left], g_toy[~left], h_toy[~left], 1.0))

toy_booster = xgb.train({"tree_method": "exact", "max_depth": 1, "eta": 1.0, "lambda": 1.0,
                         "base_score": float(y_toy.mean())},
                        xgb.DMatrix(x_toy[:, None], label=y_toy), num_boost_round=1)
toy_dump = json.loads(toy_booster.get_dump(dump_format="json", with_stats=True)[0])
print(json.dumps(toy_dump, indent=1))

th.check.approx(toy_dump["split_condition"], 4.5, tol=1e-6, label="XGBoost splits where we do")
th.check.approx(toy_dump["gain"], split_gain(g_toy[left], h_toy[left], g_toy[~left], h_toy[~left], 1.0), tol=1e-5, label="XGBoost's gain is our formula")
th.check.approx(toy_dump["children"][0]["leaf"], leaf_value(g_toy[left], h_toy[left], 1.0), tol=1e-5, label="XGBoost's left leaf is −G/(H + λ)")
```

(XGBoost writes its questions as $x < t$ rather than $x \le t$; with $t$ a midpoint it's
the same split.) Now raise `gamma` past the gain and the split is pruned:

```python
def toy_tree_with_gamma(gamma):
    b = xgb.train({"tree_method": "exact", "max_depth": 1, "eta": 1.0, "lambda": 1.0, "gamma": gamma,
                   "base_score": float(y_toy.mean())}, xgb.DMatrix(x_toy[:, None], label=y_toy), num_boost_round=1)
    return json.loads(b.get_dump(dump_format="json")[0])

th.check("split" in toy_tree_with_gamma(120.0), "γ = 120 < gain: the split stays")
th.check("leaf" in toy_tree_with_gamma(125.0), "γ = 125 > gain: the tree is a single leaf")
```

::: exercise {#leafw title="A regularised leaf"}
A leaf's points have gradients summing to $G = -6$ and second derivatives summing to
$H = 4$. With $\lambda = 1$, what is the leaf value? Store it as `w_leaf`.
:::

```python {answer=leafw}
w_leaf = ???
```

```python {check=leafw hide=code}
th.check.approx(float(w_leaf), 1.2, tol=1e-9, label="w_leaf = −G/(H + λ)")
```

::: hint
$w^* = -G/(H + \lambda)$.
:::

::: solution
$-(-6)/(4 + 1) = 1.2$. Without the penalty it would be $1.5$.

```python
w_leaf = 6 / (4 + 1)
```
:::

::: exercise {#gainex title="A split's gain"}
A split sends $G_L = -8, H_L = 4$ left and $G_R = 6, H_R = 6$ right. With $\lambda = 1$,
what gain would XGBoost report? Store it as `gain_ex`. Would the split survive
`gamma=20`?
:::

```python {answer=gainex}
gain_ex = ???
```

```python {check=gainex hide=code}
th.check.approx(float(gain_ex), 64 / 5 + 36 / 7 - 4 / 11, tol=1e-9, label="gain_ex = G_L²/(H_L+λ) + G_R²/(H_R+λ) − G²/(H+λ)")
```

::: hint
The parent has $G = -8 + 6 = -2$ and $H = 10$.
:::

::: solution
$\frac{64}{5} + \frac{36}{7} - \frac{4}{11} \approx 12.8 + 5.143 - 0.364 = 17.58$. Less
than $20$, so `gamma=20` would prune it. The two sides want to move in opposite
directions, which is what makes the split worth having; the parent on its own barely wants
to move at all.

```python
gain_ex = split_gain(np.array([-8.0]), np.array([4.0]), np.array([6.0]), np.array([6.0]), 1.0)
```
:::

## XGBoost by hand

A tree grower that uses $g$, $h$, $\lambda$ and $\gamma$. It's lesson 4's running-sum
search with the gain formula in place of the variance, plus one step at the end: after
growing, a split whose children are both leaves and whose gain is below $\gamma$ is cut back
to a leaf (this is how XGBoost prunes, from the bottom up).

```python
def xgb_grow(X, g, h, depth, lam, gamma):
    leaf = {"value": leaf_value(g, h, lam)}
    if depth == 0 or len(g) < 2:
        return leaf
    G, H = g.sum(), h.sum()
    best = (None, None, 0.0)
    for j in range(X.shape[1]):
        order = np.argsort(X[:, j], kind="stable")
        xs = X[order, j]
        GL, HL = np.cumsum(g[order])[:-1], np.cumsum(h[order])[:-1]
        gain = GL**2 / (HL + lam) + (G - GL)**2 / (H - HL + lam) - G**2 / (H + lam)
        gain = np.where(xs[1:] > xs[:-1], gain, -np.inf)
        i = int(np.argmax(gain))
        if gain[i] > best[2]:
            best = (j, (xs[i] + xs[i + 1]) / 2, float(gain[i]))
    j, t, gain = best
    if j is None:
        return leaf
    go = X[:, j] <= t
    L = xgb_grow(X[go], g[go], h[go], depth - 1, lam, gamma)
    R = xgb_grow(X[~go], g[~go], h[~go], depth - 1, lam, gamma)
    if gain < gamma and "feature" not in L and "feature" not in R:
        return leaf                                         # prune
    return {"feature": j, "threshold": float(t), "gain": gain, "left": L, "right": R}

def predict(tree, X):
    out = np.empty(len(X))
    for i, x in enumerate(X):
        node = tree
        while "feature" in node:
            node = node["left"] if x[node["feature"]] <= node["threshold"] else node["right"]
        out[i] = node["value"]
    return out

def sigmoid(z):
    return 1 / (1 + np.exp(-z))

def xgb_by_hand(X, y, rounds, eta, depth, lam, gamma, objective="squared"):
    base = float(y.mean())
    F = np.full(len(y), base if objective == "squared" else np.log(base / (1 - base)))
    start, trees = F[0], []
    for _ in range(rounds):
        if objective == "squared":
            g, h = F - y, np.ones(len(y))
        else:
            p = sigmoid(F)
            g, h = p - y, p * (1 - p)
        tree = xgb_grow(X, g, h, depth, lam, gamma)
        trees.append(tree)
        F = F + eta * predict(tree, X)
    return start, trees
```

The data: three features, a curved target, 200 training and 500 validation points. Drag
`lam` and `gamma`; our model and XGBoost's are rebuilt side by side.

```python
rng = np.random.default_rng(0)
X3 = rng.uniform(-2, 2, size=(200, 3))
y3 = X3[:, 0]**2 + np.sin(2 * X3[:, 1]) + rng.normal(0, 0.3, size=200)
X3_valid = rng.uniform(-2, 2, size=(500, 3))
y3_valid = X3_valid[:, 0]**2 + np.sin(2 * X3_valid[:, 1]) + rng.normal(0, 0.3, size=500)

lam = th.param("lam", 1.0, 0, 50)
gamma = th.param("gamma", 0.0, 0, 20)
hand_start, hand_trees = xgb_by_hand(X3, y3, 30, 0.3, 3, float(lam), float(gamma))
xgb_model = xgb.train({"tree_method": "exact", "max_depth": 3, "eta": 0.3, "lambda": float(lam), "gamma": float(gamma),
                       "min_child_weight": 0, "base_score": float(y3.mean())},
                      xgb.DMatrix(X3, label=y3), num_boost_round=30)

E_hand = th.Ensemble(trees=hand_trees, base=hand_start, learning_rate=0.3, data=(X3, y3),
                     valid=(X3_valid, y3_valid), features=["x0", "x1", "x2"])
_mine = E_hand.predict(X3_valid)
_theirs = xgb_model.predict(xgb.DMatrix(X3_valid))
print(f"λ = {float(lam):.1f}, γ = {float(gamma):.1f}:  validation MSE by hand {np.mean((_mine - y3_valid)**2):.4f},  XGBoost {np.mean((_theirs - y3_valid)**2):.4f}")

def count_leaves(tree):
    return 1 if "feature" not in tree else count_leaves(tree["left"]) + count_leaves(tree["right"])

print(f"leaves per tree (first five rounds): {[count_leaves(_t) for _t in hand_trees[:5]]}")
th.check.approx(_mine, _theirs, tol=1e-4, label="30 rounds of XGBoost by hand match XGBoost")
```

::: view {of="E_hand" kind="ensemble" height=340}
:::

::: view {of="E_hand" kind="tree" height=340}
index: 0
:::

With large `gamma` the trees lose their weaker splits; with large `lam` every leaf value
shrinks and the model learns more slowly per round. The same check for a classifier:

```python
_yc = (X3[:, 0] * X3[:, 1] + rng.normal(0, 0.3, size=200) > 0).astype(float)
_cs, _ct = xgb_by_hand(X3, _yc, 20, 0.3, 3, 1.0, 0.5, objective="logistic")
_xc = xgb.train({"tree_method": "exact", "objective": "binary:logistic", "max_depth": 3, "eta": 0.3,
                 "lambda": 1.0, "gamma": 0.5, "min_child_weight": 0, "base_score": float(_yc.mean())},
                xgb.DMatrix(X3, label=_yc), num_boost_round=20)
th.check.approx(_cs + 0.3 * sum(predict(_t, X3_valid) for _t in _ct),
                _xc.predict(xgb.DMatrix(X3_valid), output_margin=True), tol=1e-4,
                label="logistic XGBoost by hand matches XGBoost's log-odds")
```

One XGBoost round on lesson 1's ten classification points, for the next exercise:

```python
x10 = np.arange(1, 11, dtype=float)
y10 = np.array([0, 0, 1, 0, 0, 1, 1, 0, 1, 1], dtype=float)
booster10 = xgb.train({"tree_method": "exact", "objective": "binary:logistic", "base_score": 0.5, "max_depth": 1,
                       "eta": 0.3, "lambda": 1.0, "min_child_weight": 0}, xgb.DMatrix(x10[:, None], label=y10), 1)
dump10 = json.loads(booster10.get_dump(dump_format="json")[0])
th.check.approx(dump10["split_condition"], 5.5, tol=1e-6, label="the first split is at 5.5")
```

::: exercise {#loglead title="An XGBoost classifier's first leaf"}
Lesson 1's ten points $x = 1, \dots, 10$ with labels
$0, 0, 1, 0, 0, 1, 1, 0, 1, 1$ are given to XGBoost's logistic objective, starting at
probability $0.5$ (`base_score=0.5`), with `eta=0.3`, `lambda=1`, `max_depth=1`. Its first
tree splits at $x < 5.5$. Compute the value of the **left** leaf by hand, including the
learning rate, and store it as `w_left`.
:::


```python {answer=loglead}
w_left = ???
```

```python {check=loglead hide=code}
th.check.approx(float(w_left), dump10["children"][0]["leaf"], tol=1e-6, label="w_left = XGBoost's left leaf")
```

::: hint
At probability $0.5$, every point has $g = 0.5 - y$ and $h = 0.25$. The left leaf holds
$x = 1, \dots, 5$.
:::

::: hint
Then $w = -\eta \cdot G / (H + \lambda)$.
:::

::: solution
On the left, labels $0, 0, 1, 0, 0$ give $g = 0.5, 0.5, -0.5, 0.5, 0.5$, so $G = 1.5$, and
$H = 5 \cdot 0.25 = 1.25$. Then $w = -0.3 \cdot 1.5 / 2.25 = -0.2$: the left side's
log-odds go down by $0.2$.

```python
_g = 0.5 - y10[:5]
w_left = -0.3 * _g.sum() / (5 * 0.25 + 1.0)
```
:::

## More regularisation: the full list

All of these fight the overfitting from lessons 2 and 4:

| parameter | what it does |
|---|---|
| `max_depth` | small trees (lesson 2) |
| `eta` (`learning_rate`) | shrinkage: small steps (lesson 4) |
| `lambda` ($\lambda$) | shrinks leaf values, most for leaves with little data |
| `gamma` ($\gamma$) | a price per split: weak splits are pruned |
| `min_child_weight` | each child needs $H \ge$ this (for squared error: that many points) |
| `subsample` | each tree sees a random fraction of the rows (like lesson 3's bootstrap) |
| `colsample_bytree` | each tree sees a random fraction of the features (like a random forest) |

::: exercise {#minchild title="Confident points weigh little"}
In a log-loss model, `min_child_weight=1` requires $H = \sum p_i(1 - p_i) \ge 1$ in every
leaf. How many points, all currently predicted with $p = 0.99$, does a leaf need to be
allowed? Store the smallest number as `n_confident`.
:::

```python {answer=minchild}
n_confident = ???
```

```python {check=minchild hide=code}
th.check.equal(int(n_confident), 102, label="n_confident is the least n with n · 0.99 · 0.01 ≥ 1")
```

::: hint
Each point contributes $h = 0.99 \times 0.01 = 0.0099$.
:::

::: solution
$n \ge 1/0.0099 \approx 101.01$, so $102$ points. At $p = 0.5$, four points would do. Regions
the model is already sure about have tiny $h$, so XGBoost won't carve them into small
leaves: the second derivative acts as a measure of how much data a leaf really has.

```python
n_confident = int(np.ceil(1 / (0.99 * 0.01)))
```
:::

::: exercise {#lamhalf title="How much shrinkage?"}
A squared-error leaf holds 10 points. Which $\lambda$ makes its value exactly half of what
it would be with $\lambda = 0$? Store it as `lam_half`.
:::

```python {answer=lamhalf}
lam_half = ???
```

```python {check=lamhalf hide=code}
th.check.approx(float(lam_half), 10.0, tol=1e-9, label="lam_half = H for a 10-point squared-error leaf")
```

::: hint
With squared error, $h = 1$ for every point, so $H = 10$. Compare $-G/10$ with
$-G/(10 + \lambda)$.
:::

::: solution
$\frac{G}{10 + \lambda} = \frac12 \cdot \frac{G}{10}$ when $\lambda = 10$. In general
$\lambda = H$ halves a leaf: a leaf with 1000 points barely notices $\lambda = 10$, while a
leaf with 3 points is shrunk to less than a quarter. That's the point: small leaves are the
ones most likely to be fitting noise.

```python
lam_half = 10.0
```
:::

## Histograms: fast splits

Our search sorts each feature at every node and tries every gap: with a million rows,
that's slow. Both XGBoost (`tree_method="hist"`, its default) and LightGBM first cut each
feature into a few hundred **bins** at most (by default 256 for XGBoost, 255 for LightGBM)
at its quantiles, once, before training. Then a node's split search only needs the sums $G$
and $H$ in each bin (one pass over the points, with `np.bincount`) and tries the bin edges
as thresholds: a few hundred candidates at most, however many rows there are.

```python
from sklearn.datasets import make_friedman1

Xf, yf = make_friedman1(n_samples=500, n_features=5, noise=1.0, random_state=0)
Xf_valid, yf_valid = make_friedman1(n_samples=500, n_features=5, noise=1.0, random_state=1)
names = ["x0", "x1", "x2", "x3", "x4"]

def hist_gain(xcol, g, h, n_bins, lam=1.0):
    """Best gain on one feature when thresholds are restricted to quantile bin edges."""
    edges = np.quantile(xcol, np.linspace(0, 1, n_bins + 1)[1:-1])
    bins = np.searchsorted(edges, xcol, side="left")         # x <= edges[k] lands in a bin <= k
    Gb = np.bincount(bins, weights=g, minlength=n_bins)
    Hb = np.bincount(bins, weights=h, minlength=n_bins)
    GL, HL = np.cumsum(Gb)[:-1], np.cumsum(Hb)[:-1]
    G, H = g.sum(), h.sum()
    return float(np.max(GL**2 / (HL + lam) + (G - GL)**2 / (H - HL + lam) - G**2 / (H + lam)))

_gf, _hf = yf.mean() - yf, np.ones(len(yf))
_exact = xgb_grow(Xf[:, [3]], _gf, _hf, 1, 1.0, 0.0)["gain"]
for _nb in [4, 16, 64, 256]:
    print(f"{_nb:3d} bins: best gain on x3 {hist_gain(Xf[:, 3], _gf, _hf, _nb):9.1f}   (exact {_exact:.1f})")
th.check(hist_gain(Xf[:, 3], _gf, _hf, 256) > 0.99 * _exact, "256 bins lose almost nothing on the best split")
th.check(hist_gain(Xf[:, 3], _gf, _hf, 4) <= _exact, "bins can only restrict the choice")
```

**LightGBM** adds another twist: it grows trees **leaf-wise** (always split the leaf with
the largest gain anywhere in the tree, up to `num_leaves` leaves) rather than level by
level, so its trees are lopsided where the data needs detail.

## Early stopping

How many rounds? Lesson 4 picked them by looking at the validation curve afterwards. Both
libraries do it during training: give them a validation set and `early_stopping_rounds`,
and they stop when the validation loss hasn't improved for that many rounds, remembering
the best round.

```python
eta = th.param("eta", 0.1, 0.01, 0.5, log=True)
model_es = xgb.XGBRegressor(n_estimators=2000, learning_rate=float(eta), max_depth=3, early_stopping_rounds=30,
                            random_state=0)
model_es.fit(Xf, yf, eval_set=[(Xf_valid, yf_valid)], verbose=False)
valid_rmse = model_es.evals_result()["validation_0"]["rmse"]
print(f"eta {float(eta):.3f}: stopped after {len(valid_rmse)} rounds, best round {model_es.best_iteration + 1}, "
      f"validation MSE {min(valid_rmse)**2:.3f}")
th.check(model_es.best_iteration == int(np.argmin(valid_rmse)), "the best iteration is where the validation loss is lowest")
th.check(len(valid_rmse) == model_es.best_iteration + 1 + 30, "training stopped 30 rounds after the best one")
th.check.approx(np.mean((model_es.predict(Xf_valid) - yf_valid)**2), min(valid_rmse)**2, tol=1e-4, label="predict uses the best round, not the last")
E_xgb = th.Ensemble(model_es, data=(Xf, yf), valid=(Xf_valid, yf_valid), features=names)
```

::: view {of="E_xgb" kind="ensemble" height=340}
:::

Drag `eta`: smaller steps take more rounds, and usually stop a little lower. LightGBM does
the same with a callback:

```python
import lightgbm as lgb

model_lgb = lgb.LGBMRegressor(n_estimators=2000, learning_rate=float(eta), num_leaves=8, random_state=0, verbose=-1)
model_lgb.fit(Xf, yf, eval_X=(Xf_valid,), eval_y=(yf_valid,), callbacks=[lgb.early_stopping(30, verbose=False)])
lgb_curve = model_lgb.evals_result_["valid_0"]["l2"]
print(f"LightGBM: best round {model_lgb.best_iteration_}, validation MSE {min(lgb_curve):.3f}")
th.check(model_lgb.best_iteration_ == int(np.argmin(lgb_curve)) + 1, "LightGBM's best iteration (counted from 1) minimises the validation loss")
E_lgb = th.Ensemble(model_lgb, data=(Xf, yf), valid=(Xf_valid, yf_valid), features=names)
```

::: view {of="E_lgb" kind="ensemble" height=340}
:::

The validation set used for early stopping has now influenced the model (it chose the
number of rounds), so for an honest final score keep a third set, the **test** set, that
nothing has touched.
