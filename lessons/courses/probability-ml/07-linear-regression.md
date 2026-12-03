---
theorize: 1
---
# Linear regression and least squares

Here is the first real machine-learning model. We have pairs $(x_i, y_i)$, say house size
and price, and want to predict $y$ from $x$ with a straight line

$$\hat y = w x + b.$$

$w$ (the **weight**, or slope) and $b$ (the **bias**, or intercept) are the model's
parameters. Learning means choosing them to fit the data. We'll do it three ways: by hand
with sliders, with gradient descent, and exactly with linear algebra.

## The data

Thirty points that follow the line $y = 2x + 1$, plus normally distributed noise (lesson
3) with standard deviation 1. A real dataset wouldn't tell us the true line; we keep it to
see how close learning gets.

```python
import numpy as np

rng = np.random.default_rng(0)
x_data = rng.uniform(0, 10, size=30)
y_data = 2 * x_data + 1 + rng.normal(0, 1, size=30)
for _xi, _yi in list(zip(x_data, y_data))[:5]:
    print(f"x = {_xi:5.2f}   y = {_yi:6.2f}")
print("…")
```

## How wrong is a line? The loss

For each point the line predicts $\hat y_i = w x_i + b$; the **residual** $y_i - \hat y_i$
is how far off it is. The **mean squared error** averages the squared residuals:

$$\text{MSE}(w, b) = \frac1n \sum_{i=1}^n \big(y_i - (w x_i + b)\big)^2.$$

Squaring makes every error count as positive and punishes big errors most. Try to fit the
line by hand: drag `w_guess` and `b_guess` to make the MSE as small as you can.

```python
def mse(w, b):
    return np.mean((y_data - (w * x_data + b))**2)

w_guess = th.param("w_guess", 1.0, -1, 4)
b_guess = th.param("b_guess", 0.0, -5, 5)
print(f"line y = {float(w_guess):.2f} x + {float(b_guess):.2f}:  MSE = {mse(float(w_guess), float(b_guess)):.3f}")
my_line = th.Function(lambda x: w_guess * x + b_guess)
```

::: view {of="my_line" kind="plot" height=240}
camera: {cx: 5, cy: 11, span: 12, yspan: 26}
:::

The data runs from about $(0, 1)$ to $(10, 21)$. You'll find you can get the MSE down to
about $0.9$ but no lower: that's the noise.

