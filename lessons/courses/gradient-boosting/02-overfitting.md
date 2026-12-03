---
theorize: 1
---
# Trees overfit

Lesson 1 ended with a warning: a deep enough tree puts every training point in its own leaf
and gets the training error down to zero. That sounds perfect and isn't. This lesson
measures what goes wrong, gives it a name (**variance**), and looks at the two usual
controls: the depth, and the smallest number of points allowed in a leaf.

## Data with a known truth

We make the data ourselves so we know the right answer: $y = \sin(2x) + \varepsilon$ with
noise $\varepsilon \sim N(0, 0.5^2)$, for $x$ between $0$ and $6$. There are 80 **training**
points, which the tree learns from, and 1000 more **validation** points that it never sees.
The validation error measures what we actually care about: how well the tree predicts new
data.

```python
import numpy as np
from sklearn.tree import DecisionTreeRegressor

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

print(f"{len(y_train)} training points, {len(y_valid)} validation points")
```

From here on we use scikit-learn's `DecisionTreeRegressor`. It grows trees exactly as our
`grow` from lesson 1 did (best variance-reducing question first, greedily), only faster.

## Depth against error

Drag `depth`. The plot shows the tree's prediction, a step function of $x$: one step per
leaf.

```python
depth = th.param("depth", 3, 1, 12, int=True)
tree_d = DecisionTreeRegressor(max_depth=int(depth), random_state=0).fit(X_train, y_train)
tree_curve = th.Function(lambda x: tree_d.predict(np.reshape(np.asarray(x, dtype=float), (-1, 1))).reshape(np.shape(x)))
print(f"depth {int(depth)}: {tree_d.get_n_leaves()} leaves   "
      f"training MSE {mse(tree_d.predict(X_train), y_train):.3f}   validation MSE {mse(tree_d.predict(X_valid), y_valid):.3f}")
```

::: view {of="tree_curve" kind="plot" height=260}
camera: {cx: 3, cy: 0, span: 6.5, yspan: 3.5}
:::

At depth 1 the prediction is two flat steps: far too simple to follow a sine wave. Around
depth 3 or 4 it follows the wave. By depth 10 it jumps up and down to hit every training
point, noise included. The table makes it precise:

```python
depths = list(range(1, 13))
train_err, valid_err = [], []
for _d in depths:
    _t = DecisionTreeRegressor(max_depth=_d, random_state=0).fit(X_train, y_train)
    train_err.append(mse(_t.predict(X_train), y_train))
    valid_err.append(mse(_t.predict(X_valid), y_valid))
    print(f"depth {_d:2d}   training {train_err[-1]:.3f}   validation {valid_err[-1]:.3f}")

th.check(all(a >= b - 1e-12 for a, b in zip(train_err, train_err[1:])), "the training error never goes up with depth")
th.check(train_err[-1] == 0, "a deep enough tree fits the training data exactly")
th.check(min(valid_err) < valid_err[0] and min(valid_err) < valid_err[-1], "the validation error is lowest in the middle")
```

The training error only goes down: a deeper tree can always do at least as well **on the
data it was grown from**. The validation error falls, then rises again. Going past the
bottom of that curve is **overfitting**: the extra questions describe the noise in these 80
points, which won't be repeated in new data.

How low could the validation error go? Even the true function $\sin(2x)$ can't predict the
noise. Its MSE is about the noise variance, $0.5^2 = 0.25$. Every model's validation error
sits above that **noise floor**.

The tree view shows the tree itself; `th.Ensemble` reports its training and validation
error too.

```python
E_depth = th.Ensemble(tree_d, data=(X_train, y_train), valid=(X_valid, y_valid), features=["x"])
```

::: view {of="E_depth" kind="tree" height=380}
index: 0
:::

