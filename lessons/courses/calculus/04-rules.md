---
theorize: 1
---
# Rules of differentiation

Working out every derivative from the limit definition would be slow. Instead we work
out a handful of basic derivatives once, and a few **rules** for combining them. With
those you can differentiate almost any formula by hand. Each rule below is checked
against Theorize's `d`.

## The power rule

$$\frac{d}{dx} x^n = n\,x^{n - 1}.$$

Bring the power down in front, and lower the power by one. We found $x^2 \to 2x$ and
$x^3 \to 3x^2$ last lesson. It works for any power, including negative and fractional
ones: $\sqrt x = x^{1/2}$ has derivative $\tfrac12 x^{-1/2}$.

```th
quint(x) = x^5
dquint = d(quint)
check dquint(2) == 5*2^4 "x⁵ → 5x⁴"
root(x) = sqrt(x)
droot = d(root)
check droot(4) ~= 0.5*4^(-0.5) "√x → ½ x^(−½)"
recip(x) = 1/x
drecip = d(recip)
check drecip(2) ~= -1*2^(-2) "x^(−1) → −x^(−2)"
```

A constant doesn't change, so its derivative is $0$ (the graph is flat). And
$x = x^1 \to 1 \cdot x^0 = 1$: a line of slope $1$.

## Sums and constant multiples

Derivatives respect addition and scaling:
$$(f + g)' = f' + g', \qquad (c f)' = c\,f'.$$
So polynomials are done term by term. **Worked example:**
$$\frac{d}{dx}\left(4x^3 - 5x^2 + 7x - 2\right) = 12x^2 - 10x + 7.$$

```th
poly(x) = 4*x^3 - 5*x^2 + 7*x - 2
dpoly = d(poly)
check dpoly(1) == 12 - 10 + 7 "term by term, at x = 1"
check dpoly(0) == 7 "the constant −2 contributes nothing"
```

## The basic functions

| $f(x)$ | $f'(x)$ |
|---|---|
| $e^x$ | $e^x$ |
| $\ln x$ | $1/x$ |
| $\sin x$ | $\cos x$ |
| $\cos x$ | $-\sin x$ |

$e^x$ is its own derivative: its slope at every point equals its height. That is what
makes $e$ special, and why it appears in every differential equation later on.

```th
ex(x) = exp(x)
dex = d(ex)
check dex(1.3) ~= ex(1.3) "e^x is its own slope"
lg(x) = log(x)
dlg = d(lg)
check dlg(4) ~= 1/4 "ln x → 1/x"
sn(x) = sin(x)
dsn = d(sn)
check dsn(0.7) ~= cos(0.7) "sin → cos"
cs(x) = cos(x)
dcs = d(cs)
check dcs(0.7) ~= -sin(0.7) "cos → −sin"
```

Look at $\sin$ and its derivative together: the slope of $\sin$ is largest where $\sin$
crosses zero going up, and zero at its peaks, exactly where $\cos$ is largest and zero.

::: view {of="dsn" kind="plot" height=200}
camera: {cx: 3, cy: 0, span: 14, yspan: 3}
:::

## The product rule

The derivative of a product is **not** the product of derivatives. Instead:
$$(f\,g)' = f'\,g + f\,g'.$$
"Derivative of the first times the second, plus the first times the derivative of the
second." **Worked example:** $x^2 e^x$ has derivative $2x\,e^x + x^2 e^x$.

```th
prod(x) = x^2*exp(x)
dprod = d(prod)
check dprod(1.5) ~= 2*1.5*exp(1.5) + 1.5^2*exp(1.5) "product rule"
check dprod(1.5) != (2*1.5)*exp(1.5) "not the product of the derivatives"
```

Why? Picture a rectangle with sides $f$ and $g$. If $f$ grows by a little $\Delta f$ and
$g$ by $\Delta g$, the area grows by two thin strips, $\Delta f \cdot g$ and
$f \cdot \Delta g$, plus a tiny corner $\Delta f \,\Delta g$ that vanishes in the limit.

## The quotient rule

$$\left(\frac{f}{g}\right)' = \frac{f'\,g - f\,g'}{g^2}.$$

**Worked example:** $\tan x = \dfrac{\sin x}{\cos x}$ has derivative
$\dfrac{\cos x \cos x - \sin x(-\sin x)}{\cos^2 x} = \dfrac{1}{\cos^2 x}$, since
$\sin^2 + \cos^2 = 1$.

```th
tn(x) = tan(x)
dtn = d(tn)
check dtn(0.4) ~= 1/cos(0.4)^2 "quotient rule for tan"
```

## The chain rule

For a composition, "outside of inside":
$$\frac{d}{dx} f(g(x)) = f'(g(x)) \cdot g'(x).$$
Differentiate the outer function (leaving the inside alone), then multiply by the
derivative of the inside.

Picture it as gears: if $g$ turns 3 times as fast as $x$, and $f$ turns 2 times as fast
as $g$, then $f$ turns $2 \times 3 = 6$ times as fast as $x$. Rates multiply.

**Worked example:** $\sin(3x)$. Outer: $\sin$, with derivative $\cos$. Inner: $3x$,
with derivative $3$. So the answer is $3\cos(3x)$.

Move the slider: $\sin(kx)$ wiggles $k$ times as fast, so its slopes are $k$ times as
steep.

```th
k = param(3, 0.5, 5)
wiggle(x) = sin(k*x)
dwiggle = d(wiggle)
check dwiggle(0) ~= k "the slope at 0 is k"
check dwiggle(0.3) ~= k*cos(k*0.3) "chain rule: k cos(kx)"
```

::: view {of="dwiggle" kind="plot" height=200}
camera: {cx: 0, cy: 0, span: 8, yspan: 12}
:::