::: exercise {#mse3 title="An MSE by hand"}
The line $\hat y = x$ (so $w = 1$, $b = 0$) and three points $(1, 1)$, $(2, 3)$, $(3, 2)$.
What is the MSE? Store it as `mse_small`.
:::

```python {answer=mse3}
mse_small = ???
```

```python {check=mse3 hide=code}
th.check.approx(float(mse_small), 2/3, tol=1e-12, label="mse_small = MSE of y = x on the three points")
```

::: hint
The predictions are $1, 2, 3$. The residuals are $1 - 1$, $3 - 2$, $2 - 3$.
:::

::: solution
Residuals $0, 1, -1$; squares $0, 1, 1$; mean $2/3$.

```python
mse_small = np.mean((np.array([1, 3, 2]) - np.array([1, 2, 3]))**2)
```
:::

## The loss landscape

The MSE is a function of two numbers, $w$ and $b$: a surface like those in the last lesson.
In the contour map, the horizontal axis is $w$ and the vertical one $b$; the bottom of the
bowl is the best line.

```python
loss_surface = th.Function(lambda w, b: mse(w, b))
```

::: view {of="loss_surface" kind="contour" height=320}
camera: {cx: 2, cy: 1, span: 6}
:::

The bowl is a long, thin valley: changing $w$ by a little changes every prediction (by up
to 10 times as much), while changing $b$ moves all predictions by the same small amount.

## Learning by gradient descent

Gradient descent from $(w, b) = (0, 0)$, as in the last lesson. Drag `lr`:

```python
lr = th.param("lr", 0.02, 0.001, 0.026, log=True)
fit_run = th.optimize(loss_surface, x0=(0.0, 0.0), lr=float(lr), steps=1000)
print(fit_run, " → (w, b) =", np.round(fit_run.result, 4))
```

::: view {of="fit_run" kind="optimizer" height=320}
mode: Path
:::

The path dives into the valley in a few steps, then crawls along it. Too large a step and it
diverges (the steep direction of this valley has curvature about 79, so the limit is
$2/79 \approx 0.025$).

## Solving it exactly: the normal equations

At the bottom of the bowl both partial derivatives are zero. Differentiating the MSE:

$$\frac{\partial\,\text{MSE}}{\partial w} = -\frac2n \sum_i x_i\big(y_i - w x_i - b\big) = 0, \qquad
\frac{\partial\,\text{MSE}}{\partial b} = -\frac2n \sum_i \big(y_i - w x_i - b\big) = 0.$$

These are two **linear** equations in $w$ and $b$. In matrix form, put a column of $x$'s
and a column of 1's into a matrix $X$ (one row per data point) and the parameters into
$\theta = (w, b)$. Then the predictions are $X\theta$, and the equations become the
**normal equations**

$$X^\top X\,\theta = X^\top y.$$

```python
X = np.column_stack([x_data, np.ones_like(x_data)])    # rows (x_i, 1)
theta_hat = np.linalg.solve(X.T @ X, X.T @ y_data)
w_hat, b_hat = theta_hat
print(f"best line: y = {w_hat:.4f} x + {b_hat:.4f}   MSE = {mse(w_hat, b_hat):.4f}")

calm_run = th.optimize(loss_surface, x0=(0.0, 0.0), lr=0.02, steps=4000)
th.check.approx(np.array(calm_run.result), theta_hat, tol=1e-6, label="gradient descent and the normal equations agree")
th.check.approx(theta_hat, np.linalg.lstsq(X, y_data, rcond=None)[0], tol=1e-10, label="NumPy's least-squares solver agrees")
th.check(abs(w_hat - 2) < 0.2 and abs(b_hat - 1) < 0.5, "the fit is close to the true line y = 2x + 1")
```

The fit isn't exactly $2x + 1$, because of the noise; with more data it would get closer
(the law of large numbers again).

**A picture from linear algebra.** The residual vector $r = y - X\hat\theta$ is
**perpendicular** to both columns of $X$: $X^\top r = 0$ is just the normal equations
again. The best fit $X\hat\theta$ is the orthogonal projection of $y$ onto the column space
of $X$. That's why it's called least *squares*: it minimises the length $|r|$.

```python
residual = y_data - X @ theta_hat
th.check.approx(X.T @ residual, np.zeros(2), tol=1e-9, label="the residual is perpendicular to the columns of X")
th.check.approx(residual.mean(), 0, tol=1e-12, label="so the residuals average to zero")
```

**Why squares? A probability answer.** Suppose the data really is $y_i = w x_i + b +
\varepsilon_i$ with normal noise $\varepsilon_i \sim N(0, \sigma^2)$. The **likelihood** of
the data (lesson 5) is the product of the normal densities of the residuals; its logarithm is

$$\log P(\text{data} \mid w, b) = \text{const} - \frac{1}{2\sigma^2} \sum_i \big(y_i - w x_i - b\big)^2.$$

So maximising the likelihood is the same as minimising the squared error. Least squares is
**maximum likelihood** under Gaussian noise.

```python
def neg_log_lik(w, b, sigma=1.0):
    r = y_data - (w * x_data + b)
    return np.sum(r**2 / (2 * sigma**2) + 0.5 * np.log(2 * np.pi * sigma**2))

_r2 = np.random.default_rng(2)
_nudges = _r2.normal(0, 0.05, size=(100, 2))
th.check(all(neg_log_lik(w_hat + dw, b_hat + db) > neg_log_lik(w_hat, b_hat) for dw, db in _nudges),
         "the least-squares line is also the most likely line")
```

::: exercise {#const title="The best constant"}
Suppose the model is just a constant, $\hat y = c$ (no $x$ at all). For the data
$y = 2, 3, 7$, which $c$ minimises the MSE? Store it as `c_best`.
:::

```python {answer=const}
c_best = ???
```

```python {check=const hide=code}
th.check.approx(float(c_best), 4, tol=1e-9, label="c_best minimises the MSE of a constant")
```

::: hint
$\text{MSE}(c) = \frac13\big((2 - c)^2 + (3 - c)^2 + (7 - c)^2\big)$. Set its derivative to 0.
:::

::: solution
The derivative is $-\frac23\big((2 - c) + (3 - c) + (7 - c)\big) = 0$, so
$c = (2 + 3 + 7)/3 = 4$: the **mean**. The mean is the least-squares summary of a list of
numbers.

```python
c_best = np.mean([2, 3, 7])
```
:::

::: exercise {#three title="A line through three points"}
Find the least-squares line through $(0, 1)$, $(1, 3)$, $(2, 4)$. Store it as `wb`, the
pair $(w, b)$.
:::

```python {answer=three}
wb = ???
```

```python {check=three hide=code}
th.check.approx(np.array(wb, dtype=float), np.array([1.5, 7/6]), tol=1e-9, label="wb = (w, b) of the least-squares line")
```

::: hint
Build $X$ with rows $(0, 1)$, $(1, 1)$, $(2, 1)$ and $y = (1, 3, 4)$, then solve
$X^\top X\theta = X^\top y$.
:::

::: hint
By hand: $X^\top X = \begin{pmatrix} 5 & 3 \\ 3 & 3 \end{pmatrix}$ and $X^\top y = (11, 8)$.
:::

::: solution
$5w + 3b = 11$ and $3w + 3b = 8$; subtracting, $2w = 3$, so $w = 1.5$ and
$b = (8 - 4.5)/3 = 7/6$. No line passes through all three points; this one has the smallest
squared error.

```python
X3 = np.array([[0, 1], [1, 1], [2, 1]], dtype=float)
y3 = np.array([1, 3, 4], dtype=float)
wb = np.linalg.solve(X3.T @ X3, X3.T @ y3)
```
:::

::: exercise {#quad title="Fitting a curve"}
"Linear" regression means linear in the **parameters**, not in $x$. Fit
$\hat y = a x^2 + b x + c$ to the data below by least squares, and store
`abc = (a, b, c)`.

```text
quad_rng = np.random.default_rng(5)
xq = quad_rng.uniform(-3, 3, size=40)
yq = 0.5 * xq**2 - xq + 2 + quad_rng.normal(0, 0.5, size=40)
```
:::

```python {answer=quad}
abc = ???
```

```python {check=quad hide=code}
_qr = np.random.default_rng(5)
_xq = _qr.uniform(-3, 3, size=40)
_yq = 0.5 * _xq**2 - _xq + 2 + _qr.normal(0, 0.5, size=40)
_A = np.column_stack([_xq**2, _xq, np.ones(40)])
th.check.approx(np.array(abc, dtype=float), np.linalg.lstsq(_A, _yq, rcond=None)[0], tol=1e-8, label="abc is the least-squares quadratic")
```

::: hint
Copy the data lines into your answer cell. Then make a matrix with three columns:
$x^2$, $x$, and 1.
:::

::: hint
`np.column_stack([xq**2, xq, np.ones(40)])`, then the normal equations (or
`np.linalg.lstsq(A, yq, rcond=None)[0]`).
:::

::: solution
Each row of the matrix is $(x_i^2, x_i, 1)$, and the model is still "matrix times
parameters", so the same normal equations apply. The fit comes out near the true
$(0.5, -1, 2)$.

```python
quad_rng = np.random.default_rng(5)
xq = quad_rng.uniform(-3, 3, size=40)
yq = 0.5 * xq**2 - xq + 2 + quad_rng.normal(0, 0.5, size=40)
Aq = np.column_stack([xq**2, xq, np.ones(40)])
abc = np.linalg.solve(Aq.T @ Aq, Aq.T @ yq)
```
:::

::: exercise {#limit title="The step-size limit"}
The Hessian of $\text{MSE}(w, b)$ is the matrix $\frac2n X^\top X$ (the same at every point,
because the MSE is quadratic). For the lesson's data, compute the largest step size
$2/\lambda_{\max}$ for which gradient descent converges. Store it as `lr_max`.
:::

```python {answer=limit}
lr_max = ???
```

```python {check=limit hide=code}
th.check.approx(float(lr_max), 2 / np.linalg.eigvalsh(2 / 30 * X.T @ X).max(), tol=1e-9, label="lr_max = 2/λ_max of the MSE's Hessian")
```

::: hint
`np.linalg.eigvalsh(M)` gives the eigenvalues of a symmetric matrix `M`; take the largest.
:::

::: solution
$\lambda_{\max} \approx 78.7$, so $\eta < 2/78.7 \approx 0.0254$: just below the top of the
`lr` slider (0.026), which is why the path flies off there. The smallest eigenvalue is about $0.51$, which is why the walk along the valley is
slow. The ratio $\lambda_{\max}/\lambda_{\min} \approx 150$ (the **condition number**)
measures how hard the problem is for gradient descent. Centring $x$ (subtracting its mean)
makes it much smaller.

```python
lr_max = 2 / np.linalg.eigvalsh(2 / len(x_data) * X.T @ X).max()
```
:::
