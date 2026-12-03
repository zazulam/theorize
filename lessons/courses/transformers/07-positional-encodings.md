---
theorize: 1
---
# Positional encodings

At the end of lesson 4 we found that attention ignores order: shuffle the tokens and the
outputs are shuffled the same way, nothing more. To attention a sentence is a **bag** of
words. But "dog bites man" and "man bites dog" mean different things. This lesson gives
every token a sense of *where* it is.

## The problem, concretely

Give three words random embeddings and run one self-attention layer over both sentences.
The vector that comes out at "dog" is identical in the two sentences, though "dog" is the
biter in one and the bitten in the other.

```python
import numpy as np

def softmax_rows(S):
    e = np.exp(S - S.max(axis=-1, keepdims=True))
    return e / e.sum(axis=-1, keepdims=True)

def self_attention(X, WQ, WK, WV):
    Q, K, V = X @ WQ, X @ WK, X @ WV
    return softmax_rows(Q @ K.T / np.sqrt(K.shape[1])) @ V

rng = np.random.default_rng(0)
d = 8
emb = {w: rng.standard_normal(d) for w in ["dog", "bites", "man"]}
WQ, WK, WV = (rng.standard_normal((d, d)) / np.sqrt(d) for _ in range(3))

s1 = np.array([emb[w] for w in ["dog", "bites", "man"]])
s2 = np.array([emb[w] for w in ["man", "bites", "dog"]])
o1, o2 = self_attention(s1, WQ, WK, WV), self_attention(s2, WQ, WK, WV)
th.check(np.allclose(o1[0], o2[2]), "without positions, 'dog' gets the same output in both sentences")
```

## Add a vector that says where you are

The fix is simple: before the first layer, **add** to each token's embedding a vector
$p_t$ that depends only on its position $t$: $x_t = \text{embedding}(\text{token}_t) +
p_t$. Now the same word at different places is a different vector, and attention can
use that. (Adding, not appending, keeps the width $d$; in a high-dimensional space the
two signals can sit in nearly orthogonal directions, as lesson 1's last exercise
suggests.)

There are two common choices for $p_t$:

- **learned**: a table of $n_{\max}$ vectors, trained like the token embeddings
  (lesson 9 does this);
- **sinusoidal**: a fixed formula, from the original transformer paper.

The sinusoidal encoding uses waves of different frequencies. For position $t$ and pair
$i = 0, 1, \dots, d/2 - 1$:

$$p_{t, 2i} = \sin(\omega_i t), \qquad p_{t, 2i+1} = \cos(\omega_i t), \qquad
\omega_i = 10000^{-2i/d}.$$

Pair 0 has $\omega_0 = 1$ and repeats every $2\pi \approx 6.3$ positions; the last pair turns
very slowly. Like the hands of a clock, or the digits of a binary counter, fast ones tell
neighbouring positions apart and slow ones tell far-apart positions apart.

```python
def sinusoidal(n, d):
    t = np.arange(n)[:, None]                    # positions, as a column
    omega = 10000.0 ** (-2 * np.arange(d // 2) / d)
    P = np.zeros((n, d))
    P[:, 0::2] = np.sin(t * omega)               # even columns
    P[:, 1::2] = np.cos(t * omega)               # odd columns
    return P

PE = sinusoidal(40, 16)
th.check(np.allclose(PE[0, 0::2], 0) and np.allclose(PE[0, 1::2], 1), "position 0 is (0, 1, 0, 1, …)")
th.check.approx(PE[1, 0], np.sin(1.0), label="p₁,₀ = sin(1)")
th.check(np.allclose(np.linalg.norm(PE, axis=1), np.sqrt(8)), "every p_t has length √(d/2), since sin² + cos² = 1 per pair")
th.check(len({tuple(np.round(r, 9)) for r in PE}) == 40, "all 40 positions get different vectors")
```

::: view {of="PE" kind="matrix" height=420}
:::

Rows are positions 0 to 39, columns the 16 coordinates. The left columns flicker fast,
the right ones barely change.

### One wave at a time

`pair` picks $i$; the plot is $\sin(\omega_i t)$ as a function of position $t$. Pair 0 has
wavelength $2\pi$; each next pair is slower by a factor $10000^{2/d}$.

```python
pair = th.param("pair", 0, 0, 7, int=True)
w_i = 10000.0 ** (-2 * int(pair) / 16)
wave = th.Function(lambda t: th.sin(w_i * t))
print(f"ω = {w_i:.4f}, wavelength = {2 * np.pi / w_i:.1f} positions")
```

::: view {of="wave" kind="plot" height=260}
camera: {cx: 20, cy: 0, span: 44, yspan: 2.6}
:::

