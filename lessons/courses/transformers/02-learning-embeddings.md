---
theorize: 1
---
# Learning embeddings

Lesson 1 cut text into characters and wrote an embedding table by hand. Real models do
neither: they cut text into **subword** pieces learned from data, and they **learn** the
table by gradient descent. This lesson builds both by hand in NumPy, then looks at the
other end of the model: how the last vector becomes a probability for every token, and
why that step usually reuses the embedding table.

## Pieces between characters and words

Characters are too small: "newest" is six tokens, so sentences become long sequences,
and attention's cost grows with the square of the length. Whole words are too many: every
name, typo and new word needs its own entry, and a word never seen in training can't be
written at all.

**Byte-pair encoding** (BPE) finds pieces in between. Start from single characters, then
repeat: count every pair of neighbouring pieces in the corpus, and **merge the most
frequent pair** into one new piece. Each merge adds one entry to the vocabulary and
shortens the text. Here is a tiny corpus; `_` marks the end of a word, so that "est" at
the end of a word can become a different piece from "est" in the middle.

```python
import numpy as np
from collections import Counter

text = "low low low low low lower lower newest newest newest newest newest newest widest widest widest"

def split_words(text):
    """Each distinct word as a tuple of characters plus '_', with its count."""
    return Counter(tuple(w) + ("_",) for w in text.split())

def pair_counts(words):
    """How often each pair of neighbouring pieces occurs in the corpus."""
    c = Counter()
    for w, n in words.items():
        for a, b in zip(w, w[1:]):
            c[a, b] += n
    return c

words0 = split_words(text)
pairs0 = pair_counts(words0)
print(words0)
print(pairs0.most_common(6))
th.check(words0[tuple("newest") + ("_",)] == 6, "newest occurs 6 times")
th.check(pairs0["e", "s"] == 6 + 3, "e s occurs in newest (6) and widest (3)")
th.check(pairs0["l", "o"] == 5 + 2, "l o occurs in low (5) and lower (2)")
```

Three pairs tie for most frequent, with 9 each: `e s`, `s t` and `t _`. We break ties
alphabetically, so the first merge is `e s` → `es`. Merging means rewriting every word,
replacing each `e` followed by `s` with the single piece `es`.

```python
def best_pair(words):
    """The most frequent pair; ties go to the alphabetically first."""
    c = pair_counts(words)
    return min(c, key=lambda p: (-c[p], p))

def merge(words, pair):
    a, b = pair
    out = Counter()
    for w, n in words.items():
        new, i = [], 0
        while i < len(w):
            if i + 1 < len(w) and w[i] == a and w[i + 1] == b:
                new.append(a + b)
                i += 2
            else:
                new.append(w[i])
                i += 1
        out[tuple(new)] += n
    return out

words1 = merge(words0, best_pair(words0))
print(words1)
th.check(best_pair(words0) == ("e", "s"), "the first merge is e s")
th.check(tuple(["n", "e", "w", "es", "t", "_"]) in words1, "newest is now n e w es t _")
```

Repeat that and you have BPE. The list of merges, in order, *is* the tokenizer.

```python
def learn_bpe(text, n_merges):
    words, merges = split_words(text), []
    for _ in range(n_merges):
        if not pair_counts(words):          # every word is already one piece
            break
        p = best_pair(words)
        merges.append(p)
        words = merge(words, p)
    return merges, words

def n_tokens(words):
    """Length of the whole corpus in tokens."""
    return sum(len(w) * n for w, n in words.items())

chars = sorted({ch for w in words0 for ch in w})    # the starting vocabulary
merges10, words10 = learn_bpe(text, 10)
print(merges10)
print(words10)
th.check(len(chars) == 11, "11 starting pieces: 10 letters and _")
th.check(n_tokens(words0) == 95, "as characters, the corpus is 95 tokens long")
th.check(n_tokens(words10) == 28, "after 10 merges it is 28")
```

Drag `n_merges` to watch the corpus shrink as the vocabulary grows. Every merge buys one
vocabulary entry and pays for it with shorter text; by 15 merges every word is a single
piece, and BPE has turned back into a word-level tokenizer.

