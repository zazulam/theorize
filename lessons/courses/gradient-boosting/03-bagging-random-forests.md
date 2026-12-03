---
theorize: 1
---
# Bagging and random forests

Lesson 2 found that a fully grown tree has almost no bias but a lot of variance: each tree
is wrong in its own random way. Random errors cancel when you average them. This lesson
turns that into a method: grow many deep trees on slightly different data and average
their predictions. That's **bagging**, and with one more trick it's a **random forest**.

## Averaging shrinks variance

Take $B$ independent estimates, each with variance $\sigma^2$. Their average has variance

$$\operatorname{Var}\Big(\frac1B \sum_{b=1}^B Z_b\Big) = \frac{1}{B^2} \cdot B\sigma^2 = \frac{\sigma^2}{B}$$

(the variance of a sum of independent variables is the sum of the variances, from the
probability course). Ten estimates: a tenth of the variance. Let's check by simulation:

```python
import numpy as np

rng = np.random.default_rng(0)
sigma2, B = 4.0, 10
draws = rng.normal(0, np.sqrt(sigma2), size=(100_000, B))     # 100,000 experiments of B estimates
print(f"variance of one estimate {draws[:, 0].var():.3f}, of the average of {B}: {draws.mean(axis=1).var():.3f}")
th.check.approx(draws.mean(axis=1).var(), sigma2 / B, tol=0.02, label="averaging B independent estimates divides the variance by B")
```

But trees grown on the same data aren't independent: they make **correlated** errors. If
each pair of estimates has correlation $\rho$, the variance of the average is

$$\operatorname{Var}(\text{average}) = \rho\,\sigma^2 + \frac{1 - \rho}{B}\,\sigma^2.$$

As $B$ grows the second term vanishes, but the first stays: **correlation sets a floor**
that no number of trees gets below. To make correlated estimates, give them a shared part:
$Z_b = \sqrt{\rho}\,S + \sqrt{1 - \rho}\,E_b$ with $S, E_1, \dots, E_B$ independent
standard normals (times $\sigma$); then each $Z_b$ has variance $\sigma^2$ and each pair has
covariance $\rho\sigma^2$.

```python
rho = th.param("rho", 0.3, 0, 1)
B_avg = th.param("B_avg", 10, 1, 200, log=True, int=True)
_shared = rng.normal(size=(20_000, 1))
_own = rng.normal(size=(20_000, int(B_avg)))
corr_draws = np.sqrt(sigma2) * (np.sqrt(float(rho)) * _shared + np.sqrt(1 - float(rho)) * _own)
formula = float(rho) * sigma2 + (1 - float(rho)) * sigma2 / int(B_avg)
print(f"ρ = {float(rho):.2f}, B = {int(B_avg)}: simulated variance {corr_draws.mean(axis=1).var():.3f}, formula {formula:.3f}, floor ρσ² = {float(rho) * sigma2:.3f}")
th.check.approx(corr_draws.mean(axis=1).var(), formula, tol=0.05, label="the correlated-average formula matches the simulation")
```

Drag `B_avg` up: the variance falls towards the floor $\rho\sigma^2$ and stops. Drag `rho`
down: the floor drops. A good ensemble wants **many** members that are **not too
correlated**.

