---
theorize: 1
---
# Growth, decay and the logistic equation

Three differential equations describe a surprising amount of the world: exponential
growth and decay, Newton's law of cooling, and logistic growth towards a limit. This
lesson solves them, and introduces a way to understand an equation from a picture
without solving it at all.

## Exponential growth and decay

$$y' = k\,y.$$
"The rate of change is proportional to the amount." With $k > 0$ this is growth
(bacteria, compound interest); with $k < 0$ it is decay (radioactive atoms, a drug
being cleared from the blood). Last lesson we saw the solution:
$$y(t) = y_0\,e^{kt},$$
where $y_0 = y(0)$ is the starting amount. Move $k$ through zero:

```th
k = param(0.5, -1, 1)
y0 = 2
amount(t) = y0*exp(k*t)
damount = d(amount)
check damount(1.5) ~= k*amount(1.5) "the rate is k times the amount"
check amount(0) == y0 "starting amount"
```

::: view {of="amount" kind="plot" height=240}
camera: {cx: 2.5, cy: 5, span: 7, yspan: 12}
:::

## Doubling times and half-lives

Exponentials change by the same **factor** in equal times. Growth doubles every
$$t_{\text{double}} = \frac{\ln 2}{k},$$
because $e^{k t_{\text{double}}} = e^{\ln 2} = 2$. Decay halves every
$t_{1/2} = \ln 2 / |k|$, the **half-life**.

```th
growth_k = 0.5
t_double = log(2)/growth_k
check y0*exp(growth_k*t_double) ~= 2*y0 "doubled after one doubling time"
check y0*exp(growth_k*2*t_double) ~= 4*y0 "quadrupled after two"
```

**Worked example: carbon dating.** Carbon-14 has a half-life of 5730 years. A bone has
25% of the carbon-14 it had when alive. 25% is half of a half, so two half-lives have
passed: about 11 460 years. With the formula: $k = -\ln 2/5730$, and
$e^{kt} = 0.25$ gives $t = \ln(0.25)/k$.

```th
k_c14 = -log(2)/5730
age = log(0.25)/k_c14
check age ~= 2*5730 "two half-lives"
```

## Newton's law of cooling

A cup of tea at temperature $T$ in a room at $T_a$ cools at a rate proportional to the
temperature *difference*:
$$T' = -k\,(T - T_a).$$
The difference $D = T - T_a$ obeys $D' = -kD$, plain decay, so
$D = D_0 e^{-kt}$ and
$$T(t) = T_a + (T_0 - T_a)\,e^{-kt}.$$

```th
T_room = 20
tea(t) = T_room + (90 - T_room)*exp(-0.1*t)
dtea = d(tea)
check dtea(7) ~= -0.1*(tea(7) - T_room) "Newton's law holds"
check tea(0) == 90 "it starts at 90°"
check tea(100) - T_room < 0.01 "and ends at room temperature"
```

## Logistic growth

Real populations can't grow exponentially for ever: food and space run out. The
**logistic equation** slows the growth as the population $P$ approaches a **carrying
capacity** $K$:
$$P' = r\,P\left(1 - \frac{P}{K}\right).$$
When $P$ is small, $1 - P/K \approx 1$ and it grows like $rP$, exponentially. As $P$
nears $K$ the bracket goes to $0$ and growth stops. Above $K$ it is negative: an
overcrowded population shrinks.

Here is its slope field, with $K = 10$. Move $r$, click to add solutions:

```th
r = param(1, 0.2, 2)
K_cap = 10
logistic(t, P) = (1, r*P*(1 - P/K_cap))
```

::: view {of="logistic" kind="phase" height=380}
camera: {cx: 4, cy: 6, span: 13}
trajectories: [[0, 0.5], [0, 2], [0, 14], [0, 10], [-2, 0.1]]
:::

Every positive starting population ends up at $K = 10$. The ones starting small trace
an **S-shaped** curve: slow, then fast, then levelling off.

