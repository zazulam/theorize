---
theorize: 1
---
# Symmetries of shapes

Abstract algebra starts with something you can see. Cut a square out of paper, put it on
the table and draw its outline. A **symmetry** of the square is a way to pick it up and put
it back down so that it fits its outline exactly. Only where the corners end up matters,
not how you moved it in between.

## Counting the symmetries of a square

Number the corners 1, 2, 3, 4, going anticlockwise. Here is every way to put the square
back:

- **Do nothing.** This counts: it is the symmetry called the **identity**, written $e$.
- **Rotate** anticlockwise by 90°, 180° or 270°. Call the 90° turn $r$. Then 180° is
  "do $r$ twice", written $r^2$, and 270° is $r^3$. A fourth turn brings every corner
  home, so $r^4 = e$.
- **Flip** the square over. There are four mirror lines: two through the middles of
  opposite sides, and two through opposite corners. Call one of the flips $s$.

That is $1 + 3 + 4 = 8$ symmetries. Theorize knows this collection as `D(4)`: the
symmetries of a regular polygon with 4 sides.

```th
D4 = D(4)
check order(D4) == 8 "a square has 8 symmetries"
```

`order(D4)` counts the symmetries. Click `D4` in the Objects list to see more facts
about it.

## Doing one symmetry after another

Two symmetries done one after the other give another symmetry: the square still fits
its outline. This is the key move of the whole subject: symmetries can be **composed**.

We write $x \cdot y$ (or just $xy$) for "do $y$ first, then $x$", the same order as
$f(g(t))$ for functions: the one written nearest the shape acts first. So $r^2 = r \cdot r$ is
two quarter turns.

Theorize names the 8 symmetries of the square

$$e,\ r,\ r^2,\ r^3,\ s,\ sr,\ sr^2,\ sr^3$$

where $sr$ means "turn by 90°, then flip". Every symmetry of the square is one of these.

`order(D4, x)` asks how many times you must repeat the symmetry $x$ before everything is
back where it started:

```th
check order(D4, r) == 4 "four quarter turns make a full turn"
check order(D4, r^2) == 2 "two half turns make a full turn"
check order(D4, s) == 2 "flipping twice puts the square back"
```

The identity is the only symmetry whose order is 1: it is already "back where it
started". That gives a test for whether two symmetries $x$ and $y$ are the same: do $x$,
then undo $y$. If that does nothing at all, $x = y$. Theorize writes "undo $y$" as
`inv(y)`, the **inverse** of $y$.

```th
check order(D4, r^3 * inv(r)) == 2 "r³ is not r: they differ by a half turn"
check order(D4, r^3 * inv(inv(r))) == 1 "a 270° turn is the same as undoing a 90° turn"
```

## Order matters

With numbers, $2 \times 3 = 3 \times 2$. With symmetries the order you do them in can
change the result. Take a square, turn it then flip it; then start again and flip it
then turn it. The corners end up in different places:

```th
check order(D4, s*r * inv(r*s)) != 1 "turn-then-flip differs from flip-then-turn"
check order(D4, r*s * inv(s*r^3)) == 1 "but flip-then-turn equals turn back three times, then flip"
```

The second claim says $rs = sr^3$: moving a flip past a turn reverses the turn's
direction. Try it with a paper square.

## Picture: the Cayley graph

Here is every symmetry of the square as a dot. An arrow of one colour joins $x$ to
$x \cdot r$; a line of the other colour joins $x$ to $x \cdot s$ (no arrowhead: $s$ undoes
itself). Find the four turns $e, r, r^2, r^3$ going round a loop of arrows, and the four
flips going round another. Click a dot to select it. Following the
arrows is composing symmetries.

::: view {of="D4" kind="cayley" height=360}
:::

## Other polygons

A regular polygon with $n$ sides has $n$ turns (counting "do nothing") and $n$ mirror
lines, so $2n$ symmetries. Theorize calls them `D(n)`, the **dihedral group**. Move the
slider and watch the Cayley graph grow.

```th
n = param(5, 3, 10, int)
Dn = D(n)
check order(Dn) == 2*n "a regular n-gon has 2n symmetries"
check order(Dn, r) == n "n turns of 360°/n make a full turn"
```

