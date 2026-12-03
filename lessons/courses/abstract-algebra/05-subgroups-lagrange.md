---
theorize: 1
---
# Subgroups and Lagrange's theorem

Inside the 8 symmetries of a square sit smaller groups: the 4 turns on their own, or
"do nothing" and one flip. These **subgroups** follow a strict rule about their sizes,
and that rule tells us a lot about a group just from its order.

## Subgroups

A **subgroup** of $G$ is a collection $H$ of elements of $G$ that is a group by itself,
with the same operation: it contains $e$, and combining or inverting elements of $H$ never
leads out of $H$.

The easiest way to make one is to start with some elements and take everything you can
build from them. `subgroup(G, x, y, …)` is the smallest subgroup containing $x, y, \ldots$:
the subgroup **generated** by them, written $\langle x, y, \ldots \rangle$.

```th
D4 = D(4)
Rot = subgroup(D4, r)
Flip = subgroup(D4, s)
Half = subgroup(D4, r^2, s)
check order(Rot) == 4 "⟨r⟩ = the four turns"
check order(Flip) == 2 "⟨s⟩ = {e, s}"
check order(Half) == 4 "⟨r², s⟩ = {e, r², s, sr²}"
check subgroup(D4, r^3) == Rot "r³ generates the same turns as r"
```

Every element generates a cyclic subgroup, and its size is the element's order:
$\langle x \rangle = \{e, x, x^2, \ldots, x^{k-1}\}$ when $x$ has order $k$.

## The subgroup lattice

Here are **all** the subgroups of `D4`, with the whole group at the top, $\{e\}$ at the
bottom, and a line when one sits directly inside another. Rows are by size. Click a
subgroup to see its facts.

::: view {of="D4" kind="lattice" height=400}
:::

```th
check subgroups(D4) == 10 "D₄ has 10 subgroups"
```

Count the sizes in the picture: 1, 2, 4 and 8. There are no subgroups of size 3, 5, 6
or 7. That is no accident.

## Lagrange's theorem

> **Lagrange's theorem.** If $H$ is a subgroup of a finite group $G$, then $|H|$ divides
> $|G|$.

Here is the idea, which we develop properly in the next lesson. For any $g$ in $G$, the
"shifted copy" $gH = \{g h : h \in H\}$ has exactly $|H|$ elements (different $h$ give
different $gh$, since you can cancel $g$). Two shifted copies are either the same or
don't overlap. And every $g$ lies in its own copy $gH$. So the copies cut $G$ into equal
pieces of size $|H|$, and $|G| = (\text{number of pieces}) \times |H|$.

The number of pieces is the **index** $[G : H] = |G| / |H|$.

```th
check index(D4, Rot) == 2 "the turns and the flips: 2 pieces of 4"
check index(D4, Flip) == 4 "4 pieces of 2"
check order(D4) == index(D4, Flip) * order(Flip) "|G| = [G : H] × |H|"
```

The Cayley graph below colours each piece $g\langle r \rangle$ differently: the turns and
the flips.

::: view {of="D4" kind="cayley" height=340}
selection: { subgroup: [0, 1, 2, 3] }
:::

## What Lagrange tells you

Three consequences, each from one line of reasoning:

1. **The order of an element divides the order of the group**, because $x$ generates a
   subgroup of size $\operatorname{order}(x)$.
2. **So $x^{|G|} = e$** for every $x$ in $G$.
3. **A group whose order is a prime $p$ is cyclic.** Take any $x \ne e$. Its order divides
   $p$ and isn't 1, so it is $p$, and $x$ generates everything.

```th
S4 = S(4)
check mod(order(S4), order(S4, (1 2 3))) == 0 "3 divides 24"
check mod(order(S4), order(S4, (1 2 3 4))) == 0 "4 divides 24"
check cyclic(Z(7)) "a group of order 7"
check order(Z(7), 3) == 7 "every non-zero element of Z₇ has order 7"
```

The converse is false: a divisor of $|G|$ need not be the size of a subgroup. $A_4$ has
12 elements but no subgroup of size 6. Look for one in its lattice:

```th
A4 = A(4)
check subgroups(A4) == 10 "A₄ has 10 subgroups, none of size 6"
```