**Another:** $e^{x^2}$. Outer: $e^{(\cdot)}$, its own derivative. Inner: $x^2$, with
derivative $2x$. Answer: $2x\,e^{x^2}$.

```th
bell(x) = exp(x^2)
dbell = d(bell)
check dbell(0.8) ~= 2*0.8*exp(0.8^2) "chain rule for e^(x²)"
```

## Checking with sympy

Python's `sympy` gives derivatives as formulas, so you can compare your hand
calculation symbolically:

```python
import sympy as sp
xr = sp.symbols("x")
by_hand = 2*xr*sp.sin(xr) + xr**2*sp.cos(xr)
th.check(sp.simplify(sp.diff(xr**2*sp.sin(xr), xr) - by_hand) == 0, "product rule for x² sin x")
chain_ex = sp.diff(sp.log(xr**2 + 1), xr)
th.check(sp.simplify(chain_ex - 2*xr/(xr**2 + 1)) == 0, "chain rule for ln(x² + 1)")
print(chain_ex)
```

## Exercises

In each exercise, define the derivative as a formula you worked out by hand. (You could
cheat with `d`, but the point is to practise the rules. Use `d` afterwards to check.)

::: exercise {#polynomial title="A polynomial"}
Differentiate $3x^4 - 2x^3 + x - 9$ and define the result as `p1(x)`.
:::

```th {answer=polynomial}
p1(x) = ???
```

```th {check=polynomial hide=code}
check p1(0) ~= 1 "p1(0)"
check p1(1) ~= 12 - 6 + 1 "p1(1)"
check p1(2) ~= 12*8 - 6*4 + 1 "p1(2)"
check p1(-1) ~= -12 - 6 + 1 "p1(-1)"
check p1(0.5) ~= 12*0.125 - 6*0.25 + 1 "p1(0.5)"
```

::: hint
Term by term with the power rule: $3x^4 \to 12x^3$. The constant $-9$ disappears.
:::

::: solution
$12x^3 - 6x^2 + 1$.

```th
p1(x) = 12*x^3 - 6*x^2 + 1
```
:::

::: exercise {#product title="A product"}
Differentiate $x^2 \sin x$ and define the result as `p2(x)`.
:::

```th {answer=product}
p2(x) = ???
```

```th {check=product hide=code}
check p2(0.5) ~= 2*0.5*sin(0.5) + 0.25*cos(0.5) "p2(0.5)"
check p2(2) ~= 4*sin(2) + 4*cos(2) "p2(2)"
check p2(-1.3) ~= 2*(-1.3)*sin(-1.3) + 1.69*cos(-1.3) "p2(-1.3)"
```

::: hint
First $f = x^2$, second $g = \sin x$. Then $f' g + f g'$.
:::

::: solution
$(x^2)' \sin x + x^2 (\sin x)' = 2x \sin x + x^2 \cos x$.

```th
p2(x) = 2*x*sin(x) + x^2*cos(x)
```
:::

::: exercise {#chain-power title="A power of a bracket"}
Differentiate $(3x + 1)^5$ and define the result as `p3(x)`.
:::

```th {answer=chain-power}
p3(x) = ???
```

```th {check=chain-power hide=code}
check p3(0) ~= 15 "p3(0)"
check p3(1) ~= 15*4^4 "p3(1)"
check p3(-0.5) ~= 15*(-0.5)^4 "p3(-0.5)"
```

::: hint
Outer: $(\cdot)^5$, derivative $5(\cdot)^4$. Inner: $3x + 1$, derivative $3$.
:::

::: solution
$5(3x + 1)^4 \cdot 3 = 15(3x + 1)^4$. (Expanding the bracket first would work too, but
it is a lot more work.)

```th
p3(x) = 15*(3*x + 1)^4
```
:::

::: exercise {#chain-exp title="A bell curve"}
Differentiate $e^{-x^2}$ and define the result as `p4(x)`. Where is its slope zero?
:::

```th {answer=chain-exp}
p4(x) = ???
```

```th {check=chain-exp hide=code}
check p4(0) ~= 0 "p4(0)"
check p4(1) ~= -2*exp(-1) "p4(1)"
check p4(-0.5) ~= exp(-0.25) "p4(-0.5)"
```

::: hint
Inner: $-x^2$, with derivative $-2x$.
:::

::: solution
$e^{-x^2} \cdot (-2x) = -2x\,e^{-x^2}$. It is zero only at $x = 0$, the top of the
bell.

```th
p4(x) = -2*x*exp(-x^2)
```
:::

::: exercise {#quotient title="A quotient"}
Differentiate $\dfrac{x}{x^2 + 1}$ and define the result as `p5(x)`. Then find where
the original function is highest (its slope is zero there, with $x > 0$) and store
that $x$ as `x_peak`.
:::

```th {answer=quotient}
p5(x) = ???
x_peak = ???
```

```th {check=quotient hide=code}
check p5(0) ~= 1 "p5(0)"
check p5(2) ~= (1 - 4)/25 "p5(2)"
check p5(-3) ~= (1 - 9)/100 "p5(-3)"
check x_peak ~= 1 "the slope is zero at x_peak"
```

::: hint
$f = x$, $g = x^2 + 1$, so $f' = 1$ and $g' = 2x$. Use $\dfrac{f'g - fg'}{g^2}$.
:::

::: hint
The top simplifies to $1 - x^2$. When is that zero?
:::

::: solution
$\dfrac{1 \cdot (x^2 + 1) - x \cdot 2x}{(x^2 + 1)^2} = \dfrac{1 - x^2}{(x^2 + 1)^2}$.
It is zero when $x^2 = 1$; for $x > 0$ that's $x = 1$, where the function is $1/2$.

```th
p5(x) = (1 - x^2)/(x^2 + 1)^2
x_peak = 1
```
:::