::: exercise {#bestdepth title="The best depth"}
Which depth from 1 to 12 has the lowest validation MSE? Store it as `best_depth`.
:::

```python {answer=bestdepth}
best_depth = ???
```

```python {check=bestdepth hide=code}
th.check.equal(int(best_depth), depths[int(np.argmin(valid_err))], label="best_depth minimises the validation MSE")
```

::: hint
`valid_err` holds the validation errors for `depths`. `np.argmin` finds the position of
the smallest.
:::

::: solution
The validation error is lowest at depth 3 (a step function with 8 steps follows one and a
bit periods of the wave well enough).

```python
best_depth = depths[int(np.argmin(valid_err))]
```
:::

::: exercise {#floor title="The noise floor"}
Compute the validation MSE of the **true** function: predict $\sin(2x)$ for every
validation point. Store it as `floor`.
:::

```python {answer=floor}
floor = ???
```

```python {check=floor hide=code}
th.check.approx(float(floor), mse(f_true(X_valid[:, 0]), y_valid), tol=1e-9, label="floor = validation MSE of sin(2x)")
```

::: hint
`X_valid` has one column; `X_valid[:, 0]` is the $x$ values. Use `f_true` and `mse`.
:::

::: solution
It comes out close to $0.25$, the noise variance: what's left is pure noise, which nothing
can predict. The best tree (about $0.37$) still has about $0.1$ to gain, but no model can
get below the floor on average.

```python
floor = mse(f_true(X_valid[:, 0]), y_valid)
```
:::

## Bias and variance

Why does the validation error go back up? Imagine collecting a **new** training set of 80
points (same $\sin(2x)$, fresh noise) and growing the tree again. A deep tree would come
out quite different, because it chases different noise. A shallow tree would come out
nearly the same each time, but always too coarse.

We can do that experiment, since we know how the data is made: 200 training sets, a tree
grown on each, and their predictions on a grid of $x$ values.

```python
grid = np.linspace(0.1, 5.9, 50)

def simulate(depth, points, n=80, sims=200, seed=7, min_leaf=1):
    """Predictions at `points` of trees grown on `sims` fresh training sets: one row per set."""
    r = np.random.default_rng(seed)
    rows = []
    for _ in range(sims):
        Xs, ys = sample(n, r)
        t = DecisionTreeRegressor(max_depth=depth, min_samples_leaf=min_leaf, random_state=0).fit(Xs, ys)
        rows.append(t.predict(np.reshape(points, (-1, 1))))
    return np.array(rows)
```

At each $x$ there are 200 predictions $\hat f_1(x), \dots, \hat f_{200}(x)$. Two numbers
describe them:

- the **bias**: how far their average is from the truth, $\overline{\hat f}(x) - f(x)$;
- the **variance**: how much they spread around their own average,
  $\frac1{200}\sum_s \big(\hat f_s(x) - \overline{\hat f}(x)\big)^2$.

They add up exactly. The average squared error against the truth is

$$\frac1S\sum_s \big(\hat f_s(x) - f(x)\big)^2 = \underbrace{\big(\overline{\hat f}(x) - f(x)\big)^2}_{\text{bias}^2} + \underbrace{\frac1S\sum_s \big(\hat f_s(x) - \overline{\hat f}(x)\big)^2}_{\text{variance}},$$

because when you expand $\big((\hat f_s - \overline{\hat f}) + (\overline{\hat f} - f)\big)^2$,
the cross term $2(\overline{\hat f} - f)\sum_s(\hat f_s - \overline{\hat f})$ is zero:
deviations from an average sum to zero. (A new point's $y$ adds its noise on top, which is
the noise floor.)

```python
bias2, variance = {}, {}
for _d in [1, 2, 3, 4, 6, None]:
    _P = simulate(_d, grid)
    bias2[_d] = float(np.mean((_P.mean(axis=0) - f_true(grid)) ** 2))
    variance[_d] = float(np.mean(_P.var(axis=0)))
    print(f"depth {str(_d):>4}:  bias² {bias2[_d]:.4f}   variance {variance[_d]:.4f}   sum {bias2[_d] + variance[_d]:.4f}")

_P3 = simulate(3, grid)
th.check.approx(np.mean((_P3 - f_true(grid)) ** 2), np.mean((_P3.mean(0) - f_true(grid)) ** 2) + np.mean(_P3.var(0)), tol=1e-12, label="squared error = bias² + variance, exactly")
th.check(bias2[1] > 10 * bias2[None], "shallow trees have much more bias")
th.check(variance[None] > 2 * variance[1], "fully grown trees have much more variance")
```

(`None` means no depth limit: grow until every leaf is pure.) Depth trades one for the
other. Shallow trees are **biased**: wrong in the same way every time. Deep trees are
**unbiased** on average but have high **variance**: each is wrong in its own random way.
The best depth balances the two. Lesson 3 attacks the variance directly: average many deep
trees, and the random errors cancel.

::: exercise {#bvpoint title="Bias and variance at one point"}
At the single point $x = 0.8$, simulate depth-2 trees with `simulate(2, [0.8])` (the
default seed) and compute the bias squared and the variance of their predictions there.
Store them as the pair `bv = (bias_squared, variance)`.
:::

```python {answer=bvpoint}
bv = ???
```

```python {check=bvpoint hide=code}
_Pp = simulate(2, [0.8])[:, 0]
th.check.approx(np.array(bv, dtype=float), np.array([(_Pp.mean() - f_true(0.8)) ** 2, _Pp.var()]), tol=1e-9, label="bv = (bias², variance) of depth-2 trees at x = 0.8")
```

::: hint
`simulate(2, [0.8])` has 200 rows and one column. Take that column, then compare its mean
with `f_true(0.8)`, and take its variance.
:::

::: solution
Near the peak of the wave, depth-2 trees (4 steps) can't reach up to
$\sin(1.6) \approx 1$, so the bias squared is large there (about $0.26$). The variance is
large too (about $0.21$): with only 3 questions to ask, where the first ones land moves a
lot from one training set to the next, and $x = 0.8$ ends up in quite different steps.
Bias and variance are averages over all $x$; at a single point both can be big.

```python
_p = simulate(2, [0.8])[:, 0]
bv = ((_p.mean() - f_true(0.8)) ** 2, _p.var())
```
:::

## Minimum leaf size

Limiting depth isn't the only control. Another is `min_samples_leaf`: don't allow a
question that would leave fewer than $m$ points on either side. With $m = 1$ the tree grows
until every leaf is pure; with large $m$ every leaf averages many points, which smooths out
the noise (lower variance) at the cost of coarser steps (more bias).

```python
min_leaf = th.param("min_leaf", 6, 1, 40, int=True)
tree_m = DecisionTreeRegressor(min_samples_leaf=int(min_leaf), random_state=0).fit(X_train, y_train)
leaf_curve = th.Function(lambda x: tree_m.predict(np.reshape(np.asarray(x, dtype=float), (-1, 1))).reshape(np.shape(x)))
print(f"min_samples_leaf {int(min_leaf)}: {tree_m.get_n_leaves()} leaves, depth {tree_m.get_depth()}   "
      f"validation MSE {mse(tree_m.predict(X_valid), y_valid):.3f}")
```

::: view {of="leaf_curve" kind="plot" height=260}
camera: {cx: 3, cy: 0, span: 6.5, yspan: 3.5}
:::

```python
leaf_sizes = [1, 2, 4, 6, 8, 12, 20, 40]
leaf_err = [mse(DecisionTreeRegressor(min_samples_leaf=_m, random_state=0).fit(X_train, y_train).predict(X_valid), y_valid)
            for _m in leaf_sizes]
for _m, _e in zip(leaf_sizes, leaf_err):
    print(f"min_samples_leaf {_m:2d}: validation MSE {_e:.3f}")
th.check(min(leaf_err) < leaf_err[0], "requiring a few points per leaf beats growing to purity")
th.check(min(leaf_err) < leaf_err[-1], "but too many points per leaf is too coarse")
```

In practice you tune these settings (depth, leaf size) by validation error, exactly as
above. The boosted ensembles later in the course use small trees on purpose: depth 2 to 6
is typical.

::: exercise {#leaf40 title="The biggest leaves"}
With 80 training points and `min_samples_leaf=40`, a tree can make at most one split.
Without fitting a tree, work out what it predicts at $x = 1$ and store it as `pred_at_1`.
:::

```python {answer=leaf40}
pred_at_1 = ???
```

```python {check=leaf40 hide=code}
_t40 = DecisionTreeRegressor(min_samples_leaf=40).fit(X_train, y_train)
th.check.approx(float(pred_at_1), float(_t40.predict([[1.0]])[0]), tol=1e-9, label="pred_at_1 = the min_samples_leaf=40 tree's prediction at x = 1")
```

::: hint
Both sides need at least 40 of the 80 points, so the only possible split is between the
40th and 41st smallest $x$.
:::

::: hint
$x = 1$ is on the left. The left leaf predicts the mean $y$ of its points: the 40 points
with the smallest $x$. `np.argsort(X_train[:, 0])` sorts them.
:::

::: solution
The split must be exactly at the median of $x$ (about $x = 3$), and $x = 1$ falls on the
left, so the prediction is the mean of $y$ over the 40 smallest $x$ values. Over
$0 \le x \le 3$ the wave $\sin(2x)$ goes up and down, so this mean is a poor prediction:
a lot of bias.

```python
_order = np.argsort(X_train[:, 0])
pred_at_1 = y_train[_order[:40]].mean()
```
:::

::: exercise {#moredata title="Does more data cure variance?"}
Simulate fully grown trees (`depth=None`) trained on **320** points instead of 80, with
`simulate(None, grid, n=320)`, and compute their average variance over the grid (as
`variance[None]` was computed above). Store it as `var_320`. Compare it with
`variance[None]`.
:::

```python {answer=moredata}
var_320 = ???
```

```python {check=moredata hide=code}
th.check.approx(float(var_320), float(np.mean(simulate(None, grid, n=320).var(axis=0))), tol=1e-9, label="var_320 = average variance of fully grown trees on 320 points")
```

::: hint
`simulate(None, grid, n=320)` gives a $200 \times 50$ array. Take the variance down each
column (`axis=0`) and average.
:::

::: solution
It's about the same as with 80 points (both are close to the noise variance $0.25$). A
fully grown tree's leaf holds a single training point, so its prediction is that point's
$y$, noise and all, however much data you have. More data shrinks the **bias** (the steps
get finer) but not this variance. Averaging many trees does: next lesson.

```python
var_320 = float(np.mean(simulate(None, grid, n=320).var(axis=0)))
```
:::
