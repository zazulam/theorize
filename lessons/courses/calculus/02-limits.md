---
theorize: 1
---
# Limits and continuity

Calculus needs one new idea: what a function is *heading towards* as its input gets
close to some point, even when we can't put that point in. This is a **limit**.

## A function with a hole

Try $s(x) = \dfrac{\sin x}{x}$. At $x = 0$ it is $0/0$, which means nothing. But we can
put in numbers *near* $0$:

```th
s(x) = sin(x)/x
check s(0.1) ~= 0.998334166 "x = 0.1"
check s(0.01) ~= 0.999983333 "x = 0.01"
check s(-0.01) ~= s(0.01) "the same from the left"
check s(0.001) > 0.9999 "closer still"
```

The values close in on $1$ from both sides. The graph shows it too: a smooth curve that
passes through height $1$ at $x = 0$, with a single missing point there (zoom in on it).

::: view {of="s" kind="plot" height=260}
camera: {cx: 0, cy: 0.4, span: 20, yspan: 1.6}
:::

We say **the limit of $s(x)$ as $x$ approaches $0$ is $1$**, and write

$$\lim_{x \to 0} \frac{\sin x}{x} = 1.$$

Move the slider to bring $x$ closer to $0$ (it's on a log scale, so you can get very
close):

```th
x_near = param(0.5, 0.0001, 1, log)
gap_to_one = 1 - s(x_near)
check gap_to_one > 0 "sin(x)/x stays just below 1"
check gap_to_one < x_near^2 "and the gap shrinks faster than x²"
```

## What a limit means

$\lim_{x \to a} f(x) = L$ means: **you can make $f(x)$ as close to $L$ as you like by
taking $x$ close enough to $a$** (but not equal to $a$). What happens *at* $a$ doesn't
matter, only what happens near it.

Often you can find a limit with algebra. Take
$$q(x) = \frac{x^2 - 1}{x - 1}.$$
At $x = 1$ it's $0/0$ again. But $x^2 - 1 = (x - 1)(x + 1)$, so for every $x \ne 1$
the factor $x - 1$ cancels and $q(x) = x + 1$. As $x \to 1$ that heads to $2$.

```th
q(x) = (x^2 - 1)/(x - 1)
check q(1.001) ~= 2.001 "just right of 1"
check q(0.999) ~= 1.999 "just left of 1"
check q(3) ~= 3 + 1 "away from 1, q(x) is just x + 1"
```

**Worked example.** Find $\lim_{x \to 2} \dfrac{x^2 + x - 6}{x - 2}$.
Factor the top: $x^2 + x - 6 = (x - 2)(x + 3)$. Cancel: the expression is $x + 3$ for
$x \ne 2$, so the limit is $2 + 3 = 5$.

```th
worked(x) = (x^2 + x - 6)/(x - 2)
check worked(2.0001) ~= 5 , tol=1e-3
```

## Letting the computer do it

Python's `sympy` computes limits exactly:

```python
import sympy as sp
xs = sp.symbols("x")
lim_sinc = sp.limit(sp.sin(xs)/xs, xs, 0)
lim_q = sp.limit((xs**2 - 1)/(xs - 1), xs, 1)
lim_worked = sp.limit((xs**2 + xs - 6)/(xs - 2), xs, 2)
th.check(lim_sinc == 1, "sin(x)/x → 1 as x → 0")
th.check(lim_q == 2, "(x² − 1)/(x − 1) → 2 as x → 1")
th.check(lim_worked == 5, "the worked example")
```

## Limits at infinity

We can also ask what happens as $x$ grows without bound, $x \to \infty$. For
$$r(x) = \frac{3x^2 + 1}{x^2 + 5},$$
when $x$ is huge the $+1$ and $+5$ hardly matter, and $r(x) \approx 3x^2/x^2 = 3$.
The trick in general: **divide top and bottom by the highest power of $x$**:
$r(x) = \dfrac{3 + 1/x^2}{1 + 5/x^2} \to \dfrac{3 + 0}{1 + 0} = 3$.

```th
r(x) = (3*x^2 + 1)/(x^2 + 5)
check r(1000) ~= 3 , tol=1e-4
```

::: view {of="r" kind="plot" height=220}
camera: {cx: 0, cy: 1.5, span: 40, yspan: 4}
:::

The graph flattens out towards height $3$ on both sides: a **horizontal asymptote**.

## A famous limit: where $e$ comes from

Put money in a bank at 100% interest per year, compounded $n$ times a year. After one
year you have $(1 + 1/n)^n$ times your money. More compounding gives more, but not
without bound:

```th
n_comp = param(12, 1, 1000, int)
grown = (1 + 1/n_comp)^n_comp
check grown < e "never more than e"
check grown >= 2 "at least doubles"
check (1 + 1/1000000)^1000000 ~= e , tol=1e-6
```

$$\lim_{n \to \infty} \left(1 + \frac{1}{n}\right)^n = e \approx 2.71828.$$

## One-sided limits and jumps

Some functions approach different values from the left and from the right. The
**sign** function is $-1$ for negative $x$ and $+1$ for positive $x$:

```th
jump(x) = sign(x)
check jump(-0.001) == -1 "from the left: −1"
check jump(0.001) == 1 "from the right: +1"
```