```python
n_merges = th.param("n_merges", 4, 0, 20, int=True)
merges_n, words_n = learn_bpe(text, int(n_merges))
print(f"{len(chars) + len(merges_n)} pieces in the vocabulary, corpus is {n_tokens(words_n)} tokens")
for w, n in words_n.items():
    print(f"{n} × {' '.join(w)}")
```

```python
lengths = [n_tokens(learn_bpe(text, k)[1]) for k in range(16)]
print(lengths)
th.check(all(a > b for a, b in zip(lengths, lengths[1:])), "every merge makes the corpus shorter")
th.check(lengths[0] - lengths[1] == pairs0["e", "s"], "a merge saves one token per place the pair occurs")
```

### Encoding a new word

To tokenize new text, apply the learned merges **in the order they were learned**. A word
that never occurred in training is still written with pieces that did:

```python
def encode(word, merges):
    w = Counter({tuple(word) + ("_",): 1})
    for p in merges:
        w = merge(w, p)
    return list(next(iter(w)))

print(encode("lowest", merges10), encode("newer", merges10))
th.check(encode("lowest", merges10) == ["low", "est_"], "the unseen word lowest is low + est_")
th.check(encode("newest", merges10) == ["newest_"], "a frequent word is a single piece")
```

"lowest" never appears in the corpus, but it comes out as two meaningful pieces. Real
tokenizers do the same with tens of thousands of merges learned from billions of words
(GPT-2 has 50,257 tokens). They start from the 256 possible **bytes** rather than from
characters, so that any text at all, in any script, can be encoded: at worst one token
per byte.

## Learning the table

Lesson 1's embedding table had hand-picked features (animal, young, vehicle, size).
Nobody writes those for 50,000 tokens. Instead we use the idea behind **word2vec**: *a
word is known by the company it keeps*. If "cat" and "dog" appear in the same contexts,
give them vectors that predict the same contexts, and they'll end up close.

Our corpus: every sentence of a tiny grammar about animals and vehicles.

```python
animals, vehicles = ["cat", "dog", "cow", "horse"], ["car", "bus", "truck", "train"]
grammar = [(animals, ["eats", "sleeps"], ["field", "barn"]),
           (vehicles, ["drives", "stops"], ["road", "garage"])]
sentences = [f"the {n} {v} in the {p}".split()
             for nouns, verbs, places in grammar for n in nouns for v in verbs for p in places]
words = sorted({w for s in sentences for w in s})
w2i = {w: i for i, w in enumerate(words)}
V = len(words)
print(len(sentences), "sentences, e.g.", " ".join(sentences[0]), "/", " ".join(sentences[-1]))
print(words)
th.check(len(sentences) == 32 and V == 18, "32 sentences over 18 words")
```

### Skip-gram: predict the neighbours

**Skip-gram** trains two tables, both $V \times d$: $W$ (the embeddings we keep) and $C$
(vectors for words *as context*). For every word in a sentence (the *centre* $c$) and every
word within 3 places of it (a *context* $o$), the model should say "yes, these go
together": $\sigma(w_c \cdot c_o)$ near 1, with $\sigma$ the sigmoid. That alone is solved
by making every dot product huge, so we also draw $k = 2$ **negative** words at random for
each pair and ask for $\sigma(w_c \cdot c_n)$ near 0. This is **negative sampling**.

First count how often each centre word sees each context word:

```python
window = 3

def cooccurrence(sentences, window):
    N = np.zeros((V, V))
    for s in sentences:
        ids = [w2i[w] for w in s]
        for i, c in enumerate(ids):
            for j in range(max(0, i - window), min(len(ids), i + window + 1)):
                if j != i:
                    N[c, ids[j]] += 1
    return N

N = cooccurrence(sentences, window)
th.check(np.allclose(N, N.T), "seeing o near c is the same as seeing c near o: N is symmetric")
th.check(N[w2i["cat"], w2i["eats"]] == 2, "cat is next to eats twice (once per place)")
th.check(N[w2i["cat"], w2i["drives"]] == 0, "a cat never drives")
```

