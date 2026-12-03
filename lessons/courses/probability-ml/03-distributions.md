---
theorize: 1
---
# Common distributions and the normal

A handful of distributions come up again and again. This lesson meets four: the
Bernoulli, the binomial, the uniform and, most important of all, the normal.

## Bernoulli: one yes-or-no trial

A **Bernoulli** random variable is $1$ ("success") with probability $p$ and $0$ otherwise.
A coin flip is Bernoulli with $p = \tfrac12$; "this email is spam" might be Bernoulli with
$p = 0.3$. As in the last lesson,

$$E[X] = 0 \cdot (1 - p) + 1 \cdot p = p, \qquad \operatorname{Var}(X) = E[X^2] - p^2 = p - p^2 = p(1 - p).$$

```python
import math
import numpy as np

rng = np.random.default_rng(0)
spam = rng.random(100_000) < 0.3           # True with probability 0.3
th.check.approx(spam.mean(), 0.3, tol=0.005, label="Bernoulli(0.3): the mean is p")
th.check.approx(spam.var(), 0.3 * 0.7, tol=0.005, label="Bernoulli(0.3): the variance is p(1 − p)")
```

## Binomial: counting successes

Do $n$ independent Bernoulli($p$) trials and count the successes. The count $K$ has the
**binomial** distribution. To get exactly $k$ successes, choose which $k$ of the $n$
trials succeed ($\binom nk$ ways, from lesson 1); each such sequence has probability
$p^k (1-p)^{n-k}$. So

$$P(K = k) = \binom{n}{k} p^k (1 - p)^{n - k}, \qquad k = 0, 1, \dots, n.$$

Since $K$ is a sum of $n$ independent Bernoullis, the rules from the last lesson give
$E[K] = np$ and $\operatorname{Var}(K) = np(1-p)$.

Drag `n_trials` and `p_success`: the plot shows the bars $P(K = k)$.

```python
n_trials = th.param("n_trials", 20, 1, 40, int=True)
p_success = th.param("p_success", 0.5, 0.01, 0.99)

def binom_pmf(k, n, p):
    return math.comb(n, k) * p**k * (1 - p)**(n - k)

_N, _p = int(n_trials), float(p_success)
_bars = np.array([binom_pmf(j, _N, _p) for j in range(_N + 1)])
binomial = th.Function(lambda x: np.where(np.abs(x - np.round(x)) < 0.35,
                                          _bars[np.clip(np.round(x).astype(int), 0, _N)], 0)
                                 * (x > -0.5) * (x < _N + 0.5))
print(f"n = {_N}, p = {_p:.2f}: mean np = {_N*_p:.2f}, most likely k = {int(np.argmax(_bars))}")
```

::: view {of="binomial" kind="plot" height=280}
camera: {cx: 20, cy: 0.15, span: 44, yspan: 0.4}
:::

Check the formula against a simulation, and the mean and variance against $np$ and
$np(1 - p)$:

```python
_r1 = np.random.default_rng(1)
_heads = _r1.binomial(10, 0.5, size=200_000)     # 200 000 runs of 10 coin flips
th.check(abs(sum(binom_pmf(j, 10, 0.5) for j in range(11)) - 1) < 1e-12, "the binomial probabilities add up to 1")
th.check.approx(np.mean(_heads == 5), binom_pmf(5, 10, 0.5), tol=0.005, label="P(5 heads in 10) matches the simulation")
th.check.approx(_heads.mean(), 10 * 0.5, tol=0.01, label="mean = np")
th.check.approx(_heads.var(), 10 * 0.5 * 0.5, tol=0.01, label="variance = np(1 − p)")
```

