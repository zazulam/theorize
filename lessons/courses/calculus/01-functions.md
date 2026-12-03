---
theorize: 1
---
# Functions and graphs

Calculus is the mathematics of **change**: how fast something is changing right now, and
how much it has changed in total. Before we can talk about change we need the things that
change, and those are **functions**.

## A function is a rule

A function takes a number in and gives a number out. The rule "square it, then add one"
is a function; call it $f$ and write

$$f(x) = x^2 + 1.$$

The letter $x$ is a placeholder for whatever number goes in. To find $f(3)$, put $3$
where $x$ was: $f(3) = 3^2 + 1 = 10$.

```th
f(x) = x^2 + 1
check f(3) == 10 "put 3 in place of x"
check f(0) == 1 "put 0 in place of x"
check f(-3) == f(3) "squaring forgets the sign"
```

Write powers with `^` and multiplication with `*` (so $2x$ is `2*x`).

## The graph: a picture of the whole rule

A table of values shows a few inputs at a time. The **graph** shows all of them at once:
for every $x$ we mark the point $(x, f(x))$, at height $f(x)$ above the horizontal axis.

| $x$ | $-2$ | $-1$ | $0$ | $1$ | $2$ |
|---|---|---|---|---|---|
| $f(x)$ | $5$ | $2$ | $1$ | $2$ | $5$ |

Here is the graph of $f$. Drag to move around, scroll to zoom, double-click to reset.

::: view {of="f" kind="plot" height=280}
camera: {cx: 0, cy: 4, span: 8, yspan: 10}
:::

The curve is a **parabola**. It is lowest at $x = 0$ and symmetric about the vertical
axis, which is what the claim `f(-3) == f(3)` said in numbers.

## Lines: the simplest functions

A **line** is $\ell(x) = m x + b$. The number $b$ is where it crosses the vertical axis
(put $x = 0$), and $m$ is its **slope**: every step of $1$ to the right moves the line
up by $m$. Move the sliders and watch the graph.

```th
m = param(2, -3, 3)
b = param(1, -3, 3)
line(x) = m*x + b
check line(0) == b "the line crosses the vertical axis at height b"
check line(1) - line(0) ~= m "one step right climbs by m"
check line(5) - line(4) ~= m "the climb is the same everywhere"
```

::: view {of="line" kind="plot" height=260}
camera: {cx: 0, cy: 0, span: 8, yspan: 8}
:::

The last claim is the defining property of a line: its steepness is the same
everywhere. Between two points $(x_1, y_1)$ and $(x_2, y_2)$ on it,

$$m = \frac{\text{rise}}{\text{run}} = \frac{y_2 - y_1}{x_2 - x_1}.$$

Most of calculus is about curves whose steepness *changes*, and the trick will be to
look at them so closely that they look like lines.

## A toolbox of functions

A few functions turn up everywhere:

- **powers** $x^2, x^3, \sqrt{x} = x^{1/2}$;
- the **exponential** $e^x$, where $e \approx 2.71828$: it grows by the same *factor*
  for each step of $1$;
- its inverse, the **natural logarithm** $\ln x$ (written `log` or `ln`);
- the **trigonometric** functions $\sin x$ and $\cos x$, which repeat every $2\pi$
  (angles are in radians: $2\pi$ radians is a full turn).

```th
check exp(1) ~= 2.718281828 "e is about 2.71828"
check exp(3)/exp(2) ~= e "each step of 1 multiplies e^x by e"
check sqrt(9) == 3
check sin(0) == 0
check cos(0) == 1
check sin(pi/2) ~= 1
check sin(2*pi + 1) ~= sin(1) "sin repeats every 2π"
```

The exponential, drawn:

```th
growth(x) = exp(x)
```

::: view {of="growth" kind="plot" height=240}
camera: {cx: 0, cy: 4, span: 8, yspan: 10}
:::

It is always positive, tiny on the left and climbing faster and faster on the right.

## Moving and stretching graphs

Changing a formula changes the picture in predictable ways. For a wave
$g(x) = A \sin(x - c)$:

- $A$ (the **amplitude**) stretches the graph vertically;
- $c$ shifts it $c$ units to the **right** (because $x - c$ hits $0$ when $x = c$).

```th
A_amp = param(1, 0.2, 3)
c_shift = param(0, -3, 3)
wave(x) = A_amp*sin(x - c_shift)
check wave(c_shift) ~= 0 "the wave starts its rise at x = c"
check wave(c_shift + pi/2) ~= A_amp "its peak height is A"
```