The negatives are drawn with probability proportional to $(\text{count})^{3/4}$, word2vec's
choice. Rather than drawing them at random, we use their *average*, which makes training
deterministic. With $S = W C^\top$ (every centre against every context), the loss per
pair is

$$L = -\frac1T \Big[\sum_{c,o} N_{co} \ln \sigma(S_{co}) + k \sum_{c} N_c \sum_n P_n \ln \sigma(-S_{cn})\Big],$$

where $N_c$ is how many pairs have centre $c$, $P_n$ is the noise probability and $T$ the
number of pairs. Its derivative with respect to $S$ is a $V \times V$ matrix $G$, and the
chain rule through $S = WC^\top$ gives $\partial L / \partial W = G C$ and
$\partial L / \partial C = G^\top W$.

```python
def sigmoid(x):
    return 1 / (1 + np.exp(-x))

k = 2

def negatives(N):
    """Expected negatives (centre × noise word) and the number of pairs T."""
    N_c = N.sum(axis=1)                     # pairs per centre word
    P = N_c ** 0.75 / (N_c ** 0.75).sum()   # noise distribution
    return k * np.outer(N_c, P), N.sum()

def sgns_loss(W, C, N):
    Neg, T = negatives(N)
    S = W @ C.T
    return -(N * np.log(sigmoid(S)) + Neg * np.log(sigmoid(-S))).sum() / T

def sgns_grads(W, C, N):
    Neg, T = negatives(N)
    S = W @ C.T
    G = (-N * sigmoid(-S) + Neg * sigmoid(S)) / T
    return G @ C, G.T @ W

# check the gradient against a finite difference
_rng = np.random.default_rng(5)
_W, _C = _rng.standard_normal((V, 8)), _rng.standard_normal((V, 8))
_dW, _ = sgns_grads(_W, _C, N)
_E = np.zeros_like(_W); _E[3, 2] = 1e-6
_fd = (sgns_loss(_W + _E, _C, N) - sgns_loss(_W - _E, _C, N)) / 2e-6
th.check.approx(_fd, _dW[3, 2], tol=1e-6, label="the hand-derived gradient matches a finite difference")
```

Training is plain gradient descent from small random vectors, with $d = 8$:

```python
d = 8

def train_sgns(N, steps, lr=2.0, seed=0):
    """Skip-gram with (averaged) negative sampling on co-occurrence counts N."""
    rng = np.random.default_rng(seed)
    W, C = 0.1 * rng.standard_normal((V, d)), 0.1 * rng.standard_normal((V, d))
    losses = [sgns_loss(W, C, N)]
    for _ in range(steps):
        dW, dC = sgns_grads(W, C, N)
        W, C = W - lr * dW, C - lr * dC
        losses.append(sgns_loss(W, C, N))
    return W, C, np.array(losses)

W, C, losses = train_sgns(N, 300)
print(f"loss {losses[0]:.3f} → {losses[-1]:.3f}")
th.check(np.all(np.diff(losses) < 0), "the loss falls at every step")
```

### Watching clusters form

Drag `steps` to retrain for that many steps, and watch the rows of $W$ in the projection
view (each point is a word, placed by the first two principal components of the 18 × 8
table, coloured by the kind of word). At 0 steps the points are random. Within a hundred
steps the function words *the* and *in* separate out, since they are next to everything;
by about 200 the four animals have collapsed onto one point and the four vehicles onto
another, on the far side. (The animal places, field and barn, land with the animals:
they have the same neighbours, "the", "in" and an animal verb.)

```python
steps = th.param("steps", 300, 0, 400, int=True)
W_steps, _, _ = train_sgns(N, int(steps))
kinds = ["animal", "vehicle", "verb", "place", "function word"]
def kind(w):
    if w in animals: return 0
    if w in vehicles: return 1
    if w in ("eats", "sleeps", "drives", "stops"): return 2
    if w in ("field", "barn", "road", "garage"): return 3
    return 4
embedding = th.Dataset(W_steps, labels=np.array([kind(w) for w in words]), label_names=kinds)
```

::: view {of="embedding" kind="projection" height=340}
:::

