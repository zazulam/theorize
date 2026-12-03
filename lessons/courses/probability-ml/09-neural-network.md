---
theorize: 1
---
# A tiny neural network, and backpropagation by hand

Logistic regression draws a straight line between classes. Many problems need a curved
boundary. A **neural network** gets one by stacking simple pieces: linear maps (matrices)
with a bend (a **nonlinearity**) in between. This lesson builds the smallest interesting
one by hand, computes its gradients by hand with the chain rule (**backpropagation**), and
then trains it.

## A problem no line can solve: XOR

Four points: $(0,0)$ and $(1,1)$ are class 0, $(0,1)$ and $(1,0)$ are class 1 ("exactly
one input is on", the exclusive or). No straight line puts the two 1's on one side and the
two 0's on the other.

Logistic regression agrees. At $w = 0$, $b = 0$ it predicts $p = \tfrac12$ everywhere, and
the gradient there is exactly zero: the best it can do is a coin flip, with loss
$\log 2$.

```python
import numpy as np
import torch

X_xor = np.array([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]])
y_xor = np.array([0.0, 1.0, 1.0, 0.0])

def sigmoid(z):
    return 1 / (1 + np.exp(-z))

_p0 = sigmoid(X_xor @ np.zeros(2) + 0.0)
th.check.approx(X_xor.T @ (_p0 - y_xor) / 4, np.zeros(2), tol=1e-12, label="the logistic-regression gradient is zero at w = 0")
th.check.approx(np.mean(_p0 - y_xor), 0.0, tol=1e-12, label="… and for b too: it's stuck at p = 1/2")
```

(Logistic regression's loss is a single bowl, with no other valleys, so a point with zero
gradient is the best it can do.)

## Adding a hidden layer

Give the model a **hidden layer** of two units, each a logistic-regression-like unit with
a bend:

$$h = \tanh(W_1 x + b_1), \qquad p = \sigma(w_2 \cdot h + b_2).$$

$\tanh$ is an S-shaped curve like the sigmoid, but going from $-1$ to $1$:
$\tanh(a) = 2\sigma(2a) - 1$. Here $x$ is the 2-vector input, $W_1$ a $2 \times 2$ matrix,
$b_1$ a 2-vector, $h$ the 2 hidden values, and $w_2$, $b_2$ the output unit's weights.

Weights chosen by hand solve XOR. Unit 1 asks "is $x_1 + x_2 > 0.5$?" (at least one input
on), unit 2 asks "is $x_1 + x_2 > 1.5$?" (both on), and the output says "unit 1 but not
unit 2":

$$W_1 = \begin{pmatrix} 10 & 10 \\ 10 & 10 \end{pmatrix},\ b_1 = \begin{pmatrix} -5 \\ -15 \end{pmatrix}, \qquad w_2 = (10, -10),\ b_2 = -10.$$

```python
W1_hand = np.array([[10.0, 10.0], [10.0, 10.0]])
b1_hand = np.array([-5.0, -15.0])
w2_hand = np.array([10.0, -10.0])
b2_hand = -10.0

def forward(x, W1, b1, w2, b2):
    h = np.tanh(W1 @ x + b1)
    return sigmoid(w2 @ h + b2)

for _x, _y in zip(X_xor, y_xor):
    print(f"x = {_x}: hidden = {np.round(np.tanh(W1_hand @ _x + b1_hand), 3)}, p = {forward(_x, W1_hand, b1_hand, w2_hand, b2_hand):.5f}, label {_y:.0f}")
th.check(all(abs(forward(xi, W1_hand, b1_hand, w2_hand, b2_hand) - yi) < 0.001 for xi, yi in zip(X_xor, y_xor)),
         "the hand-wired network gets XOR right")
```

Seen over the whole plane, the network's output $p(x_1, x_2)$ is high on a diagonal band
between two parallel lines: a boundary no single line could make. `k` scales the hidden
weights; small $k$ blurs the band.

```python
k = th.param("k", 10, 0.5, 20)
xor_net = th.Function(lambda x1, x2: 1 / (1 + th.exp(-10 * (th.tanh(k * (x1 + x2 - 0.5)) - th.tanh(k * (x1 + x2 - 1.5)) - 1))))
```

::: view {of="xor_net" kind="contour" height=320}
camera: {cx: 0.5, cy: 0.5, span: 3}
:::

::: exercise {#fwd title="A forward pass"}
Compute the output $p$ of the hand-wired network for the input $x = (1, 0)$ yourself: first
the two hidden values, then the output. Store it as `p_10`.
:::

```python {answer=fwd}
p_10 = ???
```

```python {check=fwd hide=code}
th.check.approx(float(p_10), 1 / (1 + np.exp(-10 * (np.tanh(5) - np.tanh(-5) - 1))), tol=1e-9, label="p_10 = network output at (1, 0)")
```

::: hint
Hidden: $\tanh(10 \cdot 1 + 10 \cdot 0 - 5) = \tanh 5$ and $\tanh(10 - 15) = \tanh(-5)$.
:::

::: hint
Output score: $10 \tanh 5 - 10 \tanh(-5) - 10$; then apply the sigmoid.
:::

::: solution
$\tanh 5 \approx 0.99991$, so the score is $10 \cdot 0.99991 + 10 \cdot 0.99991 - 10 \approx
9.998$, and $p = \sigma(9.998) \approx 0.99995$.

```python
hidden_10 = np.tanh(W1_hand @ np.array([1.0, 0.0]) + b1_hand)
p_10 = sigmoid(w2_hand @ hidden_10 + b2_hand)
```
:::

::: exercise {#count title="Counting parameters"}
A classic network for 28×28-pixel digit images has 784 inputs, one hidden layer of 128
units, and 10 outputs (one score per digit, fed to a softmax). Each layer has a weight
matrix and a bias vector. How many parameters does it have? Store it as `n_params`.
:::

```python {answer=count}
n_params = ???
```

```python {check=count hide=code}
_mlp = torch.nn.Sequential(torch.nn.Linear(784, 128), torch.nn.ReLU(), torch.nn.Linear(128, 10))
th.check(int(n_params) == sum(q.numel() for q in _mlp.parameters()), "n_params = number of weights and biases")
```

::: hint
The first layer maps 784 numbers to 128: a $128 \times 784$ matrix plus 128 biases.
:::

::: solution
$128 \cdot 784 + 128 + 10 \cdot 128 + 10 = 100\,352 + 128 + 1280 + 10 = 101\,770$. Almost all
of them are in the first matrix.

```python
n_params = 128 * 784 + 128 + 10 * 128 + 10
```
:::

## The chain rule

Hand-wiring doesn't scale; we want gradient descent to find the weights. For that we need
the derivative of the loss with respect to every weight, through all the layers.

The tool is the **chain rule**: if $y = f(u)$ and $u = g(w)$, then

$$\frac{dy}{dw} = \frac{dy}{du} \cdot \frac{du}{dw}.$$

Wiggle $w$; it wiggles $u$ by a factor $du/dw$, which wiggles $y$ by a further factor
$dy/du$. Rates multiply along the chain.

**Worked example.** One unit, $p = \sigma(wx + b)$. With $u = wx + b$:
$\frac{dp}{dw} = \sigma'(u) \cdot x = \sigma(u)\big(1 - \sigma(u)\big)\,x$.

```python
x_in, b_in = 2.0, 0.5

def unit_out(w):
    return sigmoid(w * x_in + b_in)

_h = 1e-6
_slope = (unit_out(0.3 + _h) - unit_out(0.3 - _h)) / (2 * _h)       # numerical slope, as in lesson 6
th.check.approx(_slope, unit_out(0.3) * (1 - unit_out(0.3)) * x_in, tol=1e-8, label="chain rule: σ'(u) · du/dw")
```

::: exercise {#chain title="One neuron, squared error"}
Let $p = \sigma(wx + b)$ and $L = (p - y)^2$ with $x = 2$, $b = 0$, $y = 1$. Use the chain
rule to compute $dL/dw$ at $w = 0.5$. Store it as `dL_dw`.
:::

```python {answer=chain}
dL_dw = ???
```

```python {check=chain hide=code}
_wt = torch.tensor(0.5, dtype=torch.float64, requires_grad=True)
((torch.sigmoid(_wt * 2.0) - 1.0)**2).backward()
th.check.approx(float(dL_dw), _wt.grad.item(), tol=1e-9, label="dL_dw = dL/dw at w = 0.5")
```

::: hint
Three links: $\frac{dL}{dp} = 2(p - y)$, $\frac{dp}{du} = p(1 - p)$, $\frac{du}{dw} = x$.
:::

::: solution
$u = 1$, $p = \sigma(1) \approx 0.731$, so
$dL/dw = 2(0.731 - 1) \cdot 0.731 \cdot 0.269 \cdot 2 \approx -0.212$. Negative: increasing
$w$ lowers the loss, so gradient descent will increase it.

```python
p_chain = sigmoid(0.5 * 2 + 0)
dL_dw = 2 * (p_chain - 1) * p_chain * (1 - p_chain) * 2
```
:::

## Backpropagation

For the network, write the forward pass as a chain of small steps and keep every
intermediate value. For one example $(x, y)$ with cross-entropy loss:

$$a = W_1 x + b_1,\quad h = \tanh(a),\quad z = w_2 \cdot h + b_2,\quad p = \sigma(z),\quad L = -\big(y \log p + (1-y)\log(1-p)\big).$$

Then go **backwards**, each step multiplying by one local derivative (the chain rule). Write
$\bar v$ for $\partial L/\partial v$:

| step | rule | why |
|---|---|---|
| $\bar z = p - y$ | "prediction minus truth" | lesson 8 |
| $\bar w_2 = \bar z\, h$, $\ \bar b_2 = \bar z$ | $z = w_2 \cdot h + b_2$ | |
| $\bar h = \bar z\, w_2$ | same | |
| $\bar a = \bar h \odot (1 - h^2)$ | $\tanh'(a) = 1 - \tanh^2(a)$ | $\odot$: multiply entry by entry |
| $\bar W_1 = \bar a\, x^\top$, $\ \bar b_1 = \bar a$ | $a = W_1 x + b_1$ | $\bar W_1[i, j] = \bar a_i x_j$ |

One backward sweep, about as much work as the forward pass, gives *every* partial
derivative. That's **backpropagation**, and it's how all neural networks are trained.
Let's do it with some arbitrary weights, and compare with PyTorch's automatic version:

```python
W1_ex = np.array([[0.5, -0.4], [0.3, 0.8]])
b1_ex = np.array([0.1, -0.2])
w2_ex = np.array([1.2, -0.7])
b2_ex = 0.05

def backprop(x, y, W1, b1, w2, b2):
    a = W1 @ x + b1                 # forward, keeping every intermediate value
    h = np.tanh(a)
    z = w2 @ h + b2
    p = sigmoid(z)
    z_bar = p - y                   # backward, one chain-rule step at a time
    w2_bar, b2_bar = z_bar * h, z_bar
    h_bar = z_bar * w2
    a_bar = h_bar * (1 - h**2)
    W1_bar, b1_bar = np.outer(a_bar, x), a_bar
    return W1_bar, b1_bar, w2_bar, b2_bar

def autograd(x, y, W1, b1, w2, b2):
    params = [torch.tensor(v, dtype=torch.float64, requires_grad=True) for v in (W1, b1, w2, b2)]
    tW1, tb1, tw2, tb2 = params
    z = tw2 @ torch.tanh(tW1 @ torch.tensor(x) + tb1) + tb2
    torch.nn.functional.binary_cross_entropy_with_logits(z, torch.tensor(float(y), dtype=torch.float64)).backward()
    return [q.grad.numpy() for q in params]

_mine = backprop(np.array([1.0, 2.0]), 1, W1_ex, b1_ex, w2_ex, b2_ex)
_torch = autograd(np.array([1.0, 2.0]), 1, W1_ex, b1_ex, w2_ex, b2_ex)
for _name, _g1, _g2 in zip(["W1", "b1", "w2", "b2"], _mine, _torch):
    th.check.approx(np.array(_g1), _g2, tol=1e-12, label=f"backprop by hand = autograd for {_name}")
print("∂L/∂W1 =\n", _mine[0])
```

::: exercise {#bp title="Backprop for another example"}
For the same weights (`W1_ex`, `b1_ex`, `w2_ex`, `b2_ex`), work out $\partial L/\partial W_1$
for the example $x = (-1, 0.5)$ with label $y = 0$. Follow the table step by step (you may
use NumPy for the arithmetic, but not `backprop` or `autograd`). Store the $2 \times 2$
matrix as `gW1`.
:::

```python {answer=bp}
gW1 = ???
```

```python {check=bp hide=code}
th.check.approx(np.array(gW1, dtype=float), autograd(np.array([-1.0, 0.5]), 0, W1_ex, b1_ex, w2_ex, b2_ex)[0], tol=1e-9, label="gW1 = ∂L/∂W1 for x = (−1, 0.5), y = 0")
```

::: hint
Forward first: `a_ex = W1_ex @ x_ex + b1_ex`, `h_ex = np.tanh(a_ex)`, then $z$ and $p$.
:::

::: hint
Backward: $\bar z = p - 0$, $\bar h = \bar z\, w_2$, $\bar a = \bar h \odot (1 - h^2)$, and
$\bar W_1$ is the outer product `np.outer(a_bar, x_ex)`.
:::

::: solution
Each row $i$ of $\bar W_1$ is $\bar a_i$ times the input $x$: a weight's gradient is "the
error signal arriving at its unit" times "the input it multiplies".

```python
x_ex = np.array([-1.0, 0.5])
h_ex = np.tanh(W1_ex @ x_ex + b1_ex)
p_ex = sigmoid(w2_ex @ h_ex + b2_ex)
a_bar_ex = (p_ex - 0) * w2_ex * (1 - h_ex**2)
gW1 = np.outer(a_bar_ex, x_ex)
```
:::

## Training the network

Now let gradient descent find the weights. PyTorch builds the network from layers
(`Linear` is $Wx + b$) and computes the gradients by backpropagation; `th.Model` wraps it
with its loss and data so Theorize can train and inspect it. This one has 8 hidden units.
Drag `lr_net` and watch the loss curve in the optimizer lab:

```python
X_t = torch.tensor(X_xor)
y_t = torch.tensor(y_xor)[:, None]
torch.manual_seed(0)
xor_mlp = torch.nn.Sequential(torch.nn.Linear(2, 8), torch.nn.Tanh(), torch.nn.Linear(8, 1)).double()
M_xor = th.Model(xor_mlp, loss=torch.nn.functional.binary_cross_entropy_with_logits, data=(X_t, y_t))

lr_net = th.param("lr_net", 1.0, 0.05, 3, log=True)
net_run = th.optimize(M_xor, lr=float(lr_net), steps=1000)
print(net_run)
print("predictions:", torch.sigmoid(net_run.result.net(X_t)).detach().numpy().ravel().round(3))
```

::: view {of="net_run" kind="optimizer" height=300}
:::

The loss often sits on a plateau near $\log 2 \approx 0.69$ for a while (the network is
still a coin flip), then drops quickly once the hidden units specialise. The **Model** view
shows the trained network's layers and a slice of its loss landscape:

::: view {of="M_xor" kind="model" height=320}
:::

```python
_fixed_run = th.optimize(M_xor, lr=1.0, steps=1000)
_pred = torch.sigmoid(_fixed_run.result.net(X_t)).detach().numpy().ravel()
th.check(bool(np.all(np.abs(_pred - y_xor) < 0.05)), "the trained network solves XOR")
th.check(_fixed_run.final_loss < 0.01, "and its loss is close to 0")
```

## A curved boundary

XOR is tiny. Here is a dataset that really needs a curve: one class inside a disc, the
other in a ring around it.

```python
_r4 = np.random.default_rng(4)
_angle = _r4.uniform(0, 2 * np.pi, 200)
_radius = np.where(np.arange(200) < 100, _r4.uniform(0, 1, 200), _r4.uniform(1.5, 2.5, 200))
X_ring = np.column_stack([_radius * np.cos(_angle), _radius * np.sin(_angle)])
y_ring = (np.arange(200) >= 100).astype(float)
rings = th.Dataset(X_ring, labels=y_ring.astype(int), label_names=["inside", "ring"])

torch.manual_seed(1)
ring_mlp = torch.nn.Sequential(torch.nn.Linear(2, 16), torch.nn.Tanh(), torch.nn.Linear(16, 1)).double()
M_ring = th.Model(ring_mlp, loss=torch.nn.functional.binary_cross_entropy_with_logits,
                  data=(torch.tensor(X_ring), torch.tensor(y_ring)[:, None]))
ring_run = th.optimize(M_ring, lr=0.05, steps=500, optimizer="adam")
_ring_acc = np.mean((ring_run.result.net(torch.tensor(X_ring))[:, 0] > 0).numpy() == (y_ring == 1))
print(f"accuracy {_ring_acc:.1%}, final loss {ring_run.final_loss:.4f}")
th.check(_ring_acc >= 0.98, "a 16-unit network separates the disc from the ring")
```

::: view {of="rings" kind="projection" height=300}
:::

(`adam` is a refinement of gradient descent that adapts the step size per parameter; it's
the usual choice for neural networks.)

::: exercise {#train title="Train it yourself"}
Train a 2–3–1 network ($W_1$ is $3 \times 2$) on XOR with **your own** gradient descent and
backpropagation in NumPy: no PyTorch. Start from

```text
init_rng = np.random.default_rng(0)
W1t = init_rng.normal(0, 1, size=(3, 2))
b1t = np.zeros(3)
w2t = init_rng.normal(0, 1, size=3)
b2t = 0.0
```

and use the **average** loss over the four examples, step size 1, and a few thousand steps.
Store the trained parameters as `W1t`, `b1t`, `w2t`, `b2t`. The check runs your network on
the four inputs.
:::

```python {answer=train}
W1t = ???
b1t = ???
w2t = ???
b2t = ???
```

```python {check=train hide=code}
_preds = np.array([forward(xi, np.array(W1t), np.array(b1t), np.array(w2t), float(b2t)) for xi in X_xor])
th.check(bool(np.all(np.abs(_preds - y_xor) < 0.05)), "your trained network solves XOR")
th.check(float(np.mean(-y_xor * np.log(_preds) - (1 - y_xor) * np.log(1 - _preds))) < 0.01, "its average loss is below 0.01")
```

::: hint
In each step, add up the gradients from the four examples (from `backprop`, or your own
version of it) and divide by 4; then take one step: `W1t = W1t - 1.0 * gW1_avg`, and the
same for the others.
:::

::: hint
All four examples at once, with matrices: `A = X_xor @ W1t.T + b1t` (a $4 \times 3$ matrix,
one row per example), `H = np.tanh(A)`, `p = sigmoid(H @ w2t + b2t)`. Backwards:
`z_bar = (p - y_xor) / 4`, `w2_bar = H.T @ z_bar`, `A_bar = np.outer(z_bar, w2t) * (1 - H**2)`,
`W1_bar = A_bar.T @ X_xor`.
:::

::: solution
The batched version of the backprop table, repeated 5000 times. The loss falls to about
$0.0005$.

```python
init_rng = np.random.default_rng(0)
W1t = init_rng.normal(0, 1, size=(3, 2))
b1t = np.zeros(3)
w2t = init_rng.normal(0, 1, size=3)
b2t = 0.0
for _t in range(5000):
    A_t = X_xor @ W1t.T + b1t
    H_t = np.tanh(A_t)
    p_t = sigmoid(H_t @ w2t + b2t)
    z_bar_t = (p_t - y_xor) / 4
    A_bar_t = np.outer(z_bar_t, w2t) * (1 - H_t**2)
    W1t = W1t - 1.0 * (A_bar_t.T @ X_xor)
    b1t = b1t - 1.0 * A_bar_t.sum(axis=0)
    w2t = w2t - 1.0 * (H_t.T @ z_bar_t)
    b2t = b2t - 1.0 * z_bar_t.sum()
```
:::

## Where this leads

Everything in a modern language model is in this course:

- **probabilities** for the next word, from a **softmax** over scores (lesson 8);
- trained by minimising **cross-entropy**, i.e. maximising the likelihood of real text
  (lessons 5 and 8);
- by **gradient descent** (lesson 6) with gradients from **backpropagation** (this lesson);
- built from **matrices** and nonlinearities: the network here is
  `Linear → tanh → Linear`, and every transformer layer contains exactly such an MLP.

What a transformer adds is **attention**: a way for each word to look at the others,
weighted by a softmax. That's the next course.
