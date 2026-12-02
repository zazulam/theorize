---
title: Data, datasets and projections
summary: Bring arrays and tables in, label them, and look at them through principal components.
keywords: [data, dataset, numpy, torch, tensor, csv, npy, npz, safetensors, load, pca, projection, scatter, labels, th.Dataset, th.load]
related: [ml/spectra, views/projection, views/spectrum]
---
# Data, datasets and projections

Any 2-D NumPy array or torch tensor bound in a Python cell is an object: rows are samples,
columns are features. Small ones become native matrices; big ones (up to 50 million
entries) stay in Python and are copied to the engine in binary when a view or query needs
them.

`th.Dataset(X, labels=…, names=…)` adds labels (classes or numbers) and feature names, so
projections can be coloured and points inspected.

```python
import numpy as np
rng = np.random.default_rng(1)
centers = rng.normal(0, 6, (3, 20))
labels = np.repeat([0, 1, 2], 100)
D = th.Dataset(centers[labels] + rng.normal(0, 1, (300, 20)), labels=labels)
```

Open `D` in the **Projection** view: each row is a point in the plane of its first two (or
three) principal components, coloured by label; the bars show how much variance each
component explains. Switch the view to **Spectrum** (*Show as* in its header) to compare the covariance spectrum with
Marchenko–Pastur.

## Loading files

`th.load(path)`: `.npy`, `.npz` (`key=` for one array), `.csv` (numeric columns; `label=`
a column name or index becomes the labels, and the result is a `Dataset`), `.pt` (tensors
and state dicts, loaded safely without running code), `.safetensors` (needs the
`safetensors` package).

```python
D = th.load("data/iris.csv", label="species")
```

## Queries

- `project.pca` `{k: 2 | 3, scale}`: coordinates, components, explained variance.
- `data.labels`, `data.row` `{index}` (datasets).
- `spectrum.density`: see [Spectra](ml/spectra).

PCA is linear: clusters that differ along low-variance directions can overlap in the
picture. Scale the columns (`scale: true`) when features have different units.
