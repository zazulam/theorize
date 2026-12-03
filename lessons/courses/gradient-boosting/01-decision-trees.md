---
theorize: 1
---
# Decision trees

The models in the probability and machine learning course were smooth: a line, a sigmoid,
a small network, all trained by gradient descent. This course is about a different kind of
model, built from yes/no questions:

> Is $x_0 \le 4$? If yes, predict $1$. If no: is $x_1 \le 6$? If yes predict $4$, else
> predict $7$.

That's a **decision tree**. On its own it's a weak model, but hundreds of small trees added
together (**gradient boosting**, lesson 4 onwards) are usually the strongest models for
tabular data: spreadsheets of numbers, the kind of data most businesses have. This lesson builds one tree
by hand: how to choose a question, how to grow a tree from questions, and how to use it.

## One question: splitting a dataset

Eight points, one feature $x$ and a target $y$ to predict:

```python
import numpy as np

x_toy = np.array([1, 2, 3, 4, 5, 6, 7, 8], dtype=float)
y_toy = np.array([5, 6, 5, 7, 14, 15, 13, 16], dtype=float)
for _xi, _yi in zip(x_toy, y_toy):
    print(f"x = {_xi:.0f}   y = {_yi:4.0f}")
```

Our first model ignores $x$ and predicts one constant $c$ for everything. The best constant
for squared error is the mean (you showed this in the last course): here
$\bar y = 10.125$. Its mean squared error is

$$\text{MSE} = \frac1n\sum_i (y_i - \bar y)^2,$$

which is just the **variance** of $y$.

```python
print(f"mean {y_toy.mean():.4f}, MSE of the mean {np.mean((y_toy - y_toy.mean())**2):.4f}")
th.check.approx(np.mean((y_toy - y_toy.mean())**2), y_toy.var(), tol=1e-12, label="the MSE of the mean is the variance")
```

Now ask **one question**: "is $x \le t$?" for some threshold $t$. The points with
$x \le t$ go **left**, the rest go **right**, and each side predicts its own mean. With
$t = 4.5$ the left side is $5, 6, 5, 7$ (mean $5.75$) and the right side is
$14, 15, 13, 16$ (mean $14.5$).

How good is a split? Each side has its own variance (its MSE around its own mean). The
**cost** of the split is the MSE over all the points, which is the two variances weighted by
how many points went each way:

$$\text{cost}(t) = \frac{n_L}{n}\operatorname{Var}(y_L) + \frac{n_R}{n}\operatorname{Var}(y_R).$$

By hand for $t = 4.5$: the left deviations from $5.75$ are $-0.75, 0.25, -0.75, 1.25$,
whose squares average to $2.75/4 = 0.6875$. The right deviations from $14.5$ are
$-0.5, 0.5, -1.5, 1.5$, averaging $5/4 = 1.25$. So the cost is
$\tfrac48 \cdot 0.6875 + \tfrac48 \cdot 1.25 = 0.96875$, down from $20.11$ for no split.

```python
def split_cost(x, y, t):
    """MSE when each side of x <= t predicts its own mean."""
    left = x <= t
    n_left, n_right = left.sum(), (~left).sum()
    return (n_left * y[left].var() + n_right * y[~left].var()) / len(y)

th.check.approx(split_cost(x_toy, y_toy, 4.5), 0.96875, tol=1e-12, label="the hand computation of cost(4.5)")
```

The variance here is called the node's **impurity**: a node is "pure" when all its $y$ values
are equal, and then its variance is $0$.

## The best split: try them all

Which threshold is best? Only the gaps between neighbouring $x$ values matter (any $t$
between $4$ and $5$ splits the points the same way), so we try the **midpoints**
$1.5, 2.5, \dots, 7.5$ and keep the cheapest.

```python
toy_thresholds = (x_toy[:-1] + x_toy[1:]) / 2
toy_costs = [split_cost(x_toy, y_toy, t) for t in toy_thresholds]
for _t, _c in zip(toy_thresholds, toy_costs):
    print(f"t = {_t}   cost = {_c:8.4f}" + ("   ← best" if _c == min(toy_costs) else ""))
th.check.equal(toy_thresholds[int(np.argmin(toy_costs))], 4.5, label="the best threshold is between 4 and 5")
```

scikit-learn's `DecisionTreeRegressor` does exactly this search. Allowed one question
(`max_depth=1`), it picks the same threshold:

```python
from sklearn.tree import DecisionTreeRegressor

stump = DecisionTreeRegressor(max_depth=1).fit(x_toy[:, None], y_toy)
th.check.approx(stump.tree_.threshold[0], 4.5, tol=1e-6, label="scikit-learn's first split is ours")
th.check.approx(stump.predict([[2.0], [7.0]]), np.array([5.75, 14.5]), tol=1e-12, label="and its two predictions are the two means")
```

