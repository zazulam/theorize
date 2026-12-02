---
title: Spectra of random and data matrices
summary: Compare a matrix's eigenvalues with the Marchenko–Pastur or semicircle law, and spot spikes.
keywords: [spectrum, eigenvalues, marchenko-pastur, mp law, semicircle, wigner, random matrix, covariance, ks, outliers, randn, goe, cov]
related: [ml/models, ml/data, views/spectrum]
---
# Spectra of random and data matrices

Random-matrix theory predicts what the spectrum of a "structureless" matrix looks like. When
your matrix — a weight matrix, a data matrix, a Hessian — departs from that, the departure
is the signal.

## Try it

```th
X = randn(2000, 500)      # 2000 samples of 500 independent N(0, 1) features
H = goe(400)              # a symmetric (GOE) random matrix
```

Open `X` and pick **Spectrum** in the view's *Show as* menu (data matrices open as a Projection): the bars are the eigenvalues of its sample covariance
`XᵀX / n`; the curve is the Marchenko–Pastur law for ratio `p/n = 0.25`. `H` is compared
with the Wigner semicircle instead.

## What is compared with what

| The matrix | Spectrum of | Reference law |
|---|---|---|
| tall or wide (rows = samples) | covariance `XᵀX / n` | Marchenko–Pastur, ratio `γ = p/n`, variance = mean eigenvalue |
| square, symmetric | eigenvalues | semicircle, centre = mean, radius = 2 × standard deviation |
| anything | singular values (`of: singular`) | none |

Change it with the **of** and **law** controls at the top of the view's Density display, or in a query: `th.query(X, "spectrum.density", of="singular", law="none")`.

## Reading the result

- **KS distance**: the largest gap between the empirical and the law's distribution
  functions, from 0 (identical) to 1. For pure noise of a few thousand values it is below
  about 0.03; structure pushes it up.
- **Support**: where the law has mass. Eigenvalues outside it are listed as **outliers**:
  spikes, i.e. directions with real signal (a few strong features, a low-rank component).
- **Atom at zero**: when there are more features than samples (`γ > 1`), a fraction
  `1 − 1/γ` of the eigenvalues are exactly zero; the bars leave them out, and an arrow at
  zero and the fit card report the atom.

## Functions

- `randn(n, m)` / `randn(n, m, seed)`: an `n × m` matrix of independent standard normals
  (seed 0 by default, so results are reproducible).
- `goe(n)` / `goe(n, seed)`: an `n × n` Gaussian orthogonal ensemble matrix.
- `cov(X)`: the sample covariance `XᵀX / n` of a data matrix with `n` rows.

From Python, any NumPy array or torch tensor with rows as samples works the same way:
`th.query(W, "spectrum.density")` returns the histogram, the fitted law and its KS distance.

## Claims

```python
fit = th.query(W, "spectrum.density")["fit"]
th.check(fit["ks"] < 0.05, "W's spectrum is Marchenko–Pastur")
```
