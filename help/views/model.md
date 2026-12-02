---
title: Model view
summary: A model's layers with each weight matrix's spectrum against Marchenko–Pastur, a random slice of the loss landscape, and its sharpness.
keywords: [model, layers, weights, weight spectrum, marchenko-pastur, ks, outliers, heavy tail, loss landscape, loss slice, filter normalisation, li et al, random directions, sharpness, th.Model]
related: [ml/models, views/hessian, views/optimizer, ml/spectra]
---
# Model view

The default view of a `th.Model`: its anatomy (**Layers**) and a look at the loss around
the current weights (**Loss slice**). The sharpness λ_max (top Hessian eigenvalue, by
power iteration) is shown as a fact in both modes when the model has a loss.

## Try it

```python
import torch
torch.manual_seed(0)
X = torch.linspace(-2, 2, 64, dtype=torch.float64)[:, None]
y = torch.sin(2 * X)
net = torch.nn.Sequential(torch.nn.Linear(1, 32), torch.nn.Tanh(),
                          torch.nn.Linear(32, 32), torch.nn.Tanh(),
                          torch.nn.Linear(32, 1)).double()
M = th.Model(net, loss=torch.nn.functional.mse_loss, data=(X, y))
```

## Layers mode

The list shows every parameter tensor: name, shape, number of entries and Frobenius norm
(the bar compares norms). Click a weight matrix (↑ / ↓ move between them) to see its
spectrum and its facts in the inspector; vectors (biases) have no spectrum.

The spectrum is that of `WᵀW / n` for an `n × p` weight `W` (rows taken as samples), drawn
as bars, with the **Marchenko–Pastur** law that a random matrix of the same shape and
variance would follow (ratio γ = p/n, variance σ²). How to read it:

- **KS** is the Kolmogorov–Smirnov distance between the eigenvalues and the law (0 = same).
  At initialisation it is small; training moves it.
- **Outliers** (amber, dashed spikes) are eigenvalues beyond the law's support: directions
  the layer has learned, or a heavy tail (Martin & Mahoney, 2021).
- **Atom at 0**: with more columns than rows, that fraction of eigenvalues is exactly zero
  and left out of the bars.
- With fewer than 12 nonzero eigenvalues there is no density to speak of: they are drawn
  as labelled stems instead.

From Python: `th.query(M, "spectrum.layer", layer="2.weight")`.

## Loss slice mode

The loss along random directions through the current weights θ: `L(θ + α d₁ + β d₂)` for
α, β in [−span, span] (**2-D**: heatmap with contours, θ at the centre) or `L(θ + α d₁)`
(**1-D**: a curve). Directions are Gaussian and **filter-normalised** (Li et al., 2018):
each row of each weight is rescaled to the norm of that row of θ, and biases are not
moved, so slices of different models are comparable.

Caveats: a slice is two directions out of millions. It shows the loss's shape along those
directions only and can miss sharp directions entirely (the Hessian view shows them);
try other seeds before drawing conclusions. Colours rank the loss within the slice.

Hover for (α, β) and the loss; click to select a point (its loss and the difference from
the loss at θ).

## Controls and keys

| Control / key | Action |
|---|---|
| Layers / Loss slice (header) | mode |
| ↑ / ↓ | previous / next weight matrix (Layers) |
| M | Marchenko–Pastur curve on / off (Layers) |
| 1-D / 2-D, or 1 / 2 | slice dimension |
| span, seed | slice half-width and random directions; Enter to apply |
| C | contours (2-D slice) |
| drag, scroll, double-click or 0 | pan, zoom, reset |
| Esc | clear the selection |

From Python: `th.query(M, "model.loss_slice", dims=2, n=41, span=1.0, seed=0)` and
`th.query(M, "model.sharpness")`.
