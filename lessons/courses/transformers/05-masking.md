---
theorize: 1
---
# Masking and causal attention

A language model like GPT is trained to **predict the next token**: shown "hell", it
should say "o". Training is efficient because one sequence gives a prediction problem at
every position at once: from "h" predict "e", from "he" predict "l", from "hel" predict
"l", and so on, all in a single pass. But that only works if position $i$ **cannot see**
positions after $i$. Otherwise the answer is right there and the model learns to copy it.

Attention as built in lesson 4 lets every token look at every other. This lesson adds a
**mask** that blocks the future.

## Blocking the future with $-\infty$

We want $A_{ij} = 0$ whenever $j > i$ (token $i$ may only attend to itself and earlier
tokens), and each row of $A$ should still add up to 1 over the tokens it may see. The
trick: add $-\infty$ to the forbidden scores *before* the softmax. Since
$e^{-\infty} = 0$, those weights vanish, and the softmax renormalises the rest by
itself.

$$M_{ij} = \begin{cases} 0 & j \le i \\ -\infty & j > i \end{cases}, \qquad
A = \operatorname{softmax}\!\left(\frac{QK^\top}{\sqrt{d_k}} + M\right).$$

```python
import numpy as np

def softmax_rows(S):
    e = np.exp(S - S.max(axis=-1, keepdims=True))
    return e / e.sum(axis=-1, keepdims=True)

def causal_mask(n):
    return np.triu(np.full((n, n), -np.inf), k=1)   # -inf strictly above the diagonal, 0 elsewhere

M4 = causal_mask(4)
print(M4)
th.check(np.all(M4[np.tril_indices(4)] == 0), "on and below the diagonal: 0 (allowed)")
th.check(np.all(np.isneginf(M4[np.triu_indices(4, k=1)])), "above the diagonal: −∞ (blocked)")
th.check(np.exp(-np.inf) == 0, "e^(−∞) = 0")
```

The diagonal itself stays: a token may attend to itself. And the first row has only one
allowed entry, so token 0 always attends 100% to itself.

### Equal scores give a running average

If every score is the same, say 0, then row $i$ of the masked softmax spreads its weight
evenly over the $i + 1$ allowed tokens: $A_{ij} = \frac{1}{i+1}$ for $j \le i$. So the
output at position $i$ is the **mean of the values so far**, $o_i = \frac{1}{i+1}\sum_{j \le
i} v_j$. A causal attention layer can compute running statistics of the sequence.

```python
A_flat = softmax_rows(np.zeros((4, 4)) + causal_mask(4))
print(np.round(A_flat, 3))
th.check(np.allclose(A_flat[2], [1/3, 1/3, 1/3, 0]), "row 2: a third each on tokens 0, 1, 2")
v = np.array([[3.0], [5.0], [1.0], [7.0]])
th.check(np.allclose(A_flat @ v, [[3], [4], [3], [4]]), "the outputs are the running means 3, 4, 3, 4")
th.check(np.allclose(A_flat, np.tril(np.ones((4, 4))) / np.arange(1, 5)[:, None]), "A_ij = 1/(i+1) on and below the diagonal")
```

Of the $n^2$ pairs $(i, j)$, causal attention keeps the $n(n+1)/2$ with $j \le i$:

```python
th.check(np.count_nonzero(A_flat) == 4 * 5 // 2, "4·5/2 = 10 allowed pairs out of 16")
```

## The future really can't leak

The point of the mask is that output $i$ depends only on tokens $0, \dots, i$. Test it:
change the last two tokens completely and the first two outputs don't move.

```python
rng = np.random.default_rng(0)
n, d, dk = 4, 6, 3
X = rng.standard_normal((n, d))
WQ, WK, WV = (rng.standard_normal((d, dk)) for _ in range(3))

def causal_attention(X, WQ, WK, WV):
    Q, K, V = X @ WQ, X @ WK, X @ WV
    A = softmax_rows(Q @ K.T / np.sqrt(K.shape[1]) + causal_mask(len(X)))
    return A @ V, A

O, A = causal_attention(X, WQ, WK, WV)
X_changed = X.copy()
X_changed[2:] = rng.standard_normal((2, d))      # rewrite tokens 2 and 3
O_changed, _ = causal_attention(X_changed, WQ, WK, WV)
th.check(np.allclose(O[:2], O_changed[:2]), "outputs 0 and 1 ignore tokens 2 and 3")
th.check(not np.allclose(O[2:], O_changed[2:]), "outputs 2 and 3 do change")
th.check(np.allclose(np.triu(A, k=1), 0), "A is lower triangular")
th.check(np.allclose(O[0], (X @ WV)[0]), "output 0 is exactly token 0's value")
```

