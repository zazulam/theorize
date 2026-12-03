---
theorize: 1
---
# The law of large numbers and the central limit theorem

Two facts explain why averaging works, and why the normal distribution is everywhere:

1. **Law of large numbers**: the average of many independent samples gets close to the
   expectation.
2. **Central limit theorem**: the *error* of that average is (approximately) normally
   distributed, with a size that shrinks like $1/\sqrt n$.

## The law of large numbers

Flip a fair coin $n$ times and record the fraction of heads, $\bar X_n$ ("X bar"). Drag
`n_flips`:

```python
import math
import numpy as np

n_flips = th.param("n_flips", 10, 1, 1_000_000, log=True, int=True)
rng = np.random.default_rng(0)
frac = rng.integers(0, 2, size=int(n_flips)).mean()
print(f"{int(n_flips)} flips: fraction of heads = {frac:.5f}, error = {frac - 0.5:+.5f}")
```

The error doesn't shrink steadily (chance is chance), but it shrinks. **How fast?** Repeat
the whole experiment many times and look at the standard deviation of $\bar X_n$:

```python
_r1 = np.random.default_rng(1)
for _nn in (10, 100, 1000, 10000):
    _fracs = _r1.binomial(_nn, 0.5, size=20_000) / _nn       # 20 000 repeats of n flips
    print(f"n = {_nn:6d}: sd of the fraction = {_fracs.std():.5f}   0.5/sqrt(n) = {0.5 / math.sqrt(_nn):.5f}")
```

Each time $n$ grows 100-fold, the error shrinks only 10-fold. The rules for variance from
lesson 2 say exactly this. If $X_1, \dots, X_n$ are independent with variance $\sigma^2$,

$$\operatorname{Var}(\bar X_n) = \operatorname{Var}\Big(\frac{X_1 + \dots + X_n}{n}\Big) = \frac{1}{n^2} \cdot n\sigma^2 = \frac{\sigma^2}{n},$$

so the standard deviation of the average is $\sigma / \sqrt n$. For a coin, $\sigma = 1/2$.

```python
_r2 = np.random.default_rng(2)
_f100 = _r2.binomial(100, 0.5, size=50_000) / 100
th.check.approx(_f100.mean(), 0.5, tol=0.002, label="the average of 100 flips is centred on 1/2")
th.check.approx(_f100.std(), 0.5 / math.sqrt(100), tol=0.002, label="its standard deviation is σ/√n = 0.05")
```

$E[\bar X_n] = \mu$ and the spread $\sigma/\sqrt n \to 0$: that's the law of large
numbers. The $\sqrt n$ is why polls ask about a thousand people, not a million: a thousand
already gives an error of about $0.5/\sqrt{1000} \approx 1.6\%$.