## Now order matters

Add the encodings and run the same attention layer: "dog" now comes out differently in
the two sentences.

```python
P3 = sinusoidal(3, d)
o1p, o2p = self_attention(s1 + P3, WQ, WK, WV), self_attention(s2 + P3, WQ, WK, WV)
th.check(not np.allclose(o1p[0], o2p[2]), "with positions, 'dog' at the start differs from 'dog' at the end")
```

## Relative position is a rotation

Why sines and cosines and not, say, just the number $t$? Because moving $k$ places along
is the **same linear map** wherever you start. Look at one pair
$(\sin \omega t, \cos \omega t)$, a point on the unit circle at angle $\omega t$. Shifting
$t$ to $t + k$ turns the angle by $\omega k$, and by the addition formulas

$$\begin{pmatrix} \sin\omega(t+k) \\ \cos\omega(t+k) \end{pmatrix}
= \begin{pmatrix} \cos\omega k & \sin\omega k \\ -\sin\omega k & \cos\omega k \end{pmatrix}
\begin{pmatrix} \sin\omega t \\ \cos\omega t \end{pmatrix},$$

a rotation that depends on $k$ but **not on $t$**. Doing this for every pair, with one
rotation block per pair, gives a matrix $R_k$ with $p_{t+k} = R_k\, p_t$ for all $t$. So a
layer can learn "look $k$ places back" once and use it everywhere.

```python
def rot2(a):
    return np.array([[np.cos(a), np.sin(a)], [-np.sin(a), np.cos(a)]])

t0, k0, w0 = 5, 3, 1.0
th.check(np.allclose(rot2(w0 * k0) @ [np.sin(w0 * t0), np.cos(w0 * t0)], [np.sin(w0 * (t0 + k0)), np.cos(w0 * (t0 + k0))]), "one pair: rotating by ωk moves t to t + k")
```

A consequence: the dot product of two positions' encodings depends only on how far apart
they are. Since each pair contributes $\sin a \sin b + \cos a \cos b = \cos(a - b)$,

$$p_t \cdot p_{t+k} = \sum_{i} \cos(\omega_i k).$$

So the matrix of all $p_s \cdot p_t$ is constant along each diagonal, largest on the main
diagonal, and falls off (unevenly) as positions get further apart.

```python
G = PE @ PE.T
omega16 = 10000.0 ** (-2 * np.arange(8) / 16)
th.check(all(np.allclose(np.diag(G, k), np.cos(omega16 * k).sum()) for k in range(10)), "p_t · p_(t+k) = Σᵢ cos(ωᵢ k), whatever t is")
th.check(np.allclose(np.diag(G), 8), "on the diagonal: |p_t|² = d/2 = 8")
```

::: view {of="G" kind="matrix" height=420}
:::

Modern models often go one step further (**rotary** embeddings, RoPE): instead of adding
$p_t$ to the input, they rotate each query and key by its position's angles, so that
$q_i \cdot k_j$ depends on positions only through $i - j$.

