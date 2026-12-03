---
theorize: 1
---
# Tokens and embeddings

A transformer is a machine that reads a sequence of **vectors** and writes out another
sequence of vectors. Text isn't vectors, so the first job is to turn it into some. This
lesson does that in two steps: text → whole numbers (**tokens**), then whole numbers →
vectors (**embeddings**). Then we look at the one operation everything later is built on:
the dot product, as a measure of how similar two vectors are.

## Text to tokens

The simplest way to cut text up is into single characters. Collect the characters that
occur, sort them, and number them: that list is the **vocabulary**, and a character's
position in it is its **token id**.

```python
import numpy as np

text = "hello world"
vocab = sorted(set(text))          # the distinct characters, in order
stoi = {ch: i for i, ch in enumerate(vocab)}   # "string to integer"
itos = {i: ch for ch, i in stoi.items()}       # and back
V = len(vocab)

hello = [stoi[ch] for ch in "hello"]
print(vocab)
print(hello)
th.check(V == 8, "8 distinct characters in 'hello world' (the space counts)")
th.check(hello == [3, 2, 4, 4, 5], "h e l l o are tokens 3 2 4 4 5")
th.check("".join(itos[i] for i in hello) == "hello", "decoding the ids gives the text back")
```

Real models use bigger pieces than characters (common words and word fragments, about
50,000 of them; lesson 2 shows how they're chosen), but the idea is the same: a fixed vocabulary, and every piece of text
becomes a list of ids. From now on, a "token" is just a whole number from $0$ to $V-1$.

::: exercise {#encode title="Encoding a word"}
Using `stoi` from above, turn the word `"low"` into its list of token ids. Store the list
as `ids`.
:::

```python {answer=encode}
ids = ???
```

```python {check=encode hide=code}
th.check(list(ids) == [stoi[c] for c in "low"], "ids are the token ids of l, o, w")
```

::: hint
Look each character up in `stoi`: `stoi["l"]` is the id of `l`. A list comprehension
does all three at once.
:::

::: solution
`l`, `o` and `w` are the 5th, 6th and 8th characters of the sorted vocabulary
`[' ', 'd', 'e', 'h', 'l', 'o', 'r', 'w']`, counting from 0: ids 4, 5 and 7.

```python
ids = [stoi[c] for c in "low"]
```
:::

## Tokens to vectors: one-hot

The most obvious vector for token $i$ is the **one-hot** vector $e_i \in \mathbb{R}^V$:
all zeros except a 1 in place $i$. These are the rows of the $V \times V$ identity matrix.

```python
onehot = np.eye(V)
e_h, e_l = onehot[stoi["h"]], onehot[stoi["l"]]
print(e_h)
th.check(e_h @ e_h == 1, "a one-hot vector has length 1")
th.check(e_h @ e_l == 0, "two different one-hot vectors have dot product 0")
th.check.approx(np.linalg.norm(e_h - e_l), np.sqrt(2), label="every pair of one-hot vectors is √2 apart")
```

One-hot vectors are honest but useless for meaning: every pair of different tokens is
equally far apart and at right angles. "cat" is as unlike "kitten" as it is unlike
"truck". We want vectors where similar tokens point in similar directions.

## Embeddings

An **embedding** gives each token a vector of some chosen length $d$ (the model width).
Stack those vectors as the rows of a $V \times d$ matrix $E$; then token $i$'s vector is
row $i$ of $E$. In a trained model $E$ is learned by gradient descent, like any other
weight (lesson 2 trains one). To see what we want it to learn, here is one written by hand, for six words,
with $d = 4$ readable features:

| | animal | young | vehicle | size |
|---|---|---|---|---|
| cat | 1 | 0 | 0 | 0.3 |
| kitten | 1 | 1 | 0 | 0.1 |
| dog | 1 | 0 | 0 | 0.5 |
| puppy | 1 | 1 | 0 | 0.2 |
| car | 0 | 0 | 1 | 0.6 |
| truck | 0 | 0 | 1 | 1.0 |

```python
words = ["cat", "kitten", "dog", "puppy", "car", "truck"]
w2i = {w: i for i, w in enumerate(words)}
E = np.array([
    [1, 0, 0, 0.3],
    [1, 1, 0, 0.1],
    [1, 0, 0, 0.5],
    [1, 1, 0, 0.2],
    [0, 0, 1, 0.6],
    [0, 0, 1, 1.0],
])
```

Looking a token up in $E$ is the same as multiplying its one-hot vector by $E$:
$e_i^\top E$ picks out row $i$. That is why an embedding layer is "just" a linear map,
but nobody computes it by multiplying: indexing is far cheaper.

```python
x = np.eye(6)[w2i["dog"]]       # one-hot for "dog"
th.check(np.allclose(x @ E, E[w2i["dog"]]), "one-hot times E is the row for that token")
th.check(np.allclose(np.eye(6) @ E, E), "all the one-hots at once: I E = E")
```

## Similarity: the dot product

Recall the dot product $a \cdot b = \sum_k a_k b_k = |a|\,|b| \cos\theta$, where
$\theta$ is the angle between the arrows. It's large and positive when they point the same
way, zero at right angles, negative when they point apart. Dividing out the lengths gives
the **cosine similarity**, which only cares about direction:

$$\cos\theta = \frac{a \cdot b}{|a|\,|b|} \in [-1, 1].$$

```python
def cosine(a, b):
    return (a @ b) / (np.linalg.norm(a) * np.linalg.norm(b))

cat, dog, truck = E[w2i["cat"]], E[w2i["dog"]], E[w2i["truck"]]
print(f"cat·dog = {cat @ dog:.2f},  cat·truck = {cat @ truck:.2f}")
th.check.approx(cat @ dog, 1 + 0.3 * 0.5, label="cat·dog = 1·1 + 0.3·0.5")
th.check(cosine(cat, dog) > cosine(cat, truck), "cat is more like dog than like truck")
th.check.approx(cosine(cat, cat), 1.0, label="a vector has cosine 1 with itself")
```

All the similarities at once: normalise each row of $E$ to length 1, giving $\hat E$, and
then $\hat E \hat E^\top$ is the $6 \times 6$ matrix of cosines. This "every row against
every row" product is exactly the shape of computation attention does in lesson 4.

The slider `young` scales the "young" feature. Drag it and watch the similarity matrix:
at 0 a kitten is just a small cat; turned up, the young animals pull together and away
from the adult ones.

```python
young = th.param("young", 1.0, 0.0, 3.0)
Ew = E * np.array([1.0, float(young), 1.0, 1.0])
Ehat = Ew / np.linalg.norm(Ew, axis=1, keepdims=True)
cosines = Ehat @ Ehat.T
```

::: view {of="cosines" kind="matrix" height=320}
:::

Rows and columns are in the order cat, kitten, dog, puppy, car, truck.

```python
C = (E / np.linalg.norm(E, axis=1, keepdims=True)) @ (E / np.linalg.norm(E, axis=1, keepdims=True)).T
th.check(np.allclose(np.diag(C), 1), "the diagonal is all 1s: every word matches itself")
th.check(np.allclose(C, C.T), "the cosine matrix is symmetric")
th.check(C[w2i["kitten"], w2i["puppy"]] > C[w2i["kitten"], w2i["car"]], "kitten is nearer puppy than car")
```

## Directions mean things

Because the features are directions, differences between embeddings mean something too.
"kitten − cat" is roughly the direction "young". Add it to "dog" and you land near
"puppy". Trained word embeddings famously do this (king − man + woman ≈ queen), though
less cleanly than our hand-made table.

```python
target = E[w2i["kitten"]] - E[w2i["cat"]] + E[w2i["dog"]]
print(target)
th.check(np.allclose(target, [1, 1, 0, 0.3]), "kitten − cat + dog = (1, 1, 0, 0.3)")
th.check(cosine(target, E[w2i["puppy"]]) > 0.99, "and that's almost exactly puppy's direction")
```

::: exercise {#lookup title="Looking up a row"}
Make the one-hot vector for `"puppy"` (length 6) and multiply it by `E`. Store the
result as `v_puppy`.
:::

```python {answer=lookup}
v_puppy = ???
```

```python {check=lookup hide=code}
th.check(np.shape(v_puppy) == (4,), "v_puppy is a vector of length 4")
th.check(np.allclose(v_puppy, E[3]), "v_puppy is the row of E for puppy")
```

::: hint
`np.eye(6)[k]` is the one-hot vector for index `k`, and `w2i["puppy"]` is puppy's index.
:::

::: solution
Puppy is word 3, so the one-hot vector is $(0, 0, 0, 1, 0, 0)$ and the product picks out
row 3 of $E$: $(1, 1, 0, 0.2)$.

```python
v_puppy = np.eye(6)[w2i["puppy"]] @ E
```
:::

::: exercise {#cos title="Cat and truck"}
Compute the cosine similarity of `"cat"` and `"truck"` by hand (with `@` and
`np.linalg.norm`, or the `cosine` function above). Store it as `c`.
:::

```python {answer=cos}
c = ???
```

```python {check=cos hide=code}
th.check.approx(c, 0.3 / (np.sqrt(1.09) * np.sqrt(2.0)), tol=1e-9, label="c is the cosine of cat and truck")
```

::: hint
cat $= (1, 0, 0, 0.3)$ and truck $= (0, 0, 1, 1)$. Only the size feature is non-zero in
both, so the dot product is $0.3 \cdot 1$. The lengths are $\sqrt{1 + 0.09}$ and $\sqrt 2$.
:::

::: solution
$\text{cat}\cdot\text{truck} = 0.3$, $|\text{cat}| = \sqrt{1.09}$, $|\text{truck}| = \sqrt 2$,
so $c = 0.3 / \sqrt{2.18} \approx 0.203$: a small positive similarity, all of it from
size.

```python
c = cosine(E[w2i["cat"]], E[w2i["truck"]])
```
:::

::: exercise {#analogy title="Nearest neighbour"}
Find the word whose embedding has the largest cosine similarity with
`E[w2i["truck"]] - E[w2i["car"]] + E[w2i["cat"]]`, **leaving out** truck, car and cat
themselves. Store the word (a string) as `best`.
:::

```python {answer=analogy}
best = ???
```

```python {check=analogy hide=code}
_t = E[w2i["truck"]] - E[w2i["car"]] + E[w2i["cat"]]
_cands = [w for w in words if w not in ("truck", "car", "cat")]
th.check(best == max(_cands, key=lambda w: cosine(_t, E[w2i[w]])), "best is the nearest remaining word")
```

::: hint
"truck − car" is the direction "bigger". Compute the target vector, then the cosine with
each of kitten, dog and puppy, and take the largest (`max(..., key=...)` does this).
:::

::: solution
truck − car $= (0, 0, 0, 0.4)$, so the target is cat made bigger: $(1, 0, 0, 0.7)$. Of the
remaining words, dog $(1, 0, 0, 0.5)$ points almost the same way.

```python
t = E[w2i["truck"]] - E[w2i["car"]] + E[w2i["cat"]]
best = max([w for w in words if w not in ("truck", "car", "cat")], key=lambda w: cosine(t, E[w2i[w]]))
```
:::

::: exercise {#random title="Room for many directions"}
Real embeddings have hundreds of dimensions. Here is a surprising fact about high
dimensions: random directions are almost at right angles.

With `rng = np.random.default_rng(0)`, draw 200 random vectors in $\mathbb{R}^{512}$
(`rng.standard_normal((200, 512))`, one per row). Compute the cosine similarity of every
pair of *different* rows and store the **mean of their absolute values** as `m`.
:::

```python {answer=random}
m = ???
```

```python {check=random hide=code}
th.check(0 < m < 0.1, "random directions in 512 dimensions are nearly orthogonal")
th.check.approx(m, np.sqrt(2 / (np.pi * 512)), tol=0.05, label="m ≈ √(2/(π d))")
```

::: hint
Normalise the rows to length 1 first; then `U @ U.T` holds every cosine. The diagonal
(each row with itself) is all 1s: leave it out, e.g. with
`C[~np.eye(200, dtype=bool)]`.
:::

::: hint
Why so small? For random unit vectors the cosine behaves like a normal variable with mean
0 and variance $1/d$, so its typical size is about $1/\sqrt d \approx 0.044$; the mean of
$|\cos|$ is $\sqrt{2/(\pi d)}$.
:::

::: solution
Normalise, take all the cosines at once, drop the diagonal, average the absolute values.
The answer is about $0.035$: in 512 dimensions there's room for a great many directions
that are each almost perpendicular to all the others, which is what lets a model store
many separate features in one vector.

```python
rng = np.random.default_rng(0)
R = rng.standard_normal((200, 512))
U = R / np.linalg.norm(R, axis=1, keepdims=True)
Cr = U @ U.T
m = np.abs(Cr[~np.eye(200, dtype=bool)]).mean()
```
:::
