# Gradient boosting, tree by tree

Boosting adds small trees one round at a time, each fitted to what the ensemble so far
gets wrong. The target here is a wave in `wave`, a bowl in `bowl`, a slope in `slope` and
nothing in `noise`, plus noise.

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

The training loss keeps falling; the validation loss stops improving after the marked
round, and the gap that opens after it is overfitting. Scrub the rounds: the tree view below
follows.

::: view {of="E" kind="ensemble" height=380}
round: 40
:::

::: view {of="E" kind="tree" height=380}
index: 0
depth: 3
row: 5
:::

Partial dependence shows what the model learned about one feature, averaged over the data;
the faint ICE curves are single rows.

::: view {of="E" kind="partial-dependence" height=340}
feature: wave
:::

And why it predicts what it does for one validation row (TreeSHAP):

::: view {of="E" kind="attribution" height=300}
row: 5
:::
