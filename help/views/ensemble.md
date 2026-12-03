---
title: Tree ensemble views
summary: Boosting rounds against training and validation loss, feature importance, single trees, partial dependence and per-prediction attribution for th.Ensemble.
keywords: [ensemble, gradient boosting, xgboost, lightgbm, random forest, decision tree, scikit-learn, th.Ensemble, staged loss, overfitting, early stopping, best round, feature importance, gain, permutation importance, tree, split, cover, partial dependence, pdp, ice, shap, treeshap, saabas, attribution, contributions, waterfall, log-odds]
related: [ml/models, views/model, views/optimizer]
---
# Tree ensemble views

A `th.Ensemble` has four views: **Ensemble** (the overview), **Tree**, and, when it has
data, **Partial dependence** and **Attribution**. Pick one with "Show as" in the view
header, or embed it in a scratchpad with a `::: view` block. Settings go in the block's
body, so a lesson can open a view at a given round, tree, feature or row.

## Try it

```python
import numpy as np
import xgboost

rng = np.random.default_rng(0)
X = rng.uniform(-3, 3, size=(600, 4))
y = 2 * np.sin(X[:, 0]) + 0.5 * X[:, 1] ** 2 - X[:, 2] + 0.8 * rng.normal(size=600)
model = xgboost.XGBRegressor(n_estimators=200, max_depth=4, learning_rate=0.1).fit(X[:300], y[:300])
E = th.Ensemble(model, data=(X[:300], y[:300]), valid=(X[300:], y[300:]),
                features=["wave", "bowl", "slope", "noise"])
```

`th.Ensemble` wraps fitted scikit-learn trees and forests (`DecisionTree*`,
`RandomForest*`, `ExtraTrees*`, `GradientBoosting*`, `HistGradientBoosting*`), XGBoost
and LightGBM models. `data=(X, y)` and `valid=(Xv, yv)` give the loss curves, permutation
importance, partial dependence and attribution. A fitted model left in a cell is wrapped
automatically, without data, so only its structure (the Ensemble and Tree views) is shown.

## Ensemble view

- A **header strip**: the kind of ensemble and library, the number of trees, the deepest
  tree, the learning rate η, and the task.
- **Loss by round**: the loss (mean squared error, or log-loss for classifiers) on the
  training data (white) and the validation data (coral) after each boosting round (for a
  forest: the average of the first trees). The round with the lowest validation loss is
  marked with a dashed amber line, and the region after it is shaded: there the training
  loss keeps falling while the validation loss stops improving or rises. That gap is
  overfitting, and the marked round is where early stopping would stop. **Log** switches
  the y axis between log and linear.
- **Feature importance**, beside the curve (below it in narrow panels), largest first.
  **Gain** is each feature's share of the total split gain (how much its splits reduce the
  loss on the training data). **Permutation** is how much the loss grows when that
  feature's column is shuffled, measured on the validation data if there is any: it says
  what the model needs, and can be negative for features that only add noise. Click a bar
  to see its numbers in the inspector.
- The **round** scrubber: drag on the curve, use the slider, the arrows, or type a round.
  The round is highlighted on both curves, its losses are shown in a chip, and other views
  of the same ensemble follow it: an open Tree view shows that round's tree.

Settings: `round` (1 to the number of trees), `log` (true / false), `importance` (`gain`
or `permutation`), `points` (rounds sampled for the curves, default 200).

## Tree view

One tree, top-down. A split node reads `feature < threshold` for XGBoost and
`feature ≤ threshold` for the others; its **left** branch is where the condition holds
("yes"). Leaves show their value, coloured coral for positive and sky for negative. Each
box's opacity and each edge's width follow the node's **cover**: the share of the training
rows that reach it. For gradient boosting a leaf value is that tree's contribution to the
raw score (log-odds for classifiers); the line at the bottom says which.

- **tree** with ‹ / › (or ← / →) steps through the trees; type an index to jump. The index
  also follows the round scrubbed in the Ensemble view.
- **depth** collapses the tree below that depth (default 4). Collapsed nodes are dashed,
  with the number of hidden nodes beneath; click one to open it.
- **row** highlights, in amber, the path a data row takes (validation rows when there are
  any) and the leaf it ends in. Picking a row in the Attribution view sets it too.
- Hover a node for its split, cover, gain and value; click to select it. Wide trees pan
  (drag or scroll); double-click or 0 recentres.

Settings: `index` (from 0), `depth`, `row`, `class` (multiclass boosting grows one tree per
class per round).

## Partial dependence view

The average prediction (probability for classifiers) as one feature sweeps a grid over its
2nd to 98th percentile, with every other feature left as it is in the data (thick blue).
The faint lines are **ICE** curves (individual conditional expectation): one data row each,
with only that feature changed. Parallel ICE curves mean the feature acts additively;
crossing ones mean it interacts with others. The **rug** under the axis marks the data's
values of the feature: where the rug is thin, the curve is extrapolating.

Pick the feature from the menu (or ↑ / ↓). Settings: `feature` (a name or an index), `ice`
(number of ICE curves, 0 hides them), `n` (grid points), `rug` (true / false).

## Attribution view

Why the model predicts what it does for one row: a waterfall from the **bias** (the model's
average raw prediction) through each feature's **contribution**, largest
first (coral raises the prediction, sky lowers it), to the **prediction**. The labels show
each feature's value in that row. Contributions add up exactly: bias + contributions =
prediction.

- The **method** is TreeSHAP for XGBoost and LightGBM (exact Shapley values for trees) and
  tree paths (Saabas: each split's change in node value credited to its feature) for
  scikit-learn and hand-built ensembles.
- The **space** is the prediction's own units for regressors and **log-odds** for
  classifiers, with the probability σ(log-odds) beside it.
- **row** picks a row of the validation data (training data if there is none); ‹ / › or
  ← / → step through rows. **show** sets how many features get their own bar; the rest are
  summed into one.

Settings: `row`, `max` (features shown, default 10), or `x: [..]` for an input that is not
in the data.

## Embedding the views

```
::: view {of="E" kind="ensemble" height=380}
round: 40
:::

::: view {of="E" kind="tree" height=380}
index: 0
depth: 3
row: 5
:::

::: view {of="E" kind="partial-dependence" height=340}
feature: wave
:::

::: view {of="E" kind="attribution" height=300}
row: 5
:::
```

## Controls and keys

| Control / key | Action |
|---|---|
| L (Ensemble) | log / linear loss axis |
| G / P (Ensemble) | gain / permutation importance |
| ← / → (Shift: by 10) | previous / next round (Ensemble), tree (Tree), row (Attribution, no Shift) |
| Home / End | first / last round (Ensemble) or tree (Tree) |
| B (Ensemble) | jump to the best validation round |
| drag on the curve (Ensemble) | scrub the round |
| + / − (Tree) | show one level more / less |
| click a collapsed node (Tree) | open it |
| drag, scroll, double-click or 0 (Tree) | pan a wide tree, recentre |
| ↑ / ↓ (Partial dependence) | previous / next feature |
| I / R (Partial dependence) | ICE curves, rug on / off |
| Esc | clear the selection |

From Python: `th.query(E, "ensemble.staged", points=60)`, `th.query(E, "ensemble.importance",
method="permutation")`, `th.query(E, "ensemble.tree", index=0)`, `th.query(E, "ensemble.pdp",
feature="wave")` and `th.query(E, "ensemble.contrib", row=5)`.