::: exercise {#three title="Three heads"}
Flip a fair coin 10 times. What is the probability of exactly 3 heads? Store it as `p3`.
:::

```python {answer=three}
p3 = ???
```

```python {check=three hide=code}
th.check.approx(float(p3), 120 / 1024, tol=1e-12, label="p3 = P(exactly 3 heads in 10 flips)")
```

::: hint
$n = 10$, $k = 3$, $p = \tfrac12$. You can use `binom_pmf` or `math.comb`.
:::

::: solution
$\binom{10}{3} = 120$ sequences have exactly 3 heads, each with probability
$(1/2)^{10} = 1/1024$, so $P = 120/1024 \approx 0.117$.

```python
p3 = math.comb(10, 3) / 2**10
```
:::

::: exercise {#binmv title="Mean and variance of a binomial"}
A free-throw shooter scores each shot with probability $0.3$, independently. In 20 shots,
let $K$ be the number scored. Store $E[K]$ as `mean_K` and $\operatorname{Var}(K)$ as
`var_K`.
:::

```python {answer=binmv}
mean_K = ???
var_K = ???
```

```python {check=binmv hide=code}
th.check.approx(float(mean_K), 6, tol=1e-12, label="mean_K = E[K]")
th.check.approx(float(var_K), 4.2, tol=1e-12, label="var_K = Var(K)")
```

::: hint
$K$ is binomial with $n = 20$ and $p = 0.3$.
:::

::: solution
$E[K] = np = 20 \cdot 0.3 = 6$ and $\operatorname{Var}(K) = np(1 - p) = 20 \cdot 0.3 \cdot 0.7 = 4.2$.

```python
mean_K = 20 * 0.3
var_K = 20 * 0.3 * 0.7
```
:::

## Continuous random variables: probability is area

A random number "between 0 and 1, all equally likely" is **uniform** on $[0, 1]$. There
are infinitely many possible values, and any single exact value has probability 0. Instead
we ask about intervals: $P(0.2 < U < 0.5) = 0.3$, the length of the interval.

A continuous random variable has a **probability density function** (pdf) $f$: the
probability of an interval is the **area under $f$** over it,

$$P(a < X < b) = \int_a^b f(x)\,dx,$$

and the total area is 1. For the uniform, $f(x) = 1$ on $[0, 1]$, so area = length.

```python
_r2 = np.random.default_rng(2)
_u = _r2.random(200_000)                     # uniform on [0, 1)
th.check.approx(np.mean((_u > 0.2) & (_u < 0.5)), 0.3, tol=0.005, label="P(0.2 < U < 0.5) = 0.3")
th.check.approx(_u.mean(), 0.5, tol=0.005, label="the uniform's mean is 1/2")
th.check.approx(_u.var(), 1/12, tol=0.005, label="the uniform's variance is 1/12")
```

(The integral sign $\int$ is the continuous version of a sum; you can think of it as "add
up thin strips of area". Here we only need the picture.)

## The normal distribution

The **normal** (or Gaussian) distribution with mean $\mu$ and standard deviation $\sigma$
has the bell-shaped density

$$\varphi(x) = \frac{1}{\sigma\sqrt{2\pi}} \, e^{-(x - \mu)^2 / (2\sigma^2)}.$$

We write $X \sim N(\mu, \sigma^2)$. Drag `mu` and `sigma`: $\mu$ moves the centre, $\sigma$
sets the width (and, since the area stays 1, a wider bell is lower).

```th
mu = param(0, -3, 3)
sigma = param(1, 0.3, 3)
phi(x) = exp(-(x - mu)^2/(2*sigma^2))/(sigma*sqrt(2*pi))
check phi(mu) ~= 1/(sigma*sqrt(2*pi)) "the peak is at the mean"
check phi(mu + 1) ~= phi(mu - 1) "the bell is symmetric about the mean"
```

::: view {of="phi" kind="plot" height=280}
camera: {cx: 0, cy: 0.5, span: 12, yspan: 1.4}
:::

Why does it matter so much? Because sums and averages of many independent random things
come out normal, whatever they started as (the next lesson). Measurement errors, heights,
and noise in data are all close to normal.

The **standard normal** $Z \sim N(0, 1)$ has $\mu = 0$, $\sigma = 1$. Its area to the left
of $z$ is written $\Phi(z)$ (capital phi). There's no simple formula, but Python's
`math.erf` gives it: $\Phi(z) = \tfrac12\big(1 + \operatorname{erf}(z/\sqrt2)\big)$.

```python
def Phi(z):
    return 0.5 * (1 + math.erf(z / math.sqrt(2)))

_xs = np.linspace(-10, 10, 200_001)
_pdf = np.exp(-_xs**2 / 2) / math.sqrt(2 * math.pi)
th.check.approx(np.sum(_pdf) * (_xs[1] - _xs[0]), 1, tol=1e-9, label="the total area under the standard normal is 1")
th.check.approx(Phi(0), 0.5, tol=1e-12, label="half the area is left of the mean")

_r3 = np.random.default_rng(3)
_z = _r3.standard_normal(500_000)
th.check.approx(np.mean(_z < 1), Phi(1), tol=0.003, label="simulated P(Z < 1) matches Φ(1)")
```

The **68–95–99.7 rule**: a normal value lands within 1, 2, 3 standard deviations of the
mean about 68%, 95%, 99.7% of the time.

```python
for _k in (1, 2, 3):
    print(f"P(|Z| < {_k}) = {Phi(_k) - Phi(-_k):.4f}   simulated: {np.mean(np.abs(_z) < _k):.4f}")
th.check.approx(Phi(1) - Phi(-1), 0.6827, tol=1e-4, label="68% within one σ")
th.check.approx(Phi(3) - Phi(-3), 0.9973, tol=1e-4, label="99.7% within three σ")
```

::: exercise {#within2 title="Within two standard deviations"}
Compute $P(-2 < Z < 2)$ for a standard normal $Z$, to at least 6 decimals. Store it as
`p_within2`.
:::

```python {answer=within2}
p_within2 = ???
```

```python {check=within2 hide=code}
th.check.approx(float(p_within2), math.erf(math.sqrt(2)), tol=1e-7, label="p_within2 = P(|Z| < 2)")
```

::: hint
It's the area left of 2 minus the area left of $-2$: use `Phi`.
:::

::: solution
$P(-2 < Z < 2) = \Phi(2) - \Phi(-2) \approx 0.9545$: the "95" of the rule.

```python
p_within2 = Phi(2) - Phi(-2)
```
:::

## Standardising

Any normal can be turned into the standard one. If $X \sim N(\mu, \sigma^2)$, then
$Z = (X - \mu)/\sigma$ is standard normal: subtracting $\mu$ centres it, dividing by
$\sigma$ rescales it. The number $z = (x - \mu)/\sigma$ is the **z-score** of $x$: how many
standard deviations it is from the mean.

**Worked example.** Exam marks are $N(60, 15^2)$. What fraction score below 75? The
z-score of 75 is $(75 - 60)/15 = 1$, so the answer is $\Phi(1) \approx 0.841$.

```python
_r4 = np.random.default_rng(4)
_marks = 60 + 15 * _r4.standard_normal(500_000)       # N(60, 15²)
th.check.approx(np.mean(_marks < 75), Phi((75 - 60) / 15), tol=0.003, label="P(mark < 75) = Φ(1)")
```

::: exercise {#tall title="Tall people"}
Adult heights in some population are $N(170, 10^2)$ (in cm). What fraction are taller than
185 cm? Store it as `p_tall`.
:::

```python {answer=tall}
p_tall = ???
```

```python {check=tall hide=code}
th.check.approx(float(p_tall), 1 - Phi(1.5), tol=1e-7, label="p_tall = P(height > 185)")
```

::: hint
The z-score of 185 is $(185 - 170)/10$.
:::

::: hint
$\Phi$ gives the area to the *left*; you want the area to the right.
:::

::: solution
$z = 1.5$, so $P(X > 185) = 1 - \Phi(1.5) \approx 0.0668$: about 1 person in 15.

```python
p_tall = 1 - Phi((185 - 170) / 10)
```
:::

::: exercise {#cutoff title="The top 2.5%"}
In the same population, what height $h$ is exceeded by only 2.5% of people? Store it as
`h_top`, accurate to 0.01 cm.
:::

```python {answer=cutoff}
h_top = ???
```

```python {check=cutoff hide=code}
th.check(abs(float(h_top) - (170 + 10 * 1.959963984540054)) < 0.01, "h_top is the 97.5% point of N(170, 10²)")
```

::: hint
You want $P(X < h) = 0.975$, i.e. $\Phi(z) = 0.975$ for the z-score $z$ of $h$.
Find $z$ first, then undo the standardising: $h = 170 + 10 z$.
:::

::: hint
$\Phi$ only goes up, so you can find $z$ by **bisection**: start with $z$ between 0 and 5,
look at the midpoint, and keep the half where $\Phi$ crosses 0.975.
:::

::: solution
$\Phi(z) = 0.975$ at $z \approx 1.96$, so $h \approx 170 + 19.6 = 189.6$ cm. Bisection
halves the interval each time, so 50 steps pin $z$ down to about $10^{-15}$. (Python's
`statistics.NormalDist(170, 10).inv_cdf(0.975)` does the same in one line.)

```python
lo_z, hi_z = 0.0, 5.0
for _step in range(60):
    mid_z = (lo_z + hi_z) / 2
    if Phi(mid_z) < 0.975:
        lo_z = mid_z
    else:
        hi_z = mid_z
h_top = 170 + 10 * lo_z
```
:::
