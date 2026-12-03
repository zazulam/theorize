---
theorize: 1
---
# Differential equations and slope fields

Most laws of nature don't tell you what a quantity *is*; they tell you how fast it
*changes*. "A hot drink cools at a rate proportional to how much hotter it is than the
room." "A population grows in proportion to its size." An equation that involves an
unknown function's derivative is a **differential equation** (an ODE, for "ordinary
differential equation"). Solving one means finding the function.

## The simplest kind: just integrate

$$y'(t) = 2t.$$
We want a function whose derivative is $2t$. We know one: $t^2$. But $t^2 + 5$ works
too, and $t^2 - 1$: the general solution is $y = t^2 + C$ for any constant $C$. A
differential equation usually has a whole **family** of solutions.

To pick one, we need an **initial condition**: where $y$ starts. If $y(0) = 3$, then
$0 + C = 3$, so $y = t^2 + 3$.

```th
sol_a(t) = t^2 + 3
dsol_a = d(sol_a)
check dsol_a(1.7) ~= 2*1.7 "it satisfies y′ = 2t"
check sol_a(0) == 3 "and starts at 3"
```

## When the rate depends on $y$ itself

Now take
$$y' = 2y:$$
the bigger $y$ is, the faster it grows. We can't just integrate, because we don't know
$y$ yet. But we know a function that is proportional to its own derivative: the
exponential. Try $y = C e^{2t}$: by the chain rule $y' = 2Ce^{2t} = 2y$. ✓

```th
C_start = param(3, -3, 3)
expo(t) = C_start*exp(2*t)
dexpo = d(expo)
check dexpo(0.7) ~= 2*expo(0.7) "y = Ce^(2t) solves y′ = 2y, whatever C is"
check expo(0) == C_start "C is the starting value"
```

**Checking a solution is always easy**: differentiate it and see whether the equation
holds. Finding solutions is the hard part.

## Slope fields: the picture of an ODE

An equation $y' = f(t, y)$ says: **if a solution passes through the point $(t, y)$, its
slope there is $f(t, y)$.** So draw a short arrow with that slope at many points of the
$(t, y)$ plane. That is a **slope field**, and solutions are curves that follow the
arrows everywhere.

Here is the slope field of
$$y' = t - y.$$
At each point the arrow goes 1 step right and $t - y$ steps up. (Theorize draws it as a
field $(1,\ t - y)$; the first component $1$ means "time moves forward at speed 1".)
The curves are solutions starting from different points: **click** anywhere to start
another one, drag their starting points around.

```th
slopes(t, y) = (1, t - y)
```

::: view {of="slopes" kind="phase" height=380}
camera: {cx: 2, cy: 1, span: 7}
trajectories: [[-1, 3], [-1, 1], [-1, -1], [-1, -2.5], [0, 2]]
:::

Every solution, wherever it starts, settles onto the same straight line, $y = t - 1$.
Check it is a solution: $y' = 1$ and $t - y = t - (t - 1) = 1$. ✓ The others are
$y = t - 1 + Ce^{-t}$, and the $Ce^{-t}$ part dies away.

```th
line_sol(t) = t - 1
dline_sol = d(line_sol)
check dline_sol(5) == 5 - line_sol(5) "y = t − 1 solves y′ = t − y"
C_family = 2.5
family(t) = t - 1 + C_family*exp(-t)
dfamily = d(family)
check dfamily(0.8) ~= 0.8 - family(0.8) "so does t − 1 + Ce^(−t)"
check family(10) - line_sol(10) < 0.001 "and it approaches the line"
```

## Euler's method: following the arrows

When no formula can be found (the usual case!), we can still follow the arrows
numerically. Start at $(t_0, y_0)$, take a small time step $h$, and move along the arrow:
$$y_{k+1} = y_k + h \cdot f(t_k, y_k), \qquad t_{k+1} = t_k + h.$$
This is **Euler's method**: pretend the slope stays fixed for a short time, then look
again.

**Worked example.** $y' = y$, $y(0) = 1$ (exact solution $e^t$), with $h = 0.5$:

- $y_1 = 1 + 0.5 \cdot 1 = 1.5$ at $t = 0.5$;
- $y_2 = 1.5 + 0.5 \cdot 1.5 = 2.25$ at $t = 1$.

The true value is $e \approx 2.718$: Euler cuts corners because $e^t$ keeps getting
steeper. Smaller steps do better. Move the slider to use more steps to reach $t = 1$:

```python
import math
n_steps = th.param("n_steps", 10, 1, 1000, int=True)

def euler(rate, y0, t_end, n):
    step = t_end/n
    y_now, t_now = y0, 0.0
    for _ in range(n):
        y_now, t_now = y_now + step*rate(t_now, y_now), t_now + step
    return y_now

euler_e = euler(lambda t, y: y, 1.0, 1.0, int(n_steps))
euler_err = math.e - euler_e
print(f"{int(n_steps)} steps: {euler_e:.6f}  (error {euler_err:.6f})")
th.check(0 < euler_err < math.e/(2*int(n_steps)), "the error is below e/(2n)")
th.check(math.e - euler(lambda t, y: y, 1.0, 1.0, 2*int(n_steps)) < euler_err, "twice the steps, smaller error")
```

The error is roughly proportional to the step size: halve $h$, halve the error.
Real solvers (like the one drawing the curves in the slope field) use cleverer steps,
but the idea is the same.

## Separating the variables

Some equations can be solved by hand by putting all the $y$'s on one side and all the
$t$'s on the other. **Worked example:** $y' = t\,y$. Write $y' = \dfrac{dy}{dt}$ and
rearrange:
$$\frac{dy}{y} = t\,dt \quad\Longrightarrow\quad \int \frac{dy}{y} = \int t\,dt \quad\Longrightarrow\quad \ln|y| = \frac{t^2}{2} + c,$$
so $y = C e^{t^2/2}$.

