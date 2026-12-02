---
title: Hessian view
summary: The eigenvalue density of a model's loss Hessian by stochastic Lanczos quadrature, with λ_max, negative mass and the Hutchinson trace.
keywords: [hessian, spectral density, eigenvalue density, slq, stochastic lanczos quadrature, lanczos, hvp, hessian-vector product, outliers, bulk, sharpness, lambda max, negative curvature, trace, hutchinson]
related: [ml/models, views/model, views/optimizer, ml/spectra]
---
# Hessian view

Shows the distribution of the eigenvalues of the Hessian of a `th.Model`'s loss at its
current weights, without forming the matrix: a few random probe vectors, a few dozen
Hessian–vector products each (Lanczos), and Gaussian quadrature (Ghorbani et al., 2019).

## Try it

```python
import torch
torch.manual_seed(1)
net = torch.nn.Sequential(torch.nn.Linear(2, 64), torch.nn.Tanh(), torch.nn.Linear(64, 1)).double()
X = torch.randn(200, 2, dtype=torch.float64)
y = (X[:, :1] * X[:, 1:]).tanh()
M = th.Model(net, loss=torch.nn.functional.mse_loss, data=(X, y))
trained = th.optimize(M, lr=0.05, steps=500, optimizer="adam").result
```

Click `trained` in the Objects list (it opens in the Model view), then pick **Hessian spectrum** in the view header's "Show as" menu.

## Reading it

- **The curve** is the smoothed eigenvalue density. Trained networks show a **bulk** of
  many eigenvalues near zero and a few **outliers** far to the right. The outliers are the
  sharp directions of the loss (roughly one per class or output direction in classifiers,
  Papyan 2019); the bulk is the many nearly flat ones.
- Use the **Log** mode (the default) to see outliers: their mass is tiny, so on a linear
  axis they vanish next to the bulk.
- **λ_max** (dashed line) is the sharpness. Gradient descent with step η is stable only
  if λ_max < 2/η (see the optimizer view).
- **Negative mass** (shaded sky, under λ < 0) is the fraction of eigenvalues below zero:
  directions of negative curvature. The chip pairs it with λ_min for scale: many tiny
  negative eigenvalues near a minimum are normal, so the chip also gives the
  **significant** part, eigenvalues below −10⁻³·λ_max. If that is not ~0, the point is a
  saddle at the scale that matters.
- **Trace** is Hutchinson's estimate (mean of vᵀHv over the probes) ± its standard error.
- **Nodes** (the rug under the axis) are the quadrature nodes: Ritz values, with stem
  height by weight. The density is these nodes smoothed (σ in the method line).

Caveats: it is an estimate. More **probes** make the density more reliable; more **steps**
resolve more of the spectrum (isolated outliers converge first; the bulk's shape needs
more). Each run costs probes × steps Hessian–vector products, so it can take a few
seconds; the previous picture stays until the new one arrives.

## Controls and keys

| Control / key | Action |
|---|---|
| probes (1–32, default 8), steps (2–200, default 60) | Lanczos settings; Enter to apply |
| Log / Linear (header), L | density axis |
| R | show / hide the nodes |
| click near λ_max, or M | select λ_max: inspector shows λ_max, λ_min, the GD bound 2/λ_max, negative mass, trace |
| click a node, ← / → | select a node (value, weight, ≈ number of eigenvalues it stands for) |
| drag, scroll, double-click or 0 | pan, zoom, reset the λ axis |
| Esc | clear the selection |

From Python: `th.query(M, "spectrum.hessian", probes=8, steps=60)`.
