---
title: The optimizer lab and the edge of stability
summary: Run gradient descent (or momentum, Adam) on a model or a function and watch loss and sharpness against 2/η.
keywords: [optimizer, gradient descent, gd, sgd, momentum, adam, learning rate, sharpness, edge of stability, eos, 2/eta, lambda max, divergence, th.optimize]
related: [ml/models, views/optimizer, ml/spectra]
---
# The optimizer lab and the edge of stability

`th.optimize` runs an optimizer and records what it did, step by step: the loss, the
gradient norm, the **sharpness** (the largest eigenvalue λ_max of the loss's Hessian) and,
for low-dimensional problems, the path. The result is an `OptimizerRun`; open it in the
**Optimizer** view.

## Try it

```python
import torch
torch.manual_seed(0)
X = torch.linspace(-2, 2, 64, dtype=torch.float64)[:, None]
y = torch.sin(2 * X)
net = torch.nn.Sequential(torch.nn.Linear(1, 32), torch.nn.Tanh(), torch.nn.Linear(32, 1)).double()
M = th.Model(net, loss=torch.nn.functional.mse_loss, data=(X, y))

lr = th.param("lr", 0.1, 0.02, 0.2, log=True)
run = th.optimize(M, lr=float(lr), steps=2000, sharpness_every=50)
```

Drag `lr`: the cell re-runs (it reads `lr` at top level) and the view updates.

## The 2/η line

Gradient descent with step size η is stable on a quadratic only if λ_max < 2/η; above
that it diverges. On a neural network, full-batch GD typically **raises** the sharpness
during training ("progressive sharpening") until it reaches 2/η, then hovers there while
the loss keeps decreasing, unevenly: the *edge of stability* (Cohen et al., 2021). The
optimizer view draws 2/η as a dashed line so you can see it happen.

```python
late = [s for st, s in zip(run.history["sharpness_step"], run.history["sharpness"]) if st >= 1000]
th.check.approx(max(late), 2 / float(lr), tol=0.15, label="sharpness ≈ 2/η")
```

On a quadratic the threshold is exact:

```python
q = th.Function(lambda x, y: 0.5 * (x**2 + 10 * y**2))   # λ_max = 10, so 2/λ_max = 0.2
th.check(th.optimize(q, x0=(1, 1), lr=0.21, steps=100).diverged, "diverges above 0.2")
```

## Arguments

| Argument | Meaning |
|---|---|
| `target` | a `th.Model` (a copy is trained; your model is untouched — the trained copy is `run.result`), a function of several numbers (`th.Function`, a lambda) with `x0`, or a function of one vector with `x0` a list |
| `lr`, `steps` | step size η and number of steps |
| `optimizer` | `"gd"` (default), `"momentum"`, `"nesterov"` (`momentum=0.9`), `"adam"` (`betas`, `eps`) |
| `sharpness_every` | also measure λ_max every so many steps (power iteration on Hessian–vector products for models; the exact Hessian for small functions) |
| `x0` | starting point for functions |
| `record_every` | keep every k-th step in the history |

## What you get

- `run.history`: `step`, `loss`, `grad_norm`, `sharpness`, `sharpness_step` (lists).
- `run.final_loss`, `run.diverged`, `run.result` (the trained model, or the final point).
- For 2-D functions, `run.path` and a picture of the landscape under it.

Full-batch only for now (the whole of `data` each step); stochastic minibatches are a
planned option.