```th
sep(t) = 2*exp(t^2/2)
dsep = d(sep)
check dsep(1.3) ~= 1.3*sep(1.3) "y = Ce^(t²/2) solves y′ = ty"
```

sympy's `dsolve` does this kind of work for you:

```python
import sympy as sp
t_s = sp.symbols("t")
Y = sp.Function("Y")
general = sp.dsolve(sp.Eq(Y(t_s).diff(t_s), t_s*Y(t_s)))
print(general)
th.check(sp.simplify(general.rhs.diff(t_s) - t_s*general.rhs) == 0, "dsolve's answer satisfies y′ = ty")
```

## Exercises

::: exercise {#integrate title="Just integrate"}
Solve $y' = 6t^2$ with $y(0) = 4$. Define the solution as `ya(t)`.
:::

```th {answer=integrate}
ya(t) = ???
```

```th {check=integrate hide=code}
check ya(0) ~= 4 "it starts at 4"
check ya(1) ~= 6 "ya(1)"
check ya(2) ~= 20 "ya(2)"
check ya(-1) ~= 2 "ya(-1)"
```

::: hint
An antiderivative of $6t^2$ is $2t^3$. Then add the right constant.
:::

::: solution
$y = 2t^3 + C$, and $y(0) = C = 4$. So $y = 2t^3 + 4$.

```th
ya(t) = 2*t^3 + 4
```
:::

::: exercise {#euler-by-hand title="Euler by hand"}
Use Euler's method with step $h = 0.5$ on $y' = t + y$, $y(0) = 1$, to estimate $y(1)$.
Store it as `eul`.
:::

```th {answer=euler-by-hand}
eul = ???
```

```th {check=euler-by-hand hide=code}
check eul ~= 2.5 "two Euler steps"
```

::: hint
First step: the slope at $(0, 1)$ is $0 + 1 = 1$, so $y_1 = 1 + 0.5 \cdot 1$.
:::

::: hint
Second step: the slope at $(0.5,\ y_1)$ is $0.5 + y_1$.
:::

::: solution
$y_1 = 1 + 0.5 \cdot 1 = 1.5$; the slope at $(0.5, 1.5)$ is $2$, so
$y_2 = 1.5 + 0.5 \cdot 2 = 2.5$. (The exact answer is $2e - 2 \approx 3.44$; Euler with
such big steps is rough.)

```th
eul = 1.5 + 0.5*(0.5 + 1.5)
```
:::

::: exercise {#initial-value title="Pick the right curve"}
Every solution of $y' = t - y$ is $y = t - 1 + Ce^{-t}$. Find the one with $y(0) = 2$
and define it as `yb(t)`.
:::

```th {answer=initial-value}
yb(t) = ???
```

```th {check=initial-value hide=code}
check yb(0) ~= 2 "it starts at 2"
dyb = d(yb)
check dyb(0.5) ~= 0.5 - yb(0.5) "it solves y′ = t − y (at t = 0.5)"
check dyb(2) ~= 2 - yb(2) "it solves y′ = t − y (at t = 2)"
```

::: hint
Put $t = 0$: $y(0) = -1 + C$.
:::

::: solution
$-1 + C = 2$ gives $C = 3$: $y = t - 1 + 3e^{-t}$. You can see it in the slope field:
it's the curve from $(0, 2)$.

```th
yb(t) = t - 1 + 3*exp(-t)
```
:::

::: exercise {#guess-exponential title="Guess an exponential"}
Find the positive number $k$ for which $y = e^{kt}$ solves the **second-order** equation
$$y'' - y' - 6y = 0,$$
and store it as `k_exp`.
:::

```th {answer=guess-exponential}
k_exp = ???
```

```th {check=guess-exponential hide=code}
check k_exp^2 - k_exp - 6 ~= 0 "e^(kt) solves the equation"
check k_exp > 0 "k is positive"
```

::: hint
$y' = ke^{kt}$ and $y'' = k^2 e^{kt}$. Put them in the equation and divide by $e^{kt}$
(which is never zero).
:::

::: solution
$k^2 e^{kt} - k e^{kt} - 6e^{kt} = 0$ means $k^2 - k - 6 = (k - 3)(k + 2) = 0$, so
$k = 3$ (or $k = -2$). Guessing an exponential turns a differential equation into a
polynomial one.

```th
k_exp = 3
```
:::

::: exercise {#blow-up title="Off to infinity"}
Solve $y' = y^2$ with $y(0) = 1$ by separating the variables. Define the solution as
`yc(t)`, and store the time at which it shoots off to infinity as `t_blow`.
:::

```th {answer=blow-up}
yc(t) = ???
t_blow = ???
```

```th {check=blow-up hide=code}
check yc(0) ~= 1 "it starts at 1"
dyc = d(yc)
check dyc(0.5) ~= yc(0.5)^2 "it solves y′ = y² (at t = 0.5)"
check dyc(-2) ~= yc(-2)^2 "it solves y′ = y² (at t = −2)"
check t_blow ~= 1 "where it blows up"
```

::: hint
$\dfrac{dy}{y^2} = dt$. An antiderivative of $y^{-2}$ is $-y^{-1}$.
:::

::: hint
$-\dfrac1y = t + c$, and $y(0) = 1$ gives $c = -1$.
:::

::: solution
$-1/y = t - 1$, so $y = \dfrac{1}{1 - t}$. It blows up at $t = 1$: the faster it grows,
the faster it grows, so it reaches infinity in finite time. Exponential growth
($y' = y$) never does that.

```th
yc(t) = 1/(1 - t)
t_blow = 1
```
:::
