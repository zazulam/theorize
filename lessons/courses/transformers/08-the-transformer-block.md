---
theorize: 1
---
# The transformer block

Attention lets tokens exchange information. A transformer wraps it with three more
ingredients into a **block**, and then stacks many identical blocks:

$$h = x + \operatorname{MHA}(\operatorname{LN}(x)), \qquad
\text{out} = h + \operatorname{MLP}(\operatorname{LN}(h)).$$

Read it as: normalise, let the tokens talk (attention), **add** the result back; normalise,
let each token think on its own (MLP), add that back. The new pieces are **layer norm**
(LN), the **MLP**, and the **residual** additions. This lesson builds each one in NumPy,
assembles a block, and checks it against the same block in torch.

## Layer norm

Layer norm rescales each token's vector so its entries have mean 0 and variance 1, then
applies a learned scale $\gamma$ and shift $\beta$ (one number per coordinate):

$$\mu = \frac1d \sum_m x_m, \qquad \sigma^2 = \frac1d \sum_m (x_m - \mu)^2, \qquad
\operatorname{LN}(x) = \gamma \odot \frac{x - \mu}{\sqrt{\sigma^2 + \varepsilon}} + \beta .$$

The small $\varepsilon$ (like $10^{-5}$) only prevents division by zero. Worked example,
$x = (1, 2, 3, 4)$ with $\gamma = 1$, $\beta = 0$, $\varepsilon = 0$: $\mu = 2.5$; the
deviations are $(-1.5, -0.5, 0.5, 1.5)$; $\sigma^2 = (2.25 + 0.25 + 0.25 + 2.25)/4 = 1.25$;
so $\operatorname{LN}(x) = (-1.5, -0.5, 0.5, 1.5)/\sqrt{1.25} \approx (-1.342, -0.447,
0.447, 1.342)$.

```python
import numpy as np

def layer_norm(X, gamma=1.0, beta=0.0, eps=1e-5):
    mu = X.mean(axis=-1, keepdims=True)
    var = X.var(axis=-1, keepdims=True)           # the 1/d variance, as in the formula
    return gamma * (X - mu) / np.sqrt(var + eps) + beta

x4 = np.array([1.0, 2.0, 3.0, 4.0])
th.check(np.allclose(layer_norm(x4, eps=0), np.array([-1.5, -0.5, 0.5, 1.5]) / np.sqrt(1.25)), "LN(1, 2, 3, 4) by hand")
th.check.approx(layer_norm(x4).mean(), 0.0, label="the output has mean 0")
th.check.approx(layer_norm(x4, eps=0).var(), 1.0, label="and variance 1")
```

Because it subtracts the mean and divides by the spread, layer norm doesn't care where a
vector sits or how big it is: $\operatorname{LN}(s x + b) = \operatorname{LN}(x)$ for any
$s > 0$ and any number $b$ added to every entry. Drag `scale` and `shift`: the input row
changes, the output row doesn't (up to the tiny $\varepsilon$).

```python
scale = th.param("scale", 1.0, 0.1, 10.0, log=True)
shift = th.param("shift", 0.0, -5.0, 5.0)
ln_in = (float(scale) * x4 + float(shift)).reshape(1, -1)
ln_out = layer_norm(ln_in)
```

::: view {of="ln_in" kind="matrix" height=130}
:::

::: view {of="ln_out" kind="matrix" height=130}
:::

```python
th.check(np.allclose(layer_norm(7 * x4 - 3, eps=0), layer_norm(x4, eps=0)), "LN(7x − 3) = LN(x)")
```

This keeps the numbers flowing through a deep stack at a steady size, which (lesson 4)
keeps attention scores in the range where softmax still learns. It acts on each token
separately: it never mixes tokens.

## The MLP: each token on its own

After attention, every token goes through the same small two-layer network (the kind you
built in the previous course), usually 4 times wider in the middle:

$$\operatorname{MLP}(x) = \operatorname{ReLU}(x W_1 + b_1)\, W_2 + b_2, \qquad W_1: d \times 4d,
\quad W_2: 4d \times d.$$

Applied to a matrix $X$ of tokens, it acts on each row **independently** with the same
weights: attention moves information *between* positions, the MLP processes it *within* a
position.

