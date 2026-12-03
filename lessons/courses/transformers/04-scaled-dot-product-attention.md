---
theorize: 1
---
# Scaled dot-product attention

Lesson 2 had one query looking at a few keys. In a transformer **every token** asks a
question of **every token** at the same time, and the whole thing is three matrix
products and a softmax:

$$\operatorname{Attention}(Q, K, V) = \operatorname{softmax}\!\left(\frac{Q K^\top}{\sqrt{d_k}}\right) V .$$

This lesson builds that formula piece by piece, first with loops so every number is
visible, then with matrices, and explains the $\sqrt{d_k}$.

## Queries, keys and values come from the tokens

Start with a sequence of $n$ token vectors, stacked as the rows of an $n \times d$
matrix $X$ (row $i$ is token $i$'s embedding). Each token plays three roles, and each role
gets its own learned matrix:

- **query** $q_i = x_i W_Q$: what token $i$ is looking for,
- **key** $k_i = x_i W_K$: what token $i$ offers to be found by,
- **value** $v_i = x_i W_V$: what token $i$ hands over if it's chosen.

$W_Q$ and $W_K$ are $d \times d_k$ and $W_V$ is $d \times d_v$. Doing all the rows at once
is one matrix product each: $Q = X W_Q$, $K = X W_K$, $V = X W_V$. (Recall that a row
vector times a matrix gives a row vector; $XW$ does that to every row of $X$.)

A small example with $n = 4$ tokens, $d = 3$ and $d_k = d_v = 2$:

```python
import numpy as np

X = np.array([[1.0, 0.0, 1.0],
              [0.0, 2.0, 0.0],
              [1.0, 1.0, 0.0],
              [0.0, 1.0, 1.0]])
WQ = np.array([[1.0, 0.0], [0.0, 1.0], [1.0, 1.0]])
WK = np.array([[1.0, 1.0], [0.0, 1.0], [1.0, 0.0]])
WV = np.array([[1.0, 0.0], [0.0, 1.0], [1.0, -1.0]])

Q, K, V = X @ WQ, X @ WK, X @ WV
print("Q =\n", Q, "\nK =\n", K, "\nV =\n", V)
th.check(Q.shape == (4, 2) and K.shape == (4, 2) and V.shape == (4, 2), "one query, key and value row per token")
th.check(np.allclose(Q[0], X[0] @ WQ), "row 0 of Q is token 0's query")
th.check(np.allclose(Q[0], [2, 1]), "q₀ = (1,0,1) W_Q = (2, 1)")
```

## Every query against every key

The score of query $i$ against key $j$ is $q_i \cdot k_j$. Collect them in an $n \times n$
matrix $S$ with $S_{ij} = q_i \cdot k_j$. Row $i$ holds token $i$'s scores for everyone.
That's exactly the matrix product $S = Q K^\top$: entry $(i, j)$ of a product is row $i$ of
the first factor dotted with column $j$ of the second, and column $j$ of $K^\top$ is $k_j$.

By hand: $q_0 = (2, 1)$ and $k_1 = (0, 2)$, so $S_{01} = 2 \cdot 0 + 1 \cdot 2 = 2$.

```python
S_loop = np.zeros((4, 4))
for i in range(4):
    for j in range(4):
        S_loop[i, j] = Q[i] @ K[j]

S = Q @ K.T
print(S)
th.check(np.allclose(S, S_loop), "Q Kᵀ is the table of all q_i · k_j")
th.check(S[0, 1] == 2, "S₀₁ = q₀ · k₁ = 2")
```

Note $S$ isn't symmetric: how much token $i$ wants token $j$ needn't equal how much $j$ wants $i$,
because queries and keys are made by different matrices.

```python
th.check(not np.allclose(S, S.T), "S is not symmetric (W_Q ≠ W_K)")
```

## Softmax along each row, then average the values

Each row of scores becomes a row of weights by softmax (lesson 2), giving the
**attention matrix** $A$: row $i$ is how token $i$ divides its attention, so every row is
positive and sums to 1. Token $i$'s output is the weighted average of the value rows,
$o_i = \sum_j A_{ij} v_j$, and for all tokens at once that's $O = A V$.

```python
def softmax_rows(S):
    """Softmax of each row of S, safely (subtract each row's max)."""
    e = np.exp(S - S.max(axis=-1, keepdims=True))
    return e / e.sum(axis=-1, keepdims=True)

def attention(Q, K, V):
    dk = Q.shape[-1]
    A = softmax_rows(Q @ K.T / np.sqrt(dk))
    return A @ V, A

O, A = attention(Q, K, V)
print(np.round(A, 3))
th.check(np.allclose(A.sum(axis=1), 1), "every row of A adds up to 1")
th.check(np.all(A > 0), "every weight is positive")

O_loop = np.array([sum(A[i, j] * V[j] for j in range(4)) for i in range(4)])
th.check(np.allclose(O, O_loop), "row i of A V is Σⱼ A_ij v_j")
```

::: view {of="A" kind="matrix" height=280}
:::

Row $i$, column $j$ is how much token $i$ attends to token $j$.

## Why divide by $\sqrt{d_k}$?

The formula divides the scores by $\sqrt{d_k}$ before the softmax. Here's why. Suppose,
as at the start of training, the entries of $q$ and $k$ are independent with mean 0 and
variance 1. Then each product $q_m k_m$ has mean 0 and variance 1, and the score
$q \cdot k = \sum_{m=1}^{d_k} q_m k_m$ is a sum of $d_k$ independent such terms, so

$$\operatorname{Var}(q \cdot k) = d_k, \qquad \text{standard deviation} = \sqrt{d_k}.$$

Real models use $d_k = 64$ or more, so raw scores are spread over a range of $\pm 8$ or so,
and softmax of numbers that far apart is nearly one-hot (lesson 2: small temperature).
Dividing by $\sqrt{d_k}$ brings the variance back to 1, whatever $d_k$ is.

```python
rng = np.random.default_rng(0)
d = 64
qs = rng.standard_normal((5000, d))
ks = rng.standard_normal((5000, d))
dots = (qs * ks).sum(axis=1)          # 5000 independent q·k
print(f"variance of q·k: {dots.var():.1f}   after dividing by √d: {(dots / np.sqrt(d)).var():.3f}")
th.check.approx(dots.var(), d, tol=0.1, label="Var(q·k) ≈ d_k")
th.check.approx((dots / np.sqrt(d)).var(), 1.0, tol=0.1, label="Var(q·k/√d_k) ≈ 1")
```

What a saturated softmax does: average the largest weight over many random rows of 8
scores. Unscaled, one key typically takes almost everything; scaled, the weight is shared.

```python
Qr = rng.standard_normal((2000, d))
Kr = rng.standard_normal((2000, 8, d))
raw = np.einsum("nd,nkd->nk", Qr, Kr)       # 2000 rows of 8 scores
top_raw = softmax_rows(raw).max(axis=1).mean()
top_scaled = softmax_rows(raw / np.sqrt(d)).max(axis=1).mean()
print(f"mean largest weight: unscaled {top_raw:.2f}, scaled {top_scaled:.2f}")
th.check(top_raw > 0.8, "unscaled: one key usually takes over 80%")
th.check(top_scaled < 0.5, "scaled: the attention is spread out")
```

Saturation matters for learning. The derivative of softmax is
$\partial p_i / \partial z_j = p_i(\delta_{ij} - p_j)$, the matrix
$J = \operatorname{diag}(p) - p p^\top$. When $p$ is nearly one-hot every entry of $J$ is
nearly 0, so almost no gradient flows back through the scores and $W_Q$, $W_K$ stop
learning.

```python
def softmax_jacobian(p):
    return np.diag(p) - np.outer(p, p)

p_sat = softmax_rows(np.array([8.0, 0.0, -3.0, 1.0]))
p_ok = softmax_rows(np.array([8.0, 0.0, -3.0, 1.0]) / 8)
print(f"|J| saturated {np.linalg.norm(softmax_jacobian(p_sat)):.4f}, scaled {np.linalg.norm(softmax_jacobian(p_ok)):.4f}")
th.check(np.linalg.norm(softmax_jacobian(p_sat)) < 0.01, "a saturated softmax passes back almost no gradient")
th.check(np.linalg.norm(softmax_jacobian(p_ok)) > 0.3, "a spread-out softmax passes back plenty")
```

Try it: drag `dk`. Six random tokens get random queries and keys of length `dk`. The left
view divides by $\sqrt{d_k}$, the right one doesn't. As `dk` grows the unscaled pattern
turns into hard one-hot rows; the scaled one stays soft.

```python
dk = th.param("dk", 64, 1, 512, int=True)
r = np.random.default_rng(1)
Qd, Kd = r.standard_normal((6, int(dk))), r.standard_normal((6, int(dk)))
A_scaled = softmax_rows(Qd @ Kd.T / np.sqrt(int(dk)))
A_unscaled = softmax_rows(Qd @ Kd.T)
```

::: view {of="A_scaled" kind="matrix" height=280}
:::

::: view {of="A_unscaled" kind="matrix" height=280}
:::

## Self-attention in one function

Putting it together: from the token matrix $X$ to the outputs, with the projection
matrices as the learned parameters. Each output row is a mixture of all the tokens'
values, so after this layer every token "knows about" the others.

```python
def self_attention(X, WQ, WK, WV):
    return attention(X @ WQ, X @ WK, X @ WV)[0]

O2 = self_attention(X, WQ, WK, WV)
th.check(np.allclose(O2, O), "self_attention(X) = softmax(QKᵀ/√d_k) V with Q, K, V from X")
th.check(O2.shape == (4, 2), "one output row per token, of length d_v")
```

::: exercise {#shapes title="Shapes"}
A sentence of $n = 5$ tokens has embeddings of width $d = 8$, and $d_k = d_v = 4$. What
are the shapes of $Q$, of the score matrix $S = QK^\top$, and of the output $O = AV$? Store
them as tuples `shape_Q`, `shape_S`, `shape_O`, e.g. `(5, 8)`.
:::

```python {answer=shapes}
shape_Q, shape_S, shape_O = ???
```

```python {check=shapes hide=code}
_X = np.zeros((5, 8)); _W = np.zeros((8, 4))
_Q = _X @ _W
th.check(tuple(shape_Q) == _Q.shape, "Q has one row per token, d_k columns")
th.check(tuple(shape_S) == (_Q @ _Q.T).shape, "S is n × n: every token against every token")
th.check(tuple(shape_O) == ((_Q @ _Q.T) @ (_X @ _W)).shape, "O has one row per token, d_v columns")
```

::: hint
$Q = XW_Q$ is $(5 \times 8)(8 \times 4)$. $QK^\top$ is $(5 \times 4)(4 \times 5)$.
:::

::: solution
$Q$ is $5 \times 4$; $S = QK^\top$ is $5 \times 5$ (it doesn't depend on $d$ or $d_k$ at
all, only on the length of the sentence: this is why long contexts are expensive);
$O = AV$ is $(5 \times 5)(5 \times 4) = 5 \times 4$.

```python
shape_Q, shape_S, shape_O = (5, 4), (5, 5), (5, 4)
```
:::

::: exercise {#score title="One scaled score"}
In the worked example, compute the **scaled** score of query 2 against key 3,
$q_2 \cdot k_3 / \sqrt{d_k}$, from the rows of `Q` and `K` (counting from 0). Store it as
`s23`.
:::

```python {answer=score}
s23 = ???
```

```python {check=score hide=code}
th.check.approx(s23, (Q[2] @ K[3]) / np.sqrt(2), label="s23 = q₂·k₃ / √2")
```

::: hint
$q_2 = (1, 1)$ and $k_3 = (1, 1)$, and $d_k = 2$.
:::

::: solution
$q_2 \cdot k_3 = 1 + 1 = 2$, and $2/\sqrt2 = \sqrt2 \approx 1.414$.

```python
s23 = Q[2] @ K[3] / np.sqrt(2)
```
:::

::: exercise {#variance title="Variance of a score"}
Suppose the entries of $q$ are independent with mean 0 and standard deviation 2, and those
of $k$ are independent (of each other and of $q$) with mean 0 and standard deviation 0.5.
With $d_k = 64$, what is $\operatorname{Var}(q \cdot k)$? Store the exact number as
`var_qk`.
:::

```python {answer=variance}
var_qk = ???
```

```python {check=variance hide=code}
th.check.approx(var_qk, 64 * 2**2 * 0.5**2, label="var_qk = d_k σ_q² σ_k²")
_r = np.random.default_rng(3)
_sim = ((2 * _r.standard_normal((20000, 64))) * (0.5 * _r.standard_normal((20000, 64)))).sum(axis=1).var()
th.check.approx(_sim, var_qk, tol=0.05, label="a simulation agrees with var_qk")
```

::: hint
For independent $a$, $b$ with mean 0, $\operatorname{Var}(ab) = E[a^2 b^2] = E[a^2]E[b^2]
= \sigma_a^2 \sigma_b^2$. Variances of independent terms add.
:::

::: solution
Each term $q_m k_m$ has variance $\sigma_q^2 \sigma_k^2 = 4 \cdot 0.25 = 1$, and there are
64 independent terms, so the variance is $64$. The two scales cancel here, but in general
the variance is $d_k \sigma_q^2 \sigma_k^2$: dividing by $\sqrt{d_k}$ only removes the $d_k$,
which is why models also keep $q$ and $k$ at a sensible scale (lesson 7's layer norm).

```python
var_qk = 64 * 2**2 * 0.5**2
```
:::

::: exercise {#jacobian title="The softmax Jacobian"}
For $z = (1, 2, 3)$ and $p = \operatorname{softmax}(z)$, build the $3 \times 3$ matrix
of derivatives $J_{ij} = \partial p_i / \partial z_j$ **from the formula**
$p_i(\delta_{ij} - p_j)$ (not with `softmax_jacobian`). Store it as `J`.
:::

```python {answer=jacobian}
J = ???
```

```python {check=jacobian hide=code}
_z = np.array([1.0, 2.0, 3.0]); _h = 1e-6
_fd = np.column_stack([(softmax_rows(_z + _h * np.eye(3)[j]) - softmax_rows(_z - _h * np.eye(3)[j])) / (2 * _h) for j in range(3)])
th.check(np.shape(J) == (3, 3), "J is 3 × 3")
th.check(np.allclose(J, _fd, atol=1e-7), "J matches finite differences")
```

::: hint
$\delta_{ij}$ is 1 when $i = j$ and 0 otherwise, so the formula is
$\operatorname{diag}(p) - p\,p^\top$. Build it with `np.diag` and `np.outer`, or with two
loops.
:::

::: hint
Before you check: what do the rows of $J$ add up to? Why must they?
:::

::: solution
$J = \operatorname{diag}(p) - p p^\top$. Each row and column sums to 0: the weights always
sum to 1, so nudging the scores can only move weight around, never create it.

```python
p = softmax_rows(np.array([1.0, 2.0, 3.0]))
J = np.array([[p[i] * ((1 if i == j else 0) - p[j]) for j in range(3)] for i in range(3)])
```
:::

::: exercise {#perm title="Attention doesn't see order"}
Shuffle the tokens of the worked example with `perm = [2, 0, 3, 1]`: the new sequence is
`X[perm]`. Compute the self-attention output of the shuffled sequence (same `WQ`, `WK`,
`WV`) and store it as `O_perm`. Then compare it with `O` and work out the rule.
:::

```python {answer=perm}
O_perm = ???
```

```python {check=perm hide=code}
th.check(np.shape(O_perm) == (4, 2), "O_perm has one row per token")
th.check(np.allclose(O_perm, self_attention(X[[2, 0, 3, 1]], WQ, WK, WV)), "O_perm is the attention output of the shuffled tokens")
th.check(np.allclose(O_perm, O[[2, 0, 3, 1]]), "and it is O shuffled the same way")
```

::: hint
`self_attention(X[perm], WQ, WK, WV)`. Then print `O[perm]` beside it.
:::

::: solution
`O_perm` equals `O[perm]`: shuffling the input just shuffles the output in the same way
(attention is **permutation-equivariant**). With a permutation matrix $P$: $(PX)W = P(XW)$,
the scores become $P S P^\top$, softmax of each row commutes with reordering, so
$A \mapsto P A P^\top$, and the output is $P A P^\top P V = P A V$ because $P^\top P = I$.

So as far as attention is concerned, "dog bites man" and "man bites dog" are the same
bag of words. Lesson 6 fixes that with positional encodings.

```python
perm = [2, 0, 3, 1]
O_perm = self_attention(X[perm], WQ, WK, WV)
```
:::
