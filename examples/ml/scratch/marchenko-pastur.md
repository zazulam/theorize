# Marchenko–Pastur

The covariance of pure noise is not the identity: with $n$ samples of $p$ features, its
eigenvalues spread over $[(1 - sqrt(gamma))^2, (1 + sqrt(gamma))^2]$ with $gamma = p/n$,
following the Marchenko–Pastur law. Anything outside that bulk is signal.

```th
X = randn(2000, 500)
```

Open `X` in the Spectrum view: bars are the eigenvalues of $X^T X / n$, the curve is the law.

```python
import numpy as np
rng = np.random.default_rng(0)
noise = rng.standard_normal((2000, 300))
spike = np.outer(rng.standard_normal(2000), rng.standard_normal(300)) * 0.25
Y = noise + spike
fit = th.query(Y, "spectrum.density")["fit"]
print(f"KS distance {fit['ks']:.3f}; outliers {np.round(fit['outliers'], 2)}")
th.check(len(fit["outliers"]) >= 1, "the planted direction shows as a spike")
```
