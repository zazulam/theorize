---
theorize: 1
---
# Boosting: fitting the residuals

A random forest grows big trees independently and averages them. **Boosting** does the
opposite: it grows **small** trees **one after another**, and each new tree tries to fix
what the trees so far got wrong. The idea fits in one sentence:

> Predict something simple; look at the errors; fit a small tree to the errors; add it on;
> repeat.

This lesson builds that by hand, then shows that scikit-learn's
`GradientBoostingRegressor` computes exactly the same thing.

## One round by hand

The eight points from lesson 1:

```python
import numpy as np

x_toy = np.array([1, 2, 3, 4, 5, 6, 7, 8], dtype=float)
y_toy = np.array([5, 6, 5, 7, 14, 15, 13, 16], dtype=float)
```

**Round 0.** Start with the best constant, the mean: $F_0(x) = 10.125$ for every $x$.

**Residuals.** The errors still to explain are the **residuals** $r_i = y_i - F_0(x_i)$:

```python
F0_toy = np.full(8, y_toy.mean())
r1_toy = y_toy - F0_toy
print("residuals after round 0:", r1_toy)
```

**Round 1.** Fit a stump (one question) to the **residuals**, not to $y$. The best
question is again $x \le 4.5$, and the leaves are the mean residual on each side:
$-4.375$ and $+4.375$. Adding the stump to $F_0$ gives $F_1$: $5.75$ on the left and
$14.5$ on the right.

```python
_left = x_toy <= 4.5
stump1 = np.where(_left, r1_toy[_left].mean(), r1_toy[~_left].mean())
F1_toy = F0_toy + stump1
r2_toy = y_toy - F1_toy
print("F1:", F1_toy)
print("residuals after round 1:", r2_toy)
th.check.approx(F1_toy[:4], np.full(4, 5.75), tol=1e-12, label="after one round the left points are predicted by their mean")
```

**Round 2.** The new residuals are what the first stump missed. A second stump is fitted to
**them**, and added on. And so on: each round, the model is

$$F_m(x) = F_{m-1}(x) + h_m(x),$$

where $h_m$ is a small tree fitted to the current residuals $y - F_{m-1}$. After $M$
rounds the model is a **sum** of trees:
$F_M(x) = F_0 + h_1(x) + h_2(x) + \dots + h_M(x)$.

## A tree grower, faster

We need lesson 1's `grow`, run many times. Here it is again with one change: instead of
recomputing each side's variance for every threshold, it sorts the points once and uses
**running sums**. For the first $k$ points (in sorted order) with sum $s$ and sum of
squares $q$, the sum of squared deviations from their mean is $q - s^2/k$; `np.cumsum`
gives $s$ and $q$ for every $k$ at once. Same splits, much faster.

```python
def best_split(X, y, min_leaf=1):
    """(feature, threshold, cost) of the best variance-reducing split; feature None if none."""
    n = len(y)
    best = (None, None, np.inf)
    for j in range(X.shape[1]):
        order = np.argsort(X[:, j], kind="stable")
        xs, ys = X[order, j], y[order]
        s, q = np.cumsum(ys)[:-1], np.cumsum(ys**2)[:-1]       # left sums for k = 1, …, n − 1
        k = np.arange(1, n)
        sse = (q - s**2 / k) + ((q[-1] + ys[-1]**2 - q) - (s[-1] + ys[-1] - s)**2 / (n - k))
        ok = (xs[1:] > xs[:-1]) & (k >= min_leaf) & (n - k >= min_leaf)
        if ok.any():
            i = int(np.argmin(np.where(ok, sse, np.inf)))
            if sse[i] / n < best[2] - 1e-12:
                best = (j, (xs[i] + xs[i + 1]) / 2, sse[i] / n)
    return best

def grow(X, y, depth, min_leaf=1):
    if depth == 0 or len(y) < 2 * min_leaf:
        return {"value": float(y.mean())}
    j, t, _ = best_split(X, y, min_leaf)
    if j is None:
        return {"value": float(y.mean())}
    left = X[:, j] <= t
    return {"feature": j, "threshold": float(t),
            "left": grow(X[left], y[left], depth - 1, min_leaf),
            "right": grow(X[~left], y[~left], depth - 1, min_leaf)}

def predict(tree, X):
    out = np.empty(len(X))
    for i, x in enumerate(X):
        node = tree
        while "feature" in node:
            node = node["left"] if x[node["feature"]] <= node["threshold"] else node["right"]
        out[i] = node["value"]
    return out

_mids = (x_toy[:-1] + x_toy[1:]) / 2
_brute = [np.mean((r2_toy - np.where(x_toy <= _t, r2_toy[x_toy <= _t].mean(), r2_toy[x_toy > _t].mean()))**2) for _t in _mids]
th.check.approx(best_split(x_toy[:, None], r2_toy)[1], _mids[int(np.argmin(_brute))], tol=1e-12, label="the running-sum search finds the brute-force best split")
th.check.approx(best_split(x_toy[:, None], r2_toy)[2], min(_brute), tol=1e-12, label="with the same cost")
```

