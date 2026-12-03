---
theorize: 1
---
# Gradients and gradient descent

Training a machine-learning model means choosing numbers (its **parameters**) to make a
**loss** small: a number measuring how wrong the model is. The workhorse is **gradient
descent**: feel which way is downhill, take a small step that way, repeat. This lesson
builds it from the slope of a curve.

## The slope of a curve

Take the loss $f(w) = (w - 3)^2 + 1$ of a single parameter $w$. Its lowest point is clearly
at $w = 3$. Near any point $w$, the curve looks like a straight line; the slope of that line
is the **derivative** $f'(w)$. We can estimate it by a tiny rise over run:

$$f'(w) \approx \frac{f(w + h) - f(w)}{h} \quad \text{for small } h.$$

```python
import numpy as np

def f(w):
    return (w - 3)**2 + 1

for _h in (0.1, 0.01, 0.001, 0.0001):
    print(f"h = {_h}: (f(1 + h) - f(1))/h = {(f(1 + _h) - f(1)) / _h:.5f}")
th.check.approx((f(1 + 1e-6) - f(1)) / 1e-6, -4, tol=1e-5, label="the slope at w = 1 is −4")
```

The estimates approach $-4$. The rules of calculus give the exact derivative: the
derivative of $(w - 3)^2$ is $2(w - 3)$, so $f'(w) = 2(w - 3)$ and $f'(1) = -4$. Theorize
can differentiate for you (`d(f1)` in a native cell):

```th
f1(x) = (x - 3)^2 + 1
df1 = d(f1)
check df1(1) == -4 "slope at 1"
check df1(3) == 0 "the slope is zero at the bottom"
check df1(5) == 4 "slope at 5"
```

::: view {of="f1" kind="plot" height=240}
camera: {cx: 3, cy: 4, span: 8, yspan: 9}
:::

Negative slope means the curve goes *down* to the right; positive means down to the
left. Either way, **downhill is the direction of $-f'(w)$**, and at the bottom the slope is
0.

## Gradient descent in one dimension

Gradient descent starts somewhere and repeats

$$w \leftarrow w - \eta\, f'(w),$$

where $\eta$ (eta) is the **step size**, or **learning rate**. Steep slope: big step.
Flat: small step. Drag `eta` and watch the steps from $w = 0$:

```python
eta = th.param("eta", 0.1, 0.01, 1.1)

def fprime(w):
    return 2 * (w - 3)

w_now = 0.0
for _k in range(10):
    w_now = w_now - float(eta) * fprime(w_now)
    print(f"step {_k + 1:2d}: w = {w_now:9.4f}   f(w) = {f(w_now):10.4f}")
```

- Small $\eta$ (0.01): safe but slow.
- $\eta = 0.5$: lands on 3 in one step (lucky: for this $f$, $w - 0.5 \cdot 2(w - 3) = 3$).
- $\eta$ between $0.5$ and $1$: overshoots, bounces from side to side, but closes in.
- $\eta > 1$: every bounce is bigger than the last. It **diverges**.

Why 1? The distance to the answer, $w - 3$, gets multiplied each step by the same number:
$w - \eta \cdot 2(w - 3) - 3 = (1 - 2\eta)(w - 3)$. It shrinks when $|1 - 2\eta| < 1$,
that is $0 < \eta < 1$. The 2 here is the **curvature** $f''(w)$ (the slope of the slope);
in general gradient descent on a bowl with curvature $c$ is stable for $\eta < 2/c$.

```python
def descend(eta_value, steps, w=0.0):
    for _ in range(steps):
        w = w - eta_value * fprime(w)
    return w

th.check.approx(descend(0.1, 200), 3, tol=1e-9, label="η = 0.1 converges to 3")
th.check(abs(descend(1.05, 200) - 3) > 1000, "η = 1.05 diverges")
th.check.approx(descend(0.1, 1) - 3, (1 - 2 * 0.1) * (0 - 3), tol=1e-12, label="each step multiplies the error by 1 − 2η")
```

