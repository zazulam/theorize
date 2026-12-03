---
theorize: 1
---
# The derivative as slope

A line has one steepness, its slope. A curve is steeper in some places than others. The
**derivative** measures the steepness of a curve at a single point, and it is the
central idea of calculus.

## Zoom in until it looks straight

Here is $f(x) = x^2$. Zoom in (scroll) on the point $(1, 1)$, a lot. The more you zoom,
the straighter the curve looks. Very close up, it is indistinguishable from a line,
and the slope of *that* line is what we're after.

```th
f(x) = x^2
```

::: view {of="f" kind="plot" height=280}
camera: {cx: 1, cy: 1, span: 4, yspan: 4}
:::

## Secants: slopes between two points

We know how to find the slope between two points. Take the point at $x = a$ and a
second point a little to the right, at $x = a + h$. The line through them is a
**secant**, and its slope is rise over run:

$$\text{secant slope} = \frac{f(a + h) - f(a)}{h}.$$

For $f(x) = x^2$ at $a = 1$, move $h$ towards $0$ and watch the slope:

```th
a = 1
h = param(1, 0.001, 2)
secant_slope = (f(a + h) - f(a))/h
check secant_slope ~= 2 + h "for x², the secant slope at 1 is 2 + h"
```

The slope is always $2 + h$. Why? Expand:
$$\frac{(1 + h)^2 - 1}{h} = \frac{1 + 2h + h^2 - 1}{h} = \frac{2h + h^2}{h} = 2 + h.$$
As $h$ shrinks, the secant slope heads to $2$.

To *see* the secant, look at the gap between the curve and the secant line. The gap is
zero where they cross, at $x = a$ and at $x = a + h$. As you shrink $h$ the two
crossings merge into one point where the line just **touches** the curve. That line is
the **tangent**.

```th
secant(x) = f(a) + secant_slope*(x - a)
gap(x) = f(x) - secant(x)
check gap(a) ~= 0 "the secant meets the curve at a"
check gap(a + h) ~= 0 "and again at a + h"
```

::: view {of="gap" kind="plot" height=240}
camera: {cx: 1, cy: 0, span: 4, yspan: 2}
:::

## The derivative

The **derivative of $f$ at $a$** is the limit of the secant slopes:

$$f'(a) = \lim_{h \to 0} \frac{f(a + h) - f(a)}{h}.$$

It is the slope of the tangent line, and the slope of the straight line you see when
you zoom in. For $x^2$ at $a = 1$, $f'(1) = 2$.

The same algebra works at any point $a$:
$\dfrac{(a + h)^2 - a^2}{h} = 2a + h \to 2a$. So $f'(a) = 2a$ for every $a$: the
derivative is itself a **function**, $f'(x) = 2x$. Theorize computes it with `d`:

```th
df = d(f)
check df(1) == 2 "the slope of x² at 1"
check df(3) == 6 "the slope of x² at 3"
check df(-2) == -4 "negative slope: the curve goes down there"
check df(0) == 0 "flat at the bottom"
```

::: view {of="df" kind="plot" height=220}
camera: {cx: 0, cy: 0, span: 8, yspan: 8}
:::

Read the two graphs together: where $x^2$ goes down (left of $0$), $f'$ is negative;
at the bottom, $f' = 0$; to the right it climbs ever more steeply, so $f'$ keeps growing.

## Worked example: $x^3$ at $x = 2$

$$\frac{(2 + h)^3 - 8}{h} = \frac{8 + 12h + 6h^2 + h^3 - 8}{h} = 12 + 6h + h^2 \to 12.$$

```th
cube(x) = x^3
h_tiny = 0.000001
check (cube(2 + h_tiny) - cube(2))/h_tiny ~= 12 , tol=1e-5
dcube = d(cube)
check dcube(2) == 12
```

## The tangent line

The tangent at $a$ passes through $(a, f(a))$ with slope $f'(a)$:

$$y = f(a) + f'(a)\,(x - a).$$

Near $a$ it is an excellent approximation to the curve: the gap between them shrinks
much faster than the distance from $a$.

```th
tangent(x) = f(a) + df(a)*(x - a)
check tangent(1) == 1 "it passes through (1, 1)"
check abs(f(1.01) - tangent(1.01)) < 0.001 "a step of 0.01 from a: the gap is 0.0001"
```

## Derivatives as rates of change

The slope "rise over run" is a **rate**: how fast the output changes per unit of input.
If $s(t)$ is the distance a falling stone has dropped after $t$ seconds, roughly
$s(t) = 5t^2$ metres, then $\dfrac{s(t + h) - s(t)}{h}$ is its average speed over the
next $h$ seconds, and $s'(t)$ is its speed *at the instant* $t$.