(The right side's sums are the totals minus the left side's.) Round 2's stump on the toy
data asks $x \le 7.5$: it singles out the point whose residual, $1.5$, is largest.

## Boosting the sine wave

Back to lesson 2's data: $\sin(2x)$ plus noise, 80 training points, 1000 validation points.
The whole algorithm is a short loop. One more ingredient, explained below: each tree is
multiplied by a **learning rate** $\nu$ before it's added, $F_m = F_{m-1} + \nu h_m$.

```python
def f_true(x):
    return np.sin(2 * x)

def sample(n, rng):
    x = rng.uniform(0, 6, size=n)
    return x[:, None], f_true(x) + rng.normal(0, 0.5, size=n)

rng = np.random.default_rng(1)
X_train, y_train = sample(80, rng)
X_valid, y_valid = sample(1000, rng)

def mse(pred, y):
    return float(np.mean((pred - y) ** 2))

def boost(X, y, rounds, lr, depth):
    base = float(y.mean())
    F = np.full(len(y), base)
    trees = []
    for _ in range(rounds):
        tree = grow(X, y - F, depth)            # fit the residuals
        trees.append(tree)
        F = F + lr * predict(tree, X)           # take a small step
    return base, trees
```

Drag the sliders. The plot is the boosted model $F_M(x)$; the ensemble view shows the
training and validation error after each round (scrub through the rounds), and the tree
view shows any single round's tree.

```python
lr = th.param("lr", 0.1, 0.01, 1, log=True)
rounds = th.param("rounds", 50, 1, 300, int=True)
depth = th.param("depth", 2, 1, 4, int=True)

base, trees = boost(X_train, y_train, int(rounds), float(lr), int(depth))

def boosted(X, upto=None):
    return base + float(lr) * sum((predict(_t, X) for _t in trees[:upto]), np.zeros(len(X)))

boost_curve = th.Function(lambda x: boosted(np.reshape(np.asarray(x, dtype=float), (-1, 1))).reshape(np.shape(x)))
E_boost = th.Ensemble(trees=trees, base=base, learning_rate=float(lr),
                      data=(X_train, y_train), valid=(X_valid, y_valid), features=["x"])
print(f"{int(rounds)} rounds of depth-{int(depth)} trees at learning rate {float(lr):.3f}: "
      f"training MSE {mse(boosted(X_train), y_train):.3f}, validation MSE {mse(boosted(X_valid), y_valid):.3f}")
th.check.approx(E_boost.predict(X_valid), boosted(X_valid), tol=1e-9, label="th.Ensemble adds up the trees the way we do")
```

::: view {of="boost_curve" kind="plot" height=260}
camera: {cx: 3, cy: 0, span: 6.5, yspan: 3.5}
:::

::: view {of="E_boost" kind="ensemble" height=340}
:::

::: view {of="E_boost" kind="tree" height=320}
index: 0
:::