::: exercise {#steps3 title="Three steps by hand"}
Start at $w = 0$ with $\eta = 0.25$ on $f(w) = (w - 3)^2 + 1$. Do three steps of gradient
descent by hand (then check with code). Store the result as `w3`.
:::

```python {answer=steps3}
w3 = ???
```

```python {check=steps3 hide=code}
th.check.approx(float(w3), 2.625, tol=1e-12, label="w3 = w after three steps")
```

::: hint
Step 1: $f'(0) = 2(0 - 3) = -6$, so $w = 0 - 0.25 \cdot (-6) = 1.5$.
:::

::: hint
Each step halves the distance to 3, since $1 - 2 \cdot 0.25 = 0.5$.
:::

::: solution
$0 \to 1.5 \to 2.25 \to 2.625$: the distance to 3 goes $3 \to 1.5 \to 0.75 \to 0.375$.

```python
w3 = descend(0.25, 3)
```
:::

::: exercise {#howlong title="How many steps?"}
With $\eta = 0.1$ from $w = 0$, how many steps does gradient descent need before
$|w - 3| < 0.001$? Store the smallest such number of steps as `steps_needed`.
:::

```python {answer=howlong}
steps_needed = ???
```

```python {check=howlong hide=code}
th.check(int(steps_needed) == steps_needed and abs(descend(0.1, int(steps_needed)) - 3) < 1e-3 <= abs(descend(0.1, int(steps_needed) - 1) - 3), "steps_needed is the first step with |w − 3| < 0.001")
```

::: hint
Each step multiplies the error by $1 - 2\eta = 0.8$, starting from $3$. You need
$3 \cdot 0.8^k < 0.001$.
:::

::: hint
Or count with a loop: keep stepping until the error is small enough.
:::

::: solution
$3 \cdot 0.8^k < 0.001$ means $k > \ln(3000)/\ln(1.25) \approx 35.9$, so 36 steps. Note how
the error shrinks by a fixed *factor* each step: this is called linear (or geometric)
convergence.

```python
steps_needed = 0
while abs(descend(0.1, steps_needed) - 3) >= 1e-3:
    steps_needed += 1
```
:::

## Two parameters: the gradient

Models have many parameters. With two, the loss $L(x, y)$ is a surface: a landscape with
height $L$ over the point $(x, y)$. The **contour map** below draws it like a hiking map:
lines join points of equal height.

```python
L = th.Function(lambda x, y: (x - 1)**2 + 5 * (y + 0.5)**2)
```

::: view {of="L" kind="contour" height=320}
camera: {cx: 0, cy: 0, span: 6}
:::

The lowest point is at $(1, -0.5)$. The slope now depends on the direction. The
**partial derivative** $\partial L/\partial x$ is the slope in the $x$ direction (treat $y$
as a constant and differentiate in $x$); similarly $\partial L/\partial y$. Together they
form the **gradient**

$$\nabla L = \Big(\frac{\partial L}{\partial x}, \frac{\partial L}{\partial y}\Big) = \big(2(x - 1),\ 10(y + 0.5)\big).$$

The gradient points **uphill**, in the steepest direction, at right angles to the contour
lines; its length is the steepness. As arrows (`grad_L`):

```python
grad_L = th.grad(L)
th.check.approx(np.array(grad_L(0.0, 0.0)), np.array([-2.0, 5.0]), tol=1e-9, label="∇L(0, 0) = (−2, 5)")
th.check.approx(np.array(grad_L(1.0, -0.5)), np.array([0.0, 0.0]), tol=1e-12, label="the gradient vanishes at the minimum")
```

::: view {of="grad_L" kind="phase" height=320}
:::

## Gradient descent in two dimensions

The same recipe, with the gradient: $(x, y) \leftarrow (x, y) - \eta\,\nabla L(x, y)$.
`th.optimize` runs it and records the path. Open the view, drag `lr`, and watch the path
from $(-2, 1.5)$:

```python
lr = th.param("lr", 0.05, 0.005, 0.22, log=True)
run = th.optimize(L, x0=(-2.0, 1.5), lr=float(lr), steps=60)
print(run)
```

::: view {of="run" kind="optimizer" height=340}
mode: Path
:::

The bowl is 5 times steeper in $y$ than in $x$: the curvature is 2 along $x$ and 10 along
$y$. The steep direction forces a small step ($\eta < 2/10 = 0.2$), and with a small step
the shallow direction is slow. Above about $0.1$ the path zigzags across the valley; above
$0.2$ it flies off. Switch the view to **Curves** to see the loss per step (log scale).

```python
calm = th.optimize(L, x0=(-2.0, 1.5), lr=0.19, steps=300)
wild = th.optimize(L, x0=(-2.0, 1.5), lr=0.21, steps=300)
th.check(not calm.diverged and wild.diverged, "stable just below η = 2/10, divergent just above")
th.check.approx(np.array(calm.result), np.array([1.0, -0.5]), tol=1e-6, label="gradient descent finds the minimum (1, −0.5)")
```

The curvatures are the eigenvalues of the **Hessian**, the matrix of second derivatives
(from linear algebra). The largest one, $\lambda_{\max}$, sets the speed limit
$\eta < 2/\lambda_{\max}$:

```th
L2(x, y) = (x - 1)^2 + 5*(y + 0.5)^2
H = hessian(L2, (0, 0))
check eig(H) ~= (10, 2) "the curvatures are 10 and 2"
```

::: exercise {#gradient title="A gradient"}
For $g(x, y) = x^2 y + y^3$, compute the gradient at $(1, 2)$ by hand. Store it as `grad_g`
(a pair of numbers).
:::

```python {answer=gradient}
grad_g = ???
```

```python {check=gradient hide=code}
th.check.approx(np.array(grad_g, dtype=float), np.array([4.0, 13.0]), tol=1e-9, label="grad_g = ∇g(1, 2)")
```

::: hint
For $\partial g/\partial x$, treat $y$ as a constant: $x^2 y$ differentiates to $2xy$, and
$y^3$ (a constant now) to 0.
:::

::: hint
$\partial g/\partial y = x^2 + 3y^2$.
:::

::: solution
$\nabla g = (2xy,\ x^2 + 3y^2) = (4,\ 13)$ at $(1, 2)$. Check: `th.grad(lambda x, y: x**2*y + y**3)(1.0, 2.0)`.

```python
grad_g = (2 * 1 * 2, 1**2 + 3 * 2**2)
```
:::

::: exercise {#speed title="The speed limit"}
What is the largest step size for which gradient descent on
$M(x, y) = 2x^2 + \tfrac12 y^2$ does not diverge? Store it as `eta_max`.
:::

```python {answer=speed}
eta_max = ???
```

```python {check=speed hide=code}
th.check.approx(float(eta_max), 0.5, tol=1e-9, label="eta_max = 2/λ_max")
```

::: hint
The curvature along $x$ is the second derivative of $2x^2$; along $y$, of $\tfrac12 y^2$.
:::

::: hint
The steepest curvature decides: $\eta < 2/\lambda_{\max}$.
:::

::: solution
The curvatures are $4$ and $1$, so $\lambda_{\max} = 4$ and $\eta < 2/4 = 0.5$. You can
watch it: `th.optimize(th.Function(lambda x, y: 2*x**2 + 0.5*y**2), x0=(1.0, 1.0), lr=0.49, steps=200).diverged` is `False`, and with `lr=0.51` it's `True`.

```python
eta_max = 2 / 4
```
:::

::: exercise {#numgrad title="A numerical gradient"}
Write a function `num_grad(func, x, y)` that estimates the gradient of a function of two
variables with **central differences**:
$\partial_x \approx \frac{F(x + h, y) - F(x - h, y)}{2h}$ (and the same in $y$), with
$h = 10^{-5}$. Return a pair. It should be accurate to about $10^{-8}$. (Replace the whole line `num_grad = ???` with your `def`.)
:::

```python {answer=numgrad}
num_grad = ???
```

```python {check=numgrad hide=code}
_test = lambda x, y: np.sin(x) * y**2 + np.exp(x * y)
_exact = (np.cos(0.3) * 1.44 + (-1.2) * np.exp(-0.36), 2 * np.sin(0.3) * (-1.2) + 0.3 * np.exp(-0.36))
th.check.approx(np.array(num_grad(_test, 0.3, -1.2), dtype=float), np.array(_exact), tol=1e-7, label="num_grad matches the exact gradient")
th.check.approx(np.array(num_grad(lambda x, y: (x - 1)**2 + 5 * (y + 0.5)**2, 0.0, 0.0), dtype=float), np.array([-2.0, 5.0]), tol=1e-7, label="num_grad(L) at (0, 0)")
```

::: hint
```text
def num_grad(func, x, y, h=1e-5):
    gx = (func(x + h, y) - func(x - h, y)) / (2 * h)
    gy = ...
    return (gx, gy)
```
:::

::: solution
The central difference averages the slopes just left and right of the point, which
cancels the leading error: it's accurate to about $h^2 = 10^{-10}$, much better than the
one-sided $(F(x+h) - F(x))/h$, accurate only to about $h$. Numerical gradients are slow
for models with millions of parameters (two loss evaluations per parameter), so in
practice they are used only to *test* exact gradients. Backpropagation, in the last
lesson, computes all of them at once.

```python
def num_grad(func, x, y, h=1e-5):
    gx = (func(x + h, y) - func(x - h, y)) / (2 * h)
    gy = (func(x, y + h) - func(x, y - h)) / (2 * h)
    return (gx, gy)
```
:::