A one-question tree is called a **stump**.

## Two features: the greedy search

With several features, a question is a pair: a feature $j$ and a threshold $t$ ("is
$x_j \le t$?"). The search is the same, over every feature and every midpoint. Here are 80
points with two features, where (we know, because we made it) $y$ is about $1$ when
$x_0 \le 4$, and otherwise about $4$ or $7$ depending on whether $x_1 \le 6$:

```python
rng = np.random.default_rng(0)
X2 = rng.uniform(0, 10, size=(80, 2))
y2 = np.where(X2[:, 0] <= 4, 1.0, np.where(X2[:, 1] <= 6, 4.0, 7.0)) + rng.normal(0, 0.5, 80)

def best_split(X, y, min_leaf=1):
    """The (feature, threshold, cost) with the lowest cost, or None if no split is allowed."""
    best = None
    for j in range(X.shape[1]):
        values = np.unique(X[:, j])                       # sorted, without repeats
        for t in (values[:-1] + values[1:]) / 2:          # midpoints
            left = X[:, j] <= t
            if left.sum() < min_leaf or (~left).sum() < min_leaf:
                continue
            cost = split_cost(X[:, j], y, t)
            if best is None or cost < best[2]:
                best = (j, t, cost)
    return best

j0, t0, c0 = best_split(X2, y2)
print(f"best first question: x{j0} <= {t0:.3f}   cost {c0:.3f}  (no split: {y2.var():.3f})")
th.check(j0 == 0 and abs(t0 - 4) < 0.3, "the first question found is about x0, near 4")
```

## Growing a tree

One question splits the data in two. Then we do the same again **inside each side**: find
the best question for the left points alone, and for the right points alone. That's a
recursive function. It stops when it reaches a maximum depth (or a side is too small to
split), and the node becomes a **leaf** that predicts the mean of its points.

We store a tree as nested dictionaries: a question node is
`{"feature": j, "threshold": t, "left": …, "right": …}` and a leaf is `{"value": v}`.

```python
def grow(X, y, depth, min_leaf=1):
    """Grow a regression tree greedily, at most `depth` questions deep."""
    if depth == 0 or len(y) < 2 * min_leaf or y.var() == 0:
        return {"value": float(y.mean())}
    split = best_split(X, y, min_leaf)
    if split is None:
        return {"value": float(y.mean())}
    j, t, _ = split
    left = X[:, j] <= t
    return {"feature": j, "threshold": float(t),
            "left": grow(X[left], y[left], depth - 1, min_leaf),
            "right": grow(X[~left], y[~left], depth - 1, min_leaf)}

tree2 = grow(X2, y2, depth=2)
print(tree2)
```

Each split is the best **one** question at that moment, not the best pair of questions
together. That's what "greedy" means. It's fast, and it's what every tree library does.

## Predicting: walk the tree

To predict for a new point, start at the top, answer the question, go left or right, and
repeat until you reach a leaf.

```python
def predict_one(tree, x):
    node = tree
    while "feature" in node:                       # a question, not a leaf
        node = node["left"] if x[node["feature"]] <= node["threshold"] else node["right"]
    return node["value"]

def predict(tree, X):
    return np.array([predict_one(tree, x) for x in X])

print("x = (2, 9) →", round(predict_one(tree2, [2, 9]), 3), "   x = (8, 9) →", round(predict_one(tree2, [8, 9]), 3))
th.check(abs(predict_one(tree2, [8, 9]) - 7) < 0.5, "a point with x0 > 4 and x1 > 6 lands in the 'about 7' leaf")
```

Our tree and scikit-learn's agree, prediction for prediction:

```python
sk_tree2 = DecisionTreeRegressor(max_depth=2).fit(X2, y2)
th.check.approx(predict(tree2, X2), sk_tree2.predict(X2), tol=1e-12, label="our depth-2 tree predicts what scikit-learn's does")
th.check(sk_tree2.tree_.feature[0] == tree2["feature"], "both ask about the same feature first")
```

Drag `depth` to grow the tree deeper and open it in the tree view. `th.Ensemble(trees=[…])`
draws any tree written as nested dictionaries.

```python
depth = th.param("depth", 2, 1, 6, int=True)
my_tree = grow(X2, y2, depth=int(depth))
E_tree = th.Ensemble(trees=[my_tree], data=(X2, y2), features=["x0", "x1"])
print(f"depth {int(depth)}: training MSE {np.mean((predict(my_tree, X2) - y2)**2):.4f}")
```

::: view {of="E_tree" kind="tree" height=380}
index: 0
:::

At depth 2 the tree has found the three groups we built in. Deeper trees keep splitting,
and the training MSE keeps falling, but they are now splitting the **noise** (the
$\pm 0.5$ random wobble). Lesson 2 is about why that's bad.

::: exercise {#leaves title="Counting leaves"}
Write a recursive function `n_leaves(tree)` that returns the number of leaves of a tree in
our nested-dictionary format. (A leaf has no `"feature"` key.)
:::

```python {answer=leaves}
def n_leaves(tree):
    ???
```

```python {check=leaves hide=code}
th.check.equal(n_leaves({"value": 3.0}), 1, label="n_leaves of a single leaf")
th.check.equal(n_leaves(tree2), 4, label="n_leaves of the depth-2 tree")
_lop = {"feature": 0, "threshold": 1, "left": {"value": 0}, "right": {"feature": 1, "threshold": 2, "left": {"value": 1}, "right": {"feature": 0, "threshold": 3, "left": {"value": 2}, "right": {"value": 3}}}}
th.check.equal(n_leaves(_lop), 4, label="n_leaves of a lopsided tree")
th.check.equal(n_leaves(grow(X2, y2, depth=4)), len(np.unique(predict(grow(X2, y2, depth=4), X2))), label="n_leaves of a depth-4 tree")
```

::: hint
A leaf has 1 leaf. A question node has (leaves on the left) + (leaves on the right).
:::

::: solution
The same shape as `predict_one`, but visiting both sides:

```python
def n_leaves(tree):
    if "feature" not in tree:
        return 1
    return n_leaves(tree["left"]) + n_leaves(tree["right"])
```
:::

::: exercise {#besttoy title="Find the best threshold"}
For the six points $x = 1, 2, 3, 4, 5, 6$ with $y = 1, 2, 6, 7, 8, 20$, which threshold
$t$ (a midpoint) gives the cheapest split? Store it as `t_best`.
:::

```python {answer=besttoy}
t_best = ???
```

```python {check=besttoy hide=code}
th.check.approx(float(t_best), 5.5, tol=1e-9, label="t_best is the cheapest midpoint")
```

::: hint
Make the arrays and use `best_split` (it wants a 2-D `X`: `x[:, None]`), or compute
`split_cost` at each midpoint $1.5, \dots, 5.5$.
:::

::: hint
The eye might say $t = 2.5$ (small values vs the rest), but the outlier $20$ is far from
everything. Compare the costs.
:::

::: solution
The costs are about $30.5, 21.5, 19.8, 16.3, 6.5$ for $t = 1.5, \dots, 5.5$. The best
question isolates the $20$: squared error punishes one big deviation more than several
small ones. (This sensitivity to outliers is a property of the squared error, and comes
back in lesson 5.)

```python
_x6 = np.array([1, 2, 3, 4, 5, 6], dtype=float)
_y6 = np.array([1, 2, 6, 7, 8, 20], dtype=float)
t_best = best_split(_x6[:, None], _y6)[1]
```
:::

## Classification: Gini and entropy

For classification, $y$ is a class (say $0$ or $1$), and a leaf predicts the **proportion**
of class 1 among its points (a probability), or the majority class. The variance is
replaced by a measure of how mixed the classes are. If a node has class proportions
$p_1, \dots, p_K$:

- **Gini impurity**: $G = 1 - \sum_k p_k^2$, the chance that two points drawn at random
  (with replacement) from the node have different classes;
- **entropy**: $H = -\sum_k p_k \log_2 p_k$, in bits.

Both are $0$ for a pure node and largest for a 50/50 mix ($G = 0.5$, $H = 1$). For two
classes, the Gini impurity $1 - p^2 - (1-p)^2 = 2p(1-p)$ is exactly the variance of the
0/1 labels, times 2: so splitting by Gini is the regression search applied to 0/1 labels.

```python
def gini(labels):
    p = np.bincount(labels) / len(labels)
    return 1 - np.sum(p**2)

def entropy(labels):
    p = np.bincount(labels) / len(labels)
    p = p[p > 0]
    return -np.sum(p * np.log2(p))

_six_four = np.array([1] * 6 + [0] * 4)
print(f"6 of class 1, 4 of class 0: Gini {gini(_six_four):.4f}, entropy {entropy(_six_four):.4f} bits")
th.check.approx(gini(_six_four), 1 - 0.6**2 - 0.4**2, tol=1e-12, label="Gini by the formula")
th.check.approx(gini(_six_four), 2 * _six_four.var(), tol=1e-12, label="for two classes, Gini is twice the variance of the labels")
th.check.approx(entropy(np.array([0, 1])), 1.0, tol=1e-12, label="a 50/50 node has 1 bit of entropy")
```

A split's cost is again the impurities weighted by size. Ten points on a line:

```python
xc = np.arange(1, 11, dtype=float)
yc = np.array([0, 0, 1, 0, 0, 1, 1, 0, 1, 1])

def class_cost(x, labels, t, impurity):
    left = x <= t
    return (left.sum() * impurity(labels[left]) + (~left).sum() * impurity(labels[~left])) / len(labels)

_mids = (xc[:-1] + xc[1:]) / 2
_gc = [class_cost(xc, yc, t, gini) for t in _mids]
for _t, _c in zip(_mids, _gc):
    print(f"t = {_t}   Gini cost = {_c:.4f}")

from sklearn.tree import DecisionTreeClassifier
_clf = DecisionTreeClassifier(max_depth=1).fit(xc[:, None], yc)
th.check.approx(_clf.tree_.threshold[0], _mids[int(np.argmin(_gc))], tol=1e-6, label="scikit-learn's classifier picks our Gini split")
```

The best question, $x \le 5.5$, leaves $1$ of $5$ in class 1 on the left and $4$ of $5$
on the right: the leaves predict probabilities $0.2$ and $0.8$.

The **information gain** of a split is the parent's entropy minus the weighted entropy of
the children: how many bits of uncertainty about the class the question removes.

::: exercise {#gini31 title="A Gini impurity"}
A node holds 3 points of class A and 1 of class B. What is its Gini impurity? Store it as
`g31`.
:::

```python {answer=gini31}
g31 = ???
```

```python {check=gini31 hide=code}
th.check.approx(float(g31), 0.375, tol=1e-9, label="g31 = Gini impurity of a 3:1 node")
```

::: hint
$p_A = 3/4$, $p_B = 1/4$, and $G = 1 - p_A^2 - p_B^2$.
:::

::: solution
$1 - \tfrac{9}{16} - \tfrac{1}{16} = \tfrac{6}{16} = 0.375$. Equivalently $2p(1-p)$ with
$p = 1/4$.

```python
g31 = 1 - (3/4)**2 - (1/4)**2
```
:::

::: exercise {#infogain title="Information gain"}
A node has 5 points of each class. A question sends 4 of class 1 and 1 of class 0 to the
left, and 1 of class 1 and 4 of class 0 to the right. How many bits of information does
it gain? Store it as `info_gain`.
:::

```python {answer=infogain}
info_gain = ???
```

```python {check=infogain hide=code}
_h8 = -(0.8 * np.log2(0.8) + 0.2 * np.log2(0.2))
th.check.approx(float(info_gain), 1 - _h8, tol=1e-9, label="info_gain = parent entropy − weighted child entropy")
```

::: hint
The parent is 50/50: 1 bit. Each child is an 80/20 mix; both have the same entropy, and
each holds half the points.
:::

::: solution
$H(0.8, 0.2) = -(0.8 \log_2 0.8 + 0.2 \log_2 0.2) \approx 0.722$ bits, so the gain is
$1 - (\tfrac12 \cdot 0.722 + \tfrac12 \cdot 0.722) \approx 0.278$ bits. The question
removes just over a quarter of a bit of uncertainty per point.

```python
info_gain = entropy(np.array([0] * 5 + [1] * 5)) - (0.5 * entropy(np.array([1] * 4 + [0])) + 0.5 * entropy(np.array([1] + [0] * 4)))
```
:::

::: exercise {#leafcount title="How deep for every point alone?"}
A tree of depth $d$ has at most $2^d$ leaves. Our 80 points all have different
$x_0$ values, so a deep enough tree can put each point in its own leaf and reach training
MSE $0$. What is the smallest depth $d$ for which that is even **possible**? Store it as
`d_alone`. Then check with `grow(X2, y2, depth=…)` that the training MSE is $0$ at some
depth (it may need more than $d$, because greedy splits aren't balanced).
:::

```python {answer=leafcount}
d_alone = ???
```

```python {check=leafcount hide=code}
th.check.equal(int(d_alone), 7, label="d_alone is the smallest d with 2^d ≥ 80")
```

::: hint
You need $2^d \ge 80$. $2^6 = 64$ isn't enough.
:::

::: solution
$2^7 = 128 \ge 80 > 64 = 2^6$, so $d = 7$ is the least that could work, i.e.
$\lceil \log_2 80 \rceil$. A tree that memorises every training point has learned the noise
too: that's the next lesson.

```python
d_alone = int(np.ceil(np.log2(80)))
```
:::