```python
def mlp(X, W1, b1, W2, b2):
    return np.maximum(0, X @ W1 + b1) @ W2 + b2

rng = np.random.default_rng(0)
d = 8
W1, b1 = rng.standard_normal((d, 4 * d)) / np.sqrt(d), rng.standard_normal(4 * d) * 0.1
W2, b2 = rng.standard_normal((4 * d, d)) / np.sqrt(4 * d), rng.standard_normal(d) * 0.1
X5 = rng.standard_normal((5, d))
Y5 = mlp(X5, W1, b1, W2, b2)
th.check(np.allclose(Y5[2], mlp(X5[2:3], W1, b1, W2, b2)[0]), "row 2 of the output depends only on row 2 of the input")
X5_changed = X5.copy(); X5_changed[4] += 1.0
th.check(np.allclose(mlp(X5_changed, W1, b1, W2, b2)[:4], Y5[:4]), "changing token 4 changes no other token's output")
```

## Residual connections

The block doesn't *replace* $x$ by $f(x)$; it computes $x + f(x)$. Each sublayer only
adds a correction to a running vector, often called the **residual stream**. The reason
is gradients. By the chain rule the derivative of a stack of layers is a product of
their Jacobians. Without residuals, if each layer shrinks a gradient a little, the product
shrinks exponentially with depth and the early layers can't learn. With residuals each
factor is $I + J_f$, and the identity part carries the gradient straight through.