::: exercise {#sdmean title="Averaging dice"}
You roll 100 dice and average them. What is the standard deviation of that average?
Store it as `sd_mean`. (A single die has variance $35/12$.)
:::

```python {answer=sdmean}
sd_mean = ???
```

```python {check=sdmean hide=code}
th.check.approx(float(sd_mean), math.sqrt(35/12) / 10, tol=1e-9, label="sd_mean = sd of the average of 100 dice")
```

::: hint
$\sigma/\sqrt n$, with $\sigma = \sqrt{35/12}$ and $n = 100$.
:::

::: solution
$\sigma/\sqrt n = \sqrt{35/12}/10 \approx 0.171$: the average of 100 dice is usually within
about $0.17$ of $3.5$.

```python
sd_mean = math.sqrt(35/12) / math.sqrt(100)
```
:::

::: exercise {#howmany title="How many flips?"}
How many coin flips do you need so that the standard deviation of the fraction of heads is
at most $0.01$? Store the smallest such whole number as `n_needed`.
:::

```python {answer=howmany}
n_needed = ???
```

```python {check=howmany hide=code}
th.check(int(n_needed) == n_needed and 0.5 / math.sqrt(n_needed) <= 0.01 < 0.5 / math.sqrt(n_needed - 1), "n_needed is the smallest n with 0.5/√n ≤ 0.01")
```

::: hint
Solve $0.5/\sqrt n \le 0.01$ for $n$: first $\sqrt n \ge 0.5/0.01$.
:::

::: solution
$\sqrt n \ge 50$, so $n \ge 2500$. To halve an error you need four times as many samples.

```python
n_needed = 2500
```
:::

## The central limit theorem

The law of large numbers says how *big* the error of an average is. The central limit
theorem says what *shape* its distribution has: for large $n$, $\bar X_n$ is approximately
normal, $N(\mu, \sigma^2/n)$, **whatever the distribution of each $X_i$**.

A single die is flat (each face $1/6$), nothing like a bell. Average `n_dice` dice, 50 000
times, and draw the histogram of the averages, scaled so its area is 1:

```python
n_dice = th.param("n_dice", 1, 1, 40, int=True)
_n = int(n_dice)
_r3 = np.random.default_rng(3)
_means = _r3.integers(1, 7, size=(50_000, _n)).mean(axis=1)
_edges = (np.arange(_n, 6 * _n + 2) - 0.5) / _n          # one bar for each possible average k/n
_counts, _unused = np.histogram(_means, bins=_edges)
_density = _counts / (len(_means) * (1 / _n))           # bar heights, so the total area is 1
averages = th.Function(lambda x: _density[np.clip(np.searchsorted(_edges, x) - 1, 0, len(_density) - 1)]
                                 * (x > _edges[0]) * (x < _edges[-1]))
clt_normal = th.Function(lambda x: th.exp(-(x - 3.5)**2 / (2 * (35/12) / n_dice)) / th.sqrt(2 * th.pi * (35/12) / n_dice))
print(f"{_n} dice: the averages have mean {_means.mean():.3f} and sd {_means.std():.3f};"
      f" the theory says 3.5 and {math.sqrt(35/12/_n):.3f}")
```

The histogram (`averages`):

::: view {of="averages" kind="plot" height=260}
camera: {cx: 3.5, cy: 0.7, span: 6, yspan: 1.8}
:::

and the normal density $N(3.5, \tfrac{35}{12 n})$ that the theorem predicts
(`clt_normal`):

::: view {of="clt_normal" kind="plot" height=260}
camera: {cx: 3.5, cy: 0.7, span: 6, yspan: 1.8}
:::

With 1 die the histogram is flat; with 2 it's a triangle; by about 5 it looks like a bell,
and from then on it matches the normal curve ever more closely (and gets narrower, like
$1/\sqrt n$). For 30 dice, a normal value lands within $1.96$ standard deviations of its
mean 95% of the time, and so do the averages:

```python
_r4 = np.random.default_rng(5)
_m30 = _r4.integers(1, 7, size=(50_000, 30)).mean(axis=1)
_sd30 = math.sqrt(35/12 / 30)
th.check.approx(_m30.std(), _sd30, tol=0.005, label="the average of 30 dice has sd σ/√30")
th.check.approx(np.mean(np.abs(_m30 - 3.5) < 1.96 * _sd30), 0.95, tol=0.01, label="95% of averages land within 1.96 sd, as for a normal")
```

The starting distribution can even be lopsided. The **exponential** distribution (waiting
times, with mean 1 and sd 1) is very skewed: most values are small, a few are large, so 63%
of values fall below the mean. Averages of 100 of them are nearly symmetric, like a normal:

```python
_r5 = np.random.default_rng(6)
_e1 = _r5.exponential(1.0, size=200_000)
_e100 = _r5.exponential(1.0, size=(50_000, 100)).mean(axis=1)
print(f"one value below its mean: {np.mean(_e1 < 1):.3f};  average of 100 below its mean: {np.mean(_e100 < 1):.3f}")
th.check.approx(np.mean(_e1 < 1), 1 - math.exp(-1), tol=0.005, label="a single exponential is skewed: 63% below the mean")
th.check.approx(np.mean(_e100 < 1), 0.5, tol=0.03, label="the average of 100 is nearly symmetric")
```

::: exercise {#cover title="Check the 95% by simulation"}
Use your own generator `ex_rng = np.random.default_rng(1)`. Simulate 10 000 experiments of
rolling 50 dice, and store in `frac_in` the fraction of experiments whose average lies
within $1.96\,\sigma/\sqrt{50}$ of $3.5$ (with $\sigma^2 = 35/12$).
:::

```python {answer=cover}
frac_in = ???
```

```python {check=cover hide=code}
th.check(0.935 < float(frac_in) < 0.965, "frac_in is close to 95%")
```

::: hint
`ex_rng.integers(1, 7, size=(10_000, 50))` is a table with one experiment per row;
`.mean(axis=1)` averages each row.
:::

::: hint
`np.abs(averages_50 - 3.5) < 1.96 * math.sqrt(35/12 / 50)` is True or False for each
experiment; `np.mean` of it is the fraction that are True.
:::

::: solution
About 95% of the averages fall in the interval, as the central limit theorem predicts.

```python
ex_rng = np.random.default_rng(1)
averages_50 = ex_rng.integers(1, 7, size=(10_000, 50)).mean(axis=1)
frac_in = np.mean(np.abs(averages_50 - 3.5) < 1.96 * math.sqrt(35/12 / 50))
```
:::

## Using the CLT: error bars

Since $\bar X_n$ is approximately $N(\mu, \sigma^2/n)$, it lands within $1.96\,\sigma/\sqrt n$
of the true mean $\mu$ 95% of the time. Turned around: the interval

$$\bar X_n \pm 1.96\,\frac{\sigma}{\sqrt n}$$

contains $\mu$ about 95% of the time. This is a **95% confidence interval**, the "margin of
error" quoted with polls. The standard normal's area function is
$\Phi(z) = \tfrac12\big(1 + \operatorname{erf}(z/\sqrt2)\big)$ as in the last lesson.

```python
def Phi(z):
    return 0.5 * (1 + math.erf(z / math.sqrt(2)))

th.check.approx(Phi(1.96) - Phi(-1.96), 0.95, tol=1e-4, label="±1.96 sd covers 95% of a normal")
```

**Worked example.** In a poll of $n = 400$ people, $55\%$ say yes. Each answer is
Bernoulli, with $\sigma = \sqrt{p(1-p)} \approx \sqrt{0.55 \cdot 0.45} \approx 0.497$, so the
margin of error is $1.96 \cdot 0.497/\sqrt{400} \approx 0.049$: the true fraction is
probably between 50% and 60%.

```python
th.check.approx(1.96 * math.sqrt(0.55 * 0.45) / math.sqrt(400), 0.0488, tol=1e-3, label="margin of error for n = 400")
```

::: exercise {#margin title="A bigger poll"}
A poll of 1000 people finds 52% in favour. Using $\sigma \approx \sqrt{0.52 \cdot 0.48}$,
what is the 95% margin of error? Store it as `margin` (as a fraction, e.g. `0.05` for 5%).
:::

```python {answer=margin}
margin = ???
```

```python {check=margin hide=code}
th.check.approx(float(margin), 1.96 * math.sqrt(0.52 * 0.48 / 1000), tol=1e-6, label="margin = 1.96 σ/√n")
```

::: hint
Same as the worked example, with $p = 0.52$ and $n = 1000$.
:::

::: solution
$1.96 \cdot \sqrt{0.52 \cdot 0.48}/\sqrt{1000} \approx 0.031$, i.e. about $\pm 3$
percentage points. So 52% is *not* clear evidence of a majority: 49% is inside the interval.

```python
margin = 1.96 * math.sqrt(0.52 * 0.48) / math.sqrt(1000)
```
:::

::: exercise {#approx title="How good is the approximation?"}
Waiting times are exponential with mean 1 and standard deviation 1. You average $n = 30$ of
them. Use the CLT to approximate the probability that the average is more than $1.3$.
Store it as `p_clt`. Then simulate it (with your own generator) and compare.
:::

```python {answer=approx}
p_clt = ???
```

```python {check=approx hide=code}
th.check.approx(float(p_clt), 1 - Phi(0.3 * math.sqrt(30)), tol=1e-6, label="p_clt = the CLT approximation of P(average > 1.3)")
```

::: hint
The CLT says the average is about $N(1, 1/30)$. What is the z-score of $1.3$?
:::

::: hint
$z = (1.3 - 1)/(1/\sqrt{30})$, and you want the area to the right of $z$: $1 - \Phi(z)$.
:::

::: solution
$z = 0.3\sqrt{30} \approx 1.64$, so $P \approx 1 - \Phi(1.64) \approx 0.050$. A simulation
gives about $0.059$: close, but not exact. The exponential is so skewed that 30 samples
still leave a slightly heavier right tail than the normal has. The CLT is an
approximation, and it's worst far out in the tails.

```python
p_clt = 1 - Phi((1.3 - 1) / (1 / math.sqrt(30)))
exp_rng = np.random.default_rng(7)
print("simulated:", np.mean(exp_rng.exponential(1.0, size=(200_000, 30)).mean(axis=1) > 1.3))
```
:::
