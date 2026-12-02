---
title: Equivariance view
summary: The equivariance error of a function per group element, against the tolerance, and the commutative diagram x → g·x → f(g·x) versus f(x) → g·f(x) as images for one element and input.
keywords: [equivariance, invariance, equivariant network, th.equivariance, commutative diagram, group action, rotation, reflection, shift, relative error, tolerance, symmetrize]
related: [algebra/equivariance, views/representation, ml/models]
---
# Equivariance view

Shows a report from `th.equivariance(f, xs, actions)`: for each group element $g$, how far
$f(g dot x)$ is from $g dot f(x)$ (or from $f(x)$ for an invariant $f$), and the images
behind one of those numbers.

## Try it

```python
import torch
torch.manual_seed(0)
cnn = torch.nn.Sequential(
    torch.nn.Conv2d(1, 8, 3, padding=1, padding_mode="circular"), torch.nn.ReLU(),
    torch.nn.Conv2d(8, 1, 3, padding=1, padding_mode="circular"),
)
xs = torch.randn(8, 1, 16, 16)
with torch.no_grad():
    plain = th.equivariance(cnn, xs, th.actions.rotations())
```

Click `plain` in the Objects list; it opens in this view.

## Reading it

- **Verdict** (first chip): "equivariant under $C_4$: max error 5.1e−8" in green, or
  "not equivariant: error 1.06 at r" in red. The next chip gives the tolerance, the number
  of group elements and inputs, and how the group acts on the outputs.
- **Bars**: the relative error $norm(f(g dot x) - g dot f(x)) / norm(f(x))$ per element,
  averaged over the inputs, on a log axis (L for linear). A tick above a bar marks the
  largest error over the inputs. Green bars are within the **tolerance** (dashed line),
  red ones above it. The identity's error is exactly 0, drawn as a stub on the axis.
  Shifts of $ZZ_n$ are labelled $t^k$ (shift by $k$).
- **Diagram** for the picked element $g$ (default: the worst) and one input $x$: the top
  path applies $g$ then $f$, giving $f(g dot x)$; the bottom path applies $f$ then $g$,
  giving $g dot f(x)$. On the right, their **difference**. If $f$ is equivariant, the two
  right-hand images match and the difference is blank. Images use a diverging scale
  (sky negative, warm positive): inputs share one scale, the outputs and the difference
  another, so a small difference looks small. **Amplify difference** (A) gives the
  difference its own scale to show the pattern of the error. The scales are at the bottom.
- **Invariant reports** with vector outputs (classifiers): the outputs are shown as paired
  bars per component, $f(g dot x)$ in blue against $f(x)$ in grey.

## Controls and keys

| Control / key | Action |
|---|---|
| click a bar, ← / → | pick the element (the inspector shows its mean and largest error and the verdict) |
| W | pick the worst element |
| ‹ ›, ↑ / ↓, [ / ] | previous / next input from the batch |
| Log, L | log or linear error axis |
| Amplify difference, A | the difference on its own colour scale |
| hover a bar | the element's errors in a card and the status bar |
| Esc | clear the selection |

From Python: `plain.equivariant`, `plain.max_error`, `th.query(plain, "eq.example", element=1, sample=0)`.