::: view {of="A4" kind="lattice" height=380}
:::

::: exercise {#halfturns title="Half-turns of a hexagon"}
In `D(6)`, how many elements does $\langle r^2 \rangle$ have? Store the number as `o1`.
:::

```th {answer=halfturns}
o1 = ???
```

```th {check=halfturns hide=code}
check o1 == order(subgroup(D(6), r^2)) "the size of ⟨r²⟩ in D₆"
```

::: hint
$r$ turns by 60°, so $r^2$ turns by 120°. How many different turns do you get by
repeating it?
:::

::: solution
$r^2$ turns by 120°, so $\langle r^2 \rangle = \{e, r^2, r^4\}$: 3 elements (the turns of
the triangle hiding inside the hexagon).

```th
o1 = 3
```
:::

::: exercise {#order4in10 title="An impossible element"}
Can a group with 10 elements contain an element of order 4? Store `true` or `false` as
`four`.
:::

```th {answer=order4in10}
four = ???
```

```th {check=order4in10 hide=code}
check four == false "whether an element of order 4 fits in a group of order 10"
```

::: hint
An element's order is the size of the subgroup it generates.
:::

::: solution
No. An element of order 4 would generate a subgroup with 4 elements, and 4 doesn't divide
10, which Lagrange's theorem forbids.

```th
four = false
```
:::

::: exercise {#z12subs title="The subgroups of a clock"}
How many subgroups does $\mathbb{Z}_{12}$ have? Store the number as `n12`. (Open the
lattice view on `Z(12)` to check your thinking, after you've thought.)
:::

```th {answer=z12subs}
n12 = ???
```

```th {check=z12subs hide=code}
check n12 == subgroups(Z(12)) "the number of subgroups of Z₁₂"
```

::: hint
By Lagrange, a subgroup has 1, 2, 3, 4, 6 or 12 elements. For each size, how many
subgroups of $\mathbb{Z}_{12}$ are there of that size?
:::

::: hint
A subgroup of a cyclic group is cyclic. $\langle 3 \rangle$ and $\langle 9 \rangle$ are
the same subgroup.
:::

::: solution
In $\mathbb{Z}_n$ there is exactly one subgroup for each divisor $d$ of $n$, namely
$\langle n/d \rangle$. The divisors of 12 are 1, 2, 3, 4, 6, 12, so there are 6:
$\langle 0 \rangle, \langle 6 \rangle, \langle 4 \rangle, \langle 3 \rangle,
\langle 2 \rangle, \langle 1 \rangle$.

```th
n12 = 6
```
:::

::: exercise {#square8 title="The square inside S₄"}
Build a subgroup of `S4` with exactly 8 elements, using `subgroup(S4, …)`. Store it as
`H8`.
:::

```th {answer=square8}
H8 = ???
```

```th {check=square8 hide=code}
check order(H8) == 8 "H8 has 8 elements"
check index(S4, H8) == 3 "H8 is a subgroup of S₄"
```

::: hint
Number the corners of a square 1, 2, 3, 4 going round. Its symmetries shuffle the
corners. Which permutation is a quarter turn? Which is a flip?
:::

::: solution
The quarter turn is $(1\ 2\ 3\ 4)$ and the flip in the diagonal through corners 1 and 3 is
$(2\ 4)$. Together they generate the 8 symmetries of the square. Many other answers work,
for example `subgroup(S4, (1 3 2 4), (1 2))` (the same square with its corners numbered
in another order).

```th
H8 = subgroup(S4, (1 2 3 4), (2 4))
```
:::

::: exercise {#prime13 title="A group of order 13"}
In a group of order 13, every element other than $e$ has the same order. What is it?
Store it as `o13`.
:::

```th {answer=prime13}
o13 = ???
```

```th {check=prime13 hide=code}
check o13 == 13 "the order of every non-identity element of a group of order 13"
check order(Z(13), 5) == o13 "for example 5 in Z₁₃"
```

::: hint
The order divides 13. What divides 13?
:::

::: solution
The order of $x$ divides 13, which is prime, so it is 1 or 13. Only $e$ has order 1. So
every other element has order 13 and generates the whole group: the group is cyclic,
$\mathbb{Z}_{13}$.

```th
o13 = 13
```
:::
