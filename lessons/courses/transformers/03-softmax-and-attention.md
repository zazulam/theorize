---
theorize: 1
---
# Softmax and attention as a weighted average

Attention answers one question for one token: *of all the other tokens, which ones
should I listen to, and how much?* The answer is a list of weights, one per token,
positive and adding up to 1, and the result is a **weighted average** of what those tokens
have to say. Softmax is the function that makes the weights. This lesson takes one query
at a time; lesson 4 does all of them at once with matrices.

## Softmax, again

Softmax turns any list of numbers (**scores**, or logits) $z_1, \dots, z_n$ into
probabilities:

$$\operatorname{softmax}(z)_i = \frac{e^{z_i}}{\sum_{j=1}^n e^{z_j}}.$$

Every $e^{z_i}$ is positive, and dividing by their sum makes them add up to 1. Bigger
scores get bigger shares, and because of the exponential, a score that is bigger by 1 gets
$e \approx 2.7$ times the share.

```python
import numpy as np

def softmax(z):
    z = np.asarray(z, dtype=float)
    e = np.exp(z - z.max())          # see "a constant doesn't matter" below
    return e / e.sum()

p = softmax([1.0, 2.0, 3.0])
print(p)
th.check(np.all(p > 0), "every weight is positive")
th.check.approx(p.sum(), 1.0, label="the weights add up to 1")
th.check.approx(p[2] / p[1], np.e, label="one more unit of score = e times the weight")
```

### A constant doesn't matter

Adding the same number $c$ to every score multiplies every $e^{z_i}$ by $e^c$, top and
bottom, so nothing changes: $\operatorname{softmax}(z + c) = \operatorname{softmax}(z)$.
That's why the code subtracts the largest score first. It doesn't change the answer, but
it keeps $e^{z}$ from overflowing: $e^{1000}$ is too big for a float.

```python
z = np.array([1000.0, 1001.0])
with np.errstate(over="ignore", invalid="ignore"):
    naive = np.exp(z) / np.exp(z).sum()
print("naive:", naive, " stable:", softmax(z))
th.check(np.all(np.isnan(naive)), "the naive formula gives inf/inf = nan")
th.check(np.allclose(softmax(z), softmax(z - 1000)), "softmax(z + c) = softmax(z)")
th.check.approx(softmax(z)[1], np.e / (1 + np.e), label="softmax(1000, 1001) = softmax(0, 1)")
```

## Temperature

Dividing the scores by a **temperature** $\tau > 0$ before the softmax controls how
peaked the weights are. Small $\tau$ stretches the differences, so the biggest score takes
almost everything (softmax becomes "hard max"). Large $\tau$ squashes the differences, so
the weights flatten out towards $1/n$ each.

Drag `tau` and watch the four weights for the scores $(2, 1, 0.5, -1)$:

```python
tau = th.param("tau", 1.0, 0.05, 20.0, log=True)
scores = np.array([2.0, 1.0, 0.5, -1.0])
weights = softmax(scores / float(tau)).reshape(1, -1)   # a 1 × 4 row, to show as a matrix
print(np.round(weights, 3))
```

::: view {of="weights" kind="matrix" height=160}
:::

The two ends, checked at fixed temperatures so they don't depend on the slider:

```python
th.check(softmax(scores / 0.01)[0] > 0.999, "τ → 0: all the weight on the largest score")
th.check(np.allclose(softmax(scores / 1000), 0.25, atol=1e-3), "τ → ∞: every weight → 1/4")
th.check(np.allclose(softmax(scores / 1.0), softmax(scores)), "τ = 1 is plain softmax")
```

## Attention for one query

Now the idea. Think of a dictionary: you look up a **key** and get back its **value**.
Exact lookup returns the value of the one key that matches. *Soft* lookup compares your
**query** $q$ with every key $k_i$, turns the match scores into weights, and returns a
blend of all the values:

$$s_i = q \cdot k_i, \qquad w = \operatorname{softmax}(s), \qquad
\text{output} = \sum_i w_i\, v_i .$$

The dot product is the similarity of lesson 1: a key that points the same way as the
query scores high and gets most of the weight.

### Worked example

Three keys in the plane, each with a value (also a vector in the plane), and the query
$q = (1, 0)$:

| $i$ | key $k_i$ | value $v_i$ | score $q\cdot k_i$ |
|---|---|---|---|
| 1 | $(1, 0)$ | $(10, 0)$ | $1$ |
| 2 | $(0, 1)$ | $(0, 10)$ | $0$ |
| 3 | $(-1, 0)$ | $(5, 5)$ | $-1$ |

