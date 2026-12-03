---
theorize: 1
---
# Reading a model

A boosted model of 300 trees predicts well, but nobody can read 300 trees. Yet people ask:
which features matter? How does the prediction change as one feature changes? Why did the
model say **this** for **this** row? This lesson builds the three standard answers by hand
(**feature importance**, **partial dependence**, and **SHAP contributions**), checks each
against a library, and ends with the trap they all share: correlated features.

## The model

The Friedman data from lesson 3 (five features, $y = 10\sin(\pi x_0 x_1) + 20(x_2 - 0.5)^2
+ 10 x_3 + 5 x_4 + \text{noise}$), plus a sixth feature, `noise`, which is pure random
numbers that have nothing to do with $y$. A good explanation should say so.

```python
import numpy as np
import xgboost as xgb
from sklearn.datasets import make_friedman1

X5, y_train = make_friedman1(n_samples=500, n_features=5, noise=1.0, random_state=0)
X5_valid, y_valid = make_friedman1(n_samples=500, n_features=5, noise=1.0, random_state=1)
_r = np.random.default_rng(0)
X_train = np.column_stack([X5, _r.uniform(size=500)])
X_valid = np.column_stack([X5_valid, _r.uniform(size=500)])
names = ["x0", "x1", "x2", "x3", "x4", "noise"]

def mse(pred, y):
    return float(np.mean((pred - y) ** 2))

model = xgb.XGBRegressor(n_estimators=300, learning_rate=0.05, max_depth=3, random_state=0).fit(X_train, y_train)
E = th.Ensemble(model, data=(X_train, y_train), valid=(X_valid, y_valid), features=names)
print(f"validation MSE {mse(model.predict(X_valid), y_valid):.3f}  (noise variance 1)")
```

::: view {of="E" kind="ensemble" height=340}
:::

## Gain importance

Every split reduces the training loss by its **gain** (lesson 6). Add up the gains of all
the splits on each feature, across all trees, and you get that feature's **gain
importance**: how much training loss it was used to remove. For XGBoost we can do it
straight from the dumped trees:

```python
import json

def total_gain(booster, n_features):
    totals = np.zeros(n_features)
    def walk(node):
        if "leaf" in node:
            return
        totals[int(node["split"][1:])] += node["gain"]       # "f3" → feature 3
        for child in node["children"]:
            walk(child)
    for text in booster.get_dump(dump_format="json", with_stats=True):
        walk(json.loads(text))
    return totals

gain_imp = total_gain(model.get_booster(), 6)
_score = model.get_booster().get_score(importance_type="total_gain")
th.check.approx(gain_imp, np.array([_score.get(f"f{_j}", 0.0) for _j in range(6)]), tol=1e-4, label="our total gain is XGBoost's")
for _n, _g in zip(names, gain_imp / gain_imp.sum()):
    print(f"{_n:>6}: {_g:6.1%}")
```

It ranks $x_3$ first (the term $10 x_3$ is about as big as the whole sine term, which $x_0$
and $x_1$ share) and `noise` last.

## Permutation importance

A different question: how much **worse** does the model get if it can't use a feature?
Shuffle that feature's column in the validation data (so it carries no information but
keeps its distribution), and measure how much the validation loss goes up. That's
**permutation importance**.

```python
def permutation_importance_by_hand(model, X, y, seed=0):
    r = np.random.default_rng(seed)
    base = mse(model.predict(X), y)
    out = []
    for j in range(X.shape[1]):
        Xp = X.copy()
        Xp[:, j] = r.permutation(Xp[:, j])
        out.append(mse(model.predict(Xp), y) - base)
    return np.array(out)

perm_imp = permutation_importance_by_hand(model, X_valid, y_valid)
for _n, _p in zip(names, perm_imp):
    print(f"{_n:>6}: validation MSE goes up by {_p:7.3f}")

from sklearn.inspection import permutation_importance
_sk_perm = permutation_importance(model, X_valid, y_valid, scoring="neg_mean_squared_error", n_repeats=5, random_state=0)
th.check(list(np.argsort(-perm_imp)[:2]) == [3, 1] or list(np.argsort(-perm_imp)[:2]) == [3, 0], "x3 matters most, then x0 or x1")
th.check(set(np.argsort(-perm_imp)[:3]) == set(np.argsort(-_sk_perm.importances_mean)[:3]), "scikit-learn's permutation importance picks the same top three")
th.check(abs(perm_imp[5]) < 0.05, "shuffling the noise feature changes nothing")
```

