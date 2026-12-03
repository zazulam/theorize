---
theorize: 1
---
# Conditional probability and Bayes' rule

New information changes probabilities. If you learn the total of two dice is 8, a 1 on the
first die becomes impossible. **Bayes' rule** is the arithmetic of updating beliefs on
evidence, and it is how a lot of machine learning thinks about learning from data.

## Conditional probability

$P(A \mid B)$, "the probability of $A$ given $B$", is the probability of $A$ once you know
$B$ happened. Knowing $B$ shrinks the sample space to $B$; of that, the part where $A$ also
happens is $A \cap B$ ("$A$ and $B$"). So

$$P(A \mid B) = \frac{P(A \cap B)}{P(B)}.$$

**Worked example.** Two dice. Given that the total is 8, what's the chance that the first
die shows 2? The pairs with total 8 are $(2,6), (3,5), (4,4), (5,3), (6,2)$; one of the
five starts with 2, so $P = 1/5$. With the formula: $P(A \cap B) = 1/36$ and
$P(B) = 5/36$, giving $1/5$ again.

```python
from fractions import Fraction
from itertools import product
import numpy as np

pairs = list(product(range(1, 7), repeat=2))
def P(event):
    return Fraction(sum(1 for w in pairs if event(w)), len(pairs))

total8 = lambda w: w[0] + w[1] == 8
first2 = lambda w: w[0] == 2
P_first2_given_8 = P(lambda w: first2(w) and total8(w)) / P(total8)
th.check(P_first2_given_8 == Fraction(1, 5), "P(first die is 2 | total is 8) = 1/5")
th.check(P(first2) == Fraction(1, 6), "without the information it was 1/6")
```

Simulation agrees: among the rolls that total 8, keep count of how often the first die is 2.

```python
rng = np.random.default_rng(0)
_a, _b = rng.integers(1, 7, size=(2, 600_000))
_given = (_a + _b) == 8                        # keep only the rolls with total 8
th.check.approx(np.mean(_a[_given] == 2), 0.2, tol=0.01, label="among totals of 8, the first die is 2 about 1/5 of the time")
```

Rearranging the definition gives the **multiplication rule**
$P(A \cap B) = P(B)\,P(A \mid B)$. Events are **independent** when knowing $B$ doesn't
change $A$: $P(A \mid B) = P(A)$, i.e. $P(A \cap B) = P(A)\,P(B)$.