The weights are $e^1, e^0, e^{-1}$ divided by their sum $e + 1 + e^{-1} \approx 4.086$,
that is about $(0.665, 0.245, 0.090)$. The output is
$0.665\,(10, 0) + 0.245\,(0, 10) + 0.090\,(5, 5) \approx (7.10, 2.90)$: mostly the first
value, as the query asked.

```python
q = np.array([1.0, 0.0])
K = np.array([[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]])    # one key per row
Vals = np.array([[10.0, 0.0], [0.0, 10.0], [5.0, 5.0]])  # one value per row

s = np.array([q @ k for k in K])          # one score per key
w = softmax(s)
out = sum(w[i] * Vals[i] for i in range(3))
print("scores", s, " weights", np.round(w, 3), " output", np.round(out, 3))

total = np.e + 1 + 1 / np.e
th.check(np.allclose(w, [np.e / total, 1 / total, 1 / (np.e * total)]), "weights are e¹, e⁰, e⁻¹ over their sum")
th.check(np.allclose(out, [10 * w[0] + 5 * w[2], 10 * w[1] + 5 * w[2]]), "the output is the weighted sum of values")
```

The same thing without loops: the scores are $K q$ (each row of $K$ dotted with $q$) and
the weighted sum is $w^\top V$ (the weights times the rows of $V$).

```python
th.check(np.allclose(K @ q, s), "all the scores at once: K q")
th.check(np.allclose(softmax(K @ q) @ Vals, out), "the output at once: softmax(K q)ᵀ V")
```

### It's an average

Because the weights are positive and sum to 1, the output is an **average** of the values
(a convex combination): it lies inside the triangle the values make, and each coordinate
is between the smallest and largest value's coordinate. Attention can blend what it
finds, but never extrapolate beyond it.

```python
th.check(np.all(Vals.min(axis=0) <= out) and np.all(out <= Vals.max(axis=0)), "each coordinate of the output is between the values' extremes")
```

### Temperature again, on attention

Here is the same lookup with a temperature, $\operatorname{softmax}(K q / \tau)$. Turn
`temp` down and the output snaps to the first value $(10, 0)$ (a hard lookup); turn it up
and it drifts to the plain mean of the three values, $(5, 5)$.

```python
temp = th.param("temp", 1.0, 0.05, 20.0, log=True)
w_t = softmax(K @ q / float(temp))
attn_out = (w_t @ Vals).reshape(1, -1)
print("weights", np.round(w_t, 3), " output", np.round(attn_out, 3))
```

::: view {of="attn_out" kind="matrix" height=140}
:::

```python
th.check(np.allclose(softmax(K @ q / 0.01) @ Vals, [10, 0], atol=1e-6), "cold: the output is the best key's value")
th.check(np.allclose(softmax(K @ q / 1e6) @ Vals, Vals.mean(axis=0), atol=1e-4), "hot: the output is the mean of the values")
```