### Why they disagree

The two measures answer different questions, on different data. Gain is measured on the
**training** data, during training: any split that happened to reduce training loss
counts, including splits on noise. Permutation importance is measured on **validation**
data: it only counts what helps predict new points. The difference shows most with deep
trees, which split on noise a lot. A random forest of fully grown trees:

```python
from sklearn.ensemble import RandomForestRegressor

forest = RandomForestRegressor(n_estimators=100, random_state=0).fit(X_train, y_train)
forest_gain = forest.feature_importances_                    # scikit-learn's gain importance, shares
forest_perm = permutation_importance_by_hand(forest, X_valid, y_valid)
forest_perm_share = forest_perm / forest_perm.sum()
for _n, _g, _p in zip(names, forest_gain, forest_perm_share):
    print(f"{_n:>6}: gain share {_g:6.1%}   permutation share {_p:6.1%}")
th.check(forest_gain[5] > 10 * max(forest_perm_share[5], 1e-4), "the forest's gain importance gives the noise feature far more credit than permutation does")
```

The deep trees used `noise` for splits near the leaves, where it reduced the training error
of tiny groups of points by fitting their noise; none of that helps on new data. So:
**gain** importance is cheap and comes free with the model, but can credit features for
overfitting; **permutation** importance is slower but measures what matters for
prediction.

