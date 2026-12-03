---
theorize: 1
---
# Multi-head attention

One attention layer gives each token **one** weighted average of the others. But a word
usually needs several kinds of context at once: the word just before it, the subject of
the sentence, the last time the same name appeared. One softmax row can't point at all of
them sharply. The fix is to run several attentions side by side, each with its own small
$W_Q$, $W_K$, $W_V$, and join their answers. Each one is a **head**.

## The recipe

With model width $d$ and $h$ heads, each head works in a smaller space of width
$d_k = d/h$:

1. head $k$ has its own $W_Q^{(k)}, W_K^{(k)}, W_V^{(k)}$, each $d \times d_k$, and computes
   ordinary scaled attention: $\text{head}_k = \operatorname{softmax}\!\big(Q_k K_k^\top /
   \sqrt{d_k}\big) V_k$, an $n \times d_k$ matrix;
2. the heads' outputs are put side by side (**concatenated**) into an $n \times d$ matrix;
3. a final $d \times d$ matrix $W_O$ mixes them: $O = [\text{head}_1, \dots,
   \text{head}_h]\, W_O$.

## Two heads built by hand

To see heads doing different jobs, let's build two whose job we choose. The sentence is
`a b a c`. Each token's vector is its one-hot token (4 letters) followed by its one-hot
position (4 places), so $d = 8$, and with $h = 2$ heads $d_k = 4$.

```python
import numpy as np

def softmax_rows(S):
    e = np.exp(S - S.max(axis=-1, keepdims=True))
    return e / e.sum(axis=-1, keepdims=True)

tokens = [0, 1, 0, 2]                    # a b a c
n, d, h = 4, 8, 2
dk = d // h
X = np.hstack([np.eye(4)[tokens], np.eye(4)])   # [token one-hot | position one-hot]
print(X)
th.check(X.shape == (n, d), "4 tokens of width 8")
```

**Head 0 looks at the previous token.** Its key for token $j$ is $j$'s position one-hot;
its query for token $i$ is $c$ times the one-hot of position $i - 1$. Then
$q_i \cdot k_j = c$ when $j = i - 1$ and 0 otherwise. Its value is the token one-hot, so
the head's output at $i$ is (roughly) "what the previous token was".

**Head 1 looks for the same token.** Its query is $c$ times the token one-hot and its key
is the token one-hot, so $q_i \cdot k_j = c$ exactly when tokens $i$ and $j$ are the same
letter. Its value is the position one-hot: "where else does my letter occur?"

The sizes of the queries control how sharp the attention is (lesson 2). Drag `sharp`
($c$) and watch both patterns.

```python
sharp = th.param("sharp", 6.0, 0.0, 12.0)

def two_heads(c):
    shift = np.eye(4, k=1)                # shift.T has its 1s at (p, p − 1)
    tok = np.vstack([np.eye(4), np.zeros((4, 4))])        # picks the token block
    pos = np.vstack([np.zeros((4, 4)), np.eye(4)])        # picks the position block
    prev_q = np.vstack([np.zeros((4, 4)), c * shift.T])   # position p ↦ c · e_(p−1)
    heads = {
        "prev": (prev_q, pos, tok),        # (W_Q, W_K, W_V)
        "same": (c * tok, tok, pos),
    }
    return heads

def head(X, WQ, WK, WV):
    Q, K, V = X @ WQ, X @ WK, X @ WV
    A = softmax_rows(Q @ K.T / np.sqrt(WQ.shape[1]))
    return A @ V, A

H = two_heads(float(sharp))
out_prev, A_prev = head(X, *H["prev"])
out_same, A_same = head(X, *H["same"])
```

::: view {of="A_prev" kind="matrix" height=260}
:::

::: view {of="A_same" kind="matrix" height=260}
:::

`A_prev` has its weight just below the diagonal (row 0 has no previous token, so it
spreads out evenly). `A_same` links positions 0 and 2, the two `a`s. The checks use
$c = 6$ so they don't depend on the slider:

```python
H6 = two_heads(6.0)
o_prev6, A_prev6 = head(X, *H6["prev"])
o_same6, A_same6 = head(X, *H6["same"])
th.check(all(A_prev6[i, i - 1] > 0.8 for i in range(1, 4)), "head 'prev': each token attends mostly to the one before")
th.check(np.allclose(A_prev6[0], 0.25), "token 0 has no previous token: uniform")
th.check(np.isclose(A_same6[0, 0], A_same6[0, 2]) and A_same6[0, 2] > 0.45, "head 'same': the first a splits between both a's")
th.check(A_same6[1, 1] > 0.8, "b is the only b: it attends mostly to itself")
th.check(np.argmax(o_prev6[2]) == tokens[1], "at position 2, head 'prev' reports token b")
```

Concatenate the two heads and mix with $W_O$ (here the identity, so the output is just the
two heads side by side): each token now carries "the previous token" *and* "where my letter
occurs". A single head with one softmax row per token couldn't point sharply at both.

```python
O_concat = np.hstack([o_prev6, o_same6])
th.check(O_concat.shape == (n, d), "concatenating 2 heads of width 4 gives width 8 again")
```

## All heads at once, with reshapes

Writing a loop over heads is clear but slow. In practice the heads' matrices are stored
side by side as one $d \times d$ matrix: $W_Q = [W_Q^{(1)} \cdots W_Q^{(h)}]$. Then
$Q = X W_Q$ holds every head's queries, head $k$ in columns $k d_k$ to $(k+1)d_k - 1$. A
reshape to $(n, h, d_k)$ and a transpose to $(h, n, d_k)$ put each head in its own slab,
and `@` on 3-D arrays does all heads' products in one go.

```python
def split_heads(M, h):
    n, d = M.shape
    return M.reshape(n, h, d // h).transpose(1, 0, 2)      # (h, n, d_k)

def multi_head(X, WQ, WK, WV, WO, h):
    Q, K, V = (split_heads(X @ W, h) for W in (WQ, WK, WV))
    dk = Q.shape[-1]
    A = softmax_rows(Q @ K.transpose(0, 2, 1) / np.sqrt(dk))   # (h, n, n)
    heads = A @ V                                                # (h, n, d_k)
    concat = heads.transpose(1, 0, 2).reshape(X.shape[0], -1)   # (n, h·d_k)
    return concat @ WO, A

rng = np.random.default_rng(0)
Xr = rng.standard_normal((5, 8))
WQr, WKr, WVr, WOr = (rng.standard_normal((8, 8)) / np.sqrt(8) for _ in range(4))
O_fast, A_fast = multi_head(Xr, WQr, WKr, WVr, WOr, h=2)

# the slow way: one head at a time, with column slices
cols = [slice(k * 4, (k + 1) * 4) for k in range(2)]
O_slow = np.hstack([head(Xr, WQr[:, c], WKr[:, c], WVr[:, c])[0] for c in cols]) @ WOr
th.check(np.allclose(O_fast, O_slow), "the reshape version equals the loop over heads")
th.check(A_fast.shape == (2, 5, 5), "one 5 × 5 attention matrix per head")
```

## Same thing in torch

PyTorch has this layer built in, `torch.nn.MultiheadAttention`. It stores
$W_Q, W_K, W_V$ transposed and stacked in one `in_proj_weight`, and $W_O$ transposed in
`out_proj`. Load our matrices into it and it gives the same numbers:

```python
import torch

mha = torch.nn.MultiheadAttention(embed_dim=8, num_heads=2, bias=False).double()
with torch.no_grad():
    mha.in_proj_weight.copy_(torch.tensor(np.vstack([WQr.T, WKr.T, WVr.T])))
    mha.out_proj.weight.copy_(torch.tensor(WOr.T))
xt = torch.tensor(Xr)
out_t, A_t = mha(xt, xt, xt, average_attn_weights=False)
th.check(np.allclose(out_t.detach().numpy(), O_fast), "torch's MultiheadAttention = our multi_head")
th.check(np.allclose(A_t.detach().numpy(), A_fast), "and the same attention weights, head by head")
```

## Parameters don't depend on $h$

Each of $W_Q, W_K, W_V, W_O$ is $d \times d$ in total however you slice it, so the layer has
$4d^2$ weights (plus $4d$ biases if it has them), for any number of heads. More heads means
more, narrower patterns for the same price.

```python
for heads_ in (1, 2, 4, 8):
    m_ = torch.nn.MultiheadAttention(embed_dim=8, num_heads=heads_, bias=False)
    th.check(sum(p.numel() for p in m_.parameters()) == 4 * 8**2, f"{heads_} heads: 4d² = 256 weights")
```

::: exercise {#count title="Sizes"}
A layer has width $d = 12$ and $h = 3$ heads, without biases. Store the width of each head
as `dk12` and the total number of weights in $W_Q, W_K, W_V, W_O$ as `n_weights`.
:::

```python {answer=count}
dk12, n_weights = ???
```

```python {check=count hide=code}
th.check(dk12 == 12 // 3, "each head has width d/h")
th.check(n_weights == sum(p.numel() for p in torch.nn.MultiheadAttention(12, 3, bias=False).parameters()), "n_weights is the layer's weight count")
```

::: hint
$d_k = d/h$. And the total is the same as for one head: four $d \times d$ matrices.
:::

::: solution
$d_k = 12/3 = 4$, and $4 d^2 = 4 \cdot 144 = 576$.

```python
dk12, n_weights = 4, 576
```
:::

A matrix of queries for the next exercise: 5 tokens, width 12, to be split into 3 heads.

```python
Qbig = np.arange(60.0).reshape(5, 12)
```

::: exercise {#split title="Splitting into heads"}
Split `Qbig` into 3 heads **without** using `split_heads`: make an array `Qh` of shape
$(3, 5, 4)$ with `Qh[k]` equal to columns $4k, \dots, 4k + 3$ of `Qbig`.
:::

```python {answer=split}
Qh = ???
```

```python {check=split hide=code}
th.check(np.shape(Qh) == (3, 5, 4), "Qh has shape (heads, tokens, d_k)")
th.check(all(np.array_equal(Qh[k], Qbig[:, 4 * k : 4 * k + 4]) for k in range(3)), "Qh[k] is head k's block of columns")
```

::: hint
Either stack slices, `np.stack([Qbig[:, 0:4], ...])`, or reshape to `(5, 3, 4)` and swap the
first two axes with `.transpose(1, 0, 2)`.
:::

::: solution
Reshaping row by row cuts each row of 12 into 3 pieces of 4, which is exactly head 0's,
head 1's and head 2's part; the transpose then brings the head index to the front.

```python
Qh = Qbig.reshape(5, 3, 4).transpose(1, 0, 2)
```
:::

::: exercise {#mh title="Multi-head attention by hand"}
Using `Xr`, `WQr`, `WKr`, `WVr` and `WOr` from above, compute multi-head attention with
$h = 4$ heads (so $d_k = 2$) and store the output ($5 \times 8$) as `O_h4`. You may use
`head`, `split_heads` and `softmax_rows`.
:::

```python {answer=mh}
O_h4 = ???
```

```python {check=mh hide=code}
_c4 = [slice(2 * k, 2 * k + 2) for k in range(4)]
_o4 = np.hstack([head(Xr, WQr[:, c], WKr[:, c], WVr[:, c])[0] for c in _c4]) @ WOr
th.check(np.shape(O_h4) == (5, 8), "O_h4 is 5 × 8")
th.check(np.allclose(O_h4, _o4), "O_h4 is 4-head attention of Xr")
```

::: hint
`multi_head(Xr, WQr, WKr, WVr, WOr, h=4)` does it; or loop over the four column slices
`[0:2]`, `[2:4]`, `[4:6]`, `[6:8]` with `head`, concatenate and multiply by `WOr`.
:::

::: solution
```python
O_h4 = multi_head(Xr, WQr, WKr, WVr, WOr, h=4)[0]
```

It's a different answer from the 2-head output: the same weight matrices, sliced
differently, define different attention patterns.
:::

::: exercise {#blocks title="Concatenate, or add up"}
Multiplying a concatenation by $W_O$ is the same as giving each head its own block of
**rows** of $W_O$ and **adding** the results:
$[\text{head}_1, \dots, \text{head}_h] W_O = \sum_k \text{head}_k\, W_O^{(k)}$, where
$W_O^{(k)}$ is rows $k d_k, \dots, (k+1) d_k - 1$ of $W_O$.

For the 2-head layer with `Xr` and the `r` matrices, compute the right-hand side, the sum,
and store it as `O_sum`. (It must equal `O_fast`.)
:::

```python {answer=blocks}
O_sum = ???
```

```python {check=blocks hide=code}
th.check(np.shape(O_sum) == (5, 8), "O_sum is 5 × 8")
th.check(np.allclose(O_sum, O_fast), "the sum over heads equals concat-then-W_O")
```

::: hint
Head $k$'s output is `head(Xr, WQr[:, c], WKr[:, c], WVr[:, c])[0]` with `c = cols[k]`, and
its block of $W_O$ is `WOr[c, :]`: the same slice, but of rows.
:::

::: solution
This is block matrix multiplication: a row vector split into pieces times a matrix split
into the matching row blocks is the sum of the piece-by-block products. It means each head
writes its own contribution into the full width-$d$ output, and the layer adds them up,
which is how people often think of heads: independent readers and writers.

```python
O_sum = sum(head(Xr, WQr[:, c], WKr[:, c], WVr[:, c])[0] @ WOr[c, :] for c in cols)
```
:::

::: exercise {#nexthead title="A head that looks ahead"}
Build the query matrix for a head that attends to the **next** token: a $d \times d_k$ =
$8 \times 4$ matrix `WQ_next` which, used with head "prev"'s keys (`H6["prev"][1]`, the
position one-hots) on the sentence `X`, makes token $i$ put more than 80% of its weight on
token $i + 1$, for $i = 0, 1, 2$.
:::

```python {answer=nexthead}
WQ_next = ???
```

```python {check=nexthead hide=code}
_An = softmax_rows((X @ WQ_next) @ (X @ H6["prev"][1]).T / 2)
th.check(np.shape(WQ_next) == (8, 4), "WQ_next is 8 × 4")
th.check(all(_An[i, i + 1] > 0.8 for i in range(3)), "token i attends mostly to token i + 1")
```

::: hint
The keys are position one-hots, so $q_i \cdot k_j$ is component $j$ of $q_i$. You want $q_i$
to be $c\, e_{i+1}$. Only the position part of $x_i$ (rows 4 to 7 of `WQ_next`) should
matter.
:::

::: hint
Row $4 + p$ of `WQ_next` is what position $p$ contributes to the query. Put a 6 in column
$p + 1$ of it. Is 6 sharp enough once the scores are divided by $\sqrt{d_k} = 2$?
:::

::: solution
Row $4 + p$ of $W_Q$ is the query contributed by "being at position $p$". Make it
$6\,e_{p+1}$ for $p = 0, 1, 2$ (position 3 has no next token; leave its row 0). The scaled
score for the next token is $6/2 = 3$, giving weight $e^3/(e^3 + 3) \approx 0.87$.

```python
WQ_next = np.zeros((8, 4))
for p in range(3):
    WQ_next[4 + p, p + 1] = 6.0
```
:::