Hover a point to see its row; `words[row]` is the word. Cosines in the trained table
(300 steps) confirm the picture:

```python
def cosine(a, b):
    return (a @ b) / (np.linalg.norm(a) * np.linalg.norm(b))

def emb(w):
    return W[w2i[w]]

print(f"cat·dog {cosine(emb('cat'), emb('dog')):.3f}   cat·car {cosine(emb('cat'), emb('car')):.3f}"
      f"   eats·sleeps {cosine(emb('eats'), emb('sleeps')):.3f}   eats·drives {cosine(emb('eats'), emb('drives')):.3f}")
th.check(cosine(emb("cat"), emb("dog")) > 0.99, "cat and dog end up pointing the same way")
th.check(cosine(emb("cat"), emb("car")) < 0.6, "cat and car don't")
th.check(cosine(emb("eats"), emb("sleeps")) > cosine(emb("eats"), emb("drives")) + 0.5, "eats is far nearer sleeps than drives")

_Wc = W - W.mean(axis=0)
_pc1 = _Wc @ np.linalg.svd(_Wc)[2][0]
_a, _v = _pc1[[w2i[w] for w in animals]], _pc1[[w2i[w] for w in vehicles]]
th.check(np.all(np.sign(_a) == np.sign(_a[0])) and np.all(np.sign(_v) == -np.sign(_a[0])),
         "the first principal component puts animals on one side and vehicles on the other")
```

Nothing told the model which words are animals. Cat, dog, cow and horse appear in exactly
the same contexts ("the _ eats in the …"), so the same vector serves them all. Note what
does **not** happen: "eats" doesn't land next to "cat", though they're always together.
Words get close when they have the same *neighbours*, not when they *are* neighbours.

In a transformer the embedding table isn't trained by a separate skip-gram objective: it
is just the first weight matrix, trained with everything else on next-token prediction.
But the pressure is the same: tokens that behave alike get alike vectors, because that
lets the rest of the network treat them alike.

## The other end: unembedding

A language model's last layer produces one vector $h \in \mathbb{R}^d$ per position.
To predict the next token it needs a score for each of the $V$ tokens: multiply by an
**output matrix** $U$ ($d \times V$) to get the **logits** $z = hU$, then softmax them
into probabilities. This step is called the **unembedding**: logit $j$ is the dot
product of $h$ with column $j$ of $U$, a vector that stands for "token $j$ comes next".

Skip-gram already has this shape. Its context table $C$ is an unembedding: $W_{\text{cat}} C^\top$
scores every word as a neighbour of "cat". Softmax that, and the top four are cat's real
neighbours:

```python
def softmax(z):
    e = np.exp(z - z.max())
    return e / e.sum()

h = emb("cat")             # the "last vector"
logits = h @ C.T           # U = Cᵀ, shape d × V
p = softmax(logits)
top4 = [words[j] for j in np.argsort(p)[::-1][:4]]
print(top4, np.round(np.sort(p)[::-1][:4], 3))
th.check.approx(p.sum(), 1.0, label="the probabilities sum to 1")
th.check(set(top4) == {"the", "in", "eats", "sleeps"}, "the most likely neighbours of cat are the, in, eats, sleeps")
```

### Weight tying

The embedding table $E$ is $V \times d$; the output matrix $U$ is $d \times V$. Same
numbers of entries, and both hold one $d$-vector per token. **Weight tying** uses one
table for both: $U = E^\top$. Then the logit for token $j$ is $h \cdot E_j$: the model
predicts the token whose embedding $h$ points toward. GPT-2 does this, and so do many
smaller models since.

