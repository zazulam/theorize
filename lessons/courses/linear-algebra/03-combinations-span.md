---
theorize: 1
---
# Linear combinations and span

You can scale vectors and add them. Put the two together and you get the single most
important construction in linear algebra: the **linear combination**.

## A recipe of two vectors

Take $v = (2, 1)$ and $w = (1, 3)$. Pick two numbers $a$ and $b$ and form

$$a v + b w.$$

That is a **linear combination** of $v$ and $w$, with **coefficients** $a$ and $b$.
Think of $v$ and $w$ as two kinds of step you are allowed to take, and $a$, $b$ as how
many of each (fractions and negatives allowed).

```th
v = (2, 1)
w = (1, 3)
check 2*v + 1*w == (5, 5) "two v-steps and one w-step reach (5, 5)"
check 1*v - 1*w == (1, -2) "a negative coefficient walks w backwards"
check 0*v + 0*w == (0, 0) "zero of each stays at the origin"
```

Here is the walk: $a$ steps of $v$, then $b$ steps of $w$. Move the sliders and watch
where it ends.

```th
a = param(2, -3, 3)
b = param(1, -3, 3)
ramp(t) = min(max(t, 0), 1)
recipe(t) = (2*a*ramp(t) + 1*b*ramp(t - 1), 1*a*ramp(t) + 3*b*ramp(t - 1))
check recipe(2) == a*v + b*w "the walk ends at a v + b w"
```

::: view {of="recipe" kind="curve" height=340}
t0: 0
t1: 2
camera: { cx: 0, cy: 0, span: 16 }
:::

Try to reach the point $(0, 5)$, or $(-4, 3)$. With enough patience you can reach any
point of the plane.

## Finding the coefficients

**Worked example.** Which $a, b$ give $a(2, 1) + b(1, 3) = (5, 5)$? Write out the two
components as two equations:

$$2a + b = 5, \qquad a + 3b = 5.$$

The first says $b = 5 - 2a$. Put that into the second: $a + 3(5 - 2a) = 5$, so
$15 - 5a = 5$ and $a = 2$. Then $b = 5 - 4 = 1$. Always check by putting them back:

```th
check 2*v + 1*w == (5, 5) "a = 2, b = 1 is right"
```

This "substitute one equation into the other" method is all we need for now; lesson 6
turns it into a machine.

## Span: everything you can reach

The **span** of some vectors is the set of all their linear combinations: every point
you can reach with those steps.

- The span of one nonzero vector $u$ is the **line** through the origin along $u$
  (you can only go forwards and backwards).
- The span of two vectors that don't lie on one line is the **whole plane**.
- But if $w$ is just a multiple of $v$, the second vector adds no new direction, and the
  span is still only a line.

```th
line(t) = (t*1, t*2)
check line(3) == 3*(1, 2) "points of the span of (1, 2) are multiples of it"
check (2, 4) == 2*(1, 2) "(2, 4) adds nothing new: the span of (1, 2) and (2, 4) is a line"
```

::: view {of="line" kind="curve" height=280}
t0: -3
t1: 3
:::

## A test for "on one line"

When are $u = (u_1, u_2)$ and $w = (w_1, w_2)$ on the same line through the origin?
Exactly when the ratios match, $u_1 / u_2 = w_1 / w_2$, which cross-multiplies to a test
with no division:

$$u_1 w_2 - u_2 w_1 = 0.$$

```th
para(u1, u2, w1, w2) = u1*w2 - u2*w1
check para(1, 2, 2, 4) == 0 "(1, 2) and (2, 4) are on one line"
check para(2, 1, 1, 3) == 5 "(2, 1) and (1, 3) are not, so they span the plane"
```

Remember this expression $u_1 w_2 - u_2 w_1$. In lesson 7 it comes back as the
**determinant**, and there it measures an area.

Vectors where one is a combination of the others are called **linearly dependent**;
otherwise they are **linearly independent**. Two independent vectors in the plane are a
**basis**: every point is reached in exactly one way.

## The standard basis

The simplest basis is $e_1 = (1, 0)$ and $e_2 = (0, 1)$. The components of a vector are
its coefficients in this basis:

$$(x, y) = x\,e_1 + y\,e_2.$$

```th
e1 = (1, 0)
e2 = (0, 1)
check 7*e1 + 4*e2 == (7, 4) "the components are the recipe in e1 and e2"
```

## In space

Everything works with three components. Two independent vectors in space span a
**plane** through the origin, not all of space; it takes three to reach everything.

