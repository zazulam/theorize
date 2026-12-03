---
theorize: 1
---
# Random variables, expectation and variance

A **random variable** is a number that depends on chance: the face of a die, the total of
two dice, the number of heads in ten flips, tomorrow's temperature. We write it with a
capital letter, $X$.

Its **distribution** says which values it can take and how likely each is. For a fair die,
each face $1, \dots, 6$ has probability $1/6$. When the values can be listed, the table of
values and probabilities is called the **probability mass function** (pmf),
$p(x) = P(X = x)$. The probabilities add up to 1.

```python
from fractions import Fraction
import numpy as np

die = {x: Fraction(1, 6) for x in range(1, 7)}      # value -> probability
print(die)
th.check(sum(die.values()) == 1, "the probabilities of a die add up to 1")
```

## The average: expectation

Roll a die many times and average the results. Simulate first: drag `n`.

```python
n = th.param("n", 50, 1, 20000, log=True, int=True)
rng = np.random.default_rng(0)
rolls = rng.integers(1, 7, size=int(n))
print(f"average of {int(n)} rolls: {rolls.mean():.4f}")
```

The averages close in on $3.5$. The plot below shows the **running average** of 2000
rolls: after 1 roll, after 2, …, after 2000 (move along the horizontal axis). It wanders at
first, then flattens out at $3.5$.

```python
_r1 = np.random.default_rng(1)
_many = _r1.integers(1, 7, size=2000)
_running = np.cumsum(_many) / np.arange(1, 2001)      # average of the first 1, 2, 3, … rolls
running_average = th.Function(lambda x: _running[np.clip(np.floor(x).astype(int) - 1, 0, 1999)])
th.check.approx(_running[-1], 3.5, tol=0.1, label="after 2000 rolls the average is close to 3.5")
```

::: view {of="running_average" kind="plot" height=280}
camera: {cx: 1000, cy: 3.5, span: 2100, yspan: 3}
:::

Where does $3.5$ come from? In $600$ rolls you expect about $100$ of each face, so the
total is about $100 \cdot (1 + 2 + \dots + 6)$ and the average is about
$\tfrac{1}{6}(1 + 2 + \dots + 6) = 3.5$. In general the **expectation** (or expected value,
or mean) of $X$ is the probability-weighted average of its values:

$$E[X] = \sum_x x \, p(x).$$

```python
E_die = sum(x * p for x, p in die.items())
print("E[X] =", E_die)
th.check(E_die == Fraction(7, 2), "the expectation of a die is 7/2")
```

The expectation needn't be a value $X$ can take: no die shows $3.5$.

**Worked example.** A bet: roll a die; you win 3 euros on a six, otherwise you lose 1 euro.
Your winnings $W$ are $3$ with probability $\tfrac16$ and $-1$ with probability
$\tfrac56$, so $E[W] = 3 \cdot \tfrac16 - 1 \cdot \tfrac56 = -\tfrac{2}{6} = -\tfrac13$.
On average you lose a third of a euro per game.

```python
bet = {3: Fraction(1, 6), -1: Fraction(5, 6)}
th.check(sum(w * p for w, p in bet.items()) == Fraction(-1, 3), "E[W] = 3·(1/6) − 1·(5/6)")

_r2 = np.random.default_rng(2)
_games = np.where(_r2.integers(1, 7, size=200_000) == 6, 3, -1)
th.check.approx(_games.mean(), -1/3, tol=0.01, label="200 000 simulated bets lose about 1/3 each")
```

