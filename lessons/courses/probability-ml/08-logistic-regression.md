---
theorize: 1
---
# Logistic regression, cross-entropy and softmax

Linear regression predicts a number. Often we want a **class** instead: spam or not, cat or
dog, which word comes next. The trick is to predict a **probability** for each class, and
to measure the error with the likelihood of what actually happened.

## The data: two classes

Two clouds of points in the plane, 100 of each: class 0 around $(-1, -1)$, class 1 around
$(1.5, 1)$. They overlap a little, so no rule can be perfect.

```python
import numpy as np

rng = np.random.default_rng(0)
X_cls = np.vstack([rng.normal([-1, -1], 1, size=(100, 2)),
                   rng.normal([1.5, 1], 1, size=(100, 2))])
y_cls = np.repeat([0, 1], 100)
points = th.Dataset(X_cls, labels=y_cls, names=["x1", "x2"], label_names=["class 0", "class 1"])
```

::: view {of="points" kind="projection" height=320}
:::

(The projection view turns the plane so the direction of greatest spread is horizontal,
but with two features it shows all of the data: nothing is hidden.)

## From a score to a probability: the sigmoid

A linear model gives a **score** $z = w_1 x_1 + w_2 x_2 + b$ (any real number). To turn
it into a probability between 0 and 1 we squash it with the **sigmoid** (or logistic)
function

$$\sigma(z) = \frac{1}{1 + e^{-z}}.$$

Large positive scores give probabilities near 1, large negative ones near 0, and $z = 0$
gives exactly $\tfrac12$. Drag `a` to scale the score: a bigger $a$ makes a sharper switch.

```th
a = param(1, 0.2, 8)
s(x) = 1/(1 + exp(-a*x))
ds = d(s)
check s(0) == 1/2 "a score of 0 means 50:50"
check s(-1.3) ~= 1 - s(1.3) "σ(−z) = 1 − σ(z)"
check ds(0.7) ~= a*s(0.7)*(1 - s(0.7)) "the slope is a·σ(1 − σ)"
```

::: view {of="s" kind="plot" height=240}
camera: {cx: 0, cy: 0.5, span: 12, yspan: 1.4}
:::

The derivative has a neat form: $\sigma'(z) = \sigma(z)\,\big(1 - \sigma(z)\big)$ (the
check above includes the factor $a$ from the chain rule).

**Logistic regression** is the model

$$p = P(y = 1 \mid x) = \sigma(w \cdot x + b).$$

## The loss: cross-entropy

How should we score a prediction $p$ when the true label is $y$? Use the probability the
model gave to what actually happened: $p$ if $y = 1$, $1 - p$ if $y = 0$. Over the whole
dataset, the probability of all the labels is the product of these: the **likelihood**
(lesson 5). We want it large. Products of many small numbers are awkward, so take minus
the logarithm and average. That's the **cross-entropy** loss (or log loss):

$$\text{CE} = -\frac1n \sum_i \Big( y_i \log p_i + (1 - y_i) \log(1 - p_i) \Big).$$

Each term is just $-\log(\text{probability given to the right answer})$:

```python
import math

def ce_one(p, y):
    return -math.log(p) if y == 1 else -math.log(1 - p)

for _pp in (0.99, 0.9, 0.6, 0.5, 0.1, 0.01):
    print(f"true label 1, predicted p = {_pp:4}: loss = {ce_one(_pp, 1):.3f}")
th.check.approx(ce_one(0.5, 1), math.log(2), tol=1e-12, label="a 50:50 guess costs log 2 ≈ 0.693")
th.check(ce_one(0.01, 1) > 5 * ce_one(0.6, 1), "being confidently wrong costs far more")
```

A confident right answer costs almost nothing; a confident *wrong* answer costs a lot
(and $p = 0$ for the right class would cost infinity).

