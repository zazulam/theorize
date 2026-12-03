---
theorize: 1
---
# Boosting is gradient descent

Lesson 4 fitted each new tree to the **residuals** $y - F$. Why residuals? This lesson
shows that the residuals are a **gradient**, so boosting is gradient descent, the method
from the probability and machine learning course, done in an unusual space. Once you see
that, any loss you can differentiate can be boosted: absolute error, which shrugs off
outliers, and the log-loss, which turns boosting into a classifier.

## Recap: gradient descent

To minimise a loss $L(\theta)$ over parameters $\theta$, repeat

$$\theta \leftarrow \theta - \eta\, \nabla L(\theta):$$

take a small step (learning rate $\eta$) **downhill**, in the direction of the negative
gradient.

## The predictions as parameters

Here is the twist. Forget the tree's parameters, and treat the **predictions themselves**,
$F = (F_1, \dots, F_n)$ with $F_i = F(x_i)$, as the things to adjust. The squared-error
loss (with a convenient $\tfrac12$)

$$L(F) = \sum_{i=1}^n \tfrac12 (y_i - F_i)^2$$

has partial derivatives

$$\frac{\partial L}{\partial F_i} = -(y_i - F_i),$$

so the **negative gradient is exactly the vector of residuals**. "Fit a tree to the
residuals and add a bit of it" is "step in the direction of the negative gradient". Let's
check the derivative numerically:

```python
import numpy as np

y_demo = np.array([3.0, 5.0, 10.0])
F_demo = np.array([6.0, 6.0, 6.0])

def sq_loss(F):
    return np.sum(0.5 * (y_demo - F) ** 2)

def numeric_grad(loss, F, h=1e-6):
    return np.array([(loss(F + h * e) - loss(F - h * e)) / (2 * h) for e in np.eye(len(F))])

th.check.approx(-numeric_grad(sq_loss, F_demo), y_demo - F_demo, tol=1e-6, label="the negative gradient of the squared loss is the residual")
```

Why not just do plain gradient descent on $F$? A step of size $1$ sets $F_i = y_i$
exactly: the model memorises the training targets and says nothing about any **new** $x$.
The tree is what makes the step useful. Fitting a small tree to the negative gradient finds
a step that is (nearly) downhill **and** is a simple function defined for every $x$: points
that are close together get the same step. The tree is the gradient, smoothed and
generalised. That's why it's called **gradient boosting**, and why people say it does
gradient descent **in function space**.

## Any loss: pseudo-residuals

The recipe (Friedman, 2001), for a loss $\ell(y, F)$ for one point:

1. Start with the best constant: $F_0 = \arg\min_c \sum_i \ell(y_i, c)$.
2. Each round $m$:
   - compute the **pseudo-residuals** $r_i = -\dfrac{\partial \ell(y_i, F)}{\partial F}\Big|_{F = F_{m-1}(x_i)}$;
   - grow a small tree to fit them (with the usual squared-error splits), which decides
     the **shape**: which points share a leaf;
   - in each leaf, choose the **value** that best reduces the actual loss for the points
     in it: $\gamma = \arg\min_\gamma \sum_{i \in \text{leaf}} \ell\big(y_i, F_{m-1}(x_i) + \gamma\big)$;
   - $F_m = F_{m-1} + \nu \cdot \text{tree}$.

For squared error, the pseudo-residuals are the residuals and the best leaf value is their
mean: lesson 4 exactly. Here's the recipe as code, with a loss given as three functions:
the best constant, the negative gradient, and the best leaf value.

