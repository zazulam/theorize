---
theorize: 1
---
# Counting and probability

Probability is a way of putting a number on "how likely". In this course we always do two
things: first we **simulate** (let the computer try something many times and count), then
we **work it out** exactly and check the two agree.

The cells here are Python. `np` is NumPy, a library for arrays of numbers;
`rng = np.random.default_rng(0)` makes a random number generator. The `0` is its **seed**:
with the same seed you get the same "random" numbers every time, so the checks are
repeatable.

## Outcomes and events

Roll one die. The possible **outcomes** are $1, 2, 3, 4, 5, 6$. The set of all outcomes is
called the **sample space**, written $\Omega$ (omega). An **event** is a set of outcomes,
for example "the roll is even" $= \{2, 4, 6\}$.

When all outcomes are equally likely,

$$P(A) = \frac{\text{number of outcomes in } A}{\text{number of outcomes in } \Omega}.$$

```python
from fractions import Fraction

omega = [1, 2, 3, 4, 5, 6]
even = [w for w in omega if w % 2 == 0]      # keep the outcomes that are even
P_even = Fraction(len(even), len(omega))
print("even outcomes:", even, " P(even) =", P_even)
th.check(P_even == Fraction(1, 2), "three of the six faces are even")
```

`Fraction` keeps answers exact: $3/6$ is shown as $1/2$, not $0.5$.

## Simulate first

Now let the computer roll the die. Drag the slider `n` (the number of rolls) and watch the
**relative frequency** (the fraction of rolls that were even) settle towards $1/2$.

```python
import numpy as np

n = th.param("n", 100, 10, 100000, log=True, int=True)
rng = np.random.default_rng(0)
rolls = rng.integers(1, 7, size=int(n))       # whole numbers from 1 to 6 (7 is excluded)
freq_even = np.mean(rolls % 2 == 0)
print(f"{int(n)} rolls, fraction even = {freq_even:.4f}")
print("first ten rolls:", rolls[:10])
```

With few rolls the fraction wobbles a lot; with many rolls it is close to $1/2$. Here is the
same experiment with a million rolls:

```python
_r1 = np.random.default_rng(1)
big = _r1.integers(1, 7, size=1_000_000)
th.check.approx(np.mean(big % 2 == 0), 0.5, tol=0.005, label="a million rolls: about half are even")
th.check.approx(np.mean(big == 6), 1/6, tol=0.005, label="a million rolls: about 1/6 are sixes")
```

This "frequency settles down to the probability" is the **law of large numbers**; lesson 4
is about it.

## Two dice

Roll two dice. An outcome is now a pair $(a, b)$, and there are $6 \times 6 = 36$ of them,
all equally likely. `itertools.product` lists every pair.

```python
from itertools import product

pairs = list(product(omega, omega))          # (1,1), (1,2), …, (6,6)
print(len(pairs), "outcomes; the first few:", pairs[:4])

sum7 = [p for p in pairs if p[0] + p[1] == 7]
print("pairs adding to 7:", sum7)
P_sum7 = Fraction(len(sum7), len(pairs))
th.check(len(pairs) == 36, "two dice have 36 outcomes")
th.check(P_sum7 == Fraction(1, 6), "six of the 36 pairs add to 7")
```

Each possible total and its probability:

```python
for _total in range(2, 13):
    _count = sum(1 for p in pairs if sum(p) == _total)
    print(f"total {_total:2d}: {_count} pairs, P = {Fraction(_count, 36)}", "#" * _count)
```

7 is the most likely total because the most pairs add up to it.

