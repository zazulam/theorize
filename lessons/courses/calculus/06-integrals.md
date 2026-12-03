---
theorize: 1
---
# Integrals: area and accumulation

Derivatives answer "how fast is it changing right now?". **Integrals** answer the
opposite question: "if I know how fast it changes at every moment, how much has it
changed in total?". The picture is **area under a graph**, and the surprise at the end
of this lesson is that integrals and derivatives undo each other.

## Distance is area under speed

Drive at a steady 60 km/h for 2 hours and you cover $60 \times 2 = 120$ km. On a graph
of speed against time, that is the area of a rectangle, height 60, width 2.

If the speed changes, the distance is still the area under the speed graph: chop time
into short pieces, on each of which the speed is nearly constant, and add up the thin
rectangles.

## Rectangles under a curve

Let's find the area under $y = x^2$ from $x = 0$ to $x = 3$. Cut $[0, 3]$ into $n$
strips of width $w = 3/n$, and on each strip draw a rectangle whose height is the curve
at the strip's **left** edge. The graph below is that staircase of rectangles: move the
slider to use more, thinner strips, and watch it hug the parabola.

```th
n_strips = param(6, 1, 60, int)
w_strip = 3/n_strips
stairs(x) = (w_strip*floor(x/w_strip))^2
check stairs(1.2) <= 1.2^2 "left-edge rectangles sit under the curve"
```

::: view {of="stairs" kind="plot" height=260}
camera: {cx: 1.5, cy: 4.5, span: 3.4, yspan: 10}
:::

Adding up the rectangles is a **Riemann sum**. Python does the adding; it also tries
right edges (rectangles poke above the curve) and midpoints:

```python
import numpy as np
n_rect = th.param("n_rect", 6, 1, 500, int=True)
width = 3/int(n_rect)
left_edges = np.arange(int(n_rect))*width
left_sum = float(np.sum(left_edges**2)*width)
right_sum = float(np.sum((left_edges + width)**2)*width)
mid_sum = float(np.sum((left_edges + width/2)**2)*width)
print(f"left {left_sum:.5f}   midpoint {mid_sum:.5f}   right {right_sum:.5f}")
th.check(left_sum < 9 < right_sum, "the true area 9 is trapped between the left and right sums")
th.check(abs(mid_sum - 9) < abs(left_sum - 9), "midpoints do better")
```

As $n$ grows, all three close in on the same number, $9$. That limit is the **definite
integral**:
$$\int_0^3 x^2\,dx = \lim_{n \to \infty} \sum (\text{height}) \times (\text{width}) = 9.$$

The $\int$ is a stretched S for "sum", and $dx$ recalls the thin widths.

## Signed area

Where the curve is below the axis, the "height" is negative, so that area counts
**negatively**. Over a full wave of $\sin x$ the positive hump and the negative hump
cancel:

```python
import sympy as sp
xi = sp.symbols("x")
wave_total = sp.integrate(sp.sin(xi), (xi, 0, 2*sp.pi))
hump = sp.integrate(sp.sin(xi), (xi, 0, sp.pi))
th.check(wave_total == 0, "a full wave of sin: the areas cancel")
th.check(hump == 2, "one hump of sin has area 2")
```

## Accumulation, and the Fundamental Theorem

Fix a starting point and let the right end move: the **accumulation function**
$$A(x) = \int_0^x f(t)\,dt$$
is the area from $0$ up to $x$. How fast does $A$ grow when $x$ moves right a little,
by $h$? It gains a thin strip of width $h$ and height about $f(x)$, so
$A(x + h) - A(x) \approx f(x)\,h$. Divide by $h$ and let $h \to 0$:

$$A'(x) = f(x).$$

**The rate at which area accumulates is the height of the curve.** This is the
**Fundamental Theorem of Calculus**. Let's test it for $f = \cos$: sympy finds
$A(x) = \int_0^x \cos t\,dt$, and Theorize differentiates it.

```python
ta = sp.symbols("t")
xa = sp.symbols("x")
A_cos = sp.integrate(sp.cos(ta), (ta, 0, xa))
print(A_cos)
```

```th
dA = d(A_cos)
check dA(1) ~= cos(1) "A′ = cos"
check dA(2.5) ~= cos(2.5) "at another point"
```

## Antiderivatives

An **antiderivative** of $f$ is any $F$ with $F' = f$. Read the derivative table
backwards:

| $f(x)$ | an antiderivative $F(x)$ |
|---|---|
| $x^n$ ($n \ne -1$) | $\dfrac{x^{n + 1}}{n + 1}$ |
| $1/x$ | $\ln x$ (for $x > 0$) |
| $e^x$ | $e^x$ |
| $\cos x$ | $\sin x$ |
| $\sin x$ | $-\cos x$ |

Adding a constant doesn't change a derivative, so antiderivatives come with a
"$+\,C$": $x^3/3 + 5$ works just as well as $x^3/3$.

The Fundamental Theorem turns area problems into antiderivative problems: **if
$F' = f$, then**
$$\int_a^b f(x)\,dx = F(b) - F(a).$$
(Any $C$ cancels in the subtraction.) We write $\big[F(x)\big]_a^b$ for $F(b) - F(a)$.