```python
def grow(X, y, depth):
    """Lesson 4's tree grower (squared-error splits, running sums)."""
    n = len(y)
    if depth == 0 or n < 2:
        return {"value": float(y.mean())}
    best = (None, None, np.inf)
    for j in range(X.shape[1]):
        order = np.argsort(X[:, j], kind="stable")
        xs, ys = X[order, j], y[order]
        s, q = np.cumsum(ys)[:-1], np.cumsum(ys**2)[:-1]
        k = np.arange(1, n)
        sse = (q - s**2 / k) + ((q[-1] + ys[-1]**2 - q) - (s[-1] + ys[-1] - s)**2 / (n - k))
        sse = np.where(xs[1:] > xs[:-1], sse, np.inf)
        i = int(np.argmin(sse))
        if sse[i] < best[2] - 1e-12:
            best = (j, (xs[i] + xs[i + 1]) / 2, sse[i])
    j, t, _ = best
    if j is None:
        return {"value": float(y.mean())}
    left = X[:, j] <= t
    return {"feature": j, "threshold": float(t), "left": grow(X[left], y[left], depth - 1), "right": grow(X[~left], y[~left], depth - 1)}

def predict(tree, X):
    out = np.empty(len(X))
    for i, x in enumerate(X):
        node = tree
        while "feature" in node:
            node = node["left"] if x[node["feature"]] <= node["threshold"] else node["right"]
        out[i] = node["value"]
    return out

def set_leaves(tree, X, value, mask=None):
    """The same tree with each leaf's value replaced by value(mask of the training points in it)."""
    mask = np.ones(len(X), dtype=bool) if mask is None else mask
    if "feature" not in tree:
        return {"value": float(value(mask))}
    go_left = X[:, tree["feature"]] <= tree["threshold"]
    return {"feature": tree["feature"], "threshold": tree["threshold"],
            "left": set_leaves(tree["left"], X, value, mask & go_left),
            "right": set_leaves(tree["right"], X, value, mask & ~go_left)}

def gradient_boost(X, y, loss, rounds, lr, depth):
    base = float(loss["init"](y))
    F = np.full(len(y), base)
    trees = []
    for _ in range(rounds):
        shape = grow(X, loss["neg_grad"](y, F), depth)                       # where to step
        tree = set_leaves(shape, X, lambda m: loss["leaf"](y[m], F[m]))       # how far, per leaf
        trees.append(tree)
        F = F + lr * predict(tree, X)
    return base, trees

squared = {"init": np.mean,
           "neg_grad": lambda y, F: y - F,
           "leaf": lambda y, F: np.mean(y - F)}
```

## Absolute error: ignoring outliers

The **absolute** loss $\ell = |y - F|$ grows only linearly with the error, so one wild
point can't dominate. Its derivative with respect to $F$ is $-\operatorname{sign}(y - F)$,
so the pseudo-residuals are just **signs**, $\pm 1$: every point pulls with the same
strength, however far away it is. The best constant for absolute loss is the **median**
(half the points above, half below), so $F_0$ is the median of $y$ and each leaf value is the
median of its points' residuals $y_i - F_{m-1}(x_i)$.

```python
absolute = {"init": np.median,
            "neg_grad": lambda y, F: np.sign(y - F),
            "leaf": lambda y, F: np.median(y - F)}
```

Here are 100 points of $\sin(2x)$ with small noise, but each point has a 1 in 10 chance
of being an **outlier**, pushed 3 to 6 units up or down: a sensor glitch, a typo. We score the models against the
true curve on 1000 new $x$ values.

```python
rng = np.random.default_rng(3)
x_out = rng.uniform(0, 6, size=100)
X_out = x_out[:, None]
y_out = np.sin(2 * x_out) + rng.normal(0, 0.3, size=100)
glitch = rng.random(100) < 0.1
y_out[glitch] += rng.choice([-1, 1], size=glitch.sum()) * rng.uniform(3, 6, size=glitch.sum())
X_check = rng.uniform(0, 6, size=(1000, 1))
truth = np.sin(2 * X_check[:, 0])

def error_curve(base, trees, lr):
    """MSE against the true curve after each round."""
    steps = np.cumsum([predict(_t, X_check) for _t in trees], axis=0)
    return ((base + lr * steps - truth) ** 2).mean(axis=1)

_bs, _ts = gradient_boost(X_out, y_out, squared, 200, 0.1, 2)
_ba, _ta = gradient_boost(X_out, y_out, absolute, 200, 0.1, 2)
curve_sq, curve_abs = error_curve(_bs, _ts, 0.1), error_curve(_ba, _ta, 0.1)
print(f"{glitch.sum()} outliers.  Error against the truth, best round:  squared loss {curve_sq.min():.3f},  absolute loss {curve_abs.min():.3f}")
th.check(curve_abs.min() < 0.25 * curve_sq.min(), "absolute loss is far less disturbed by the outliers")
```