## The phase line: understanding without solving

Since the right-hand side doesn't depend on $t$, all the information is in the graph of
the growth rate $g(P) = rP(1 - P/K)$ against $P$:

```th
growth_rate(P) = r*P*(1 - P/K_cap)
```

::: view {of="growth_rate" kind="plot" height=220}
camera: {cx: 6, cy: 0, span: 16, yspan: 6}
:::

- Where $g(P) = 0$, $P$ doesn't change: an **equilibrium**. Here $P = 0$ and $P = K$.
- Where $g > 0$ (between $0$ and $K$) $P$ increases: it moves **right** along the
  $P$-axis. Where $g < 0$ (above $K$) it moves **left**.

So populations flow *towards* $K$ from both sides: $K$ is a **stable** equilibrium.
They flow *away* from $0$: it's **unstable** (a few individuals start growing).

The slope of $g$ at an equilibrium decides it: $g' < 0$ means stable, $g' > 0$ unstable.
Near the equilibrium, the distance from it obeys $D' \approx g'\,D$, exponential decay
or growth.

```th
dgrowth = d(growth_rate)
check growth_rate(0) == 0 "0 is an equilibrium"
check growth_rate(K_cap) == 0 "K is an equilibrium"
check dgrowth(0) > 0 "0 is unstable"
check dgrowth(K_cap) < 0 "K is stable"
check dgrowth(K_cap/2) == 0 "the growth rate peaks at K/2"
```

The growth rate is largest at $P = K/2$: that is the steepest point of the S-curve.

## The formula

Separating variables (with partial fractions) gives
$$P(t) = \frac{K}{1 + A\,e^{-rt}}, \qquad A = \frac{K - P_0}{P_0}.$$
Rather than repeat the algebra, let's check it: symbolically with sympy, then
numerically.

```python
import sympy as sp
t_l, r_l, K_l, A_l = sp.symbols("t r K A", positive=True)
P_formula = K_l/(1 + A_l*sp.exp(-r_l*t_l))
residual = sp.simplify(sp.diff(P_formula, t_l) - r_l*P_formula*(1 - P_formula/K_l))
th.check(residual == 0, "the formula solves P' = rP(1 − P/K)")
```

```th
P0 = 0.5
A_l0 = (K_cap - P0)/P0
pop(t) = K_cap/(1 + A_l0*exp(-r*t))
dpop = d(pop)
check pop(0) ~= P0 "it starts at P0"
check dpop(3) ~= r*pop(3)*(1 - pop(3)/K_cap) "it obeys the logistic equation"
check pop(200) ~= K_cap , tol=1e-6
```

::: view {of="pop" kind="plot" height=220}
camera: {cx: 5, cy: 5, span: 14, yspan: 12}
:::

## Exercises

