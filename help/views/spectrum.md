---
title: Spectrum view
summary: Eigenvalues in the complex plane and singular values, or the spectral density against Marchenko–Pastur or the semicircle.
keywords: [spectrum, eigenvalues, singular values, density, histogram, marchenko-pastur, semicircle, ks, outliers, spike, atom, bins, random matrix]
related: [ml/spectra, views/projection, ml/data]
---
# Spectrum view

The Spectrum view has two displays. Switch between them with **Density** and **Eigenvalues**
at the top left.

- **Eigenvalues** shows the eigenvalues as points in ℂ, with the unit circle and the
  spectral radius, beside the singular values as bars. Small square matrices open here.
- **Density** shows a histogram of the spectrum with a reference law from random-matrix
  theory fitted to it. Data matrices open here: matrices that are not square, matrices
  with more than 64 rows, datasets and large arrays.

```th
M = mat(2, 1, 0; 1, 2, 1; 0, 1, 2)
W = randn(1500, 300)      # 1500 samples of 300 features
H = goe(400)              # symmetric random matrix
```

`M` opens on its eigenvalues. `W` opens on the density of its covariance spectrum against
Marchenko–Pastur. `H` opens on its eigenvalue density against the semicircle.

## Density

- **Bars**: a histogram of the values, scaled so that its area is the fraction of the values
  it covers. This makes it line up with the law. A rug under the axis marks each value when
  there are at most a few thousand.
- **Curve**: the fitted law, labelled with its parameters (`Marchenko–Pastur, γ = 0.25`, or
  `semicircle, r = 2`).
- **Dashed lines**: the edges of the law's support, the interval where it has mass.
- **Triangles** (amber): outliers, values outside the support. Outliers far beyond the
  support appear after an axis break (`//`) at the right, so the bulk keeps its resolution.
- **Arrow at 0**: the atom at zero (see below).
- **Fit card** (right, or a line under the tools when the view is narrow): the law and its
  parameters, the support, the KS distance, the atom, and the list of outliers.

### What is compared with what

| `of` | Values | `law: auto` |
|---|---|---|
| covariance | eigenvalues of `XᵀX / n` (rows are samples) | Marchenko–Pastur with ratio `γ = p / n` and variance = mean eigenvalue |
| eigenvalues | eigenvalues of a symmetric matrix | semicircle with centre = mean and radius = 2 × standard deviation |
| singular | singular values | none |

`auto` picks `eigenvalues` for symmetric matrices and `covariance` for everything else.

### How to read it

- **KS** is the Kolmogorov–Smirnov distance: the largest gap between the empirical and the
  law's cumulative distribution functions. It runs from 0 (identical) to 1. The card puts it
  in words: below 0.05 **fits**, below 0.1 **rough fit**, otherwise **doesn't fit**. For pure
  noise with a few hundred values or more, it is usually below 0.03. Eigenvalues are not
  independent samples, so read KS as a distance, not as a p-value.
- **Outliers** are directions with real signal: a planted spike, a few strong features,
  or a low-rank component on top of noise. Click one, or its chip in the card, to see its
  value, which edge it is beyond and by how much, its ratio to the edge, and its share of
  the total.
- **The atom at zero.** With more features than samples (`γ > 1`), a fraction `1 − 1/γ`
  of the covariance eigenvalues are exactly zero. The histogram leaves them out, and the arrow
  and the card report the fraction.
- **A bulk that doesn't match the curve** (wrong width, or a skewed shape) means the
  entries are not independent with equal variance: correlated features, heavy tails, or a
  scale that varies across columns.

### Controls

| Control | What it does |
|---|---|
| of: covariance / eigenvalues / singular | which spectrum to show (eigenvalues only for square matrices) |
| law: auto / MP / semicircle / none | the reference law (MP only for covariance spectra) |
| bins − / + / auto | fewer or more bins, or the default (about 1.5 √n). The view re-bins without recomputing the spectrum |

### Mouse and keys

- Hover a bar to read its range, count, density and the law's density in the status bar.
  Click a bar to inspect it.
- Click an outlier triangle or chip to inspect it. **←** / **→** step through the outliers.
  **Esc** clears the selection.

## Eigenvalues

- Eigenvalues are drawn as points in ℂ, with the unit circle (dashed) and the spectral radius
  ρ (amber, dotted). Coincident eigenvalues are drawn once and labelled with their
  multiplicity (`λ₁ ×2`).
- Singular values are drawn as bars, with the condition number κ and the numerical rank
  underneath.
- Click an eigenvalue to inspect the eigenpair: its value (exact when the engine finds a
  closed form, for matrices up to 48 × 48), its modulus, its argument, its multiplicity and its
  eigenvector. Click a bar to inspect that singular value.
- Drag to pan, scroll to zoom, and double-click to fit. The arrow keys move between
  eigenvalues, **Enter** inspects the current one, and **Esc** clears the selection.

## Queries

The density display uses `spectrum.density` `{bins, of, law}`. Its answer holds the
values, the histogram, and `fit`: `law`, `params`, the curve `x` / `density`, `atom`, `ks`,
`support` and `outliers`. You can use it in a claim:

```python
import numpy as np
rng = np.random.default_rng(0)
Y = rng.standard_normal((2000, 300)) + np.outer(rng.standard_normal(2000), rng.standard_normal(300)) * 0.25
fit = th.query(Y, "spectrum.density")["fit"]
th.check(len(fit["outliers"]) >= 1, "the planted direction shows as a spike")
```

See [Spectra of random and data matrices](ml/spectra) for the background.