::: exercise {#sum8 title="A total of 8"}
Two dice are rolled. What is the probability that the total is 8? Store it as `p8` (a
`Fraction` or a decimal).
:::

```python {answer=sum8}
p8 = ???
```

```python {check=sum8 hide=code}
th.check.approx(float(p8), 5/36, tol=1e-9, label="p8 = P(total is 8)")
```

::: hint
List the pairs: $(2, 6), (3, 5), \dots$ How many are there out of 36?
:::

::: hint
You can let Python count, as in the example for 7: change `7` to `8`.
:::

::: solution
The pairs are $(2,6), (3,5), (4,4), (5,3), (6,2)$: five of the 36, so $P = 5/36 \approx 0.139$.

```python
p8 = Fraction(sum(1 for p in pairs if sum(p) == 8), 36)
```
:::

## The complement: "at least one"

The **complement** of an event $A$ is "$A$ does not happen". Exactly one of the two happens,
so

$$P(\text{not } A) = 1 - P(A).$$

This is the trick for "at least one" questions. Flip a coin three times. "At least one
head" is the complement of "no heads at all" = "tails, tails, tails". When separate rolls
or flips don't influence each other (they are **independent**), probabilities of "this
*and* that" multiply:

$$P(\text{at least one head}) = 1 - P(TTT) = 1 - \tfrac12 \cdot \tfrac12 \cdot \tfrac12 = \tfrac78.$$

```python
flips = list(product("HT", repeat=3))       # all 8 sequences of three flips
some_head = [f for f in flips if "H" in f]
th.check(Fraction(len(some_head), len(flips)) == 1 - Fraction(1, 2)**3, "P(at least one head) = 1 − P(no heads)")

_r2 = np.random.default_rng(2)
sim = _r2.integers(0, 2, size=(100_000, 3))  # 100 000 experiments of 3 flips (1 = head)
th.check.approx(np.mean(sim.max(axis=1) == 1), 7/8, tol=0.005, label="simulation agrees with 7/8")
```

::: exercise {#six title="At least one six"}
Roll a die four times. What is the probability of at least one six? Store it as `p_six`.
:::

```python {answer=six}
p_six = ???
```

```python {check=six hide=code}
th.check.approx(float(p_six), 1 - (5/6)**4, tol=1e-9, label="p_six = P(at least one six in four rolls)")
```

::: hint
The complement of "at least one six" is "no six on any of the four rolls".
:::

::: hint
One roll is not a six with probability $5/6$, and the four rolls are independent.
:::

::: solution
$P(\text{no six in four rolls}) = (5/6)^4 = 625/1296$, so
$P(\text{at least one six}) = 1 - 625/1296 = 671/1296 \approx 0.518$: slightly better than
even odds. (Gamblers in 17th-century France bet on exactly this.)

```python
p_six = 1 - Fraction(5, 6)**4
```
:::

## Counting without listing

Listing outcomes stops working when there are millions of them. Two counting rules do the
job instead.

**Arrangements.** In how many orders can 3 people stand in a line? 3 choices for the first
place, then 2, then 1: $3 \times 2 \times 1 = 6$. In general $n! = n \times (n-1) \times
\dots \times 1$ ("$n$ factorial").

**Choices.** In how many ways can you choose $k$ things out of $n$, when order doesn't
matter? This is "$n$ choose $k$":

$$\binom{n}{k} = \frac{n!}{k!\,(n-k)!}.$$

For example, there are $\binom{5}{2} = \frac{120}{2 \cdot 6} = 10$ ways to choose 2 of 5
letters:

```python
import math
from itertools import combinations, permutations

print(list(combinations("ABCDE", 2)))
th.check(len(list(permutations("ABC"))) == math.factorial(3) == 6, "3 people line up in 3! = 6 orders")
th.check(len(list(combinations("ABCDE", 2))) == math.comb(5, 2) == 10, "5 choose 2 is 10")
```

**Worked example.** Flip a coin 4 times. What is $P(\text{exactly 2 heads})$? There are
$2^4 = 16$ equally likely sequences. A sequence with exactly 2 heads is fixed by choosing
*which* 2 of the 4 flips are heads: $\binom42 = 6$ ways. So $P = 6/16 = 3/8$.

```python
two_heads = [f for f in product("HT", repeat=4) if f.count("H") == 2]
th.check(Fraction(len(two_heads), 16) == Fraction(math.comb(4, 2), 2**4), "P(2 heads in 4 flips) = C(4,2)/16")
```

::: exercise {#aces title="Four aces"}
A poker hand is 5 cards dealt from a 52-card deck (order doesn't matter, every hand equally
likely). What is the probability that the hand contains all four aces? Store it as
`p_aces`.
:::

```python {answer=aces}
p_aces = ???
```

```python {check=aces hide=code}
th.check.approx(float(p_aces) * 1e5, 48 / math.comb(52, 5) * 1e5, tol=1e-9, label="p_aces = P(all four aces in 5 cards)")
```

::: hint
How many hands are there in all? That's choosing 5 of 52: `math.comb(52, 5)`.
:::

::: hint
A hand with all four aces is fixed by its fifth card. How many choices are there for it?
:::

::: solution
There are $\binom{52}{5} = 2\,598\,960$ hands. A hand with all four aces has the four aces
plus any one of the other 48 cards, so 48 such hands, and
$P = 48 / 2\,598\,960 \approx 0.0000185$, about 1 in 54 000.

```python
p_aces = Fraction(48, math.comb(52, 5))
```
:::

## The birthday problem

How many people must be in a room before it's more likely than not that two share a
birthday? (Ignore 29 February and assume all 365 days are equally likely.) Most people
guess around 180. Simulate first: the slider `k` is the number of people.

```python
k = th.param("k", 23, 2, 80, int=True)
_r3 = np.random.default_rng(3)
rooms = _r3.integers(0, 365, size=(20_000, int(k)))    # 20 000 rooms of k people
shared = [len(set(room)) < int(k) for room in rooms]    # fewer distinct days than people?
print(f"{int(k)} people: a shared birthday in {np.mean(shared):.1%} of 20 000 rooms")
```

Now the exact answer, with the complement trick. "No two share" means the second person
avoids the first one's day ($364/365$), the third avoids both ($363/365$), and so on:

$$P(\text{some shared birthday}) = 1 - \frac{365}{365} \cdot \frac{364}{365} \cdots \frac{365 - k + 1}{365}.$$

```python
def p_shared(k):
    q = 1.0
    for i in range(k):
        q *= (365 - i) / 365
    return 1 - q

_table = np.array([p_shared(j) for j in range(367)])
birthday = th.Function(lambda x: _table[np.clip(np.floor(x).astype(int), 0, 366)])

th.check(p_shared(22) < 0.5 < p_shared(23), "23 is the first group size above one half")
_r4 = np.random.default_rng(4)
_rooms = _r4.integers(0, 365, size=(20_000, 23))
th.check.approx(np.mean([len(set(r)) < 23 for r in _rooms]), p_shared(23), tol=0.015, label="simulation agrees with the formula for 23 people")
```

The plot is $P(\text{shared birthday})$ against the number of people: it climbs fast because
the number of *pairs* of people, $\binom{k}{2}$, grows fast ($\binom{23}{2} = 253$).

::: view {of="birthday" kind="plot" height=300}
camera: {cx: 40, cy: 0.5, span: 90, yspan: 1.3}
:::

::: exercise {#bday99 title="Almost certain"}
What is the smallest number of people for which the probability of a shared birthday is
more than $0.99$? Store it as `k99` (a whole number).
:::

```python {answer=bday99}
k99 = ???
```

```python {check=bday99 hide=code}
th.check(int(k99) == k99 and p_shared(int(k99)) > 0.99 and p_shared(int(k99) - 1) <= 0.99, "k99 is the smallest group with P > 0.99")
```

::: hint
Use the function `p_shared(k)` from above. Try a few values, or let a loop count up.
:::

::: hint
```text
k99 = 2
while p_shared(k99) <= 0.99:
    k99 = k99 + 1
```
:::

::: solution
Count up until the probability first passes $0.99$: it happens at 57 people
($P \approx 0.9901$, while 56 people give $0.9883$). Only 57 people, out of 365 possible
birthdays!

```python
k99 = 2
while p_shared(k99) <= 0.99:
    k99 += 1
```
:::
