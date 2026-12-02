---
title: Optimizer view (optimizer lab)
summary: Loss, sharpness against the 2/η line, and gradient norm per step of an optimizer run; for functions of two variables, the path over the loss landscape.
keywords: [optimizer, optimizer lab, OptimizerRun, loss curve, sharpness, lambda max, 2/eta, edge of stability, eos, divergence, gradient norm, path, landscape, th.optimize]
related: [ml/optimizer-lab, views/hessian, views/model]
---
# Optimizer view (optimizer lab)

Shows an `OptimizerRun` (from `th.optimize(...)`): what the optimizer did, step by step.

## Try it

```python
import torch
torch.manual_seed(0)
X = torch.linspace(-2, 2, 64, dtype=torch.float64)[:, None]
y = torch.sin(2 * X)
net = torch.nn.Sequential(torch.nn.Linear(1, 32), torch.nn.Tanh(), torch.nn.Linear(32, 1)).double()
M = th.Model(net, loss=torch.nn.functional.mse_loss, data=(X, y))
run = th.optimize(M, lr=0.1, steps=2000, sharpness_every=50)

q = th.Function(lambda x, y: 0.5 * (x**2 + 10 * y**2))
calm = th.optimize(q, x0=(1.0, 1.0), lr=0.19, steps=100)
wild = th.optimize(q, x0=(1.0, 1.0), lr=0.21, steps=100)
```

Click `run` in the Objects list; open `calm` and `wild` and switch to **Path**.

## Curves mode

Panels share one step axis:

- **loss**, on a log scale by default (a linear scale is used when some loss is ≤ 0).
- **sharpness λ_max**, the top eigenvalue of the loss's Hessian, when the run tracked it
  (`sharpness_every=…`), one dot per measurement. The dashed amber line is **2/η**
  (η is the learning rate). On a quadratic, gradient descent is stable exactly while
  λ_max < 2/η. On neural networks, sharpness typically rises until it meets 2/η and then
  hovers just below it while the loss keeps falling, unevenly: the *edge of stability*
  (Cohen et al., 2021). The panel title reads it off for you, e.g. "at end ≈ 19.1 vs
  2/η = 20 (95%)".
- **gradient norm** ‖∇L‖ (log scale), when switched on.

When the run **diverged**, a red dashed line marks the step from which the loss stays
above its starting value, labelled "✗ diverged from step k".

Hover for a readout of step, loss, λ_max (the nearest measurement, with its step when it
differs) and gradient norm. Click to select a step: the inspector shows its loss,
sharpness, λ_max as a percentage of 2/η, gradient norm and (for functions) the point.

## Path mode

For runs on functions (`th.optimize(f, x0=…)`), the path drawn over the loss landscape:
colours rank the loss in the region, lines are contours. ◇ marks the start, a filled
circle the end (✗ if the run diverged), dots the individual steps. Hover a step for its
loss; click it to select it (the selection is shared with Curves). Paths in more than two
dimensions show their first two coordinates without a landscape. Model runs have no path.

The axes keep equal scales, so an ill-conditioned bowl looks as elongated as it is; very
elongated regions (a diverging path) get independent scales.

## Tools and keys

| Key | Action |
|---|---|
| L | log / linear loss axis |
| G | gradient-norm panel |
| C | contours (Path) |
| ← / → (Shift: ×10) | previous / next step; Home / End: first / last |
| Esc | clear the selection |
| 0, or double-click | reset zoom |

Drag to pan and scroll to zoom along the step axis (Curves) or the plane (Path).