**Worked example:** $\displaystyle\int_0^3 x^2\,dx = \left[\frac{x^3}{3}\right]_0^3 = \frac{27}{3} - 0 = 9$, the area
the rectangles were closing in on, now in one line.

```th
F_sq(x) = x^3/3
check F_sq(3) - F_sq(0) == 9 "F(3) − F(0)"
dF_sq = d(F_sq)
check dF_sq(1.7) ~= 1.7^2 "F really is an antiderivative of x²"
```

**Worked example:** $\displaystyle\int_1^2 \left(4x^3 - \frac1x\right)dx = \big[x^4 - \ln x\big]_1^2 = (16 - \ln 2) - (1 - 0) = 15 - \ln 2$.

```python
worked_int = sp.integrate(4*xi**3 - 1/xi, (xi, 1, 2))
th.check(sp.simplify(worked_int - (15 - sp.log(2))) == 0, "15 − ln 2")
```

## Exercises

::: exercise {#polynomial-area title="An area by antiderivative"}
Compute $\displaystyle\int_0^2 (3x^2 + 1)\,dx$ and store it as `I1`.
:::

```th {answer=polynomial-area}
I1 = ???
```

```th {check=polynomial-area hide=code}
check I1 ~= 10 "the integral of 3x² + 1 over [0, 2]"
```

::: hint
An antiderivative of $3x^2 + 1$ is $x^3 + x$.
:::

::: solution
$\big[x^3 + x\big]_0^2 = (8 + 2) - 0 = 10$.

```th
I1 = (2^3 + 2) - (0^3 + 0)
```
:::

::: exercise {#log-area title="Under a hyperbola"}
Compute $\displaystyle\int_1^e \frac{1}{x}\,dx$ and store it as `I2`.
:::

```th {answer=log-area}
I2 = ???
```

```th {check=log-area hide=code}
check I2 ~= 1 "the integral of 1/x over [1, e]"
```

::: hint
An antiderivative of $1/x$ is $\ln x$.
:::

::: solution
$\ln e - \ln 1 = 1 - 0 = 1$. (This is one way to define $e$: the number where the area
under $1/x$ from $1$ reaches exactly $1$.)

```th
I2 = log(e) - log(1)
```
:::

::: exercise {#sine-hump title="One hump of a sine wave"}
Compute $\displaystyle\int_0^{\pi/2} \sin x\,dx$ and store it as `I3`.
:::

```th {answer=sine-hump}
I3 = ???
```

```th {check=sine-hump hide=code}
check I3 ~= 1 "the integral of sin over [0, π/2]"
```

::: hint
An antiderivative of $\sin x$ is $-\cos x$. Be careful with the signs.
:::

::: solution
$\big[-\cos x\big]_0^{\pi/2} = -\cos(\pi/2) + \cos 0 = 0 + 1 = 1$: half of the hump of
area $2$.

```th
I3 = -cos(pi/2) + cos(0)
```
:::

::: exercise {#by-hand title="A Riemann sum by hand"}
Approximate $\displaystyle\int_0^2 x^2\,dx$ with $4$ strips using **right** edges, and
store the sum as `R4`. Is it bigger or smaller than the true area $8/3$?
:::

```th {answer=by-hand}
R4 = ???
```

```th {check=by-hand hide=code}
check R4 ~= 3.75 "the right sum with 4 strips"
```

::: hint
The strips have width $0.5$; their right edges are at $0.5, 1, 1.5, 2$.
:::

::: solution
$0.5 \times (0.25 + 1 + 2.25 + 4) = 0.5 \times 7.5 = 3.75$. That is more than
$8/3 \approx 2.67$: on a rising curve, right-edge rectangles poke out above it.

```th
R4 = 0.5*(0.5^2 + 1^2 + 1.5^2 + 2^2)
```
:::

::: exercise {#there-and-back title="There and back again"}
A cyclist on a straight road has velocity $v(t) = 3t^2 - 12t + 9$ km per hour (negative
means going backwards), for $0 \le t \le 3$. Store her **displacement** (where she ends
up relative to the start) as `disp`, and the **total distance** she rides as `dist`.
:::

```th {answer=there-and-back}
disp = ???
dist = ???
```

```th {check=there-and-back hide=code}
check disp ~= 0 "displacement: the integral of v"
check dist ~= 8 "distance: the integral of |v|"
```

::: hint
An antiderivative of $v$ is $P(t) = t^3 - 6t^2 + 9t$. Displacement is $P(3) - P(0)$.
:::

::: hint
For distance, backwards travel counts too. $v(t) = 3(t - 1)(t - 3)$: it is positive
on $[0, 1]$ and negative on $[1, 3]$. Integrate each piece and add their sizes.
:::

::: solution
$P(3) - P(0) = 27 - 54 + 27 - 0 = 0$: she ends where she started. But
$P(1) - P(0) = 4$ (forwards $4$ km) and $P(3) - P(1) = -4$ (back $4$ km), so she rode
$8$ km in all. The integral counts signed area; distance needs the areas' sizes.

```th
disp = 0
dist = 4 + 4
```
:::