::: exercise {#permx0 title="One shuffle by hand"}
Shuffle column $x_0$ of `X_valid` once with `np.random.default_rng(1).permutation`, and
compute how much the validation MSE of `model` goes up. Store it as `perm_x0`.
:::

```python {answer=permx0}
perm_x0 = ???
```

```python {check=permx0 hide=code}
_Xp = X_valid.copy()
_Xp[:, 0] = np.random.default_rng(1).permutation(_Xp[:, 0])
th.check.approx(float(perm_x0), mse(model.predict(_Xp), y_valid) - mse(model.predict(X_valid), y_valid), tol=1e-6, label="perm_x0 = MSE increase when x0 is shuffled")
```

::: hint
Copy `X_valid` first (`.copy()`), so the original isn't changed. Then replace column 0 by
its permutation and compare the two MSEs.
:::

::: solution
About $10$ (one shuffle is noisy: repeats average that out).

```python
_Xs = X_valid.copy()
_Xs[:, 0] = np.random.default_rng(1).permutation(_Xs[:, 0])
perm_x0 = mse(model.predict(_Xs), y_valid) - mse(model.predict(X_valid), y_valid)
```
:::

## Partial dependence

Importance says **how much**; partial dependence says **how**. To see the model's
average response to $x_j$, set $x_j$ to a value $v$ in **every** row of the data, predict,
and average:

$$\text{PD}_j(v) = \frac1n \sum_{i=1}^n F(x_{i,1}, \dots, x_{i,j-1},\ v,\ x_{i,j+1}, \dots).$$

Repeat for a grid of $v$ and plot.

```python
def partial_dependence_by_hand(model, X, j, grid):
    out = []
    for v in grid:
        Xv = X.copy()
        Xv[:, j] = v
        out.append(model.predict(Xv).mean())
    return np.array(out)

from sklearn.inspection import partial_dependence
_pd = partial_dependence(model, X_train, [3], grid_resolution=11, method="brute")
grid3 = _pd["grid_values"][0]
pd3 = partial_dependence_by_hand(model, X_train, 3, grid3)
th.check.approx(pd3, _pd["average"][0], tol=1e-5, label="our partial dependence matches scikit-learn's")
_slope = np.polyfit(grid3, pd3, 1)[0]
print(f"slope of the x3 curve: {_slope:.2f}")
th.check.approx(_slope, 10.0, tol=0.1, label="the model learned the 10·x3 term")
```

The truth has the term $10 x_3$, and the model's partial dependence on $x_3$ is a line of
slope about $10$. The view draws the average curve with thin **ICE** curves (individual
conditional expectation): the same computation for single rows. Parallel ICE curves mean
the feature acts on its own; curves of different shapes mean it **interacts** with other
features (as $x_0$ and $x_1$ do, through $\sin(\pi x_0 x_1)$).

::: view {of="E" kind="partial-dependence" height=300}
feature: 3
:::

::: view {of="E" kind="partial-dependence" height=300}
feature: 2
:::

The $x_2$ curve is a bowl with its bottom near $0.5$: the $20(x_2 - 0.5)^2$ term.

::: exercise {#pdhalf title="One point of a partial dependence"}
Compute the model's partial dependence on $x_2$ at $v = 0.5$ over the **training** data.
Store it as `pd_half`.
:::

```python {answer=pdhalf}
pd_half = ???
```

```python {check=pdhalf hide=code}
_Xh = X_train.copy()
_Xh[:, 2] = 0.5
th.check.approx(float(pd_half), float(model.predict(_Xh).mean()), tol=1e-6, label="pd_half = mean prediction with x2 set to 0.5")
```

::: hint
`partial_dependence_by_hand(model, X_train, 2, [0.5])` returns a one-element array.
:::

::: solution
Set column 2 to $0.5$ in every row and average the predictions. It's the lowest point of the
$x_2$ curve: $20(x_2 - 0.5)^2$ is zero there.

```python
pd_half = float(partial_dependence_by_hand(model, X_train, 2, [0.5])[0])
```
:::

## Explaining one prediction: Shapley values

For one row $x$, we want numbers $\phi_1, \dots, \phi_p$, one per feature, that **add up**
to the prediction's difference from the average:

$$F(x) = \text{(average prediction)} + \phi_1 + \phi_2 + \dots + \phi_p.$$

Game theory has a fair way to share out a total among players: the **Shapley value**. Let
$v(S)$ be the model's average prediction when the features in a set $S$ are fixed at $x$'s
values and the others come from a background sample of rows. Feature $j$'s contribution is
how much adding it changes $v$, averaged over every **order** in which the features could be
added:

$$\phi_j = \sum_{S \subseteq \{1..p\} \setminus \{j\}} \frac{|S|!\,(p - |S| - 1)!}{p!}\,\big(v(S \cup \{j\}) - v(S)\big).$$

(The weight is the fraction of orderings in which exactly the features in $S$ come before
$j$.) With 6 features there are only $2^6 = 64$ sets $S$, so we can compute it exactly.

```python
from itertools import combinations
from math import factorial

def shapley_by_hand(predict, x, background):
    p = len(x)
    v = {}
    for k in range(p + 1):
        for S in combinations(range(p), k):
            Z = background.copy()
            Z[:, list(S)] = x[list(S)]                 # features in S fixed at x
            v[S] = predict(Z).mean()
    phi = np.zeros(p)
    for j in range(p):
        others = [i for i in range(p) if i != j]
        for k in range(p):
            for S in combinations(others, k):
                weight = factorial(k) * factorial(p - k - 1) / factorial(p)
                phi[j] += weight * (v[tuple(sorted(S + (j,)))] - v[S])
    return phi, v[()]

row = th.param("row", 0, 0, 499, int=True)
x_row = X_valid[int(row)]
background = X_train[:100]
phi, avg = shapley_by_hand(model.predict, x_row, background)
pred = float(model.predict(x_row[None])[0])
print(f"row {int(row)}: prediction {pred:.3f} = average {avg:.3f} + contributions:")
for _n, _xv, _ph in zip(names, x_row, phi):
    print(f"   {_n:>6} = {_xv:.2f}:  {_ph:+.3f}")
th.check.approx(avg + phi.sum(), pred, tol=1e-5, label="the contributions add up to the prediction")
th.check(abs(phi[5]) < 0.25, "the noise feature contributes almost nothing")
```

XGBoost computes contributions with **TreeSHAP**, an exact fast algorithm that walks the
trees. Instead of a background sample, it uses the share of the training data that went
each way at each split (the split's **cover**), so its numbers differ a little from ours, but they add up to the
prediction in the same way. This is what the attribution view shows; drag `row` to move
through the validation rows here, and set the view's row to match.

```python
_contrib = model.get_booster().predict(xgb.DMatrix(x_row[None]), pred_contribs=True)[0]   # 6 features, then the bias
th.check.approx(_contrib.sum(), pred, tol=1e-4, label="XGBoost's contributions add up to the prediction too")
th.check(np.corrcoef(_contrib[:6], phi)[0, 1] > 0.9, "and they agree closely with our exact Shapley values")
```

::: view {of="E" kind="attribution" height=300}
row: 0
:::

::: exercise {#phitoy title="Shapley values by hand"}
The model $f(x_1, x_2) = 3x_1 + x_1 x_2$, the row $x = (1, 2)$, and a background of the
single point $(0, 0)$. Compute both Shapley values by hand (there are only two orders to
add the features in) and store them as `phi_toy = (phi_1, phi_2)`.
:::

```python {answer=phitoy}
phi_toy = ???
```

```python {check=phitoy hide=code}
th.check.approx(np.asarray(phi_toy, dtype=float), np.array([4.0, 1.0]), tol=1e-9, label="phi_toy = Shapley values of 3x₁ + x₁x₂ at (1, 2)")
```

::: hint
$v(\varnothing) = f(0, 0) = 0$, $v(\{1\}) = f(1, 0) = 3$, $v(\{2\}) = f(0, 2) = 0$,
$v(\{1, 2\}) = f(1, 2) = 5$.
:::

::: hint
Order "1 then 2": feature 1 adds $3 - 0$, feature 2 adds $5 - 3$. Order "2 then 1":
feature 2 adds $0 - 0$, feature 1 adds $5 - 0$. Average each feature over the two orders.
:::

::: solution
$\phi_1 = \tfrac12(3 + 5) = 4$ and $\phi_2 = \tfrac12(2 + 0) = 1$, which add up to
$f(1, 2) - f(0, 0) = 5$. The interaction term $x_1 x_2 = 2$ is split equally between the
two features; $x_1$ also gets all of its own term $3x_1$.

```python
phi_toy = (4.0, 1.0)
```
:::

::: exercise {#shapfn title="Shapley values for a linear model"}
For a **linear** model $f(x) = w \cdot x + b$, the Shapley values with a background sample
have a simple formula. Find it, and write `linear_shapley(w, x, background)` returning the
array of $\phi_j$. Check it against `shapley_by_hand` on a small example of your own.
:::

```python {answer=shapfn}
def linear_shapley(w, x, background):
    ???
```

```python {check=shapfn hide=code}
_w = np.array([2.0, -1.0, 0.5])
_bg = np.random.default_rng(5).normal(size=(20, 3))
_x = np.array([1.0, 2.0, -3.0])
_ref, _ = shapley_by_hand(lambda Z: Z @ _w + 0.7, _x, _bg)
th.check.approx(np.asarray(linear_shapley(_w, _x, _bg), dtype=float), _ref, tol=1e-9, label="linear_shapley matches the brute-force Shapley values")
_w2 = np.array([0.0, 3.0])
_bg2 = np.array([[1.0, 1.0], [3.0, -1.0]])
th.check.approx(np.asarray(linear_shapley(_w2, np.array([5.0, 2.0]), _bg2), dtype=float), np.array([0.0, 6.0]), tol=1e-9, label="linear_shapley on a second model")
```

::: hint
In a linear model, fixing $x_j$ changes $v$ by the same amount whatever else is fixed:
$w_j$ times (the difference between $x_j$ and the background's average $x_j$).
:::

::: solution
$\phi_j = w_j\,(x_j - \bar z_j)$, where $\bar z_j$ is the background mean of feature $j$.
Every term in the Shapley sum is equal, and the weights add up to 1. With no interactions,
Shapley values are just "coefficient times how unusual this value is".

```python
def linear_shapley(w, x, background):
    return np.asarray(w) * (np.asarray(x) - background.mean(axis=0))
```
:::

## The catch: correlated features

All three methods change one feature while holding the others fixed. That's a problem
when features move together. Add a seventh feature that's a near copy of $x_3$:

```python
_rc = np.random.default_rng(2)
Xc_train = np.column_stack([X_train, X_train[:, 3] + _rc.normal(0, 0.05, size=500)])
Xc_valid = np.column_stack([X_valid, X_valid[:, 3] + _rc.normal(0, 0.05, size=500)])
names_c = names + ["x3copy"]
model_c = xgb.XGBRegressor(n_estimators=300, learning_rate=0.05, max_depth=3, random_state=0).fit(Xc_train, y_train)

perm_c = permutation_importance_by_hand(model_c, Xc_valid, y_valid)
gain_c = total_gain(model_c.get_booster(), 7)
print(f"validation MSE with the copy {mse(model_c.predict(Xc_valid), y_valid):.3f}, without {mse(model.predict(X_valid), y_valid):.3f}")
for _n, _p, _g in zip(names_c, perm_c, gain_c / gain_c.sum()):
    print(f"{_n:>6}: permutation {_p:7.3f}   gain share {_g:6.1%}")
th.check(perm_c[3] < 0.8 * perm_imp[3], "with a copy present, x3's permutation importance drops")
th.check(perm_c[6] > 0.5, "the copy gets some of x3's credit")
```

The model predicts as well as before, but $x_3$'s importance is now **shared** with its
copy in an arbitrary way (whichever the trees happened to split on), and each alone looks
less important than $x_3$ really is. Shuffling one of them also creates rows that never
occur in reality ($x_3 = 0.1$ with $\text{x3copy} = 0.9$), and the model's predictions there
mean nothing. Partial dependence and Shapley values with a background sample make the same
kind of impossible rows. Read importances of correlated features as importances of the
**group**.

::: exercise {#dropcol title="Drop the column and retrain"}
A blunter test: **retrain** the model without $x_3$ (keep everything else, including
`x3copy`, and the same settings), and compute how much the validation MSE goes up compared
with `model_c`. Store it as `drop_increase`. What does it say about whether $x_3$ is
"important"?
:::

```python {answer=dropcol}
drop_increase = ???
```

```python {check=dropcol hide=code}
_keep = [0, 1, 2, 4, 5, 6]
_m = xgb.XGBRegressor(n_estimators=300, learning_rate=0.05, max_depth=3, random_state=0).fit(Xc_train[:, _keep], y_train)
th.check.approx(float(drop_increase), mse(_m.predict(Xc_valid[:, _keep]), y_valid) - mse(model_c.predict(Xc_valid), y_valid), tol=1e-6, label="drop_increase = validation MSE without x3 minus with it")
```

::: hint
Keep columns `[0, 1, 2, 4, 5, 6]`. Fit a new `xgb.XGBRegressor` with the same arguments as
`model_c`, then compare validation MSEs.
:::

::: solution
The increase is tiny (it can even be slightly negative): the copy carries the same
information, so the model barely needs $x_3$. Yet $x_3$ is the single most important
**quantity** in the data. "Important" depends on the question: important to this model,
given the other features, or important in the world. Feature importance answers the
first.

```python
_keep = [0, 1, 2, 4, 5, 6]
_m_drop = xgb.XGBRegressor(n_estimators=300, learning_rate=0.05, max_depth=3, random_state=0).fit(Xc_train[:, _keep], y_train)
drop_increase = mse(_m_drop.predict(Xc_valid[:, _keep]), y_valid) - mse(model_c.predict(Xc_valid), y_valid)
```
:::