```th
p = (1, 0, 1)
q = (0, 1, 1)
check 2*p + 3*q == (2, 3, 5) "combinations of p and q always have z = x + y"
```

## Exercises

::: exercise {#combo title="Mix a combination"}
With $v = (2, 1)$ and $w = (1, 3)$ from the lesson, compute $2v - 3w$ and store it as
`lc`.
:::

```th {answer=combo}
lc = ???
```

```th {check=combo hide=code}
check lc == (1, -7) "lc = 2v - 3w"
```

::: hint
$2v = (4, 2)$ and $3w = (3, 9)$.
:::

::: solution
$2v - 3w = (4 - 3,\ 2 - 9) = (1, -7)$.

```th
lc = 2*v - 3*w
```
:::

::: exercise {#coeffs title="Find the recipe"}
Find numbers $a, b$ with $a(2, 1) + b(1, 3) = (0, 5)$. Store them as `ca` and `cb`.
:::

```th {answer=coeffs}
ca = ???
cb = ???
```

```th {check=coeffs hide=code}
check ca*v + cb*w == (0, 5) "ca v + cb w = (0, 5)"
```

::: hint
The components give $2a + b = 0$ and $a + 3b = 5$.
:::

::: hint
The first equation says $b = -2a$. Substitute it into the second.
:::

::: solution
From $2a + b = 0$, $b = -2a$. Then $a + 3(-2a) = 5$, so $-5a = 5$ and $a = -1$, $b = 2$.
Check: $-1 \cdot (2, 1) + 2 \cdot (1, 3) = (-2 + 2,\ -1 + 6) = (0, 5)$.

```th
ca = -1
cb = 2
```
:::

::: exercise {#parallel title="When do two vectors line up?"}
For which number $c$ do $(3, c)$ and $(6, 4)$ lie on one line through the origin? Store
it as `cpar`.
:::

```th {answer=parallel}
cpar = ???
```

```th {check=parallel hide=code}
check para(3, cpar, 6, 4) == 0 "(3, cpar) and (6, 4) are on one line"
```

::: hint
$(3, c)$ would have to be half of $(6, 4)$. Or use the test $u_1 w_2 - u_2 w_1 = 0$.
:::

::: solution
The test gives $3 \cdot 4 - c \cdot 6 = 0$, so $c = 2$. Indeed $(3, 2) = \tfrac12 (6, 4)$.

```th
cpar = 2
```
:::

::: exercise {#three title="Three steps in space"}
Write $(1, 2, 3)$ as a combination $r_1 (1, 0, 0) + r_2 (1, 1, 0) + r_3 (1, 1, 1)$.
Store the coefficients as `r1`, `r2`, `r3`.
:::

```th {answer=three}
r1 = ???
r2 = ???
r3 = ???
```

```th {check=three hide=code}
check r1*(1, 0, 0) + r2*(1, 1, 0) + r3*(1, 1, 1) == (1, 2, 3) "the combination makes (1, 2, 3)"
```

::: hint
Only the third vector has a $z$-component, so start from the last component:
$r_3 = 3$.
:::

::: hint
The $y$-component says $r_2 + r_3 = 2$. Then the $x$-component says
$r_1 + r_2 + r_3 = 1$.
:::

::: solution
Work from the bottom up. $z$: $r_3 = 3$. $y$: $r_2 + 3 = 2$, so $r_2 = -1$. $x$:
$r_1 - 1 + 3 = 1$, so $r_1 = -1$. Check: $(-1, 0, 0) + (-1, -1, 0) + (3, 3, 3) = (1, 2, 3)$.

```th
r1 = -1
r2 = -1
r3 = 3
```
:::

::: exercise {#plane title="Inside the plane?"}
The span of $p = (1, 0, 1)$ and $q = (0, 1, 1)$ is a plane in space. Find the number $z$
that puts $(1, 2, z)$ in that plane, and store it as `z3`. Then think: what single
equation describes every point $(x, y, z)$ of this plane?
:::

```th {answer=plane}
z3 = ???
```

```th {check=plane hide=code}
check 1*p + 2*q == (1, 2, z3) "(1, 2, z3) is a combination of p and q"
```

::: hint
A combination $a p + b q$ is $(a, b, a + b)$. Which $a$ and $b$ give first components
$1$ and $2$?
:::

::: solution
$a p + b q = (a, b, a + b)$. To start with $(1, 2, \ldots)$ we need $a = 1$, $b = 2$, and
then the last component is $3$. So $z = 3$; any other $z$ is off the plane.

Every point of the plane has the form $(a, b, a + b)$, so the plane is described by the
single equation $z = x + y$.

```th
z3 = 3
```
:::
