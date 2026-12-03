---
theorize: 1
---
# Vectors: arrows you can add

Linear algebra is the maths of things you can **add** and **stretch**. The simplest such
things are arrows in the plane, and almost everything in this course can be drawn with
them. So we start there, slowly.

## An arrow is a pair of numbers

Stand at the origin $(0, 0)$. Walk 3 steps right and 4 steps up. The arrow from where you
started to where you ended is the **vector** $v = (3, 4)$. The two numbers are its
**components**: how far it goes across, and how far it goes up.

```th
a = param(3, -5, 5)
b = param(4, -5, 5)
arrow(t) = (a*t, b*t)
```

The view draws the arrow from the origin to $(a, b)$. Drag the sliders `a` and `b` and
watch it move: negative `a` points left, negative `b` points down.

::: view {of="arrow" kind="curve" height=320}
t0: 0
t1: 1
:::

A vector only records a *direction and a distance*, not a starting point. The arrow
"3 right, 4 up" is the same vector whether you draw it from the origin or from your
front door. We usually draw it from the origin because then the vector and the point at
its tip have the same numbers.

## Adding: walk one arrow, then the other

To add $v$ and $w$, walk along $v$, then from where you stand walk along $w$. Where you
end up is $v + w$. Because the "across" steps and the "up" steps don't interfere, you
just add the components separately:

$$v + w = (v_1 + w_1,\ v_2 + w_2).$$

```th
v = (3, 4)
w = (1, -2)
check v + w == (4, 2) "adding is done component by component"
check v + w == w + v "the order of adding doesn't matter"
```

Here is the walk itself: from the origin along $v$ to $(3, 4)$, then along $w$ to
$(4, 2)$. (`ramp(t)` goes from 0 to 1 as $t$ goes from 0 to 1 and then stays at 1; it
lets one curve trace two arrows in turn.)

```th
ramp(t) = min(max(t, 0), 1)
walk(t) = (3*ramp(t) + 1*ramp(t - 1), 4*ramp(t) - 2*ramp(t - 1))
check walk(1) == (3, 4) "halfway through the walk we are at the tip of v"
check walk(2) == (4, 2) "the walk ends at v + w"
```

::: view {of="walk" kind="curve" height=320}
t0: 0
t1: 2
:::

Walking $w$ first and then $v$ gives the other two sides of a parallelogram, and ends at
the same corner. That is why $v + w = w + v$.

## Scaling: stretch, shrink, flip

Multiplying a vector by a number $k$ (a **scalar**) multiplies every component by $k$.
In the picture it stretches the arrow by the factor $k$, keeping it on the same line.

```th
k = param(2, -3, 3)
scaled(t) = (3*k*t, 4*k*t)
check 2*v == (6, 8) "a scalar multiplies every component"
check 0.5*v == (1.5, 2) "a scalar between 0 and 1 shrinks"
check -1*v == (-3, -4) "a negative scalar flips the arrow round"
```

::: view {of="scaled" kind="curve" height=320}
t0: 0
t1: 1
:::

Move `k`: at $k = 1$ the arrow is $v$ itself, at $k = 0$ it shrinks to nothing, and for
negative $k$ it points the opposite way. Every arrow you can make this way lies on one
line through the origin.

One thing to know about writing it here: you multiply a vector by a number with `*`
(`0.5*v`), but you don't divide a vector with `/`. Write `0.5*v` instead of `v/2`.

## Subtracting: the arrow between two tips

$w - v$ is the vector you must add to $v$ to get $w$: $v + (w - v) = w$. In the picture
it is the arrow **from the tip of $v$ to the tip of $w$**. This is how you find the
step from one point to another.

```th
P = (1, 1)
Q = (4, 5)
step = Q - P
check step == (3, 4) "from P to Q is 3 across and 4 up"
check P + step == Q "adding the step to P lands on Q"
```

## More components

Nothing above needed the plane. A vector in space has three components,
$(x, y, z)$, and a list of a hundred numbers is a vector in a hundred-dimensional space.
The rules are the same: add component by component, scale every component.