scikit-learn's `GradientBoostingRegressor(loss="absolute_error")` does the same: its first
round, starting from the median and fitting a stump to the signs, gives the same model as
ours.

```python
from sklearn.ensemble import GradientBoostingRegressor

_sk_abs = GradientBoostingRegressor(loss="absolute_error", n_estimators=1, learning_rate=1.0, max_depth=1).fit(X_out, y_out)
_b1, _t1 = gradient_boost(X_out, y_out, absolute, 1, 1.0, 1)
th.check.approx(_sk_abs.predict(X_check), _b1 + predict(_t1[0], X_check), tol=1e-9, label="one round of absolute-error boosting matches scikit-learn")
```

(After many rounds the two drift slightly apart: with $\pm 1$ targets, several splits often
tie for best, and which one wins is an implementation detail.)

::: exercise {#prabs title="Signs"}
For the absolute loss, with targets $y = (1, 4, 10)$ and current predictions
$F = (2, 4.5, 3)$, what are the pseudo-residuals? Store them as the array `r_abs`.
:::

```python {answer=prabs}
r_abs = ???
```

```python {check=prabs hide=code}
th.check.approx(np.asarray(r_abs, dtype=float), np.array([-1.0, -1.0, 1.0]), tol=1e-12, label="r_abs = sign(y − F)")
```

::: hint
$-\partial |y - F| / \partial F = \operatorname{sign}(y - F)$. The size of the error doesn't matter.
:::

::: solution
The errors $y - F$ are $-1, -0.5, 7$; their signs are $-1, -1, 1$. The third point is off
by 7, but pulls no harder than the others.

```python
r_abs = np.sign(np.array([1, 4, 10]) - np.array([2, 4.5, 3]))
```
:::

::: exercise {#leafabs title="The best leaf value for absolute loss"}
A leaf holds three points with residuals $y_i - F_{m-1}(x_i) = 1, 2, 100$. Which constant
$\gamma$ minimises $\sum_i |r_i - \gamma|$? Store it as `gamma_abs`. Compare with the
best value for squared error.
:::

```python {answer=leafabs}
gamma_abs = ???
```

```python {check=leafabs hide=code}
th.check.approx(float(gamma_abs), 2.0, tol=1e-9, label="gamma_abs minimises the sum of absolute deviations")
```

::: hint
Try a few values: $\gamma = 2$ gives $1 + 0 + 98$. Moving $\gamma$ right of $2$ brings it
closer to one point and further from two.
:::

::: solution
The median, $2$. Moving away from the median always brings you closer to fewer points than
you move away from. The squared-error leaf would be the mean, $34.3$, dragged far off by
the single $100$.

```python
gamma_abs = np.median([1, 2, 100])
```
:::

## Log-loss: boosting a classifier

For two classes, $y \in \{0, 1\}$, we do what logistic regression did: let $F(x)$ be a
**score** (the log-odds), turn it into a probability with the sigmoid
$p = \sigma(F) = 1/(1 + e^{-F})$, and use the log-loss

$$\ell(y, F) = -\big[y \log p + (1 - y)\log(1 - p)\big].$$

From the last course, $\partial \ell / \partial F = p - y$. So the pseudo-residuals are

$$r_i = y_i - p_i:$$

"label minus predicted probability", the classification version of a residual. The best
constant is the log-odds of the base rate, $\log\frac{\bar y}{1 - \bar y}$.

The best leaf value has no formula, so we take **one Newton step** from $\gamma = 0$. For a
function of one variable, Newton's method jumps to the minimum of the local parabola:
$\gamma = -\frac{\text{first derivative}}{\text{second derivative}}$. The second derivative
of $\ell$ is $\partial^2 \ell/\partial F^2 = p(1 - p)$ (the derivative of $p - y$, using
$\sigma' = \sigma(1 - \sigma)$). Summed over the leaf:

$$\gamma = \frac{\sum_{i \in \text{leaf}} (y_i - p_i)}{\sum_{i \in \text{leaf}} p_i(1 - p_i)}.$$

Lesson 6 builds XGBoost on exactly this idea.

```python
def sigmoid(z):
    return 1 / (1 + np.exp(-z))

logistic = {"init": lambda y: np.log(y.mean() / (1 - y.mean())),
            "neg_grad": lambda y, F: y - sigmoid(F),
            "leaf": lambda y, F: np.sum(y - sigmoid(F)) / np.sum(sigmoid(F) * (1 - sigmoid(F)))}

def log_loss(y, F):
    p = np.clip(sigmoid(F), 1e-15, 1 - 1e-15)          # avoid log(0) when a model is very sure
    return -np.mean(y * np.log(p) + (1 - y) * np.log(1 - p))

_y3, _F3 = np.array([1.0, 0.0, 1.0]), np.array([0.5, -1.0, 2.0])
th.check.approx(-numeric_grad(lambda F: 3 * log_loss(_y3, F), _F3), _y3 - sigmoid(_F3), tol=1e-6, label="the negative gradient of the log-loss is y − p")
```

The data: two interleaved half-moons, 300 training and 500 validation points.

```python
from sklearn.datasets import make_moons

X_moon, y_moon = make_moons(n_samples=300, noise=0.3, random_state=0)
X_moon_v, y_moon_v = make_moons(n_samples=500, noise=0.3, random_state=1)
y_moon, y_moon_v = y_moon.astype(float), y_moon_v.astype(float)

clf_rounds = th.param("clf_rounds", 60, 1, 200, int=True)
clf_lr = th.param("clf_lr", 0.3, 0.01, 1, log=True)
clf_base, clf_trees = gradient_boost(X_moon, y_moon, logistic, int(clf_rounds), float(clf_lr), 2)

def clf_score(X):
    return clf_base + float(clf_lr) * sum((predict(_t, X) for _t in clf_trees), np.zeros(len(X)))

_acc = np.mean((clf_score(X_moon_v) > 0) == (y_moon_v == 1))
print(f"{int(clf_rounds)} rounds: validation log-loss {log_loss(y_moon_v, clf_score(X_moon_v)):.3f}, accuracy {_acc:.1%}")
E_clf = th.Ensemble(trees=clf_trees, base=clf_base, learning_rate=float(clf_lr),
                    data=(X_moon, y_moon.astype(int)), valid=(X_moon_v, y_moon_v.astype(int)),
                    features=["x0", "x1"], task="classification")
th.check.approx(E_clf.predict(X_moon_v), sigmoid(clf_score(X_moon_v)), tol=1e-9, label="th.Ensemble turns the summed scores into probabilities with the sigmoid")
```

::: view {of="E_clf" kind="ensemble" height=340}
:::

::: view {of="E_clf" kind="tree" height=320}
index: 0
:::

The tree view's leaf values are steps in **log-odds**, not probabilities: the trees add
up scores, and only the total goes through the sigmoid. Compare with scikit-learn's
`GradientBoostingClassifier`, which uses this same recipe:

```python
from sklearn.ensemble import GradientBoostingClassifier

_sk_clf = GradientBoostingClassifier(n_estimators=int(clf_rounds), learning_rate=float(clf_lr), max_depth=2, random_state=0).fit(X_moon, y_moon)
th.check.approx(_sk_clf.decision_function(X_moon_v), clf_score(X_moon_v), tol=1e-6, label="scikit-learn's log-odds match our hand-built classifier")
th.check.approx(_sk_clf.predict_proba(X_moon_v)[:, 1], sigmoid(clf_score(X_moon_v)), tol=1e-6, label="and so do its probabilities")
```

::: exercise {#prlog title="Classification pseudo-residuals"}
Labels $y = (1, 0, 1)$, current scores $F = (0, 2, -1)$. What are the log-loss
pseudo-residuals? Store them as the array `r_log`.
:::

```python {answer=prlog}
r_log = ???
```

```python {check=prlog hide=code}
th.check.approx(np.asarray(r_log, dtype=float), np.array([1, 0, 1]) - 1 / (1 + np.exp(-np.array([0.0, 2.0, -1.0]))), tol=1e-9, label="r_log = y − σ(F)")
```

::: hint
First the probabilities $p = \sigma(F)$, then $y - p$.
:::

::: solution
$p = (0.5, 0.881, 0.269)$, so $r = (0.5, -0.881, 0.731)$. The second point is confidently
wrong (score $2$ for a $0$): it pulls hardest. The first is undecided and pulls half as
hard as it could.

```python
r_log = np.array([1, 0, 1]) - sigmoid(np.array([0.0, 2.0, -1.0]))
```
:::

::: exercise {#newtonleaf title="A Newton leaf"}
A leaf holds three points with labels $1, 1, 0$, and all three currently have score
$F = 0$. What value does the log-loss recipe give the leaf? Store it as `gamma_log`.
:::

```python {answer=newtonleaf}
gamma_log = ???
```

```python {check=newtonleaf hide=code}
th.check.approx(float(gamma_log), 2 / 3, tol=1e-9, label="gamma_log = Σ(y − p) / Σ p(1 − p)")
```

::: hint
At $F = 0$, $p = 0.5$ and $p(1 - p) = 0.25$ for every point.
:::

::: solution
$\sum (y - p) = 0.5 + 0.5 - 0.5 = 0.5$ and $\sum p(1-p) = 0.75$, so $\gamma = 2/3$. Check:
the exact best constant would make the leaf's probability $2/3$, i.e. score
$\log 2 \approx 0.693$; one Newton step gets close.

```python
_p = sigmoid(np.zeros(3))
gamma_log = np.sum(np.array([1, 1, 0]) - _p) / np.sum(_p * (1 - _p))
```
:::

::: exercise {#huber title="The Huber loss"}
The **Huber** loss is a compromise: squared for small errors, absolute for big ones. With
$r = y - F$ and a threshold $\delta > 0$,

$$\ell = \begin{cases} \tfrac12 r^2 & |r| \le \delta \\ \delta\big(|r| - \tfrac\delta2\big) & |r| > \delta. \end{cases}$$

Write `huber_neg_grad(y, F, delta)` returning the pseudo-residuals $-\partial\ell/\partial F$
(arrays in, array out).
:::

```python {answer=huber}
def huber_neg_grad(y, F, delta):
    ???
```

```python {check=huber hide=code}
_yh = np.array([0.0, 1.0, 5.0, -3.0, 2.0])
_Fh = np.array([0.5, 1.0, 0.0, 0.0, 2.8])
th.check.approx(np.asarray(huber_neg_grad(_yh, _Fh, 1.0), dtype=float), np.clip(_yh - _Fh, -1, 1), tol=1e-12, label="huber_neg_grad with δ = 1")
th.check.approx(np.asarray(huber_neg_grad(_yh, _Fh, 2.0), dtype=float), np.clip(_yh - _Fh, -2, 2), tol=1e-12, label="huber_neg_grad with δ = 2")
```

::: hint
Differentiate each piece with respect to $F$ (remember $r = y - F$, so $dr/dF = -1$).
:::

::: hint
Small errors give back $r$ itself (like squared loss); big ones give $\pm\delta$ (like
absolute loss, scaled).
:::

::: solution
For $|r| \le \delta$, $-\partial\ell/\partial F = r$; for $|r| > \delta$ it's
$\delta \operatorname{sign}(r)$. Together: $r$ **clipped** to $[-\delta, \delta]$. Ordinary
points behave as in squared loss, while outliers pull with a capped force.

```python
def huber_neg_grad(y, F, delta):
    return np.clip(y - F, -delta, delta)
```
:::