With `rounds` at 1, the model is the mean plus a tenth of one small tree: nearly flat.
Each round adds a little detail. The training error falls every round; the validation error
falls, bottoms out, and slowly rises as later trees start fitting noise.

scikit-learn's `GradientBoostingRegressor`, with the same settings, builds the same trees:

```python
from sklearn.ensemble import GradientBoostingRegressor

sk_boost = GradientBoostingRegressor(n_estimators=int(rounds), learning_rate=float(lr), max_depth=int(depth)).fit(X_train, y_train)
th.check.approx(sk_boost.predict(X_valid), boosted(X_valid), tol=1e-6, label="scikit-learn's gradient boosting matches our loop")
th.check.approx(sk_boost.init_.constant_.ravel()[0], base, tol=1e-12, label="it starts from the mean too")
```

::: exercise {#resid0 title="The first residuals"}
For the targets $y = 3, 5, 10$, what are the residuals after round 0? Store them as the
array `r0`.
:::

```python {answer=resid0}
r0 = ???
```

```python {check=resid0 hide=code}
th.check.approx(np.asarray(r0, dtype=float), np.array([-3.0, -1.0, 4.0]), tol=1e-9, label="r0 = y − mean(y)")
```

::: hint
Round 0 predicts the mean, $6$, for everything.
:::

::: solution
$3 - 6, 5 - 6, 10 - 6$. Residuals from the mean always add up to zero.

```python
r0 = np.array([3, 5, 10]) - np.mean([3, 5, 10])
```
:::

::: exercise {#round1 title="One step"}
Same targets, $y = 3, 5, 10$ at $x = 1, 2, 3$. Round 1 fits a stump to the residuals that
splits $x \le 2.5$, and the learning rate is $\nu = 0.5$. What does the model predict for
the three points after round 1? Store it as the array `F1`.
:::

```python {answer=round1}
F1 = ???
```

```python {check=round1 hide=code}
th.check.approx(np.asarray(F1, dtype=float), np.array([5.0, 5.0, 8.0]), tol=1e-9, label="F1 = F0 + ν · (stump fitted to the residuals)")
```

::: hint
The stump's left leaf is the mean of the residuals $-3, -1$; its right leaf is the residual
$4$.
:::

::: solution
The leaves are $-2$ and $4$. Half of each is added to $6$: $6 - 1 = 5$ for the first two
points and $6 + 2 = 8$ for the third.

```python
F1 = 6 + 0.5 * np.array([-2, -2, 4])
```
:::

## The learning rate: why small steps

With learning rate $\nu = 1$, each tree fixes as much of the residual as it can. That
sounds efficient, but each tree is fitted to a residual that contains noise, and a full
step commits to that noise straight away. With a small $\nu$, each tree only takes a
fraction of its correction; the next tree re-examines what's left. Many small corrections
**average out** the noise in individual trees (like the averaging in lesson 3), and the
validation error changes slowly with the number of rounds, so its minimum is easy to find.
This is called **shrinkage**.

```python
lr_compare = {}
for _lr in [1.0, 0.3, 0.1]:
    _base, _trees = boost(X_train, y_train, 300, _lr, 2)
    _steps = np.cumsum([predict(_t, X_valid) for _t in _trees], axis=0)
    _curve = ((_base + _lr * _steps - y_valid) ** 2).mean(axis=1)            # validation MSE after each round
    lr_compare[_lr] = (_curve.min(), int(_curve.argmin()) + 1, _curve[-1])
    print(f"lr {_lr:4}: best validation MSE {_curve.min():.4f} at round {int(_curve.argmin()) + 1:3d};   after 300 rounds {_curve[-1]:.4f}")

th.check(lr_compare[0.1][0] < lr_compare[1.0][0], "small steps reach a lower validation error")
th.check(lr_compare[0.1][1] > 5 * lr_compare[1.0][1], "but they need many more rounds to get there")
th.check(lr_compare[1.0][2] > lr_compare[1.0][0] + 0.05, "full steps overfit quickly")
th.check(lr_compare[0.1][0] < 0.367, "boosting beats lesson 2's best single tree (0.367)")
```

The pattern is general: lower the learning rate, raise the number of rounds. Typical
values are $\nu$ between $0.01$ and $0.3$, and the number of rounds is chosen by watching
the validation error (**early stopping**, lesson 6).

::: exercise {#onepoint title="How fast does a residual shrink?"}
Imagine a single training point with residual $r_0$, and a tree that fits it exactly each
round. With learning rate $\nu$, each round removes a fraction $\nu$ of what's left. With
$\nu = 0.1$, after how many rounds is the residual first below 1% of $r_0$? Store the
number as `rounds_1pct`.
:::

```python {answer=onepoint}
rounds_1pct = ???
```

```python {check=onepoint hide=code}
th.check.equal(int(rounds_1pct), 44, label="rounds_1pct is the least m with 0.9^m < 0.01")
```

::: hint
After one round the residual is $(1 - \nu) r_0$; after $m$ rounds, $(1 - \nu)^m r_0$.
:::

::: hint
Solve $0.9^m < 0.01$: $m > \ln 0.01 / \ln 0.9$.
:::

::: solution
$\ln 0.01 / \ln 0.9 \approx 43.7$, so $m = 44$. With $\nu = 1$ a single round would do.
That's the trade: small steps cost rounds.

```python
rounds_1pct = int(np.ceil(np.log(0.01) / np.log(0.9)))
```
:::

::: exercise {#step title="Write one round"}
Write `boost_step(F, X, y, lr, depth)`: given the current predictions `F` on the training
points, fit a tree of the given depth to the residuals and return the pair
`(tree, new_F)`. Use `grow` and `predict`.
:::

```python {answer=step}
def boost_step(F, X, y, lr, depth):
    ???
```

```python {check=step hide=code}
_F = np.full(len(y_train), y_train.mean())
_ts = []
for _i in range(3):
    _tree, _F = boost_step(_F, X_train, y_train, 0.3, 2)
    _ts.append(_tree)
_b, _ref = boost(X_train, y_train, 3, 0.3, 2)
th.check.approx(_F, _b + 0.3 * sum(predict(_t, X_train) for _t in _ref), tol=1e-9, label="three boost_steps give boost's training predictions")
th.check(_ts[2] == _ref[2], "the third tree is boost's third tree")
```

::: hint
The residuals are `y - F`. Grow a tree on them; the new predictions are `F` plus `lr`
times the tree's predictions.
:::

::: solution
It's the body of the loop in `boost`:

```python
def boost_step(F, X, y, lr, depth):
    tree = grow(X, y - F, depth)
    return tree, F + lr * predict(tree, X)
```
:::

::: exercise {#stoprounds title="When to stop"}
Boost the training data for 300 rounds with learning rate $0.1$ and depth-2 trees. After
which round is the validation MSE lowest? Store that number of rounds (counting from 1) as
`best_rounds`.
:::

```python {answer=stoprounds}
best_rounds = ???
```

```python {check=stoprounds hide=code}
th.check.equal(int(best_rounds), lr_compare[0.1][1], label="best_rounds minimises the validation MSE of the lr 0.1 run")
```

::: hint
`boost(X_train, y_train, 300, 0.1, 2)` gives the base and the trees. The prediction after
$m$ rounds is the base plus $0.1$ times the sum of the first $m$ trees: `np.cumsum` over
the trees' predictions gives all of them at once.
:::

::: solution
Exactly what the learning-rate table did. The validation curve is flat near its minimum
(round 48 or so), so stopping a few rounds early or late costs little: one more reason to
like small learning rates.

```python
_b, _ts = boost(X_train, y_train, 300, 0.1, 2)
_curve = ((_b + 0.1 * np.cumsum([predict(_t, X_valid) for _t in _ts], axis=0) - y_valid) ** 2).mean(axis=1)
best_rounds = int(np.argmin(_curve)) + 1
```
:::