::: view {of="wave" kind="plot" height=240}
camera: {cx: 0, cy: 0, span: 14, yspan: 7}
:::

## Combining functions

Functions can be fed into each other: **composition** $f(g(x))$ means "do $g$, then
do $f$ to the result". Order matters.

```th
sq(x) = x^2
plus3(x) = x + 3
sq_after(x) = sq(plus3(x))
plus3_after(x) = plus3(sq(x))
check sq_after(1) == 16 "first add 3 (4), then square (16)"
check plus3_after(1) == 4 "first square (1), then add 3 (4)"
```

Two functions are **inverses** when each undoes the other. $e^x$ and $\ln x$ are a pair:

```th
check log(exp(2.5)) ~= 2.5 "ln undoes exp"
check exp(log(7)) ~= 7 "exp undoes ln"
check log(2*5) ~= log(2) + log(5) "ln turns products into sums"
```

The last rule is why logarithms are useful: they answer "what power?" questions. To
solve $e^x = 7$, apply $\ln$ to both sides: $x = \ln 7$.

## Exercises

::: exercise {#evaluate title="Evaluating a function"}
Define the function $p(x) = 3x^2 - 2x + 1$ as `p`.
:::

```th {answer=evaluate}
p(x) = ???
```

```th {check=evaluate hide=code}
check p(0) ~= 1 "p(0)"
check p(2) ~= 9 "p(2)"
check p(-1) ~= 6 "p(-1)"
check p(0.5) ~= 0.75 "p(0.5)"
```

::: hint
Remember `*` for multiplication: $3x^2$ is `3*x^2`.
:::

::: solution
Translate each piece: $3x^2$ is `3*x^2`, $-2x$ is `-2*x`. As a check by hand,
$p(2) = 12 - 4 + 1 = 9$.

```th
p(x) = 3*x^2 - 2*x + 1
```
:::

::: exercise {#two-points title="A line through two points"}
Find the line through $(1, 3)$ and $(4, 9)$ and define it as `L(x)`.
:::

```th {answer=two-points}
L(x) = ???
```

```th {check=two-points hide=code}
check L(1) ~= 3 "L passes through (1, 3)"
check L(4) ~= 9 "L passes through (4, 9)"
check L(2) - L(1) ~= L(3) - L(2) "L is a line"
```

::: hint
The slope is rise over run: $m = \dfrac{9 - 3}{4 - 1}$.
:::

::: hint
With $m$ known, choose $b$ so that $m \cdot 1 + b = 3$.
:::

::: solution
The slope is $m = 6/3 = 2$. Then $2 \cdot 1 + b = 3$ gives $b = 1$, so $L(x) = 2x + 1$.
Check the other point: $L(4) = 9$.

```th
L(x) = 2*x + 1
```
:::

::: exercise {#compose title="Composition"}
Let $u(x) = 2x - 3$ and $v(x) = x^2 + 1$ (defined below). Define `h(x)` to be
$v(u(x))$: first $u$, then $v$.
:::

```th
u(x) = 2*x - 3
v(x) = x^2 + 1
```

```th {answer=compose}
h(x) = ???
```

```th {check=compose hide=code}
check h(2) ~= 2 "h(2) = v(u(2))"
check h(0) ~= 10 "h(0) = v(u(0))"
check h(1.5) ~= 1 "h(1.5) = v(u(1.5))"
```

::: hint
You can write `h(x) = v(u(x))` directly, or work out the formula by hand.
:::

::: solution
$u(2) = 1$ and $v(1) = 2$, so $h(2) = 2$. In general
$h(x) = (2x - 3)^2 + 1$. Either form works:

```th
h(x) = v(u(x))
```
:::

::: exercise {#doubling title="When does it double?"}
A population grows like $N(t) = 100\, e^{0.05 t}$ ($t$ in years). After how many years
is it $200$? Store the time as `T`.
:::

```th {answer=doubling}
T = ???
```

```th {check=doubling hide=code}
check 100*exp(0.05*T) ~= 200 "N(T) = 200"
```

::: hint
Divide by $100$: you need $e^{0.05 T} = 2$.
:::

::: hint
Take $\ln$ of both sides, since $\ln$ undoes $e^{(\cdot)}$.
:::

::: solution
$e^{0.05T} = 2$, so $0.05 T = \ln 2$ and $T = \ln 2 / 0.05 \approx 13.86$ years. The
doubling time doesn't depend on the starting $100$: exponential growth doubles in equal
steps of time.

```th
T = log(2)/0.05
```
:::