::: exercise {#pe0 title="Position zero"}
With $d = 8$, write down $p_0$, the encoding of position 0, without calling `sinusoidal`.
Store it as `pe0`.
:::

```python {answer=pe0}
pe0 = ???
```

```python {check=pe0 hide=code}
th.check(np.shape(pe0) == (8,), "pe0 has 8 entries")
th.check(np.allclose(pe0, sinusoidal(1, 8)[0]), "pe0 is the encoding of position 0")
```

::: hint
At $t = 0$ every angle $\omega_i t$ is 0. What are $\sin 0$ and $\cos 0$?
:::

::: solution
Every angle is 0, so the sine entries are 0 and the cosine entries are 1, alternating.

```python
pe0 = np.array([0, 1, 0, 1, 0, 1, 0, 1.0])
```
:::

::: exercise {#wavelength title="A wavelength"}
With $d = 16$, how many positions does pair $i = 4$ take to repeat (its wavelength
$2\pi/\omega_4$)? Store the exact value as `wavelength`.
:::

```python {answer=wavelength}
wavelength = ???
```

```python {check=wavelength hide=code}
th.check.approx(wavelength, 2 * np.pi * 10000 ** (8 / 16), label="wavelength = 2π / ω₄")
```

::: hint
$\omega_4 = 10000^{-8/16} = 10000^{-1/2}$.
:::

::: solution
$\omega_4 = 10000^{-1/2} = 1/100$, so the wavelength is $2\pi \cdot 100 = 200\pi \approx
628$ positions. The slowest pair ($i = 7$) has wavelength $2\pi \cdot 10000^{14/16} \approx
19{,}000$.

```python
wavelength = 2 * np.pi * 100
```
:::

::: exercise {#build title="Build the table"}
Build the sinusoidal encodings for $n = 10$ positions and $d = 6$ **without** calling
`sinusoidal`: a $10 \times 6$ array `PE_mine` with $\sin(\omega_i t)$ in column $2i$ and
$\cos(\omega_i t)$ in column $2i + 1$, $\omega_i = 10000^{-2i/6}$.
:::

```python {answer=build}
PE_mine = ???
```

```python {check=build hide=code}
th.check(np.shape(PE_mine) == (10, 6), "PE_mine is 10 × 6")
th.check(np.allclose(PE_mine, sinusoidal(10, 6)), "PE_mine is the sinusoidal encoding")
```

::: hint
Two loops are fine: for each `t` in `range(10)` and each `i` in `range(3)`, fill
`PE_mine[t, 2*i]` and `PE_mine[t, 2*i + 1]`.
:::

::: solution
```python
PE_mine = np.zeros((10, 6))
for t in range(10):
    for i in range(3):
        w = 10000.0 ** (-2 * i / 6)
        PE_mine[t, 2 * i] = np.sin(w * t)
        PE_mine[t, 2 * i + 1] = np.cos(w * t)
```
:::

The encodings for the next exercise:

```python
P20 = sinusoidal(20, 8)
```

::: exercise {#rotate title="Shifting is a rotation"}
Build the $8 \times 8$ matrix `R3` (four $2 \times 2$ rotation blocks on the diagonal)
such that $p_{t+3} = R_3\, p_t$ for every row of `P20`, i.e. `P20[3:]` equals
`P20[:-3] @ R3.T`.
:::

```python {answer=rotate}
R3 = ???
```

```python {check=rotate hide=code}
th.check(np.shape(R3) == (8, 8), "R3 is 8 × 8")
th.check(np.allclose(P20[3:], P20[:-3] @ np.asarray(R3).T), "R3 moves every position 3 places on")
th.check(np.allclose(np.asarray(R3) @ np.asarray(R3).T, np.eye(8)), "R3 is a rotation (orthogonal)")
```

::: hint
Pair $i$ needs the block `rot2(omega_i * 3)` with $\omega_i = 10000^{-2i/8}$, placed in rows
and columns $2i, 2i+1$.
:::

::: hint
Why `P20[:-3] @ R3.T` and not `R3 @ ...`? The positions are *rows* of `P20`, and for row
vectors $p^\top R^\top = (R p)^\top$.
:::

::: solution
Put each pair's rotation by $3\omega_i$ in its own diagonal block:

```python
R3 = np.zeros((8, 8))
for j in range(4):
    R3[2 * j : 2 * j + 2, 2 * j : 2 * j + 2] = rot2(10000.0 ** (-2 * j / 8) * 3)
```

The same `R3` works for every $t$: a model that has learned to use "three places back"
at one position has learned it at all of them.
:::

::: exercise {#offset title="Only the distance matters"}
With `P20` from above, compute the dot products $p_t \cdot p_{t+5}$ for $t = 0, 1, \dots,
14$ and store them as an array `dots5` (15 numbers). Then store as `formula5` the single
number they should all equal, from the formula $\sum_i \cos(5\,\omega_i)$.
:::

```python {answer=offset}
dots5, formula5 = ???
```

```python {check=offset hide=code}
th.check(np.shape(dots5) == (15,), "dots5 has 15 entries")
th.check(np.allclose(dots5, [P20[t] @ P20[t + 5] for t in range(15)]), "dots5 are the dot products p_t · p_(t+5)")
th.check.approx(formula5, np.cos(5 * 10000.0 ** (-2 * np.arange(4) / 8)).sum(), label="formula5 = Σᵢ cos(5ωᵢ)")
th.check(np.allclose(dots5, formula5), "all of them equal the formula")
```

::: hint
`np.array([P20[t] @ P20[t + 5] for t in range(15)])`, and for the formula the four
frequencies are `10000.0 ** (-2 * np.arange(4) / 8)`.
:::

::: solution
Each pair contributes $\sin(\omega t)\sin(\omega(t+5)) + \cos(\omega t)\cos(\omega(t+5)) =
\cos(5\omega)$, independent of $t$. So the similarity of two positions, as attention sees
it through dot products, is a function of their distance only.

```python
dots5 = np.array([P20[t] @ P20[t + 5] for t in range(15)])
formula5 = np.cos(5 * 10000.0 ** (-2 * np.arange(4) / 8)).sum()
```
:::
