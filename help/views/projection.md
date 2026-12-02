---
title: Projection view
summary: The rows of a data matrix as points on their first two or three principal components, coloured by label.
keywords: [projection, pca, principal components, scatter, explained variance, scree, dataset, labels, classes, 3d, rotate, scale columns, standardise]
related: [ml/data, views/spectrum, ml/spectra]
---
# Projection view

Shows a data matrix (rows are samples, columns are features) as a cloud of points: each
row is placed by its coordinates on the first principal components (PCA). It is the
default view of tall matrices (more rows than columns, at least 20 rows): native ones such as
`randn(400, 30)`, NumPy arrays, torch tensors, and `th.Dataset` objects.

```th
X = randn(400, 30)
```

```python
import numpy as np
rng = np.random.default_rng(1)
centres = rng.normal(0, 6, (3, 20))
y = np.repeat([0, 1, 2], 200)
D = th.Dataset(centres[y] + rng.normal(0, 1, (600, 20)), labels=y,
               label_names=["a", "b", "c"])
```

Open `X`: the noise has no preferred direction, so the cloud is round and every component
explains about the same share of variance. Open `D`: three clusters, one colour each.

## What you see

- **Points**: one per row. The horizontal axis is PC1, the vertical axis PC2 (and the depth is PC3 in
  3-D). Each axis is labelled with the share of the total variance it explains.
- **Variance** (bottom left): the bars are the first ten components' shares of the total
  variance. The ones on screen are highlighted and labelled. The heading gives their sum
  (`PC1–2 83%`).
- **Legend** (bottom right, for labelled data): one colour per class with its count, or a
  colour ramp for numeric labels. Click a class to hide or show it.

## How to read it

- **Explained variance** is the fraction of the data's total variance (the sum of the
  column variances) along each component. If PC1 and PC2 together explain 80%, the picture
  shows most of the spread. If they explain 10%, it shows a thin slice of a cloud that
  extends in many other directions.
- **A flat scree** (all bars about equal) means there is no low-dimensional structure for
  PCA to find. Pure noise looks like this. **A steep drop** after a few bars means the data
  lives near a subspace of that dimension.
- **A projection can hide structure.** PCA keeps the directions of largest variance, not
  the ones that separate groups. Two clusters that differ only along a low-variance
  direction land on top of each other. Clusters that look apart in 2-D can also be apart only in the
  projection. Check PC3 in 3-D, look at the scree, and use the
  [Spectrum view](views/spectrum) to see whether any direction stands out from noise.
- **Distances are only approximate.** Points close together on screen can be far apart in
  the full space, along the directions that are not shown.
- **Units matter.** PCA on raw columns is dominated by the columns with the biggest
  numbers. Turn on **Scale columns** when features have different units, so that each column is
  divided by its standard deviation first. This is PCA on the correlation matrix.

## Tools

| Control | What it does |
|---|---|
| 2-D / 3-D | first two components in the plane, or the first three in space (needs at least three columns) |
| Scale columns | standardise each column before PCA |
| legend entries | hide or show a class |

## Mouse and keys

| Action | 2-D | 3-D |
|---|---|---|
| drag | pan | rotate |
| scroll / pinch | zoom about the pointer | zoom |
| double-click | fit all points | reset the rotation |
| hover | the row and its coordinates in the status bar | same |
| click a point | inspect the row | same |

- **←↑→↓** move the selection to the nearest point in that direction. **Enter** inspects it,
  and **Esc** clears the selection.
- Selecting a point shows its row number (from 0, as in `X[17]`), its principal coordinates,
  its label, its distance from the mean, and its first values. For a `Dataset` with
  `names=…`, the values are listed by feature name.

## Queries

The view uses `project.pca` `{k, scale}`, which returns `coords [n, k]`, `components [k, d]`,
`explained`, the first ten `variances` and `mean`. It also uses `data.labels` and
`data.row` `{index}`. You can run them yourself:

```python
p = th.query(D, "project.pca", k=2)
print(p["explained"])          # e.g. [0.61, 0.22]
```

Thousands of points stay smooth: they are drawn to one canvas, and hover uses a
screen-space grid. PCA itself runs in the engine and needs one side of the matrix to be at
most 3000.