::: exercise {#half-life title="A half-life"}
A substance decays with $y' = -0.1\,y$ ($t$ in years). Find its half-life and store it
as `half`.
:::

```th {answer=half-life}
half = ???
```

```th {check=half-life hide=code}
check exp(-0.1*half) ~= 0.5 "half is left after this time"
```

::: hint
Solve $e^{-0.1\,t} = \frac12$ with a logarithm.
:::

::: solution
$-0.1\,t = \ln \tfrac12 = -\ln 2$, so $t = \ln 2/0.1 \approx 6.93$ years.

```th
half = log(2)/0.1
```
:::

::: exercise {#bacteria title="Bacteria"}
A culture of $500$ bacteria doubles every $3$ hours. How many are there after $10$
hours? Store it as `N10`.
:::

```th {answer=bacteria}
N10 = ???
```

```th {check=bacteria hide=code}
check N10 ~= 500*exp(10*log(2)/3) "the population after 10 hours"
```

::: hint
10 hours is $10/3$ doubling times.
:::

::: solution
$N = 500 \cdot 2^{10/3} \approx 5040$. (Equivalently $k = \ln 2/3$ and
$N = 500\,e^{10k}$.)

```th
N10 = 500*2^(10/3)
```
:::

::: exercise {#cooling title="How fast does the coffee cool?"}
Coffee at $90°$ is left in a $20°$ room. After $10$ minutes it is $60°$. Find the
cooling constant $k$ in Newton's law (per minute) and store it as `kc`.
:::

```th {answer=cooling}
kc = ???
```

```th {check=cooling hide=code}
check 20 + 70*exp(-10*kc) ~= 60 "60° after 10 minutes"
```

::: hint
$T(t) = 20 + 70e^{-kt}$. Set $T(10) = 60$.
:::

::: hint
$70 e^{-10k} = 40$, so $e^{-10k} = 4/7$.
:::

::: solution
$-10k = \ln(4/7)$, so $k = \ln(7/4)/10 \approx 0.056$ per minute.

```th
kc = log(7/4)/10
```
:::

::: exercise {#harvest title="Fishing"}
A fish population (in tonnes) follows the logistic law with $r = 0.5$ and $K = 100$,
but $8$ tonnes a year are caught:
$$P' = 0.5\,P\left(1 - \frac{P}{100}\right) - 8.$$
It has two equilibria. Store the **stable** one as `P_stable` and the **unstable** one
as `P_unstable`. What happens to a population that falls below the unstable one?
:::

```th {answer=harvest}
P_stable = ???
P_unstable = ???
```

```th {check=harvest hide=code}
fish(P) = 0.5*P*(1 - P/100) - 8
dfish = d(fish)
check fish(P_stable) ~= 0 "P_stable is an equilibrium"
check fish(P_unstable) ~= 0 "P_unstable is an equilibrium"
check dfish(P_stable) < 0 "P_stable is stable"
check dfish(P_unstable) > 0 "P_unstable is unstable"
```

::: hint
Multiply out: $0.5P - 0.005P^2 - 8 = 0$, or $P^2 - 100P + 1600 = 0$.
:::

::: hint
The roots are $20$ and $80$. Which one has a negative slope of the right-hand side?
Plot it, or check the sign of $0.5 - 0.01P$.
:::

::: solution
$P^2 - 100P + 1600 = (P - 20)(P - 80)$. The right-hand side is a downward parabola,
positive between $20$ and $80$: populations there grow to $80$, populations above $80$
shrink to it, so $80$ is stable. Below $20$ the population shrinks, all the way to
collapse: $20$ is the unstable threshold.

```th
P_stable = 80
P_unstable = 20
```
:::

::: exercise {#max-harvest title="The largest sustainable catch"}
With $r = 0.5$, $K = 100$ and a catch of $H$ tonnes a year,
$P' = 0.5P(1 - P/100) - H$. If $H$ is too large there is no equilibrium at all and the
population collapses whatever it starts at. What is the largest $H$ that still allows
an equilibrium? Store it as `Hmax`.
:::

```th {answer=max-harvest}
Hmax = ???
```

```th {check=max-harvest hide=code}
check Hmax ~= 0.5*50*(1 - 50/100) "the peak of the logistic growth rate"
```

::: hint
An equilibrium needs $0.5P(1 - P/100) = H$ for some $P$: $H$ can't be more than the
highest value of the growth rate.
:::

::: hint
The growth rate $rP(1 - P/K)$ is highest at $P = K/2$.
:::

::: solution
The growth rate peaks at $P = 50$ with value $0.5 \cdot 50 \cdot \frac12 = 12.5$. For
$H \le 12.5$ the line at height $H$ meets the parabola; for $H > 12.5$ it doesn't, and
$P' < 0$ always. Fisheries call $12.5$ the *maximum sustainable yield*, and fishing
right at it is risky: the two equilibria merge, so any small shock tips it into collapse.

```th
Hmax = 12.5
```
:::