```th
p = (1, 0, 2)
q = (-1, 3, 1)
check p + q == (0, 3, 3) "three components, added one by one"
check 3*p - q == (4, -3, 5) "scale first, then subtract"
```

You can't draw a hundred dimensions, but you can always compute in them, and the
pictures in two dimensions are a reliable guide.

## Exercises

::: exercise {#sum title="Adding vectors"}
Let $a = (2, 5)$ and $b = (-1, 3)$. Compute $a + b$ and store it as `s`.
:::

```th {answer=sum}
s = ???
```

```th {check=sum hide=code}
check s == (1, 8) "s = a + b"
```

::: hint
Add the first components together, then the second components.
:::

::: solution
$a + b = (2 + (-1),\ 5 + 3) = (1, 8)$.

```th
s = (1, 8)
```
:::

::: exercise {#combo title="Scale, then add"}
With $a = (2, 5)$ and $b = (-1, 3)$ again, compute $3a - 2b$ and store it as `c3`.
:::

```th {answer=combo}
c3 = ???
```

```th {check=combo hide=code}
check c3 == (8, 9) "c3 = 3a - 2b"
```

::: hint
First $3a = (6, 15)$ and $2b = (-2, 6)$.
:::

::: hint
Then subtract component by component: $6 - (-2)$ and $15 - 6$.
:::

::: solution
$3a = (6, 15)$, $2b = (-2, 6)$, so $3a - 2b = (6 + 2,\ 15 - 6) = (8, 9)$. Theorize can
do the arithmetic if you type the vectors in:

```th
c3 = 3*(2, 5) - 2*(-1, 3)
```
:::

::: exercise {#displacement title="From one point to another"}
A robot is at the point $A = (-2, 7)$ and must drive to $B = (3, 1)$. Which vector does
it drive along? Store it as `d`.
:::

```th {answer=displacement}
d = ???
```

```th {check=displacement hide=code}
check d == (5, -6) "d goes from A to B"
check (-2, 7) + d == (3, 1) "starting at A and adding d lands on B"
```

::: hint
The step from $A$ to $B$ is "end minus start": $B - A$.
:::

::: solution
$B - A = (3 - (-2),\ 1 - 7) = (5, -6)$: five steps right and six steps down. Check:
$A + d = (-2 + 5,\ 7 - 6) = (3, 1) = B$.

```th
d = (3, 1) - (-2, 7)
```
:::

::: exercise {#which-k title="Which stretch?"}
The vector $(-6, 3)$ lies on the same line through the origin as $u = (2, -1)$. Find the
number $k$ with $k u = (-6, 3)$ and store it as `k1`.
:::

```th {answer=which-k}
k1 = ???
```

```th {check=which-k hide=code}
check k1 == -3 "k1 * (2, -1) = (-6, 3)"
```

::: hint
The first components must match: $2k = -6$.
:::

::: hint
Check the second component too: $-1 \cdot k$ should be $3$.
:::

::: solution
From the first component $2k = -6$, so $k = -3$. The second agrees: $(-1)(-3) = 3$. The
minus sign says the arrow points the opposite way to $u$, and it is three times as long.

```th
k1 = -3
```
:::

::: exercise {#midpoint title="Halfway"}
Find the point halfway between $P = (1, 1)$ and $Q = (4, 5)$ (the vectors from the
lesson) using vector arithmetic, and store it as `mid`. Then think: why does your
formula work?
:::

```th {answer=midpoint}
mid = ???
```

```th {check=midpoint hide=code}
check mid ~= (2.5, 3) "mid is halfway from P to Q"
```

::: hint
Start at $P$ and walk half of the step from $P$ to $Q$: $P + \tfrac12 (Q - P)$.
:::

::: hint
Remember to write a half as `0.5*` in front of a vector.
:::

::: solution
Start at $P$ and go half of the way along $Q - P$:
$P + \tfrac12 (Q - P) = \tfrac12 (P + Q) = (2.5, 3)$. The midpoint is the average of the
two points. Going a fraction $s$ of the way instead gives $P + s(Q - P)$, and as $s$ runs
from 0 to 1 that traces the whole segment from $P$ to $Q$.

```th
mid = P + 0.5*(Q - P)
```
:::