::: view {of="jump" kind="plot" height=200}
camera: {cx: 0, cy: 0, span: 6, yspan: 3}
:::

We write $\lim_{x \to 0^-} = -1$ and $\lim_{x \to 0^+} = 1$. Since they disagree,
$\lim_{x \to 0} \operatorname{sign}(x)$ **does not exist**. Another way a limit can fail:
$1/x$ near $0$ shoots off to $\pm\infty$.

## Continuity

A function is **continuous** at $a$ when it has no break there: the limit exists *and*
equals the value,
$$\lim_{x \to a} f(x) = f(a).$$
Informally: you can draw the graph without lifting your pen. Polynomials, $e^x$,
$\sin$, $\cos$ are continuous everywhere; $\ln x$ and $\sqrt x$ wherever they are defined.
`sign` is not continuous at $0$; `floor` (round down) jumps at every whole number.

```th
step(x) = floor(x)
check step(1.999) == 1 "just left of 2"
check step(2) == 2 "at 2"
```

::: view {of="step" kind="plot" height=200}
camera: {cx: 0, cy: 0, span: 8, yspan: 8}
:::

For continuous functions, finding a limit is easy: just put the number in. Limits only
need thought where something breaks, usually a $0/0$ or $\infty/\infty$.

## Exercises

::: exercise {#cancel title="Cancel a factor"}
Find $\displaystyle\lim_{x \to 3} \frac{x^2 - 9}{x - 3}$ and store it as `L1`.
:::

```th {answer=cancel}
L1 = ???
```

```th {check=cancel hide=code}
check L1 ~= 6 "the limit as x → 3"
```

::: hint
$x^2 - 9 = (x - 3)(x + 3)$.
:::

::: solution
For $x \ne 3$, $\dfrac{(x - 3)(x + 3)}{x - 3} = x + 3$, which heads to $6$.

```th
L1 = 6
```
:::

::: exercise {#infinity title="At infinity"}
Find $\displaystyle\lim_{x \to \infty} \frac{2x^2 + x}{5x^2 - 3}$ and store it as `L2`.
:::

```th {answer=infinity}
L2 = ???
```

```th {check=infinity hide=code}
check L2 ~= 0.4 "the limit as x → ∞"
```

::: hint
Divide the top and the bottom by $x^2$, then let $x \to \infty$: what happens to $1/x$
and $3/x^2$?
:::

::: solution
$\dfrac{2 + 1/x}{5 - 3/x^2} \to \dfrac{2}{5}$.

```th
L2 = 2/5
```
:::

::: exercise {#cosine title="Explore numerically"}
Estimate $\displaystyle\lim_{x \to 0} \frac{1 - \cos x}{x^2}$ by trying small values of
$x$, and store the exact value as `L3`.
:::

```th {answer=cosine}
L3 = ???
```

```th {check=cosine hide=code}
check L3 ~= 0.5 "the limit as x → 0"
```

::: hint
Define `try_it(x) = (1 - cos(x))/x^2` in a new cell and look at `try_it(0.01)`.
:::

::: hint
Or ask sympy: `sp.limit((1 - sp.cos(xs))/xs**2, xs, 0)` in a Python cell.
:::

::: solution
Numerically $\dfrac{1 - \cos(0.01)}{0.0001} \approx 0.4999958$, so the limit is
$\tfrac12$. (Later, Taylor polynomials will explain why: $\cos x \approx 1 - x^2/2$ for
small $x$.)

```th
L3 = 1/2
```
:::

::: exercise {#glue title="Gluing two pieces"}
The function
$$g(x) = \begin{cases} x^2 & x < 2 \\ c\,x - 1 & x \ge 2 \end{cases}$$
is made of two pieces. Find the number $c$ that makes $g$ continuous at $x = 2$, and
store it as `c_glue`.
:::

```th {answer=glue}
c_glue = ???
```

```th {check=glue hide=code}
check c_glue*2 - 1 ~= 2^2 "both pieces meet at x = 2"
```

::: hint
From the left, $g$ heads to $2^2 = 4$. What does the right piece equal at $x = 2$?
:::

::: solution
The left piece approaches $4$; the right piece equals $2c - 1$ at $x = 2$. Continuity
needs $2c - 1 = 4$, so $c = 5/2$.

```th
c_glue = 5/2
```
:::

::: exercise {#compound title="Compounding faster"}
At 200% interest compounded $n$ times a year, one year multiplies money by
$(1 + 2/n)^n$. What is $\displaystyle\lim_{n \to \infty} (1 + 2/n)^n$? Store it as `L5`.
:::

```th {answer=compound}
L5 = ???
```

```th {check=compound hide=code}
check L5 ~= exp(2) "the limit of (1 + 2/n)^n"
```

::: hint
Try $n = 10^6$ and compare with powers of $e$.
:::

::: hint
Write $n = 2m$: then $(1 + 2/n)^n = \big((1 + 1/m)^m\big)^2$.
:::

::: solution
With $n = 2m$, $(1 + 1/m)^{m}$ tends to $e$, so its square tends to $e^2 \approx 7.389$.

```th
L5 = exp(2)
```
:::