The experiment: a stack of `tanh` layers with small random weights, with and without
residuals; the size of the gradient at the input, $|\partial (u\cdot \text{out})/\partial x|$,
computed by torch's backprop. The view shows $\log_{10}$ of it for depths 1 to 30: top row
plain, bottom row residual. Drag `sigma` (the weights' scale).

```python
import torch

def input_grad(depth, residual, sigma, d=16, seed=0):
    g = torch.Generator().manual_seed(seed)
    Ws = [torch.randn(d, d, generator=g, dtype=torch.float64) * sigma / d**0.5 for _ in range(depth)]
    x = torch.randn(d, generator=g, dtype=torch.float64, requires_grad=True)
    u = torch.randn(d, generator=g, dtype=torch.float64)
    h = x
    for W in Ws:
        h = h + torch.tanh(h @ W) if residual else torch.tanh(h @ W)
    (h @ u).backward()
    return x.grad.norm().item()

sigma = th.param("sigma", 0.5, 0.1, 1.5)
log_grads = np.array([[np.log10(input_grad(L, res, float(sigma))) for L in range(1, 31)] for res in (False, True)])
```

::: view {of="log_grads" kind="matrix" height=180}
:::

```python
th.check(input_grad(30, False, 0.5) < 1e-6, "30 plain layers: the gradient has all but vanished")
th.check(input_grad(30, True, 0.5) > 1.0, "30 residual layers: it arrives intact")
```

## A whole block

Now assemble: multi-head attention (lesson 6, here with biases) plus the pieces above.
The parameters are stored the way torch stores them, so that we can compare with torch
next: a linear layer keeps its weight as (out × in) and computes $x W^\top + b$.

```python
def softmax_rows(S):
    e = np.exp(S - S.max(axis=-1, keepdims=True))
    return e / e.sum(axis=-1, keepdims=True)

def mha(X, p, h):
    n, d = X.shape
    Wq, Wk, Wv = np.split(p["in_w"], 3)            # each d × d, torch layout
    bq, bk, bv = np.split(p["in_b"], 3)
    split = lambda M: M.reshape(n, h, d // h).transpose(1, 0, 2)
    Q, K, V = split(X @ Wq.T + bq), split(X @ Wk.T + bk), split(X @ Wv.T + bv)
    A = softmax_rows(Q @ K.transpose(0, 2, 1) / np.sqrt(d // h))
    heads = (A @ V).transpose(1, 0, 2).reshape(n, d)
    return heads @ p["out_w"].T + p["out_b"]

def block(X, p, h):
    H = X + mha(layer_norm(X, p["ln1_g"], p["ln1_b"]), p, h)
    return H + mlp(layer_norm(H, p["ln2_g"], p["ln2_b"]), p["fc1_w"].T, p["fc1_b"], p["fc2_w"].T, p["fc2_b"])
```

The same block written with torch's layers:

```python
class Block(torch.nn.Module):
    def __init__(self, d, h):
        super().__init__()
        self.h = h
        self.ln1, self.ln2 = torch.nn.LayerNorm(d), torch.nn.LayerNorm(d)
        self.attn = torch.nn.MultiheadAttention(d, h, batch_first=True)
        self.mlp = torch.nn.Sequential(torch.nn.Linear(d, 4 * d), torch.nn.ReLU(), torch.nn.Linear(4 * d, d))

    def forward(self, x):
        z = self.ln1(x)
        x = x + self.attn(z, z, z, need_weights=False)[0]
        return x + self.mlp(self.ln2(x))

torch.manual_seed(0)
tblock = Block(16, 4).double()
with torch.no_grad():                                 # give LN non-trivial γ, β so they're tested too
    for ln in (tblock.ln1, tblock.ln2):
        ln.weight.normal_(1.0, 0.2); ln.bias.normal_(0.0, 0.2)

params = {
    "ln1_g": tblock.ln1.weight, "ln1_b": tblock.ln1.bias,
    "in_w": tblock.attn.in_proj_weight, "in_b": tblock.attn.in_proj_bias,
    "out_w": tblock.attn.out_proj.weight, "out_b": tblock.attn.out_proj.bias,
    "ln2_g": tblock.ln2.weight, "ln2_b": tblock.ln2.bias,
    "fc1_w": tblock.mlp[0].weight, "fc1_b": tblock.mlp[0].bias,
    "fc2_w": tblock.mlp[2].weight, "fc2_b": tblock.mlp[2].bias,
}
params = {k: v.detach().numpy().copy() for k, v in params.items()}

X6 = np.random.default_rng(1).standard_normal((6, 16))
out_np = block(X6, params, h=4)
out_torch = tblock(torch.tensor(X6)[None])[0].detach().numpy()
th.check(out_np.shape == (6, 16), "a block maps n × d to n × d: blocks stack")
th.check(np.allclose(out_np, out_torch), "our NumPy block = the torch block")
```

Because a block's output has the same shape as its input, you can stack as many as you
like; GPT-2 small stacks 12 with $d = 768$.

## Counting parameters

Per block: two layer norms ($2d$ each), attention ($4d^2$ weights, $4d$ biases), and the
MLP ($d \cdot 4d + 4d$ for the first layer, $4d \cdot d + d$ for the second). In total
$12 d^2 + 13 d$.

```python
def n_params(m):
    return sum(p.numel() for p in m.parameters())

th.check(n_params(tblock) == 12 * 16**2 + 13 * 16, "the d = 16 block has 12d² + 13d parameters")
th.check(n_params(tblock.mlp) == 2 * n_params(tblock.attn) - 3 * 16, "the MLP holds about twice as many as attention")
```

::: exercise {#ln title="Layer norm by hand"}
Compute $\operatorname{LN}(2, 4, 6, 8)$ with $\gamma = 1$, $\beta = 0$, $\varepsilon = 0$
on paper, and store the exact four numbers as `y_ln`.
:::

```python {answer=ln}
y_ln = ???
```

```python {check=ln hide=code}
th.check(np.allclose(np.asarray(y_ln, dtype=float), layer_norm(np.array([2.0, 4, 6, 8]), eps=0)), "y_ln = LN(2, 4, 6, 8)")
```

::: hint
The mean is 5. The deviations are $(-3, -1, 1, 3)$. What's the average of their squares?
:::

::: solution
$\mu = 5$, deviations $(-3, -1, 1, 3)$, $\sigma^2 = (9 + 1 + 1 + 9)/4 = 5$, so
$\operatorname{LN} = (-3, -1, 1, 3)/\sqrt5 \approx (-1.342, -0.447, 0.447, 1.342)$. That's
exactly the worked example's answer for $(1, 2, 3, 4)$: of course, since
$(2, 4, 6, 8) = 2\,(1, 2, 3, 4)$ and layer norm ignores scale.

```python
y_ln = np.array([-3, -1, 1, 3]) / np.sqrt(5)
```
:::

A batch of tokens and layer-norm parameters for the next exercise:

```python
rz = np.random.default_rng(4)
Z = rz.standard_normal((3, 5)) * 3 + 2
gZ, bZ = rz.standard_normal(5), rz.standard_normal(5)
```

::: exercise {#lnrows title="Layer norm on every token"}
Apply layer norm with scale `gZ`, shift `bZ` and $\varepsilon = 10^{-5}$ to each row of `Z`,
**without** calling `layer_norm`, and store the result as `Z_ln`.
:::

```python {answer=lnrows}
Z_ln = ???
```

```python {check=lnrows hide=code}
_ref_ln = torch.nn.functional.layer_norm(torch.tensor(Z), (5,), torch.tensor(gZ), torch.tensor(bZ), eps=1e-5).numpy()
th.check(np.shape(Z_ln) == (3, 5), "Z_ln is 3 × 5")
th.check(np.allclose(Z_ln, _ref_ln), "Z_ln matches torch's layer_norm")
```

::: hint
Means and variances **per row**: `Z.mean(axis=1, keepdims=True)` and
`Z.var(axis=1, keepdims=True)`. `keepdims` keeps them as columns so they subtract from
every entry of their row.
:::

::: solution
```python
mu_Z = Z.mean(axis=1, keepdims=True)
var_Z = ((Z - mu_Z) ** 2).mean(axis=1, keepdims=True)
Z_ln = gZ * (Z - mu_Z) / np.sqrt(var_Z + 1e-5) + bZ
```

Note the variance divides by $d$, not $d - 1$: layer norm uses the plain average.
:::

::: exercise {#count64 title="A bigger block"}
How many parameters does one block (as above, with biases) have when $d = 64$? Store the
number as `count64`.
:::

```python {answer=count64}
count64 = ???
```

```python {check=count64 hide=code}
th.check(count64 == n_params(Block(64, 4)), "count64 is the parameter count of a d = 64 block")
```

::: hint
Use $12d^2 + 13d$, or count the pieces: two layer norms, attention's four $d \times d$
matrices and four bias vectors, and the MLP's two layers.
:::

::: solution
$12 \cdot 64^2 + 13 \cdot 64 = 49152 + 832 = 49984$. The $d^2$ terms dominate: doubling
the width roughly quadruples the parameters.

```python
count64 = 12 * 64**2 + 13 * 64
```
:::

::: exercise {#identity title="A block that does nothing"}
Make a copy of `params` in which the attention's output projection (`out_w`, `out_b`) and
the MLP's second layer (`fc2_w`, `fc2_b`) are all zeros. Run `block` on `X6` with it
($h = 4$) and store the output as `out_zero`. Before you run it, predict what you'll get.
:::

```python {answer=identity}
out_zero = ???
```

```python {check=identity hide=code}
th.check(np.shape(out_zero) == (6, 16), "out_zero is 6 × 16")
th.check(np.allclose(out_zero, X6), "with both branches zeroed, the block is the identity")
```

::: hint
`p0 = {k: v.copy() for k, v in params.items()}`, then set `p0["out_w"] = 0 * p0["out_w"]`
and so on.
:::

::: solution
Each branch ends in the zeroed layer, so both branches output 0 and only the residuals
remain: `out_zero` is `X6` itself. Some models initialise these last layers at or near
zero, so that a deep network starts as (nearly) the identity and each block learns a
small correction.

```python
p0 = {k: v.copy() for k, v in params.items()}
for k in ("out_w", "out_b", "fc2_w", "fc2_b"):
    p0[k] = np.zeros_like(p0[k])
out_zero = block(X6, p0, h=4)
```
:::

::: exercise {#sphere title="Where layer norm puts things"}
With $\gamma = 1$, $\beta = 0$, $\varepsilon = 0$, every output of layer norm in width $d$
has the **same length**. Find that length as a formula in $d$, and store its value for
$d = 16$ as `r16`.
:::

```python {answer=sphere}
r16 = ???
```

```python {check=sphere hide=code}
_rows = layer_norm(np.random.default_rng(9).standard_normal((50, 16)) * 5 + 1, eps=0)
th.check(np.allclose(np.linalg.norm(_rows, axis=1), r16), "every layer-normed row of width 16 has length r16")
```

::: hint
The output $y$ has mean 0 and variance 1, so $\frac1d \sum_m y_m^2 = 1$. What is
$|y|^2 = \sum_m y_m^2$?
:::

::: solution
Variance 1 with mean 0 means $\frac1d\sum y_m^2 = 1$, so $|y|^2 = d$ and $|y| = \sqrt d$;
for $d = 16$ that is 4. Layer norm puts every token on a sphere of radius $\sqrt d$ (inside
the hyperplane of vectors with mean 0) before $\gamma$ and $\beta$ move it.

```python
r16 = np.sqrt(16)
```
:::