::: exercise {#ce title="One prediction"}
The model says $p = 0.8$ for an example whose label is 1. What is its cross-entropy loss?
Store it as `ce_08`.
:::

```python {answer=ce}
ce_08 = ???
```

```python {check=ce hide=code}
th.check.approx(float(ce_08), -math.log(0.8), tol=1e-12, label="ce_08 = −log 0.8")
```

::: hint
$-\log(\text{probability given to the right answer})$, with the natural logarithm
(`math.log`).
:::

::: solution
$-\log 0.8 \approx 0.223$.

```python
ce_08 = -math.log(0.8)
```
:::

## The gradient, and training

For one example with score $z$ and $p = \sigma(z)$, the derivative of the loss with respect
to the score is wonderfully simple (it uses $\sigma' = \sigma(1 - \sigma)$):

$$\frac{\partial\,\text{CE}}{\partial z} = p - y.$$

"Prediction minus truth." Since $z = w \cdot x + b$, the chain rule gives
$\partial\,\text{CE}/\partial w = (p - y)\,x$ and $\partial\,\text{CE}/\partial b = p - y$.
Averaged over the data, with $X$ the matrix of inputs:

$$\nabla_w \text{CE} = \frac1n X^\top (p - y), \qquad \frac{\partial\,\text{CE}}{\partial b} = \frac1n \sum_i (p_i - y_i).$$

Check against **automatic differentiation** in PyTorch (`loss.backward()` computes every
partial derivative of the loss; the last lesson explains how):

```python
import torch

def sigmoid(z):
    return 1 / (1 + np.exp(-z))

def ce_loss(w1, w2, b):
    z = w1 * X_cls[:, 0] + w2 * X_cls[:, 1] + b
    return np.mean(np.logaddexp(0, z) - y_cls * z)       # the same CE, written to avoid overflow

_w = torch.tensor([0.3, -0.2], dtype=torch.float64, requires_grad=True)
_b = torch.tensor(0.1, dtype=torch.float64, requires_grad=True)
_z = torch.tensor(X_cls) @ _w + _b
torch.nn.functional.binary_cross_entropy_with_logits(_z, torch.tensor(y_cls, dtype=torch.float64)).backward()

_p = sigmoid(X_cls @ np.array([0.3, -0.2]) + 0.1)
th.check.approx(X_cls.T @ (_p - y_cls) / 200, _w.grad.numpy(), tol=1e-12, label="∇w CE = Xᵀ(p − y)/n")
th.check.approx(np.mean(_p - y_cls), _b.grad.item(), tol=1e-12, label="∂CE/∂b = mean(p − y)")
th.check.approx(ce_loss(0.3, -0.2, 0.1), np.mean([ce_one(pi, yi) for pi, yi in zip(_p, y_cls)]), tol=1e-12, label="ce_loss is the average cross-entropy")
```

Training is now gradient descent, four lines:

```python
w_lr, b_lr = np.zeros(2), 0.0
for _step in range(3000):
    p_lr = sigmoid(X_cls @ w_lr + b_lr)
    w_lr = w_lr - 0.5 * X_cls.T @ (p_lr - y_cls) / 200
    b_lr = b_lr - 0.5 * np.mean(p_lr - y_cls)

accuracy = np.mean((sigmoid(X_cls @ w_lr + b_lr) > 0.5) == y_cls)
print(f"w = {np.round(w_lr, 3)}, b = {b_lr:.3f}, loss = {ce_loss(*w_lr, b_lr):.4f}, accuracy = {accuracy:.1%}")
th.check(accuracy >= 0.9, "logistic regression classifies at least 90% correctly")
th.check(ce_loss(*w_lr, b_lr) < math.log(2) / 4, "the loss fell well below log 2 (guessing)")
```

The **decision boundary** $w \cdot x + b = 0$ (where $p = \tfrac12$) is a straight line:
logistic regression can only separate classes with a line. The optimizer lab shows the loss
falling step by step (drag `lr_lr`):

```python
lr_lr = th.param("lr_lr", 0.5, 0.05, 5, log=True)
logreg_run = th.optimize(th.Function(ce_loss), x0=(0.0, 0.0, 0.0), lr=float(lr_lr), steps=300)
print(logreg_run)
```

::: view {of="logreg_run" kind="optimizer" height=280}
:::

## Many classes: softmax

With $K$ classes, the model gives one score per class, $z_1, \dots, z_K$ (called
**logits**), and the **softmax** turns them into probabilities:

$$\operatorname{softmax}(z)_k = \frac{e^{z_k}}{e^{z_1} + \dots + e^{z_K}}.$$

Exponentials are positive, and dividing by their sum makes them add up to 1. Bigger score,
bigger probability. With two classes and scores $(0, z)$, softmax is the sigmoid again.
The loss is the same idea, $-\log(\text{probability of the right class})$, and its gradient
with respect to the logits is again "prediction minus truth": $p - e_y$, where $e_y$ is
the vector with a 1 at the right class and 0 elsewhere.

Softmax is everywhere: it picks the next word in a language model and weighs the words in
**attention** (the next course). Dividing the scores by a **temperature** $T$ first makes
it sharper ($T < 1$) or flatter ($T > 1$). Drag `T`:

```python
def softmax(z):
    e = np.exp(z)
    return e / e.sum()

T = th.param("T", 1.0, 0.1, 5, log=True)
scores = np.array([2.0, 1.0, 0.1])
print(f"T = {float(T):.2f}: softmax(scores/T) = {np.round(softmax(scores / float(T)), 3)}")
```

```python
th.check.approx(softmax(scores).sum(), 1, tol=1e-12, label="softmax gives probabilities that add to 1")
th.check.approx(softmax(scores + 100), softmax(scores), tol=1e-12, label="adding a constant to every score changes nothing")
th.check.approx(softmax(np.array([0.0, 0.7]))[1], sigmoid(0.7), tol=1e-12, label="two-class softmax is the sigmoid")

_z3 = torch.tensor([2.0, 1.0, 0.1], dtype=torch.float64, requires_grad=True)
torch.nn.functional.cross_entropy(_z3[None], torch.tensor([0])).backward()
th.check.approx(_z3.grad.numpy(), softmax(scores) - np.array([1, 0, 0]), tol=1e-12, label="∂CE/∂z = p − e_y")
```

::: exercise {#sm title="A softmax"}
Compute the softmax of the scores $(1, 2, 3)$. Store it as `sm_123` (an array of three
numbers).
:::

```python {answer=sm}
sm_123 = ???
```

```python {check=sm hide=code}
_e = np.exp([1.0, 2.0, 3.0])
th.check.approx(np.array(sm_123, dtype=float), _e / _e.sum(), tol=1e-9, label="sm_123 = softmax(1, 2, 3)")
```

::: hint
$e^1 + e^2 + e^3 \approx 2.718 + 7.389 + 20.086 = 30.19$.
:::

::: solution
$(e^1, e^2, e^3)/30.19 \approx (0.090, 0.245, 0.665)$. Each step of 1 in score multiplies
the probability by $e \approx 2.7$.

```python
sm_123 = softmax(np.array([1.0, 2.0, 3.0]))
```
:::

::: exercise {#gradz title="The gradient of the loss"}
The scores are $z = (1, 2, 3)$ and the right class is the **first** one. Store the
gradient of the cross-entropy loss with respect to $z$ as `grad_z`.
:::

```python {answer=gradz}
grad_z = ???
```

```python {check=gradz hide=code}
_zz = torch.tensor([1.0, 2.0, 3.0], dtype=torch.float64, requires_grad=True)
torch.nn.functional.cross_entropy(_zz[None], torch.tensor([0])).backward()
th.check.approx(np.array(grad_z, dtype=float), _zz.grad.numpy(), tol=1e-9, label="grad_z = ∂CE/∂z")
```

::: hint
"Prediction minus truth": $p - e_y$ with $p = \operatorname{softmax}(z)$ and $e_y = (1, 0, 0)$.
:::

::: solution
$p - e_y \approx (0.090 - 1,\ 0.245,\ 0.665) = (-0.910,\ 0.245,\ 0.665)$. Gradient descent
moves *against* the gradient: it raises the right class's score and lowers the others,
most of all the one that took the most probability.

```python
grad_z = softmax(np.array([1.0, 2.0, 3.0])) - np.array([1.0, 0.0, 0.0])
```
:::

::: exercise {#stable title="Large scores"}
`softmax(np.array([1000.0, 1001.0, 1002.0]))` gives `nan`: $e^{1000}$ overflows. Write a
function `softmax_stable(z)` that works for any scores, using the fact that subtracting a
constant from every score changes nothing. (Replace the whole line `softmax_stable = ???`
with your `def`.)
:::

```python {answer=stable}
softmax_stable = ???
```

```python {check=stable hide=code}
_out = np.array(softmax_stable(np.array([1000.0, 1001.0, 1002.0])), dtype=float)
th.check(bool(np.all(np.isfinite(_out))), "softmax_stable doesn't overflow")
th.check.approx(_out, softmax(np.array([0.0, 1.0, 2.0])), tol=1e-12, label="softmax_stable(1000, 1001, 1002) = softmax(0, 1, 2)")
th.check.approx(np.array(softmax_stable(np.array([-3.0, 0.5, 2.0])), dtype=float), softmax(np.array([-3.0, 0.5, 2.0])), tol=1e-12, label="softmax_stable agrees with softmax on small scores")
```

::: hint
Which constant? Subtract the **largest** score: then the biggest exponent is $e^0 = 1$ and
nothing can overflow.
:::

::: solution
Subtracting $\max_k z_k$ leaves the softmax unchanged (the factor $e^{-\max}$ cancels top
and bottom) and keeps every exponent at most 0. Every deep-learning library does this.

```python
def softmax_stable(z):
    e = np.exp(z - np.max(z))
    return e / e.sum()
```
:::

::: exercise {#three title="Three classes"}
Train a **softmax regression** (logistic regression for 3 classes) on the data below by
gradient descent, and store its accuracy on the same data as `acc3`. It should reach at
least 95%.

```text
blob_rng = np.random.default_rng(3)
centres = np.array([[0, 3], [-3, -1.5], [3, -1.5]])
labels3 = np.repeat([0, 1, 2], 100)
X3 = centres[labels3] + blob_rng.normal(0, 1, size=(300, 2))
```

The model: a $2 \times 3$ weight matrix $W$ and 3 biases $b$; the scores of all points at
once are `X3 @ W + b` (a $300 \times 3$ matrix, one row of 3 logits per point).
:::

```python {answer=three}
acc3 = ???
```

```python {check=three hide=code}
th.check(0.95 <= float(acc3) <= 1.0, "acc3: softmax regression gets at least 95% right")
```

::: hint
Gradient of the average loss: with `P` the $300 \times 3$ matrix of softmax probabilities
(row by row) and `Y` the one-hot labels (`np.eye(3)[labels3]`), the gradient with respect
to the logits is `(P - Y) / 300`. Then the chain rule: `X3.T @ G` for $W$, and
`G.sum(axis=0)` for $b$.
:::

::: hint
Row-wise stable softmax: subtract `Z.max(axis=1, keepdims=True)`, exponentiate, then
divide by `.sum(axis=1, keepdims=True)`. Start from zeros and try a step size of 0.5 for a
few hundred steps.
:::

::: solution
The predicted class is the one with the largest score, `argmax` along each row. The three
blobs are well apart, so accuracy is close to 100%.

```python
blob_rng = np.random.default_rng(3)
centres = np.array([[0, 3], [-3, -1.5], [3, -1.5]])
labels3 = np.repeat([0, 1, 2], 100)
X3 = centres[labels3] + blob_rng.normal(0, 1, size=(300, 2))
Y3 = np.eye(3)[labels3]
W3, b3 = np.zeros((2, 3)), np.zeros(3)
for _it in range(500):
    Z3 = X3 @ W3 + b3
    P3 = np.exp(Z3 - Z3.max(axis=1, keepdims=True))
    P3 = P3 / P3.sum(axis=1, keepdims=True)
    G3 = (P3 - Y3) / 300
    W3 = W3 - 0.5 * X3.T @ G3
    b3 = b3 - 0.5 * G3.sum(axis=0)
acc3 = np.mean((X3 @ W3 + b3).argmax(axis=1) == labels3)
```
:::