::: exercise {#fair title="A fair game?"}
Now you win 10 euros on a six and lose 2 euros otherwise. What are your expected winnings
per game? Store the answer as `E_win`.
:::

```python {answer=fair}
E_win = ???
```

```python {check=fair hide=code}
th.check.approx(float(E_win), 0.0, tol=1e-12, label="E_win = expected winnings")
```

::: hint
$E[W] = 10 \cdot P(\text{six}) + (-2) \cdot P(\text{not a six})$.
:::

::: solution
$E[W] = 10 \cdot \tfrac16 - 2 \cdot \tfrac56 = \tfrac{10}{6} - \tfrac{10}{6} = 0$. A game
with expected winnings 0 is called **fair**: in the long run neither side gains.

```python
E_win = 10 * Fraction(1, 6) - 2 * Fraction(5, 6)
```
:::

## Rules for expectation

Two rules make expectations easy to compute. For numbers $a$ and $b$ and any random
variables $X$ and $Y$:

- $E[aX + b] = a\,E[X] + b$ (scaling and shifting the values does the same to the average);
- $E[X + Y] = E[X] + E[Y]$ (**linearity**: this holds even when $X$ and $Y$ influence each other).

So the total of two dice has expectation $3.5 + 3.5 = 7$, without listing 36 pairs. We can
also compute the expectation of any function of $X$: $E[g(X)] = \sum_x g(x)\,p(x)$.

```python
E_sq = sum(x**2 * p for x, p in die.items())          # E[X²]
print("E[X²] =", E_sq, " but E[X]² =", E_die**2)
th.check(E_sq == Fraction(91, 6), "E[X²] = (1 + 4 + 9 + 16 + 25 + 36)/6")
th.check(E_sq != E_die**2, "E[X²] is not E[X]² in general")

_r3 = np.random.default_rng(3)
_a, _b = _r3.integers(1, 7, size=(2, 100_000))          # two dice, 100 000 times
th.check.approx((_a + _b).mean(), 7, tol=0.003, label="the total of two dice averages 7")
```

## How spread out: variance

Two random variables can have the same mean and very different spreads: a die, and a coin
that pays $3$ or $4$, both average $3.5$. The **variance** measures spread: the expected
squared distance from the mean $\mu = E[X]$:

$$\operatorname{Var}(X) = E\big[(X - \mu)^2\big].$$

Its square root, the **standard deviation** $\sigma = \sqrt{\operatorname{Var}(X)}$, is in
the same units as $X$. Expanding the square gives a handy shortcut:
$\operatorname{Var}(X) = E[X^2] - \mu^2$.

```python
mu = E_die
var_die = sum((x - mu)**2 * p for x, p in die.items())
print("Var(X) =", var_die, "≈", float(var_die), " σ ≈", float(var_die)**0.5)
th.check(var_die == Fraction(35, 12), "the variance of a die is 35/12")
th.check(var_die == E_sq - mu**2, "Var(X) = E[X²] − E[X]²")

_r4 = np.random.default_rng(4)
th.check.approx(_r4.integers(1, 7, size=200_000).var(), 35/12, tol=0.02, label="simulated variance ≈ 35/12")
```

::: exercise {#coin title="Variance of a coin"}
$X$ is $1$ if a fair coin lands heads and $0$ if tails. What is $\operatorname{Var}(X)$?
Store it as `var_coin`.
:::

```python {answer=coin}
var_coin = ???
```

```python {check=coin hide=code}
th.check.approx(float(var_coin), 0.25, tol=1e-12, label="var_coin = Var(coin)")
```

::: hint
First the mean: $\mu = 0 \cdot \tfrac12 + 1 \cdot \tfrac12$. Then average $(x - \mu)^2$.
:::

::: solution
$\mu = \tfrac12$, and $X - \mu$ is $\pm\tfrac12$ either way, so
$\operatorname{Var}(X) = \tfrac14$ (and $\sigma = \tfrac12$).

```python
var_coin = Fraction(1, 2) * (0 - Fraction(1, 2))**2 + Fraction(1, 2) * (1 - Fraction(1, 2))**2
```
:::

## Rules for variance

- $\operatorname{Var}(aX + b) = a^2 \operatorname{Var}(X)$: shifting doesn't change spread;
  scaling by $a$ scales distances by $a$, so squared distances by $a^2$.
- If $X$ and $Y$ are **independent**, $\operatorname{Var}(X + Y) = \operatorname{Var}(X) +
  \operatorname{Var}(Y)$.

The second rule needs independence. Compare the total of two *different* dice with twice
*one* die: same mean $7$, but different spreads.

```python
_r5 = np.random.default_rng(5)
_d1, _d2 = _r5.integers(1, 7, size=(2, 200_000))
th.check.approx((_d1 + _d2).var(), 2 * 35/12, tol=0.03, label="two independent dice: variances add (35/6)")
th.check.approx((2 * _d1).var(), 4 * 35/12, tol=0.03, label="one die doubled: variance × 4 (35/3)")
```

::: exercise {#affine title="Scale and shift"}
$X$ is a fair die and $Y = 2X + 3$. Store $E[Y]$ as `E_Y` and $\operatorname{Var}(Y)$ as
`V_Y`.
:::

```python {answer=affine}
E_Y = ???
V_Y = ???
```

```python {check=affine hide=code}
th.check.approx(float(E_Y), 10, tol=1e-12, label="E_Y = E[2X + 3]")
th.check.approx(float(V_Y), 35/3, tol=1e-12, label="V_Y = Var(2X + 3)")
```

::: hint
Use the rules: $E[2X + 3] = 2E[X] + 3$ and $\operatorname{Var}(2X + 3) = 2^2 \operatorname{Var}(X)$.
:::

::: solution
$E[Y] = 2 \cdot \tfrac72 + 3 = 10$ and $\operatorname{Var}(Y) = 4 \cdot \tfrac{35}{12} =
\tfrac{35}{3} \approx 11.67$. The $+3$ moves the mean but not the spread.

```python
E_Y = 2 * E_die + 3
V_Y = 4 * var_die
```
:::

::: exercise {#ten title="Ten dice"}
Roll 10 independent dice and add them up. Store the variance of the total as `var_ten`.
Then check your answer by simulation (use your own generator, e.g.
`my_rng = np.random.default_rng(7)`).
:::

```python {answer=ten}
var_ten = ???
```

```python {check=ten hide=code}
th.check.approx(float(var_ten), 175/6, tol=1e-9, label="var_ten = Var(total of 10 dice)")
```

::: hint
The dice are independent, so the variances add: ten copies of $\tfrac{35}{12}$.
:::

::: hint
To simulate: `my_rng.integers(1, 7, size=(100_000, 10)).sum(axis=1)` gives 100 000 totals
of 10 dice; `.var()` is their variance.
:::

::: solution
$\operatorname{Var} = 10 \cdot \tfrac{35}{12} = \tfrac{175}{6} \approx 29.17$, so the
standard deviation of the total is about $5.4$ (around a mean of $35$).

```python
var_ten = 10 * var_die
my_rng = np.random.default_rng(7)
print("simulated:", my_rng.integers(1, 7, size=(100_000, 10)).sum(axis=1).var())
```
:::

::: exercise {#wait title="Waiting for a six"}
Keep rolling a die until the first six. On average, how many rolls does it take
(counting the roll that shows the six)? Store it as `E_wait`. Simulate first, then find
the exact value.
:::

```python {answer=wait}
E_wait = ???
```

```python {check=wait hide=code}
th.check.approx(float(E_wait), 6, tol=1e-6, label="E_wait = expected number of rolls until a six")
```

::: hint
Simulation: for each game, roll until a six and record how many rolls it took. Average
over many games. What number does it look like?
:::

::: hint
The first six comes on roll $k$ when the first $k - 1$ rolls are not sixes and roll $k$
is: $P(K = k) = (5/6)^{k-1} \cdot (1/6)$. Then $E[K] = \sum_{k \ge 1} k\,P(K = k)$; add
up the first few thousand terms.
:::

::: solution
Simulation gives about $6$. Exactly, $E[K] = \sum_{k\ge1} k \,(5/6)^{k-1}(1/6) = 6$ (in
general $1/p$ for an event of probability $p$). The sum has infinitely many terms, but
they shrink so fast that 2000 of them agree with 6 to many decimals.

```python
wait_rng = np.random.default_rng(8)
waits = []
for _game in range(20_000):
    count = 1
    while wait_rng.integers(1, 7) != 6:
        count += 1
    waits.append(count)
print("simulated average:", np.mean(waits))
E_wait = sum(kk * (5/6)**(kk - 1) * (1/6) for kk in range(1, 2001))
```
:::
