---
title: Equivariance
summary: Test whether a function or network commutes with a group action, and make it equivariant by averaging over the group.
keywords: [equivariance, invariance, equivariant network, group convolution, cnn, rotation, reflection, translation, permutation, th.equivariance, th.symmetrize, th.actions, symmetry]
related: [views/equivariance, algebra/representations, ml/models]
---
# Equivariance

A function $f$ is **equivariant** under a group $G$ when $f(g dot x) = g dot f(x)$ for
every $g in G$, and **invariant** when $f(g dot x) = f(x)$.
`th.equivariance(f, xs, actions)` measures how far from this $f$ is on the inputs `xs`.
For each group element it reports the relative error
$norm(f(g dot x) - g dot f(x)) / norm(f(x))$, averaged over the inputs (and the largest).

```python
import torch
torch.manual_seed(0)
cnn = torch.nn.Sequential(
    torch.nn.Conv2d(1, 8, 3, padding=1, padding_mode="circular"), torch.nn.ReLU(),
    torch.nn.Conv2d(8, 1, 3, padding=1, padding_mode="circular"),
)
xs = torch.randn(8, 1, 16, 16)
with torch.no_grad():
    rep = th.equivariance(cnn, xs, th.actions.rotations())
rep.equivariant      # False: a plain CNN isn't rotation-equivariant
```

The report is an object: open it in the **equivariance** view for the error per element
and the images of $x$, $g dot x$, $f(g dot x)$, $g dot f(x)$ and their difference.
`rep.equivariant` (within `tol`, default $10^(-5)$), `rep.max_error` and `bool(rep)` work
in claims:

```python
th.check(rep.equivariant, label="the CNN is C₄-equivariant")
```

## Actions

`th.actions` builds the group elements. Each acts on NumPy arrays and torch tensors alike:

| | group | acts on |
|---|---|---|
| `rotations(dims=(-2, -1))` | $C_4$ | images, by multiples of 90° |
| `dihedral(dims=(-2, -1))` | $D_4$ | images: rotations and reflections |
| `shifts(n, dim=-1)` | $Z_n$ | cyclic shifts along an axis |
| `permutations(n, dim=-2)` | $S_n$ | the order of entries along an axis: all of them for $n <= 4$, else 24 random ones |

The output is acted on the same way (`output="same"`). Use `output="invariant"` for
functions that should not change, such as classifiers, or pass a second list of actions
for the outputs.

## Making a function equivariant

`th.symmetrize(f, actions)` is the group average

$$bar(f)(x) = 1/abs(G) sum_(g in G) g^(-1) dot f(g dot x),$$

which is exactly equivariant for any $f$ (the simplest group convolution).
`output="invariant"` drops the $g^(-1)$. The actions must form a whole group.

```python
C4 = th.actions.rotations()
with torch.no_grad():
    th.check(th.equivariance(th.symmetrize(cnn, C4), xs, C4).equivariant,
             label="the averaged CNN is C₄-equivariant")
```

What it does *not* test: equivariance on inputs you didn't pass. The error is measured on
`xs`, so use inputs typical of what the network sees.
