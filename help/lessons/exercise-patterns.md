---
title: Exercise patterns
summary: Ways to check a learner's answer: numbers, vectors and matrices, functions, groups, words, several values, Python functions and data, with feedback that says what's wrong without giving the answer.
keywords: [exercise, check, answer, pattern, cookbook, approx, matrix, function, group, python, feedback, author, course]
related: [lessons/first-course, lessons/authoring, lessons/publishing]
---
# Exercise patterns

Every exercise is a prompt, an answer cell (`answer=name`, starting with `???`) and check
cells (`check=name`, usually `hide=code`) whose claims pass exactly when the answer is
right. This page collects patterns for the check. Each one is checked by
`theorize lessons check` like any other.

Two rules hold for all of them:

- **Label every claim with what it tests**, never with the expected value: "s is the sum
  of a and b", not "s = 7". The label is all the learner sees of a hidden check.
- **The check must read the answer.** `theorize lessons check` puts a deliberately wrong
  answer in and fails the exercise if it still passes.

## Numbers

```th {check=rate hide=code}
check rate ~= log(2)/10 "rate doubles the population in 10 years"
```

Use `==` for exact values (integers, fractions, values the learner types exactly) and
`~=` for anything computed in floating point. `~=` compares with a relative tolerance and
never accepts infinity or NaN.

Better still, check the defining property rather than the number. The learner can then
answer `log(2)/10`, `0.0693` or `ln(2)/10`, and the claim says what the number means:

```th {check=rate hide=code}
check exp(10*rate) ~= 2 "the population has doubled after 10 years"
```

## Vectors and matrices

```th {check=sum hide=code}
check s == (1, 8) "s = a + b"
```

```th {check=inv hide=code}
check Binv * B ~= I(2) "Binv undoes B"
check B * Binv ~= I(2) "from both sides"
```

Tuples are vectors; `mat(1, 2; 3, 4)` is a matrix (rows split by `;`). Checking a
property (`Binv * B ~= I(2)`) accepts any correct form of the answer.

## Several values in one exercise

```th {answer=eig}
l1 = ???
l2 = ???
```

```th {check=eig hide=code}
check (l1, l2) ~= eig(mat(2, 7; 0, -3)) "l1 and l2 are the eigenvalues, larger first"
check l1 >= l2 "l1 is the larger one"
```

Say the order in the prompt when it matters.

## Functions

```th {answer=deriv}
df(x) = ???
```

```th {check=deriv hide=code}
check df(0) ~= 3 "df at 0"
check df(1.5) ~= 3*cos(3*1.5) "df at 1.5"
check df(-2) ~= 3*cos(-6) "df at -2"
```

Check a function at a few points, including one the learner is unlikely to guess. Each
label names the point, so a wrong answer shows *where* it's wrong.

## Feedback in steps

Split one answer into claims from easy to hard. The learner sees each label pass or fail,
which works like a built-in hint:

```th {check=maxh hide=code}
check 3*x_max^2 - 12 ~= 0 "h is flat at x_max"
check 6*x_max < 0 "h bends down there (a maximum)"
```

A learner who finds the minimum instead sees the first claim pass and the second fail.

## Groups and algebra

```th {check=quot hide=code}
check Q == Z(2) × Z(2) "Q is the Klein four-group"
```

```th {check=ab hide=code}
check abelian(G8) == false "G8 is not abelian"
```

Groups compare up to isomorphism: with `G = D(4)`, the quotient `G / subgroup(G, r^2)`
equals `Z(2) × Z(2)`. (Take the subgroup of the same `G` you divide.) Permutations, `order`, `index`, `normal`, `subgroups` and `classes` are all
available to checks.

## Words and choices

For a word or a short phrase, normalise case:

```th {answer=kind}
kind = ???
```

```th {check=kind hide=code}
check lower(kind) == "saddle" "the kind of fixed point at the origin"
```

Say in the prompt how to answer (`kind = "saddle"`, with quotes). For multiple choice,
number the options in the prompt and ask for the number: `choice = 3`. Comparing text
with a number or a truth value is simply false, never an error.

## Python: values

```python {answer=gini}
g31 = ???
```

```python {check=gini hide=code}
th.check.approx(float(g31), 0.375, tol=1e-9, label="g31 is the Gini impurity of a 3:1 node")
```

- `th.check.approx(a, b, tol=…, label=…)` compares numbers.
- `th.check.equal(a, b, label=…)` compares exactly.
- `th.check(condition, label=…)` checks anything that's true or false.

Wrap NumPy and torch scalars in `float(...)` so a 0-d array or a tensor compares as a
number.

## Python: a function to write

```python {answer=leaves}
def n_leaves(tree):
    ???
```

```python {check=leaves hide=code}
th.check.equal(n_leaves({"value": 3.0}), 1, label="a single leaf")
th.check.equal(n_leaves(tree2), 4, label="the depth-2 tree from above")
_lop = {"feature": 0, "threshold": 1, "left": {"value": 0}, "right": {"feature": 1, "threshold": 2, "left": {"value": 1}, "right": {"value": 2}}}
th.check.equal(n_leaves(_lop), 3, label="a lopsided tree")
```

Test the simplest case, the worked example and an awkward case. Temporaries in a check
cell start with `_` (`_lop`), which keeps them private to that cell: a name can be
defined in only one cell of a lesson.

## Python: against a reference implementation

When the answer is an algorithm, compare it with one you write in the check cell, on
inputs the learner hasn't seen:

```python {check=softmax hide=code}
import numpy as np
_rng = np.random.default_rng(7)
for _k in range(3):
    _z = _rng.normal(size=5) * 10
    _ref = np.exp(_z - _z.max()) / np.exp(_z - _z.max()).sum()
    th.check(np.allclose(my_softmax(_z), _ref), label=f"random scores, try {_k + 1}")
th.check(np.isfinite(my_softmax(np.array([1000.0, 0.0]))).all(), label="no overflow on large scores")
```

Fixed seeds keep the check the same on every run. A separate claim for a known pitfall
(overflow here) points straight at it.

## Setup the exercise needs

Code blocks inside the exercise prompt are shown, not run. Put data and helpers the
exercise needs in an ordinary cell **before** the exercise:

````markdown
```python
import numpy as np
x = np.array([1, 2, 3, 4, 5, 6])
y = np.array([0, 0, 0, 1, 1, 1])
```

::: exercise {#split title="The best split"}
Using `x` and `y` above, find the threshold `t_best` that separates the classes.
:::
````

## Common problems

| `theorize lessons check` says | Fix |
|---|---|
| a check passes with a wrong answer | The check doesn't use the answer's name, or it tests something the wrong answer also satisfies. |
| the solution doesn't make the exercise done | The solution's first code block isn't the answer cell's code, or a check needs a tolerance (`~=`). |
| a name is defined in two cells | Rename one, or start temporaries with `_`. |
| a claim needs a label | Every claim in a check cell needs one; without it the learner sees the code, answer included. |
| a cell fails as written | Something before the exercises errors; run the lesson in the app and look at the first red cell. |