```th
drop(t) = 5*t^2
speed = d(drop)
check speed(3) == 30 "30 m/s after 3 seconds"
check (drop(4) - drop(2))/2 == 30 "the average speed from t = 2 to t = 4"
```

Notation: you'll see $f'(x)$, $\dfrac{df}{dx}$ and $\dfrac{d}{dx}f(x)$; they all mean
the same thing.

## Where there is no derivative

At a sharp corner the curve never looks straight, however far you zoom. $|x|$ at $0$
has slope $-1$ from the left and $+1$ from the right, so the limit doesn't exist:

```th
v_shape(x) = abs(x)
check (v_shape(0 + 0.001) - v_shape(0))/0.001 == 1 "from the right: slope +1"
check (v_shape(0 - 0.001) - v_shape(0))/(-0.001) == -1 "from the left: slope −1"
```

## Exercises

::: exercise {#secant title="A secant slope"}
Find the slope of the secant to $y = x^3$ between $x = 1$ and $x = 2$. Store it as `m1`.
:::

```th {answer=secant}
m1 = ???
```

```th {check=secant hide=code}
check m1 ~= 7 "the secant slope of x³ from 1 to 2"
```

::: hint
Rise over run: $\dfrac{2^3 - 1^3}{2 - 1}$.
:::

::: solution
$\dfrac{8 - 1}{1} = 7$.

```th
m1 = (cube(2) - cube(1))/(2 - 1)
```
:::

::: exercise {#from-definition title="From the definition"}
Use the limit definition to find the slope of $y = x^3$ at $x = 1$. Store it as `m2`.
:::

```th {answer=from-definition}
m2 = ???
```

```th {check=from-definition hide=code}
check m2 ~= 3 "the derivative of x³ at 1"
```

::: hint
Expand $(1 + h)^3 = 1 + 3h + 3h^2 + h^3$.
:::

::: hint
$\dfrac{(1 + h)^3 - 1}{h} = 3 + 3h + h^2$. What happens as $h \to 0$?
:::

::: solution
$\dfrac{(1 + h)^3 - 1}{h} = 3 + 3h + h^2 \to 3$.

```th
m2 = 3
```
:::

::: exercise {#derivative-function title="A derivative function"}
Work out the derivative of $g(x) = x^2 + 3x$ from the definition and define it as
`dg(x)`.
:::

```th {answer=derivative-function}
dg(x) = ???
```

```th {check=derivative-function hide=code}
check dg(0) ~= 3 "dg(0)"
check dg(2) ~= 7 "dg(2)"
check dg(-1.5) ~= 0 "dg(-1.5)"
```

::: hint
$\dfrac{(x + h)^2 + 3(x + h) - x^2 - 3x}{h}$. Expand and cancel.
:::

::: solution
The top is $2xh + h^2 + 3h$, so the quotient is $2x + h + 3 \to 2x + 3$.

```th
dg(x) = 2*x + 3
```
:::

::: exercise {#tangent-line title="A tangent line"}
Find the tangent line to $y = x^2$ at $x = 3$ and define it as `T(x)`.
:::

```th {answer=tangent-line}
T(x) = ???
```

```th {check=tangent-line hide=code}
check T(3) ~= 9 "T touches the curve at (3, 9)"
check T(4) - T(3) ~= 6 "T has the slope of x² at 3"
check T(0) ~= -9 "T is a line"
```

::: hint
The slope is $f'(3) = 2 \cdot 3$. The line passes through $(3, 9)$.
:::

::: solution
$y = 9 + 6(x - 3) = 6x - 9$.

```th
T(x) = 9 + 6*(x - 3)
```
:::

::: exercise {#top title="The top of the throw"}
A ball thrown upwards has height $y(t) = 20t - 5t^2$ metres after $t$ seconds. At what
time is it momentarily still (speed zero), at the top of its flight? Store it as
`t_top`.
:::

```th {answer=top}
t_top = ???
```

```th {check=top hide=code}
check 20 - 10*t_top ~= 0 "the velocity is zero at t_top"
```

::: hint
The velocity is $y'(t)$. Find it from the definition (or with `d`), then solve
$y'(t) = 0$.
:::

::: solution
$y'(t) = 20 - 10t$, which is zero at $t = 2$ s. The ball is then
$y(2) = 40 - 20 = 20$ m high.

```th
t_top = 2
```
:::
