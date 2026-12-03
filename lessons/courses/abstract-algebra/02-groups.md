---
theorize: 1
---
# Groups

The symmetries of a square had four properties that made them pleasant to work with.
A **group** is anything with those four properties. Once you know them, the same ideas
apply to shuffles of cards, clock arithmetic, rotations in space, and much more.

## The definition

A **group** is a set $G$ together with a way of combining two elements $x, y$ into a third,
$x \cdot y$, such that:

1. **Closure.** $x \cdot y$ is again in $G$. (Two symmetries in a row are a symmetry.)
2. **Associativity.** $(x \cdot y) \cdot z = x \cdot (y \cdot z)$, so we can drop the
   brackets. (Doing $z$, then $y$, then $x$ is the same however you group the steps.)
3. **Identity.** There is an element $e$ with $e \cdot x = x \cdot e = x$ for every $x$.
   ("Do nothing.")
4. **Inverses.** Every $x$ has an $x^{-1}$ with $x \cdot x^{-1} = x^{-1} \cdot x = e$.
   (Every symmetry can be undone.)

Notice what is *not* required: $x \cdot y = y \cdot x$. A group where that always holds
is called **abelian** (after Niels Abel). The symmetries of a square are not abelian.

## Examples and non-examples

- The whole numbers $\ldots, -2, -1, 0, 1, 2, \ldots$ with $+$ are a group: the identity is
  $0$ and the inverse of $5$ is $-5$. It is abelian and has infinitely many elements.
- The non-zero real numbers with $\times$ are a group: the identity is $1$ and the
  inverse of $x$ is $1/x$.
- The whole numbers with $\times$ are **not** a group: $2$ has no inverse, since no whole
  number $y$ has $2y = 1$.
- The whole numbers with $-$ are **not** a group: $(5 - 3) - 1 = 1$ but
  $5 - (3 - 1) = 3$, so associativity fails.

Theorize works with **finite** groups. The number of elements is the **order** of the
group, $|G|$.

```th
D3 = D(3)
check order(D3) == 6 "an equilateral triangle has 6 symmetries"
check abelian(D3) == false "turning and flipping don't commute"
check abelian(Z(5)) "the turns of a pentagon on their own do commute"
```

## The multiplication table

A finite group is completely described by its **Cayley table**: row $x$, column $y$ holds
$x \cdot y$. Here is the table for `D3`, the symmetries of a triangle. Hover over a cell
to read it; click an element to highlight it everywhere.

::: view {of="D3" kind="table" height=380}
:::

Look along any row: every element appears **exactly once**. That is the group axioms at
work. If $x \cdot y = x \cdot z$, multiply on the left by $x^{-1}$ to get $y = z$; so a
row can't repeat. The same holds for columns. (A grid like this is a *Latin square*,
like a solved sudoku.)

You can also read off inverses: $x^{-1}$ is the column where row $x$ holds $e$.

```th
check order(D3, r * r^2) == 1 "r · r² = e, so r⁻¹ = r²"
check order(D3, s * s) == 1 "s · s = e, so s is its own inverse"
```

## The order of an element

The **order** of an element $x$ is the smallest $k \ge 1$ with $x^k = e$. In a finite group
every element has an order: the powers $x, x^2, x^3, \ldots$ can't all be different, and
once two agree, $x^i = x^j$ with $i < j$, multiplying by $x^{-i}$ gives $x^{j-i} = e$.

```th
check order(D3, r) == 3 "a 120° turn has order 3"
check order(D3, s*r) == 2 "every flip has order 2"
check order(D3, inv(r)) == order(D3, r) "x and x⁻¹ have the same order"
```

## A new group: the quaternions

Here is a group that isn't the symmetries of a polygon. The **quaternion group** `Q8` has
8 elements $\pm 1, \pm i, \pm j, \pm k$, with the rules

$$i^2 = j^2 = k^2 = -1, \qquad ij = k,\ jk = i,\ ki = j, \qquad ji = -k,\ kj = -i,\ ik = -j.$$

The rules for $i, j, k$ go round a circle $i \to j \to k \to i$: going forwards gives
the next one, going backwards gives minus it. (William Rowan Hamilton found these in
1843 and scratched them into a bridge in Dublin.)

```th
Q = Q8
check order(Q, i^2) == 2 "i² = −1, which has order 2"
check order(Q, i) == 4 "i, −1, −i, 1: the powers of i"
check order(Q, i*j * inv(k)) == 1 "ij = k"
check order(Q, j*i * inv(k)) == 2 "ji is not k (it is −k)"
```

::: view {of="Q" kind="table" height=380}
:::

::: exercise {#flipturn title="A flip of the triangle"}
In `D3`, what is the order of $sr^2$? Store it as `ordsr2`.
:::

```th {answer=flipturn}
ordsr2 = ???
```

```th {check=flipturn hide=code}
check ordsr2 == order(D3, s*r^2) "the order of sr² in D₃"
```

::: hint
$sr^2$ starts with a flip. Is it a turn or a flip of the triangle?
:::

::: solution
$sr^2$ is "turn by 240°, then flip". A turn followed by a flip reverses the triangle's
orientation, so it is a flip, and every flip has order 2. Check:
$(sr^2)(sr^2) = s\,(r^2 s)\,r^2 = s\,(s r^{-2})\,r^2 = e$.

```th
ordsr2 = 2
```
:::

::: exercise {#undo title="Undoing a turn"}
In `D(5)`, the inverse of $r$ is a power of $r$. Find the number `p` between 0 and 4 with
$r^{-1} = r^p$.
:::

```th {answer=undo}
p = ???
```

```th {check=undo hide=code}
check order(D(5), r * r^p) == 1 "r · r^p = e"
```

::: hint
$r^5 = e$. Which power of $r$ do you multiply $r$ by to get $r^5$?
:::

::: solution
$r \cdot r^4 = r^5 = e$, so $r^{-1} = r^4$: turning back by 72° is the same as turning
forwards by $4 \times 72° = 288°$.

```th
p = 4
```
:::

::: exercise {#qab title="Do the quaternions commute?"}
Is `Q8` abelian? Store `true` or `false` as `qabelian`.
:::

```th {answer=qab}
qabelian = ???
```

```th {check=qab hide=code}
check qabelian == abelian(Q8) "whether Q₈ is abelian"
```

::: hint
Compare $ij$ with $ji$.
:::

::: solution
$ij = k$ but $ji = -k$, and $k \ne -k$. One pair that doesn't commute is enough: `Q8`
is not abelian.

```th
qabelian = false
```
:::

::: exercise {#another8 title="Another group of order 8"}
`D(4)` is a non-abelian group with 8 elements. Find a **different** non-abelian group of
order 8 (one that isn't `D(4)` with its elements renamed) among the groups you have met.
Store it as `G8`.
:::

```th {answer=another8}
G8 = ???
```

```th {check=another8 hide=code}
check order(G8) == 8 "G8 has 8 elements"
check abelian(G8) == false "G8 is not abelian"
check G8 != D(4) "G8 is not D₄ in disguise"
```

::: hint
You met it in this lesson.
:::

::: hint
How many elements of order 2 do the two groups have? `D(4)` has five: $r^2$ and the four
flips.
:::

::: solution
`Q8` works. It can't be `D(4)` renamed: renaming elements doesn't change their orders,
but `Q8` has only **one** element of order 2 (namely $-1$), while `D(4)` has five.

```th
G8 = Q8
```
:::
