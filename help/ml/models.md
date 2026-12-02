---
title: Models and their probes
summary: Wrap a torch module with its loss to inspect layers, weight spectra, loss-landscape slices, sharpness and the Hessian's spectral density.
keywords: [model, torch, nn.Module, hessian, spectral density, slq, lanczos, hvp, sharpness, loss landscape, loss slice, weight spectrum, heavy tail, th.Model]
related: [ml/optimizer-lab, ml/spectra, views/model, views/hessian]
---
# Models and their probes

`th.Model(net, loss=…, data=…)` turns a `torch.nn.Module` into an object Theorize can
probe. Open it in the **Model** view (layers, weight spectra, loss slices) or the **Hessian**
view (the Hessian's eigenvalue density).

```python
import torch
torch.manual_seed(1)
net = torch.nn.Sequential(torch.nn.Linear(2, 64), torch.nn.Tanh(), torch.nn.Linear(64, 1)).double()
X = torch.randn(200, 2, dtype=torch.float64)
y = (X[:, :1] * X[:, 1:]).tanh()
M = th.Model(net, loss=torch.nn.functional.mse_loss, data=(X, y))
```

`loss` is either a criterion `loss(pred, y)` used with `data=(X, y)` (full batch), or a
function of the network `loss(net) -> scalar` (then leave `data` out). Without a loss only
the structure probes work.

## Probes

| Probe | Query | What it is |
|---|---|---|
| layers | `model.layers` | every parameter: name, shape, size, norm |
| weight spectrum | `spectrum.layer` `{layer}` | eigenvalues of `WᵀW/n` for one weight matrix, with a Marchenko–Pastur fit: a random layer fits; training grows outliers and heavy tails |
| loss slice | `model.loss_slice` `{dims, n, span, seed}` | the loss along 1 or 2 random directions in parameter space, filter-normalised (Li et al., 2018) |
| sharpness | `model.sharpness` | λ_max of the loss Hessian by power iteration on Hessian–vector products |
| Hessian density | `spectrum.hessian` `{probes, steps}` | the whole eigenvalue density by stochastic Lanczos quadrature |

From Python: `th.query(M, "spectrum.hessian", probes=8, steps=60)`.

## How the Hessian density is computed

Theorize never forms the Hessian. Python runs Lanczos with Hessian–vector products (two
backward passes each) from a few random probe vectors and sends the tridiagonal
coefficients; the engine turns them into Gauss quadrature nodes and a smoothed density.
`probes × steps` Hessian–vector products are needed in all (8 × 60 = 480 by default).

Reading it: most mass sits near zero (flat directions); a few **outliers** to the right are
the sharp directions — λ_max among them, which bounds the stable learning rate (2/λ_max);
**negative** mass means the point is not a minimum (saddle-like directions). The trace
(Hutchinson's estimate) is the sum of all eigenvalues.

## Caveats

- Loss slices are 1-D or 2-D cuts through a space with thousands of dimensions; they show
  local shape, not the whole landscape, and depend on the random directions (change `seed`).
- Densities are smoothed (width σ); a single eigenvalue shows as a bump of that width.
