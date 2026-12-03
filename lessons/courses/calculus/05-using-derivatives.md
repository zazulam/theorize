---
theorize: 1
---
# What derivatives tell you

The derivative is the slope of the graph, so its **sign** tells you which way the graph
is going, and its **zeros** mark the places where the graph turns around. This lesson
uses that to find highest and lowest points, to approximate functions, and finally to
build polynomials that imitate any smooth function.

## Up, down and flat

- Where $f'(x) > 0$ the graph goes **up** (increasing).
- Where $f'(x) < 0$ it goes **down** (decreasing).
- Where $f'(x) = 0$ it is momentarily **flat**: a **critical point**.

Take $f(x) = x^3 - 3x$:

```th
f(x) = x^3 - 3*x
df = d(f)
check df(-2) > 0 "going up at x = −2"
check df(0) < 0 "going down at x = 0"
check df(2) > 0 "going up again at x = 2"
```

::: view {of="f" kind="plot" height=260}
camera: {cx: 0, cy: 0, span: 6, yspan: 6}
:::

$f'(x) = 3x^2 - 3 = 3(x - 1)(x + 1)$ is zero at $x = -1$ and $x = 1$. The graph climbs to
$x = -1$, falls until $x = 1$, then climbs again. So $x = -1$ is a **local maximum**
(a hilltop) and $x = 1$ a **local minimum** (a valley floor).

```th
check df(-1) == 0 "flat at −1"
check df(1) == 0 "flat at 1"
check f(-1) == 2 "the hilltop is at height 2"
check f(1) == -2 "the valley is at height −2"
```

Here is $f'$. Its zeros are exactly where $f$ turns around; it is negative exactly where
$f$ goes down.

::: view {of="df" kind="plot" height=220}
camera: {cx: 0, cy: 0, span: 6, yspan: 8}
:::

## The second derivative: bending

The derivative of the derivative, $f''$, says how the *slope* is changing. If
$f'' > 0$ the slope is increasing and the graph bends upwards like a cup (**concave
up**); if $f'' < 0$ it bends downwards like a cap (**concave down**).

That gives the **second derivative test**: at a critical point, $f'' < 0$ means a
maximum (top of a cap), and $f'' > 0$ a minimum (bottom of a cup).

```th
ddf = d(df)
check ddf(-1) < 0 "a cap at −1: a maximum"
check ddf(1) > 0 "a cup at 1: a minimum"
check ddf(0) == 0 "the bending changes sign at 0: an inflection point"
```

If $f''$ is also $0$ the test says nothing: $x^3$ and $x^4$ both have $f' = f'' = 0$ at
$0$, but one is flat-then-rising and the other is a minimum.

## Worked example: the biggest field

You have 40 m of fence and want the rectangle with the largest area. If one side is
$x$, the other is $20 - x$ (the two sides add to half the perimeter), so the area is
$$A(x) = x(20 - x) = 20x - x^2.$$
Then $A'(x) = 20 - 2x$, which is zero at $x = 10$. And $A'' = -2 < 0$, so it is a
maximum: a $10 \times 10$ square, area $100$ m².

```th
area(x) = x*(20 - x)
darea = d(area)
check darea(10) == 0 "flat at x = 10"
check area(10) == 100
check area(10) > area(9.9) "beats a nearby rectangle"
check area(10) > area(10.1) "on both sides"
```

The recipe for any such problem: write the quantity as a function of one variable, set
its derivative to zero, and check the answer is really a maximum (or minimum).

## The tangent line as an approximation

Near $a$ a smooth function is close to its tangent line:
$$f(a + h) \approx f(a) + f'(a)\,h.$$
This is the **linear approximation**. **Worked example:** estimate $\sqrt{4.1}$. Use
$g(x) = \sqrt x$ at $a = 4$, where we know $g(4) = 2$ and $g'(4) = \frac{1}{2\sqrt 4} = \frac14$:
$$\sqrt{4.1} \approx 2 + \tfrac14 \cdot 0.1 = 2.025.$$

```th
estimate = 2 + 0.25*0.1
check abs(estimate - sqrt(4.1)) < 0.0002 "off by less than 0.0002"
```

## Taylor polynomials: better than a line

A line matches $f$'s value and slope at one point. A parabola can also match its
bending ($f''$), a cubic its $f'''$, and so on. The polynomial of degree $n$ that
matches the first $n$ derivatives of $f$ at $0$ is the **Taylor polynomial**
$$T_n(x) = f(0) + f'(0)\,x + \frac{f''(0)}{2!}x^2 + \frac{f'''(0)}{3!}x^3 + \cdots + \frac{f^{(n)}(0)}{n!}x^n,$$
where $k! = 1 \cdot 2 \cdots k$. The $k!$ is there because differentiating $x^k$ $k$
times gives $k!$.

**Worked example: $e^x$.** Every derivative of $e^x$ is $e^x$, which is $1$ at $0$, so
$$e^x \approx 1 + x + \frac{x^2}{2} + \frac{x^3}{6} + \cdots + \frac{x^n}{n!}.$$

```th
taylor3(x) = 1 + x + x^2/2 + x^3/6
check abs(taylor3(0.1) - exp(0.1)) < 0.00001 "very close near 0"
check abs(taylor3(2) - exp(2)) > 0.1 "less close further out"
```

For $\sin x$ the derivatives at $0$ cycle through $0, 1, 0, -1$, so only odd powers
appear, with alternating signs:
$$\sin x \approx x - \frac{x^3}{3!} + \frac{x^5}{5!} - \frac{x^7}{7!} + \cdots$$