::: exercise {#exact title="A softmax by hand"}
Compute $\operatorname{softmax}(0, \ln 2, \ln 3)$ **exactly**, without calling `softmax`:
work out the three fractions on paper and store them as a tuple `p3`.
:::

```python {answer=exact}
p3 = ???
```

```python {check=exact hide=code}
th.check(np.allclose(np.asarray(p3, dtype=float), softmax([0, np.log(2), np.log(3)])), "p3 = softmax(0, ln 2, ln 3)")
```

::: hint
$e^0 = 1$, $e^{\ln 2} = 2$, $e^{\ln 3} = 3$. Now divide each by the total.
:::

::: solution
The exponentials are $1, 2, 3$, which add up to $6$, so the weights are
$\tfrac16, \tfrac26, \tfrac36$.

```python
p3 = (1/6, 2/6, 3/6)
```
:::

::: exercise {#stable title="A safe softmax"}
Write your own softmax function that works even for huge scores, and store it as
`my_softmax`: for example `my_softmax(np.array([1000, 1000, 1000 + np.log(2)]))` must be
$(0.25, 0.25, 0.5)$ with no `nan`. (Replace the whole line with a `def my_softmax(z):`,
or keep it and use a `lambda`.)
:::

```python {answer=stable}
my_softmax = ???
```

```python {check=stable hide=code}
_big = my_softmax(np.array([1000.0, 1000.0, 1000.0 + np.log(2)]))
th.check(np.allclose(_big, [0.25, 0.25, 0.5]), "huge scores: (0.25, 0.25, 0.5)")
th.check(np.allclose(my_softmax(np.array([1.0, 2.0, 3.0])), softmax([1.0, 2.0, 3.0])), "ordinary scores: same as softmax")
th.check(np.allclose(my_softmax(np.array([-800.0, -801.0])), softmax([0.0, -1.0])), "hugely negative scores work too")
```

::: hint
Subtracting any constant from every score leaves the softmax unchanged. Which constant
makes the largest exponent exactly $e^0 = 1$?
:::

::: solution
Subtract the maximum: then every exponent is $\le 0$, so $e^{z_i - \max z} \le 1$ never
overflows, and the largest term is exactly 1, so the sum is at least 1 and never zero.

```python
def my_softmax(z):
    z = np.asarray(z, dtype=float)
    e = np.exp(z - z.max())
    return e / e.sum()
```
:::

::: exercise {#onequery title="One query, three keys"}
With the query $q = (0, 2)$ and the keys `K` and values `Vals` of the worked example,
compute the attention output (no temperature). Store it as `o`.
:::

```python {answer=onequery}
o = ???
```

```python {check=onequery hide=code}
_w = np.exp([0.0, 2.0, 0.0]); _w = _w / _w.sum()
th.check(np.shape(o) == (2,), "o is a vector in the plane")
th.check(np.allclose(o, _w @ Vals), "o is the softmax-weighted average of the values")
```

::: hint
The scores are $q \cdot k_i$: $(0, 2, 0)$. Then softmax, then the weighted sum of the rows
of `Vals`.
:::

::: solution
The scores are $(0, 2, 0)$, so the weights are $(1, e^2, 1)/(e^2 + 2) \approx (0.106,
0.787, 0.106)$ and the output is about $(1.60, 8.40)$: mostly the second value, which
belongs to the key pointing along $q$.

```python
o = softmax(K @ np.array([0.0, 2.0])) @ Vals
```
:::

::: exercise {#golden title="A temperature for one half"}
For the scores $(2, 1, 0)$, find the temperature $\tau$ at which the largest weight,
$\operatorname{softmax}((2, 1, 0)/\tau)_1$, is **exactly** $\tfrac12$. Store it as
`tau_half`. (A formula, not a number found by trial and error.)
:::

```python {answer=golden}
tau_half = ???
```

```python {check=golden hide=code}
th.check.approx(softmax(np.array([2.0, 1.0, 0.0]) / tau_half)[0], 0.5, tol=1e-9, label="the top weight is ½ at tau_half")
```

::: hint
Write $u = e^{1/\tau}$. Then the three exponentials are $u^2$, $u$ and $1$.
:::

::: hint
$\dfrac{u^2}{u^2 + u + 1} = \dfrac12$ means $u^2 = u + 1$. You've met this equation
before.
:::

::: solution
With $u = e^{1/\tau}$ the condition is $2u^2 = u^2 + u + 1$, i.e. $u^2 - u - 1 = 0$, whose
positive root is the golden ratio $\varphi = \frac{1 + \sqrt5}{2}$. So $1/\tau = \ln\varphi$
and $\tau = 1/\ln\varphi \approx 2.078$.

```python
tau_half = 1 / np.log((1 + np.sqrt(5)) / 2)
```
:::

::: exercise {#aim title="Aiming a query"}
Choose a query vector `q2` (in the plane) so that the attention weight on the **third**
key of the worked example, $k_3 = (-1, 0)$, is more than $0.95$ (no temperature).
:::

```python {answer=aim}
q2 = ???
```

```python {check=aim hide=code}
th.check(np.shape(q2) == (2,), "q2 is a vector in the plane")
th.check(softmax(K @ np.asarray(q2, dtype=float))[2] > 0.95, "the third key gets more than 95% of the weight")
```

::: hint
Pointing $q$ along $k_3$ makes its score the largest. But with $q = (-1, 0)$ the weights
are only $(e^{-1}, 1, e)/\ldots$. What does making $q$ *longer* do to the scores?
:::

::: solution
Take $q = c\,k_3 = (-c, 0)$. The scores are $(-c, 0, c)$, and the third weight is
$e^c / (e^{-c} + 1 + e^c)$, which tends to 1 as $c$ grows; $c = 4$ already gives about
$0.98$. The length of a query acts like an inverse temperature: in a real model,
learning to make queries and keys longer is how a head learns to attend sharply.

```python
q2 = 4 * K[2]
```
:::
