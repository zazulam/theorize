---
theorize: 1
---
# A tiny transformer, trained

Time to put every piece together and train one. The task is small enough to train in a
second on a laptop, but it can't be done without attention *and* positions: **reverse a
sequence of six digits**. Shown `3 1 4 1 5 9`, the model must output `9 5 1 4 1 3`.

Output position $i$ must copy the input digit at position $5 - i$. So a token has to find
another token **by its position**, which is exactly what a query–key match can do (lesson
5 built a "previous token" head by hand). We'll train the model with gradient descent,
watch the loss fall, then open it up and look at the attention pattern it learned.

## The data

All the training data is 512 random sequences and their reversals; 1000 more sequences,
never seen in training, are kept for testing.

```python
import numpy as np
import torch
import torch.nn.functional as F

n_pos, n_digits = 6, 10
g = torch.Generator().manual_seed(0)
X_train = torch.randint(0, n_digits, (512, n_pos), generator=g)
Y_train = X_train.flip(1)                     # the reversed sequences
X_test = torch.randint(0, n_digits, (1000, n_pos), generator=g)
Y_test = X_test.flip(1)
print(X_train[0].tolist(), "→", Y_train[0].tolist())
th.check(torch.equal(Y_train[:, 0], X_train[:, 5]), "output position 0 is input position 5")
```

## The model

One block from lesson 7 between an embedding and a read-out:

1. **embed**: each digit gets a learned vector (a $10 \times d$ table), plus a learned
   **position** vector (a $6 \times d$ table, lesson 6's learned option);
2. **one transformer block**: layer norm, single-head attention, residual; layer norm,
   MLP, residual;
3. **read out**: a final layer norm and a linear map to 10 scores per position, one per
   digit, turned into probabilities by softmax.

We write the attention out by hand (as in lesson 3) rather than using
`torch.nn.MultiheadAttention`, so the model can keep its attention matrix for us to look
at afterwards. Two switches, `causal` (lesson 4's mask) and `positions`, are for the
exercises.

```python
class TinyTransformer(torch.nn.Module):
    def __init__(self, d=32, causal=False, positions=True):
        super().__init__()
        self.d, self.causal, self.positions = d, causal, positions
        self.tok = torch.nn.Embedding(n_digits, d)
        if positions:
            self.pos = torch.nn.Parameter(0.1 * torch.randn(n_pos, d))
        else:                                               # no position vectors: all zero, not trained
            self.register_buffer("pos", torch.zeros(n_pos, d))
        self.ln1, self.ln2, self.ln_out = (torch.nn.LayerNorm(d) for _ in range(3))
        self.Wq, self.Wk, self.Wv, self.Wo = (torch.nn.Linear(d, d, bias=False) for _ in range(4))
        self.mlp = torch.nn.Sequential(torch.nn.Linear(d, 4 * d), torch.nn.ReLU(), torch.nn.Linear(4 * d, d))
        self.head = torch.nn.Linear(d, n_digits)

    def forward(self, x):                                   # x: (batch, 6) digits
        h = self.tok(x) + self.pos
        z = self.ln1(h)
        S = self.Wq(z) @ self.Wk(z).transpose(-1, -2) / self.d**0.5
        if self.causal:
            future = torch.triu(torch.ones(n_pos, n_pos, dtype=torch.bool), diagonal=1)
            S = S.masked_fill(future, float("-inf"))
        A = torch.softmax(S, dim=-1)
        self.attn = A.detach()                              # keep it for inspection
        h = h + self.Wo(A @ self.Wv(z))
        h = h + self.mlp(self.ln2(h))
        return self.head(self.ln_out(h))                    # (batch, 6, 10) scores

def make_model(seed=0, **options):
    torch.manual_seed(seed)
    return TinyTransformer(**options)

net = make_model()
th.check(net(X_train[:3]).shape == (3, 6, 10), "10 scores for each of the 6 positions")
th.check(sum(p.numel() for p in net.parameters()) == 13482, "13,482 parameters")
```

## The loss

The model's job at each position is a 10-way classification, so the loss is the
**cross-entropy** from the previous course: the average of $-\ln p(\text{correct
digit})$ over all positions of all sequences. A model that knows nothing gives every digit
probability $\tfrac1{10}$, which costs $\ln 10 \approx 2.30$ per position; our untrained
model is close to that.

```python
def reversal_loss(net):
    scores = net(X_train)
    return F.cross_entropy(scores.reshape(-1, n_digits), Y_train.reshape(-1))

M = th.Model(net, loss=reversal_loss)
with torch.no_grad():
    loss0 = reversal_loss(net).item()
print(f"loss before training: {loss0:.3f}   (ln 10 = {np.log(10):.3f})")
th.check(abs(loss0 - np.log(10)) < 0.3, "untrained, the loss is about ln 10: a uniform guess")
```

## Training

`th.optimize` runs Adam, a variant of gradient descent that scales each parameter's
step by a running estimate of its gradient's size, on the whole training set for 200
steps, and records the loss at every step. Open `run` in the optimizer lab below to see
the loss curve. Drag `lr` to retrain at another learning rate (it takes about a second):
too small and 200 steps aren't enough; too large and training becomes erratic. The checks
below are about whatever run you've made, so they may fail if you push `lr` to an extreme.

```python
lr = th.param("lr", 0.01, 0.0003, 0.1, log=True)
run = th.optimize(M, lr=float(lr), steps=200, optimizer="adam")
trained = run.result.net                 # th.optimize trains a copy; this is it
print(f"loss: {run.history['loss'][0]:.3f} → {run.final_loss:.5f}")
```

::: view {of="run" kind="optimizer" height=320}
:::

```python
th.check(run.final_loss < 0.05, "after 200 steps the loss is near 0")
th.check(run.history["loss"][-1] < run.history["loss"][0] / 40, "the loss fell more than 40-fold")
```

## Does it generalise?

A low training loss could mean the model memorised 512 sequences. The real test is on the
1000 it never saw:

```python
def accuracy_by_position(net, X):
    with torch.no_grad():
        guess = net(X).argmax(dim=-1)
    return (guess == X.flip(1)).double().mean(dim=0).numpy()

acc_test = accuracy_by_position(trained, X_test)
print("test accuracy by position:", np.round(acc_test, 3))
th.check(acc_test.mean() > 0.98, "it reverses unseen sequences: it learned the rule, not the examples")

example = torch.tensor([[3, 1, 4, 1, 5, 9]])
print("3 1 4 1 5 9 →", trained(example).argmax(-1)[0].tolist())
th.check(trained(example).argmax(-1)[0].tolist() == [9, 5, 1, 4, 1, 3], "π's digits reversed")
```

## Looking inside: the attention pattern

The model stored its attention matrix on the last call. Run it on the test set and
average over the 1000 sequences: row $i$ shows where output position $i$ looked.

```python
with torch.no_grad():
    trained(X_test)
A_avg = trained.attn.mean(dim=0).double().numpy()
print(np.round(A_avg, 2))
```

::: view {of="A_avg" kind="matrix" height=300}
:::

The weight sits on the **anti-diagonal**: position 0 attends to position 5, position 1 to
4, and so on. Nobody told the model to do this; gradient descent found that the cheapest
way to lower the loss is a head that looks up "the mirror-image position", by matching
learned position vectors in queries and keys, and copies that token's value.

```python
anti = np.fliplr(np.eye(n_pos)).astype(bool)
print(f"share of attention on the anti-diagonal: {A_avg[anti].mean():.3f}")
th.check(A_avg[anti].mean() > 0.85, "the learned pattern is the anti-diagonal")
th.check(np.allclose(A_avg.sum(axis=1), 1), "rows still sum to 1")
```

The model view lists every weight matrix of the trained network (open the Layers mode).
It's tiny: about 13 thousand numbers. GPT-style models are this same recipe with
token-pieces instead of digits, next-token prediction instead of reversal, causal masks,
dozens of blocks, many heads, and billions of parameters.

```python
trained_model = th.Model(trained, loss=reversal_loss)
```

::: view {of="trained_model" kind="model" height=360}
:::

## Exercises

A helper for the exercises: train any fresh model the same way and return the trained
network.

```python
def train(net, steps=200, lr=0.01):
    return th.optimize(th.Model(net, loss=reversal_loss), lr=lr, steps=steps, optimizer="adam").result.net
```

::: exercise {#baseline title="The know-nothing loss"}
A model that ignores its input and gives every digit probability $\tfrac1{10}$: what is its
cross-entropy loss per position? Store the exact value as `baseline`.
:::

```python {answer=baseline}
baseline = ???
```

```python {check=baseline hide=code}
_uniform = torch.zeros(7, n_digits)
th.check.approx(baseline, F.cross_entropy(_uniform, torch.arange(7) % n_digits).item(), tol=1e-6, label="baseline is the loss of the uniform guess")
```

::: hint
The loss at one position is $-\ln p(\text{correct digit})$, and here $p = \tfrac1{10}$ for
every digit.
:::

::: solution
$-\ln \tfrac1{10} = \ln 10 \approx 2.303$. Equal scores (all zero, say) give exactly this:
softmax of equal scores is uniform.

```python
baseline = np.log(10)
```
:::

::: exercise {#where title="Reading the pattern"}
From `A_avg`, find for each output position $i = 0, \dots, 5$ the input position it
attends to most. Store the six positions as a list `attends_to`.
:::

```python {answer=where}
attends_to = ???
```

```python {check=where hide=code}
th.check([int(j) for j in attends_to] == [int(j) for j in np.argmax(A_avg, axis=1)], "attends_to is the argmax of each row of A_avg")
th.check([int(j) for j in attends_to] == [5, 4, 3, 2, 1, 0], "and that's the mirror position 5 − i")
```

::: hint
`np.argmax(A_avg, axis=1)` gives the column of the largest entry in each row.
:::

::: solution
Each output position looks at its mirror image, $5 - i$.

```python
attends_to = list(np.argmax(A_avg, axis=1))
```
:::

::: exercise {#hard title="The hardest digits"}
Which test sequences does the trained model get wrong? Compute, over `X_test`, the
fraction of **whole sequences** that it reverses completely correctly (all six digits
right). Store it as `seq_acc`.
:::

```python {answer=hard}
seq_acc = ???
```

```python {check=hard hide=code}
with torch.no_grad():
    _all_right = (trained(X_test).argmax(-1) == Y_test).all(dim=1).double().mean().item()
th.check.approx(seq_acc, _all_right, tol=1e-9, label="seq_acc is the whole-sequence accuracy")
```

::: hint
`trained(X_test).argmax(-1) == Y_test` is a $1000 \times 6$ table of right/wrong.
`.all(dim=1)` asks "all six right?" for each row. Wrap it in `torch.no_grad()`.
:::

::: hint
Whole-sequence accuracy can't be higher than any one position's accuracy. If each digit
were right independently with probability $a$, it would be about $a^6$.
:::

::: solution
```python
with torch.no_grad():
    seq_acc = (trained(X_test).argmax(-1) == Y_test).all(dim=1).double().mean().item()
```

It should be (nearly) 1: the model solves the task, not just most digits of it.
:::

::: exercise {#causal title="No peeking"}
Train a **causal** model, `make_model(causal=True)`, with `train`, and store its test
accuracy at each of the six positions (use `accuracy_by_position`) as `acc_causal`. Before
running it, predict which positions it can get right.
:::

```python {answer=causal}
acc_causal = ???
```

```python {check=causal hide=code}
th.check(np.shape(acc_causal) == (6,), "acc_causal has one accuracy per position")
th.check(np.all(np.asarray(acc_causal)[:3] < 0.3), "positions 0–2 are near chance (10%)")
th.check(np.all(np.asarray(acc_causal)[3:] > 0.9), "positions 3–5 are right")
```

::: hint
Output position $i$ needs input digit $5 - i$. With the causal mask, position $i$ can only
see positions $0, \dots, i$. For which $i$ is $5 - i \le i$?
:::

::: solution
Position $i$ needs digit $5 - i$, visible only if $5 - i \le i$, i.e. $i \ge 3$. Positions
3, 4 and 5 are learned perfectly (their attention rows point back at 2, 1 and 0); for
positions 0, 1 and 2 the answer is in the future, so the model can only guess, about 10%
right. This is exactly the restriction a GPT-style model lives with, which is why it
generates text one token at a time, left to right.

```python
causal_net = train(make_model(causal=True))
acc_causal = accuracy_by_position(causal_net, X_test)
```
:::

::: exercise {#nopos title="Without positions"}
Train a model **without position vectors**, `make_model(positions=False)`, and store its
overall test accuracy (the mean over all positions) as `acc_nopos`. Then explain the
result using what lesson 3 showed about attention and order.
:::

```python {answer=nopos}
acc_nopos = ???
```

```python {check=nopos hide=code}
th.check(0 <= acc_nopos < 0.5, "without positions the model can't reverse")
```

::: hint
Lesson 3, last exercise: without positions, shuffling the input just shuffles the output.
What does that say about the output at position $i$, as a function of the whole input?
:::

::: solution
Without position vectors the whole network is permutation-equivariant: the output at a
position depends only on the digit there and on the *multiset* of all six digits, not on
their order. But the right answer depends on the order (swap two input digits and the
target at other positions changes). The best it can do is guess from the multiset, well
below even half right. Its attention rows are almost uniform: there's nothing to tell the
positions apart.

```python
nopos_net = train(make_model(positions=False))
acc_nopos = float(accuracy_by_position(nopos_net, X_test).mean())
```
:::