::: exercise {#given8 title="Turned around"}
Given that the total of two dice is 8, what is the probability that the first die shows 3?
Store it as `p_first3`.
:::

```python {answer=given8}
p_first3 = ???
```

```python {check=given8 hide=code}
th.check.approx(float(p_first3), 0.2, tol=1e-12, label="p_first3 = P(first is 3 | total is 8)")
```

::: hint
Only five pairs total 8. In how many does the first die show 3?
:::

::: solution
One pair of the five, $(3, 5)$, so $1/5$. (Each first die from 2 to 6 is equally likely
here; 1 is impossible.)

```python
p_first3 = P(lambda w: w[0] == 3 and total8(w)) / P(total8)
```
:::

## Bayes' rule

Writing $P(A \cap B)$ both ways, $P(A)\,P(B \mid A) = P(B)\,P(A \mid B)$, and dividing:

$$P(A \mid B) = \frac{P(B \mid A)\,P(A)}{P(B)}.$$

It turns $P(B \mid A)$, which is often easy to know, into $P(A \mid B)$, which is what we
want. The bottom is found by splitting into the two cases "$A$" and "not $A$":
$P(B) = P(B \mid A)P(A) + P(B \mid \text{not } A)P(\text{not } A)$.

**Worked example: a medical test.** A disease affects 1% of people. A test catches 99% of
cases (its **sensitivity**) but also gives a positive result for 5% of healthy people
(**false positives**). You test positive. How likely is it that you have the disease?

Simulate a population first:

```python
_r1 = np.random.default_rng(1)
_N = 1_000_000
_sick = _r1.random(_N) < 0.01
_positive = np.where(_sick, _r1.random(_N) < 0.99, _r1.random(_N) < 0.05)
frac_sick_if_positive = np.mean(_sick[_positive])
print(f"{_positive.sum()} positives, of whom {_sick[_positive].sum()} are sick: {frac_sick_if_positive:.3f}")
```

Only about 1 in 6! Bayes' rule says why: per 10 000 people, 100 are sick and 99 of them test
positive, but 5% of the 9 900 healthy people, about 495, test positive too.

$$P(\text{sick} \mid +) = \frac{0.99 \cdot 0.01}{0.99 \cdot 0.01 + 0.05 \cdot 0.99} = \frac{0.0099}{0.0594} = \frac16.$$

```python
def posterior(prior, sens, fpr):
    return sens * prior / (sens * prior + fpr * (1 - prior))

th.check.approx(posterior(0.01, 0.99, 0.05), 1/6, tol=1e-12, label="Bayes' rule gives 1/6")
th.check.approx(frac_sick_if_positive, 1/6, tol=0.01, label="the simulated population agrees")
```

The trap is forgetting the **prior**, $P(\text{sick}) = 1\%$. The plot shows the
**posterior** $P(\text{sick} \mid +)$ against the prior; drag the test's `sens` and `fpr`:

```th
sens = param(0.99, 0.5, 1)
fpr = param(0.05, 0.001, 0.3)
post(p) = sens*p/(sens*p + fpr*(1 - p))
check post(1) == 1 "if everyone is sick, a positive changes nothing"
check post(0.5) ~= sens/(sens + fpr) "with a 50:50 prior only the test matters"
```

::: view {of="post" kind="plot" height=280}
camera: {cx: 0.5, cy: 0.5, span: 1.2, yspan: 1.2}
:::

For rare diseases (small prior, near the left edge) even a good test gives a low
posterior; lowering `fpr` is what helps.

::: exercise {#test title="A different test"}
A disease affects 2% of people. A test has sensitivity 90% and a false-positive rate of
10%. You test positive. Store $P(\text{sick} \mid +)$ as `p_sick`.
:::

```python {answer=test}
p_sick = ???
```

```python {check=test hide=code}
th.check.approx(float(p_sick), 0.018 / (0.018 + 0.098), tol=1e-9, label="p_sick = P(sick | positive)")
```

::: hint
Top: $P(+ \mid \text{sick}) P(\text{sick}) = 0.9 \cdot 0.02$. Bottom: that plus
$P(+ \mid \text{healthy}) P(\text{healthy}) = 0.1 \cdot 0.98$.
:::

::: solution
$\dfrac{0.9 \cdot 0.02}{0.9 \cdot 0.02 + 0.1 \cdot 0.98} = \dfrac{0.018}{0.116} \approx 0.155$.

```python
p_sick = posterior(0.02, 0.9, 0.1)
```
:::

::: exercise {#twice title="Test again"}
The person from the last exercise takes the same test again, and it is positive again. The
two results are independent given the true state. Now what is $P(\text{sick})$? Store it as
`p_sick2`.
:::

```python {answer=twice}
p_sick2 = ???
```

```python {check=twice hide=code}
th.check.approx(float(p_sick2), 162 / 260, tol=1e-9, label="p_sick2 = P(sick | two positives)")
```

::: hint
Today's posterior is tomorrow's prior: use your answer to the last exercise as the prior.
:::

::: solution
Update again with prior $0.155$: $\dfrac{0.9 \cdot 0.155}{0.9 \cdot 0.155 + 0.1 \cdot 0.845}
\approx 0.623$. Each positive multiplies the **odds** $P(\text{sick})/P(\text{healthy})$ by
$0.9/0.1 = 9$: $\tfrac{2}{98} \to \tfrac{18}{98} \to \tfrac{162}{98}$, i.e.
$P = 162/260$.

```python
p_sick2 = posterior(posterior(0.02, 0.9, 0.1), 0.9, 0.1)
```
:::

::: exercise {#monty title="Monty Hall"}
A prize is behind one of three doors. You pick door 1. The host, who knows where the prize
is, opens one of the *other* doors that has no prize behind it, and offers you a switch to
the remaining closed door. Should you switch? Store the probability of winning **if you
switch** as `p_switch`. Simulate it, or reason it out.
:::

```python {answer=monty}
p_switch = ???
```

```python {check=monty hide=code}
th.check.approx(float(p_switch), 2/3, tol=0.01, label="p_switch = P(win by switching)")
```

::: hint
Simulate: put the prize behind a random door. If it's behind door 1, switching loses. If
it's behind door 2 or 3, the host must open the *other* empty door, so switching wins.
:::

::: hint
Your first pick is right with probability $1/3$, and switching wins exactly when your
first pick was wrong.
:::

::: solution
Switching wins whenever the first pick was wrong, which happens $2/3$ of the time. The
host's choice isn't random: he never reveals the prize, so his opening a door carries
information. A simulation:

```python
monty_rng = np.random.default_rng(11)
prize = monty_rng.integers(1, 4, size=100_000)   # the door hiding the prize
p_switch = np.mean(prize != 1)                   # switching wins when the first pick (door 1) was wrong
```
:::

## Learning a probability from data

Here is Bayes' rule doing machine learning. A coin has an unknown probability $\theta$
(theta) of heads. Before seeing data, we treat every $\theta$ in $[0, 1]$ as equally
plausible (a uniform **prior**). After seeing $h$ heads in $n$ tosses, the **likelihood**
of $\theta$ is $P(\text{data} \mid \theta) = \theta^h (1-\theta)^{n-h}$, and Bayes' rule
says the **posterior** density is proportional to prior times likelihood:

$$p(\theta \mid \text{data}) \propto \theta^h (1 - \theta)^{n-h}.$$

Drag `heads` and `tosses`. The plot is the posterior, scaled to area 1: with more data it
gets narrower, so we become surer about $\theta$.

```python
import math

tosses = th.param("tosses", 10, 1, 100, int=True)
heads = th.param("heads", 7, 0, 100, int=True)
_n, _h = int(tosses), min(int(heads), int(tosses))
_scale = (_n + 1) * math.comb(_n, _h)            # makes the total area 1
coin_posterior = th.Function(lambda t: _scale * t**_h * (1 - t)**(_n - _h))
print(f"{_h} heads in {_n} tosses: posterior peaks at θ = {_h/_n:.2f}, posterior mean (h+1)/(n+2) = {(_h+1)/(_n+2):.3f}")
```

::: view {of="coin_posterior" kind="plot" height=280}
camera: {cx: 0.5, cy: 3, span: 1.2, yspan: 7}
:::

Two summaries of the posterior: its peak, at $\theta = h/n$ (the **maximum likelihood**
estimate, the fraction of heads), and its mean, which works out to $(h + 1)/(n + 2)$. On a
grid of $\theta$ values:

```python
_theta = np.linspace(0, 1, 100_001)
_dens = _theta**3 * (1 - _theta)**1            # 3 heads in 4 tosses
_dens = _dens / (_dens.sum() * (_theta[1] - _theta[0]))
th.check.approx(_theta[np.argmax(_dens)], 3/4, tol=1e-4, label="the posterior peaks at h/n")
th.check.approx(np.sum(_theta * _dens) * (_theta[1] - _theta[0]), 4/6, tol=1e-4, label="the posterior mean is (h+1)/(n+2)")
```

With few tosses the two differ: after 1 head in 1 toss, maximum likelihood says
$\theta = 1$ ("always heads"), while the posterior mean $2/3$ hedges. With lots of data
they agree. Most of machine learning *maximises a likelihood*, as we'll see with
regression.

::: exercise {#postmean title="Posterior mean"}
A coin shows 7 heads in 10 tosses. With a uniform prior, what is the posterior mean of
$\theta$? Store it as `theta_mean`. Compute it numerically on a grid (as above), then
compare with the formula.
:::

```python {answer=postmean}
theta_mean = ???
```

```python {check=postmean hide=code}
th.check.approx(float(theta_mean), 8/12, tol=1e-4, label="theta_mean = posterior mean after 7 heads in 10")
```

::: hint
On a grid `grid = np.linspace(0, 1, 100_001)`, the unnormalised posterior is
`grid**7 * (1 - grid)**3`. Divide by its total area to normalise.
:::

::: hint
The mean of a density $p$ is the area under $\theta\,p(\theta)$.
:::

::: solution
The mean is $(7 + 1)/(10 + 2) = 2/3 \approx 0.667$, a little closer to $1/2$ than the
observed fraction $0.7$.

```python
grid = np.linspace(0, 1, 100_001)
weights = grid**7 * (1 - grid)**3
theta_mean = np.sum(grid * weights) / np.sum(weights)
```
:::