Why it helps, beyond the saving: the gradient of the input embedding only reaches the
rows of tokens that were **in the input**, while the gradient of the output matrix
reaches **every** token (softmax pushes every wrong token's score down). Tied, every
token's vector learns at every step, which matters for rare tokens that seldom appear as
input. Here is one step of a tiny model $z = E_x U$ on a single input token:

```python
rng_s = np.random.default_rng(1)
Vs, ds = 10, 4
E_s, U_s = rng_s.standard_normal((Vs, ds)), rng_s.standard_normal((ds, Vs))
x, y = 3, 7                                  # input token 3, the next token is 7
p_s = softmax(E_s[x] @ U_s)
dz = p_s - np.eye(Vs)[y]                     # gradient of cross-entropy wrt the logits
dU = np.outer(E_s[x], dz)                    # d × V
dE = np.zeros_like(E_s); dE[x] = U_s @ dz    # only the input row
th.check(np.count_nonzero(np.abs(dE).sum(axis=1)) == 1, "the input embedding's gradient touches one row")
th.check(np.count_nonzero(np.abs(dU).sum(axis=0)) == Vs, "the output matrix's gradient touches every token")
```

The saving is large because $V$ is large. GPT-2 small has $V = 50{,}257$ and $d = 768$:

```python
V_gpt, d_gpt, n_ctx, n_layers = 50257, 768, 1024, 12
emb_params = V_gpt * d_gpt
per_block = (2 * 2 * d_gpt                              # two layer norms
             + d_gpt * 3 * d_gpt + 3 * d_gpt            # query, key, value
             + d_gpt * d_gpt + d_gpt                    # attention output
             + d_gpt * 4 * d_gpt + 4 * d_gpt            # MLP up
             + 4 * d_gpt * d_gpt + d_gpt)               # MLP down
tied = emb_params + n_ctx * d_gpt + n_layers * per_block + 2 * d_gpt
untied = tied + emb_params
print(f"embedding {emb_params:,}  tied total {tied:,}  untied total {untied:,}")
th.check(tied == 124_439_808, "GPT-2 small's published size: 124M parameters, tied")
th.check(0.2 < emb_params / untied < 0.3, "untied, the extra 38.6M-parameter matrix would be about a quarter of the model")
```

## Exercises

::: exercise {#first_merge title="The first merge"}
A different corpus: "hug" 10 times, "pug" 5, "pun" 12, "bun" 4 and "hugs" 5. Which pair
does BPE merge first? Store it as a tuple of two strings, `top`, e.g. `("h", "u")`.
:::

```python {answer=first_merge}
top = ???
```

```python {check=first_merge hide=code}
_hf = Counter({tuple("hug") + ("_",): 10, tuple("pug") + ("_",): 5, tuple("pun") + ("_",): 12,
               tuple("bun") + ("_",): 4, tuple("hugs") + ("_",): 5})
th.check(isinstance(top, tuple) and tuple(top) == best_pair(_hf), "top is the most frequent pair")
```

::: hint
Count by hand: `u g` occurs in hug, pug and hugs. Or build the counter (as `split_words`
does, with `_` at the end) and call `best_pair`.
:::

::: solution
`u g` occurs $10 + 5 + 5 = 20$ times; the runners-up are `p u` (17), and `u n` and `n _`
(16 each).

```python
hf = Counter({tuple("hug") + ("_",): 10, tuple("pug") + ("_",): 5, tuple("pun") + ("_",): 12,
              tuple("bun") + ("_",): 4, tuple("hugs") + ("_",): 5})
top = best_pair(hf)
```
:::

::: exercise {#neighbour title="Nearest neighbour"}
Using the trained table `W` (300 steps), find the word whose embedding has the largest
cosine similarity with `"garage"`'s, leaving out "garage" itself. Store it as `near`.
:::

```python {answer=neighbour}
near = ???
```

```python {check=neighbour hide=code}
_others = [w for w in words if w != "garage"]
th.check(near == max(_others, key=lambda w: cosine(emb("garage"), emb(w))), "near is garage's nearest neighbour")
```

::: hint
`max(candidates, key=lambda w: cosine(emb("garage"), emb(w)))`.
:::

::: solution
"road": the other vehicle place, which appears in exactly the same contexts
("drives in the …", "stops in the …").

```python
near = max([w for w in words if w != "garage"], key=lambda w: cosine(emb("garage"), emb(w)))
```
:::

::: exercise {#tying title="How much is the table?"}
Llama 2 7B has a vocabulary of $V = 32{,}000$ and width $d = 4096$, and does **not** tie
its weights. How many parameters would tying save? Store the number as `saved`.
:::

```python {answer=tying}
saved = ???
```

```python {check=tying hide=code}
th.check(saved == 32000 * 4096, "saved is the size of one V × d table")
```

::: hint
Tying removes the output matrix $U$, which is $d \times V$.
:::

::: solution
$V d = 32{,}000 \times 4096 \approx 131$ million, under 2% of 7 billion. With a wide model
the transformer blocks ($\approx 12 d^2$ per block) dwarf the table, which is why big models
can afford to untie it; in small models, like GPT-2 small above, the table is almost a third of
everything.

```python
saved = 32000 * 4096
```
:::

::: exercise {#halve title="Half as long"}
For the BPE corpus `text`, what is the smallest number of merges after which the corpus
is at most **half** as many tokens as it was in characters (95)? Store it as `n_half`.
:::

```python {answer=halve}
n_half = ???
```

```python {check=halve hide=code}
_n = next(m for m in range(40) if n_tokens(learn_bpe(text, m)[1]) <= n_tokens(words0) / 2)
th.check(n_half == _n, "n_half is the first merge count with at most half the tokens")
```

::: hint
`n_tokens(learn_bpe(text, m)[1])` is the corpus length after `m` merges. Try `m = 0, 1, 2, …`
until it's at most 47.5.
:::

::: solution
The lengths go 95, 86, 77, 68, 61, 54, 48, 42, …: 7 merges, and a vocabulary of 18 pieces,
halve it. The first merges are worth the most (`e s` saves 9 tokens), later ones only a few:
that diminishing return is why real vocabularies stop at tens of thousands.

```python
n_half = next(m for m in range(40) if n_tokens(learn_bpe(text, m)[1]) <= 95 / 2)
```
:::

Maybe the clusters come from the model, not the corpus? Here is a test corpus: the same
sentences, but with the 32 nouns **shuffled** among them, so that any noun can do
anything (each noun now appears in two animal sentences and two vehicle sentences).

```python
rng_sh = np.random.default_rng(0)
nouns = np.concatenate([rng_sh.permutation(animals + vehicles) for _ in range(4)])
shuffled = [[s[0], str(n)] + s[2:] for s, n in zip(sentences, nouns)]
print(" ".join(shuffled[0]), "/", " ".join(shuffled[-1]))
```

::: exercise {#shuffled title="Is it the data?"}
Train skip-gram on `shuffled` (300 steps, with `train_sgns` and `cooccurrence(shuffled, window)`).
With the new table, compute the mean cosine between two different **animals**, minus the
mean cosine between an animal and a vehicle. Store it as `gap`. (For the real corpus the
gap is about 0.5.) What do you expect?
:::

```python {answer=shuffled}
gap = ???
```

```python {check=shuffled hide=code}
_Wsh = train_sgns(cooccurrence(shuffled, window), 300)[0]
_aa = np.mean([cosine(_Wsh[w2i[a]], _Wsh[w2i[b]]) for a in animals for b in animals if a != b])
_av = np.mean([cosine(_Wsh[w2i[a]], _Wsh[w2i[b]]) for a in animals for b in vehicles])
th.check.approx(gap, _aa - _av, tol=1e-6, label="gap is the within-animal minus animal–vehicle cosine")
```

::: hint
`train_sgns(...)` returns `W, C, losses`; take the first. Row `w2i[w]` of the new `W` is
word `w`.
:::

::: hint
The within-animal mean runs over the 12 ordered pairs of different animals; the
between mean over the 16 animal–vehicle pairs.
:::

::: solution
Shuffled, "cat" drives and "car" eats as often as not, so nothing in the contexts tells
animals from vehicles: the gap all but disappears (it comes out near 0). The structure in
the embeddings is the structure of the corpus, nothing more.

```python
W_sh = train_sgns(cooccurrence(shuffled, window), 300)[0]
within = np.mean([cosine(W_sh[w2i[a]], W_sh[w2i[b]]) for a in animals for b in animals if a != b])
between = np.mean([cosine(W_sh[w2i[a]], W_sh[w2i[b]]) for a in animals for b in vehicles])
gap = within - between
```
:::