::: view {of="A" kind="matrix" height=260}
:::

## A slider: a bias towards recent tokens

Masks are one way of putting a fixed pattern into the scores; biases are another. Some
models (ALiBi) add $-m\,(i - j)$ to the score of query $i$ against key $j$: the further back
a token is, the bigger the penalty. Here the content scores are all 0, so only the bias
and the mask count. Drag `m`: at $m = 0$ it's the running average above; as $m$ grows,
each token attends more and more to itself and its nearest neighbours.

```python
m = th.param("m", 0.5, 0.0, 5.0)
N = 8
i_idx, j_idx = np.indices((N, N))
A_recent = softmax_rows(-float(m) * (i_idx - j_idx) + causal_mask(N))
```

::: view {of="A_recent" kind="matrix" height=320}
:::

```python
_A0 = softmax_rows(0.0 * (i_idx - j_idx) + causal_mask(N))
_A9 = softmax_rows(-20.0 * (i_idx - j_idx) + causal_mask(N))
th.check(np.allclose(_A0[N - 1], 1 / N), "m = 0: the last row is a plain average")
th.check(np.allclose(_A9, np.eye(N), atol=1e-6), "m large: every token attends only to itself")
```

## Padding masks

To train on many sequences at once they are stacked into one array, so they must have
the same length; short ones get filled up with a **padding** token. Padding isn't real
text, so no token should attend to it: put $-\infty$ in the padding tokens' *columns*.

There's a trap. If a whole row is $-\infty$, as happens for a query that may see nothing
at all, the softmax is $0/0$, which is `nan`. Real code masks so that every row keeps at
least one allowed entry (the causal mask always keeps the diagonal) and ignores the
outputs at padding positions.

```python
with np.errstate(invalid="ignore"):
    bad = softmax_rows(np.full((1, 3), -np.inf))
th.check(np.all(np.isnan(bad)), "a row with nothing allowed gives nan")
```