::: view {of="Dn" kind="cayley" height=360}
:::

::: exercise {#pentagon title="A pentagon"}
How many symmetries does a regular pentagon have? Store the number as `pent`.
:::

```th {answer=pentagon}
pent = ???
```

```th {check=pentagon hide=code}
check pent == order(D(5)) "the number of symmetries of a regular pentagon"
```

::: hint
Count the turns (including "do nothing") and the mirror lines. A pentagon has 5 of each.
:::

::: solution
There are 5 turns (by 0°, 72°, 144°, 216° and 288°) and 5 mirror lines (each through a
corner and the middle of the opposite side), so $5 + 5 = 10$.

```th
pent = 10
```
:::

::: exercise {#hexturn title="Turning a hexagon"}
In `D(6)`, the symmetries of a regular hexagon, $r$ is a turn by 60°. What is the order
of $r$, the number of times you must do it to get back to the start? Store it as `ord6`.
:::

```th {answer=hexturn}
ord6 = ???
```

```th {check=hexturn hide=code}
check ord6 == order(D(6), r) "the order of the 60° turn"
```

::: hint
How many 60° turns make a full 360° turn?
:::

::: solution
$360 / 60 = 6$ turns bring the hexagon back, and no fewer do.

```th
ord6 = 6
```
:::

::: exercise {#flips title="Flipping twice"}
Pick any flip of the square, say $sr$. What is its order? Store it as `ordflip`.
:::

```th {answer=flips}
ordflip = ???
```

```th {check=flips hide=code}
check ordflip == order(D4, s*r) "the order of the flip sr"
```

::: hint
$sr$ is a flip in one of the four mirror lines. What happens if you do the same flip
twice?
:::

::: solution
Every flip undoes itself: flipping twice in the same mirror line puts the square back.
So $(sr)^2 = e$ and the order is 2. Theorize agrees: `order(D4, s*r)` is 2.

```th
ordflip = 2
```
:::

::: exercise {#swap title="Moving a turn past a flip"}
We saw that $rs = sr^3$. Find the number `m` (between 0 and 3) with
$r^2 s = s r^m$.
:::

```th {answer=swap}
m = ???
```

```th {check=swap hide=code}
check order(D4, r^2*s * inv(s*r^m)) == 1 "r²s = s·r^m"
```

::: hint
Use $rs = sr^3$ twice: $r^2 s = r(rs) = r(s r^3) = (rs)r^3$.
:::

::: hint
$r^4 = e$, so you can drop multiples of 4 from the exponent.
:::

::: solution
$r^2 s = r(rs) = r s r^3 = (rs) r^3 = s r^3 r^3 = s r^6 = s r^2$, since $r^4 = e$.
So $m = 2$. This makes sense: turning by 180° backwards is the same as turning by 180°
forwards.

```th
m = 2
```
:::

::: exercise {#rectangle title="A rectangle"}
A rectangle that is not a square has fewer symmetries than a square. Work out which
ones it has. Then store its group of symmetries as `Rect`, using one of Theorize's
groups: `Z(4)` (the turns of a square on their own) or `V4` (four symmetries, each of
which undoes itself).
:::

```th {answer=rectangle}
Rect = ???
```

```th {check=rectangle hide=code}
check order(Rect) == 4 "a rectangle has 4 symmetries"
check Rect == V4 "every symmetry of a rectangle undoes itself"
```

::: hint
A 90° turn doesn't work any more: the long sides would land on the short ones. Which
turns and which mirror lines still work?
:::

::: hint
Do each of the four symmetries twice. Where do you end up?
:::

::: solution
A rectangle has four symmetries: do nothing, the 180° turn, and the flips in the two
mirror lines through the middles of opposite sides (the diagonals aren't mirror lines
any more). Each of the three non-trivial ones, done twice, puts the rectangle back, so
none has order 4 the way the 90° turn of the square does. That is `V4`, the **Klein
four-group**, not `Z(4)`. It is also `D(2)`, the symmetries of a "2-sided polygon", and
Theorize's `==` on groups knows these are the same.

```th
Rect = V4
```
:::