::: exercise {#varavg title="The variance of an average"}
Ten estimates, each with variance $4$, pairwise correlation $0.25$. What is the variance of
their average? Store it as `var_avg`.
:::

```python {answer=varavg}
var_avg = ???
```

```python {check=varavg hide=code}
th.check.approx(float(var_avg), 1.3, tol=1e-9, label="var_avg = ρσ² + (1 − ρ)σ²/B")
```

::: hint
$\rho\sigma^2 + (1-\rho)\sigma^2/B$ with $\rho = 0.25$, $\sigma^2 = 4$, $B = 10$.
:::

::: solution
$0.25 \cdot 4 + 0.75 \cdot 4 / 10 = 1 + 0.3 = 1.3$. Independent estimates would give
$0.4$; the correlation costs most of the benefit.

```python
var_avg = 0.25 * 4 + (1 - 0.25) * 4 / 10
```
:::

## The bootstrap

We have one training set. To grow different trees we need different data. The
**bootstrap** fakes new datasets from the one we have: draw $n$ points from the $n$
training points **with replacement**. Some points get drawn twice or more, some not at
all.

```python
n = 300
boot = rng.integers(0, n, size=n)              # n indices, each uniform on 0..n-1
print(f"distinct points in one bootstrap sample: {len(np.unique(boot))} of {n}")
```

A given point is missed by one draw with probability $1 - \tfrac1n$, and by all $n$ draws
with probability $(1 - \tfrac1n)^n$. For large $n$ that's close to $e^{-1} \approx 0.368$
(a limit from the calculus course: $(1 + \tfrac{x}{n})^n \to e^x$). So a bootstrap sample
contains about **63.2%** of the distinct points.

```python
_frac = np.mean([len(np.unique(rng.integers(0, n, size=n))) / n for _ in range(2000)])
th.check.approx(_frac, 1 - (1 - 1 / n) ** n, tol=0.005, label="a bootstrap sample holds 1 − (1 − 1/n)ⁿ of the points on average")
th.check.approx((1 - 1 / n) ** n, np.exp(-1), tol=0.002, label="(1 − 1/n)ⁿ is close to 1/e")
```

::: exercise {#pout title="Left out"}
In a bootstrap sample of size $n = 10$ from 10 points, what is the probability that point
number 3 is **not** in the sample? Store it as `p_out`.
:::

```python {answer=pout}
p_out = ???
```

```python {check=pout hide=code}
th.check.approx(float(p_out), 0.9**10, tol=1e-9, label="p_out = (1 − 1/10)^10")
```

::: hint
Each of the 10 draws misses point 3 with probability $9/10$, independently.
:::

::: solution
$(9/10)^{10} \approx 0.349$, already near $1/e \approx 0.368$.

```python
p_out = (1 - 1 / 10) ** 10
```
:::

## Bagging trees by hand

**Bagging** (bootstrap aggregating): grow a deep tree on each of $B$ bootstrap samples,
and predict with the average of the $B$ trees. The data is the "Friedman" benchmark: five
features $x_0, \dots, x_4$ uniform on $[0, 1]$ and

$$y = 10 \sin(\pi x_0 x_1) + 20 (x_2 - 0.5)^2 + 10 x_3 + 5 x_4 + \varepsilon, \quad \varepsilon \sim N(0, 1).$$

```python
from sklearn.datasets import make_friedman1
from sklearn.tree import DecisionTreeRegressor

X_train, y_train = make_friedman1(n_samples=300, n_features=5, noise=1.0, random_state=0)
X_valid, y_valid = make_friedman1(n_samples=500, n_features=5, noise=1.0, random_state=1)
names = ["x0", "x1", "x2", "x3", "x4"]

def mse(pred, y):
    return float(np.mean((pred - y) ** 2))

bag_rng = np.random.default_rng(1)
boots, bag_trees = [], []
for _b in range(100):
    _idx = bag_rng.integers(0, len(y_train), size=len(y_train))
    boots.append(_idx)
    bag_trees.append(DecisionTreeRegressor(random_state=_b).fit(X_train[_idx], y_train[_idx]))

tree_preds = np.array([_t.predict(X_valid) for _t in bag_trees])      # (100 trees, 500 points)
single = mse(tree_preds[0], y_valid)
bagged = mse(tree_preds.mean(axis=0), y_valid)
print(f"one deep tree: validation MSE {single:.2f}   average of 100: {bagged:.2f}")
th.check(bagged < 0.5 * single, "bagging 100 trees more than halves the validation error of one")
```

Drag `n_trees` to see the error fall as trees are added: fast at first, then levelling off
at the correlation floor.

```python
n_trees = th.param("n_trees", 10, 1, 100, int=True)
bag_curve = [mse(tree_preds[:_k].mean(axis=0), y_valid) for _k in range(1, 101)]
print(f"{int(n_trees)} trees: validation MSE {bag_curve[int(n_trees) - 1]:.2f}")
bag_error = th.Function(lambda b: np.asarray(bag_curve)[np.clip(np.round(b).astype(int) - 1, 0, 99)])
th.check(bag_curve[-1] < bag_curve[9] < bag_curve[0], "more trees, lower validation error")
```

::: view {of="bag_error" kind="plot" height=240}
camera: {cx: 50, cy: 9, span: 105, yspan: 14}
:::

To look inside, convert scikit-learn's trees to our nested dictionaries (its `tree_` keeps
the nodes in arrays: `children_left[k] == -1` marks a leaf) and hand them to `th.Ensemble`
as a forest, which averages its trees. The ensemble view's scrubber adds the trees one at a
time; the tree view shows any one of them.

```python
def to_nested(sk, node=0):
    t = sk.tree_
    if t.children_left[node] == -1:
        return {"value": float(t.value[node].ravel()[0])}
    return {"feature": int(t.feature[node]), "threshold": float(t.threshold[node]),
            "left": to_nested(sk, t.children_left[node]), "right": to_nested(sk, t.children_right[node])}

E_bag = th.Ensemble(trees=[to_nested(_t) for _t in bag_trees[:25]], kind="random forest",
                    data=(X_train, y_train), valid=(X_valid, y_valid), features=names)
th.check.approx(E_bag.predict(X_valid), tree_preds[:25].mean(axis=0), tol=1e-9, label="the converted forest predicts the average of the 25 trees")
```

::: view {of="E_bag" kind="ensemble" height=340}
:::

::: view {of="E_bag" kind="tree" height=380}
index: 0
depth: 3
:::

Every tree fits its own bootstrap sample perfectly, but has never seen about a third of the
training points, so even the training error starts well above zero. Both errors fall as
trees are added, and the training error stays far below the validation error.

::: exercise {#bagpred title="A bagged prediction"}
What does the 100-tree bag predict at the point where every feature is $0.5$? Store it as
`pred_mid`.
:::

```python {answer=bagpred}
pred_mid = ???
```

```python {check=bagpred hide=code}
th.check.approx(float(pred_mid), float(np.mean([_t.predict(np.full((1, 5), 0.5))[0] for _t in bag_trees])), tol=1e-9, label="pred_mid = average of the 100 trees' predictions at (0.5, …, 0.5)")
```

::: hint
`np.full((1, 5), 0.5)` is that point, as a one-row matrix. Ask each tree in `bag_trees`
and average.
:::

::: solution
The true value there is $10\sin(\pi/4) + 0 + 5 + 2.5 \approx 14.57$; the bag says about
$16.3$. A tree's prediction is an average of training $y$ values from a neighbourhood of
the point, and with 300 points in 5 dimensions those neighbourhoods are wide, so this is a
rough answer even after averaging.

```python
pred_mid = np.mean([_t.predict(np.full((1, 5), 0.5))[0] for _t in bag_trees])
```
:::

## Random forests: decorrelate the trees

Bagged trees are still quite correlated: the same strong features win the top splits in
almost every tree. A **random forest** adds one more piece of randomness: at **each
split**, only a random subset of the features is considered (`max_features`). Trees then
differ more, $\rho$ falls, and so does the floor. The price is that each tree is a little
worse, since it sometimes can't use the best feature. scikit-learn's
`RandomForestRegressor` with `max_features=1.0` (all features) is exactly bagging.

```python
from sklearn.ensemble import RandomForestRegressor

def tree_correlation(forest, X):
    """Average pairwise correlation of the first 30 trees' predictions."""
    P = np.array([e.predict(X) for e in forest.estimators_[:30]])
    C = np.corrcoef(P)
    return (C.sum() - 30) / (30 * 29)

forest_rho, forest_err = {}, {}
for _mf in [5, 4, 3, 2, 1]:
    _rf = RandomForestRegressor(n_estimators=100, max_features=_mf, random_state=0).fit(X_train, y_train)
    forest_rho[_mf] = tree_correlation(_rf, X_valid)
    forest_err[_mf] = mse(_rf.predict(X_valid), y_valid)
    print(f"max_features {_mf}: tree correlation {forest_rho[_mf]:.3f}   validation MSE {forest_err[_mf]:.2f}")

th.check(forest_rho[5] > forest_rho[3] > forest_rho[2] > forest_rho[1], "fewer features per split, less correlated trees")
th.check(min(forest_err[3], forest_err[2]) < forest_err[5], "a random forest beats plain bagging here")
th.check(forest_err[1] > min(forest_err.values()), "but one feature per split is too weak")
th.check(abs(forest_err[5] - bagged) < 0.15 * bagged, "scikit-learn's max_features=5 forest is our hand bagging (up to randomness)")
```

The best setting sits in the middle: decorrelation helps until the trees get too weak.
(The common defaults are about $p/3$ features for regression and $\sqrt p$ for
classification, out of $p$.) Drag `max_feat` and view the forest:

```python
max_feat = th.param("max_feat", 2, 1, 5, int=True)
forest = RandomForestRegressor(n_estimators=100, max_features=int(max_feat), random_state=0).fit(X_train, y_train)
E_forest = th.Ensemble(forest, data=(X_train, y_train), valid=(X_valid, y_valid), features=names)
print(f"max_features {int(max_feat)}: validation MSE {mse(forest.predict(X_valid), y_valid):.2f}")
```

::: view {of="E_forest" kind="ensemble" height=340}
:::

## Out-of-bag error: validation for free

Each bootstrap sample leaves out about 36.8% of the training points. A tree has never seen
its left-out points, so it can be tested on them. For each training point, average only
the trees that **didn't** see it: that's its **out-of-bag** (OOB) prediction. The OOB error
estimates the validation error without setting any data aside.

::: exercise {#oob title="Out-of-bag error"}
Using `boots` (the bootstrap indices of each of the 100 trees) and `bag_trees`, compute
the OOB MSE: for each training point $i$, average the predictions of the trees whose
bootstrap sample doesn't contain $i$, then take the MSE against `y_train` (over the points
that have at least one such tree). Store it as `oob_mse`.
:::

```python {answer=oob}
oob_mse = ???
```

```python {check=oob hide=code}
_P_tr = np.array([_t.predict(X_train) for _t in bag_trees])
_out = np.array([~np.isin(np.arange(len(y_train)), _bi) for _bi in boots])
_cnt = _out.sum(axis=0)
_oob_pred = (_P_tr * _out).sum(axis=0)[_cnt > 0] / _cnt[_cnt > 0]
th.check.approx(float(oob_mse), mse(_oob_pred, y_train[_cnt > 0]), tol=1e-9, label="oob_mse = MSE of the out-of-bag predictions")
```

::: hint
Make a $100 \times 300$ matrix of every tree's predictions on `X_train`, and a matching
True/False matrix `out[b, i]` saying whether point `i` is missing from `boots[b]`
(`np.isin` helps).
:::

::: hint
The OOB prediction of point `i` is `(P * out).sum(axis=0)[i] / out.sum(axis=0)[i]`.
:::

::: solution
Every point is out of bag for about 37 of the 100 trees, so every point gets an OOB
prediction. The OOB MSE (about $5.2$) lands near the validation MSE (about $4.0$), a little
above it: each OOB prediction averages only about 37 trees, each grown without that point,
so it describes a smaller, slightly weaker forest. It's a useful check that costs no extra
data, which is why `RandomForestRegressor(oob_score=True)` offers it.

```python
_P = np.array([_t.predict(X_train) for _t in bag_trees])
_out = np.array([~np.isin(np.arange(len(y_train)), _bi) for _bi in boots])
_cnt = _out.sum(axis=0)
_ok = _cnt > 0
oob_mse = mse((_P * _out).sum(axis=0)[_ok] / _cnt[_ok], y_train[_ok])
```
:::

::: exercise {#floor99 title="How many trees are enough?"}
With pairwise correlation $\rho = 0.25$, how many trees $B$ do you need before the
variance of the average is within 1% of its floor $\rho\sigma^2$? Store the smallest such
$B$ as `B_enough`.
:::

```python {answer=floor99}
B_enough = ???
```

```python {check=floor99 hide=code}
th.check.equal(int(B_enough), 300, label="B_enough is the smallest B with (1 − ρ)/B ≤ 0.01ρ")
```

::: hint
You need $\frac{1-\rho}{B}\sigma^2 \le 0.01 \cdot \rho\sigma^2$. The $\sigma^2$ cancels.
:::

::: solution
$B \ge \frac{1 - \rho}{0.01\,\rho} = \frac{0.75}{0.0025} = 300$. Less correlated trees
(smaller $\rho$) have a lower floor but need more of them to get near it. Either way,
adding trees never makes a forest worse on average; it only costs time.

```python
B_enough = int(np.ceil(round((1 - 0.25) / (0.01 * 0.25), 9)))
```
:::