::: exercise {#mask title="Build a mask"}
Build the causal mask for $n = 5$ **without** using `causal_mask`: a $5 \times 5$ array
with $0$ where $j \le i$ and `-np.inf` where $j > i$. Store it as `mask5`.
:::

```python {answer=mask}
mask5 = ???
```

```python {check=mask hide=code}
_i, _j = np.indices((5, 5))
th.check(np.shape(mask5) == (5, 5), "mask5 is 5 × 5")
th.check(np.all(np.asarray(mask5)[_j <= _i] == 0), "0 on and below the diagonal")
th.check(np.all(np.isneginf(np.asarray(mask5)[_j > _i])), "−∞ above the diagonal")
```

::: hint
`np.triu(B, k=1)` keeps the entries of `B` strictly above the diagonal and puts 0
everywhere else. Apply it to a matrix full of `-np.inf` (`np.full`).
:::

::: solution
Fill a $5 \times 5$ matrix with $-\infty$ and keep only the part strictly above the
diagonal; `np.triu` sets the rest to 0.

```python
mask5 = np.triu(np.full((5, 5), -np.inf), k=1)
```
:::

::: exercise {#row3 title="A row by hand"}
For $n = 5$ with all scores equal, what is row 3 of the causal attention matrix (rows and
columns counted from 0)? Store the five weights as `row3`.
:::

```python {answer=row3}
row3 = ???
```

```python {check=row3 hide=code}
th.check(np.allclose(np.asarray(row3, dtype=float), softmax_rows(np.zeros((5, 5)) + causal_mask(5))[3]), "row3 is row 3 of the causal attention matrix")
```

::: hint
Row 3 may see columns 0, 1, 2 and 3. Equal scores mean equal weights.
:::

::: solution
Four allowed tokens with equal scores, so $\tfrac14$ each, and 0 for the blocked column 4:
$(\tfrac14, \tfrac14, \tfrac14, \tfrac14, 0)$.

```python
row3 = (1/4, 1/4, 1/4, 1/4, 0)
```
:::

Queries, keys and values for 5 tokens, for the next exercise:

```python
r5 = np.random.default_rng(5)
Q5, K5, V5 = r5.standard_normal((5, 2)), r5.standard_normal((5, 2)), r5.standard_normal((5, 3))
```

::: exercise {#apply title="Causal attention, by hand"}
For the queries `Q5`, keys `K5` and values `V5` above, compute the causal attention output $\operatorname{softmax}(Q K^\top/\sqrt{d_k} + M) V$
(with $d_k = 2$) and store it as `O5`. Use `softmax_rows` and `causal_mask` if you like.
:::

```python {answer=apply}
O5 = ???
```

```python {check=apply hide=code}
_S = Q5 @ K5.T / np.sqrt(2)
_ref5 = np.array([softmax_rows(_S[i, : i + 1]) @ V5[: i + 1] for i in range(5)])
th.check(np.shape(O5) == (5, 3), "O5 has one row per token and d_v = 3 columns")
th.check(np.allclose(O5, _ref5), "O5 is causal attention of Q5, K5, V5")
```

::: hint
Scores, scale, add the mask, softmax each row, multiply by the values. Check yourself:
row 0 of your answer should equal `V5[0]`.
:::

::: solution
```python
O5 = softmax_rows(Q5 @ K5.T / np.sqrt(2) + causal_mask(5)) @ V5
```

Row 0 is exactly `V5[0]`, since token 0 can see only itself.
:::

Scores for four tokens, the last of which is padding:

```python
S_pad = np.array([[1.0, 0.0, 2.0, 5.0],
                  [0.5, 0.5, 0.0, 5.0],
                  [2.0, 1.0, 0.0, 5.0],
                  [0.0, 0.0, 0.0, 5.0]])
```

::: exercise {#padding title="Ignoring padding"}
Four tokens, not causal, but token 3 is padding. With the scores `S_pad` above, compute
the attention matrix in which **no query attends to token 3**, every row still summing
to 1. Store it as `A_pad`.
:::

```python {answer=padding}
A_pad = ???
```

```python {check=padding hide=code}
_refp = np.zeros((4, 4)); _refp[:, :3] = softmax_rows(S_pad[:, :3])
th.check(np.shape(A_pad) == (4, 4), "A_pad is 4 × 4")
th.check(np.allclose(np.asarray(A_pad)[:, 3], 0), "nobody attends to the padding token")
th.check(np.allclose(A_pad, _refp), "the other weights are the softmax over the real tokens")
```

::: hint
Make a mask that is $-\infty$ in **column** 3 and 0 elsewhere, and add it to `S_pad`
before the softmax. Notice that the padding's big score of 5 doesn't matter at all.
:::

::: solution
A padding mask blocks columns (keys), not rows: every query, including the padding token's
own query, simply can't see token 3. Its scores of 5 would otherwise have taken most of
the weight.

```python
pad_mask = np.array([0.0, 0.0, 0.0, -np.inf])   # broadcasts across every row
A_pad = softmax_rows(S_pad + pad_mask)
```
:::

Some random scores for the last exercise:

```python
S_r = np.random.default_rng(7).standard_normal((4, 4))
```

::: exercise {#renorm title="Masking without infinity"}
Here's another way to mask that never uses $-\infty$: compute $e^{S}$, multiply it
entry by entry by the lower-triangular matrix of ones $L$ (zeroing the future), then
divide each row by its sum. For the scores `S_r` above, compute $A$ this way and store it
as `A_renorm`. Then explain why it equals `softmax_rows(S_r + causal_mask(4))`.
:::

```python {answer=renorm}
A_renorm = ???
```

```python {check=renorm hide=code}
th.check(np.shape(A_renorm) == (4, 4), "A_renorm is 4 × 4")
th.check(np.allclose(A_renorm, softmax_rows(S_r + causal_mask(4))), "zero-then-renormalise equals the −∞ mask")
```

::: hint
`np.tril(np.ones((4, 4)))` is $L$; `*` multiplies entry by entry; `.sum(axis=1,
keepdims=True)` gives row sums you can divide by.
:::

::: hint
In the softmax of $S + M$, what does the numerator $e^{S_{ij} + M_{ij}}$ equal when $M_{ij}
= 0$? When $M_{ij} = -\infty$?
:::

::: solution
$e^{S_{ij} + M_{ij}} = e^{S_{ij}} e^{M_{ij}}$, and $e^{M_{ij}}$ is 1 where allowed and 0
where blocked: exactly $L_{ij}$. So the softmax's numerator is $L \odot e^{S}$ and its
denominator is that row's sum. Both methods are the same formula. Zeroing the weights
*after* an ordinary softmax and not renormalising would be wrong: the rows would sum to
less than 1.

```python
L = np.tril(np.ones((4, 4)))
W_r = np.exp(S_r) * L
A_renorm = W_r / W_r.sum(axis=1, keepdims=True)
```
:::