Raise the degree with the slider and watch the polynomial follow the sine wave over a
wider and wider stretch before it shoots off. (`sympy.series` computes Taylor
polynomials.)

```python
import sympy as sp
xt = sp.symbols("x")
deg = th.param("deg", 3, 1, 21, int=True)
taylor_sin = sp.series(sp.sin(xt), xt, 0, int(deg) + 1).removeO()
th.check(taylor_sin.subs(xt, 0) == 0, "it matches sin at 0")
th.check(sp.diff(taylor_sin, xt).subs(xt, 0) == 1, "and its slope there")
th.check(abs(float(taylor_sin.subs(xt, 0.5)) - float(sp.sin(0.5))) < 0.03, "close to sin near 0")
```

::: view {of="taylor_sin" kind="plot" height=260}
camera: {cx: 0, cy: 0, span: 20, yspan: 5}
:::

## Exercises

::: exercise {#critical title="A critical point"}
Find the critical point of $q(x) = x^2 - 6x + 5$ and store it as `xc`.
:::

```th {answer=critical}
xc = ???
```

```th {check=critical hide=code}
check 2*xc - 6 ~= 0 "q is flat at xc"
```

::: hint
Solve $q'(x) = 2x - 6 = 0$.
:::

::: solution
$q'(x) = 2x - 6 = 0$ at $x = 3$. Since $q'' = 2 > 0$ it is a minimum, $q(3) = -4$.

```th
xc = 3
```
:::

::: exercise {#hilltop title="Find the hilltop"}
The function $h(x) = x^3 - 12x$ has a local maximum and a local minimum. Store the
$x$-value of the **maximum** as `x_max` and the height there as `y_max`.
:::

```th {answer=hilltop}
x_max = ???
y_max = ???
```

```th {check=hilltop hide=code}
check 3*x_max^2 - 12 ~= 0 "h is flat at x_max"
check 6*x_max < 0 "h bends down there (a maximum)"
check y_max ~= x_max^3 - 12*x_max "y_max is h(x_max)"
```

::: hint
$h'(x) = 3x^2 - 12$ is zero at $x = \pm 2$. Which of them has $h'' < 0$?
:::

::: solution
$h''(x) = 6x$, negative at $x = -2$, so the maximum is at $x = -2$ with
$h(-2) = -8 + 24 = 16$.

```th
x_max = -2
y_max = 16
```
:::

::: exercise {#approximate title="A quick square root"}
Use the tangent line of $\sqrt x$ at $x = 9$ to estimate $\sqrt{9.2}$ (no calculator!).
Store the estimate as `est`.
:::

```th {answer=approximate}
est = ???
```

```th {check=approximate hide=code}
check est ~= 3 + 0.2/6 "the tangent-line estimate"
```

::: hint
$\sqrt 9 = 3$ and the slope of $\sqrt x$ is $\dfrac{1}{2\sqrt x}$, which is $\frac16$ at
$9$.
:::

::: solution
$\sqrt{9.2} \approx 3 + \frac16 \cdot 0.2 = 3.0333\ldots$ The true value is
$3.03315\ldots$: off by less than $0.0002$.

```th
est = 3 + 0.2/6
```
:::

::: exercise {#taylor-cos title="Taylor polynomial of cosine"}
Find the Taylor polynomial of degree 2 of $\cos x$ at $0$ and define it as `T2(x)`.
:::

```th {answer=taylor-cos}
T2(x) = ???
```

```th {check=taylor-cos hide=code}
check T2(0) ~= 1 "T2(0)"
check T2(1) ~= 0.5 "T2(1)"
check T2(-2) ~= -1 "T2(-2)"
```

::: hint
You need $\cos 0$, $\cos'(0) = -\sin 0$ and $\cos''(0) = -\cos 0$.
:::

::: solution
$\cos 0 = 1$, $\cos'(0) = 0$, $\cos''(0) = -1$, so
$T_2(x) = 1 + 0 \cdot x - \frac{1}{2!}x^2 = 1 - \dfrac{x^2}{2}$. This is why
$(1 - \cos x)/x^2 \to \frac12$ in the limits lesson.

```th
T2(x) = 1 - x^2/2
```
:::

::: exercise {#box title="The biggest box"}
From a $12 \times 12$ cm square of card, cut a square of side $s$ from each corner and
fold up the sides to make an open box. Which $s$ gives the largest volume? Store it as
`s_best`.
:::

```th {answer=box}
s_best = ???
```

```th {check=box hide=code}
check (12 - 2*s_best)*(12 - 6*s_best) ~= 0 "the volume is flat at s_best"
check s_best > 0 "a real cut"
check s_best < 6 "that leaves a base"
```

::: hint
The base is $(12 - 2s) \times (12 - 2s)$ and the height is $s$, so
$V(s) = s(12 - 2s)^2$, for $0 < s < 6$.
:::

::: hint
By the product and chain rules, $V'(s) = (12 - 2s)^2 - 4s(12 - 2s) = (12 - 2s)(12 - 6s)$.
:::

::: solution
$V'(s) = (12 - 2s)(12 - 6s)$ is zero at $s = 6$ (no box at all) and $s = 2$. At
$s = 2$ the volume is $2 \cdot 8^2 = 128$ cm³, and it is a maximum: $V = 0$ at both
ends, $s = 0$ and $s = 6$.

```th
s_best = 2
```
:::
