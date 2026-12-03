---
theorize: 1
---
# Homomorphisms and isomorphisms

We keep meeting the same group in different clothes: the symmetries of a triangle and the
shuffles of 3 things; $\mathbb{Z}_2 \times \mathbb{Z}_3$ and $\mathbb{Z}_6$. This lesson
makes "the same group" precise, and studies maps between groups that respect the
operation.

## Homomorphisms

A **homomorphism** is a map $\varphi : G \to H$ between groups with

$$\varphi(x \cdot y) = \varphi(x) \cdot \varphi(y) \quad \text{for all } x, y \text{ in } G.$$

Combining first and then mapping gives the same as mapping first and then combining.

**Example 1: reading a clock.** Send each $k$ in $\mathbb{Z}_{12}$ to its remainder
modulo 4, in $\mathbb{Z}_4$. Adding hours on a 12-hour clock and then taking the remainder
mod 4 gives the same as taking remainders first and adding them mod 4:

```th
check mod(mod(7 + 9, 12), 4) == mod(mod(7, 4) + mod(9, 4), 4) "φ(7 + 9) = φ(7) + φ(9)"
check mod(mod(11 + 11, 12), 4) == mod(mod(11, 4) + mod(11, 4), 4) "φ(11 + 11) = φ(11) + φ(11)"
```

(This works because 4 divides 12. Reading a 12-hour clock modulo 5 is not a
homomorphism: $\varphi(11 + 1) = \varphi(0) = 0$ but $\varphi(11) + \varphi(1) = 1 + 1 = 2$.)

**Example 2: flipped or not.** Send each symmetry of a polygon to $0$ if it is a turn and
$1$ if it is a flip, in $\mathbb{Z}_2$. Two flips make a turn: $1 + 1 = 0$.

**Example 3: the sign.** Send each permutation to $0$ if it is even and $1$ if it is odd,
in $\mathbb{Z}_2$. An odd permutation followed by an odd one is even.

## Kernel and image

The **kernel** of $\varphi$ is everything sent to the identity; the **image** is
everything that gets hit.

| $\varphi$ | kernel | image |
|---|---|---|
| $\mathbb{Z}_{12} \to \mathbb{Z}_4$, remainder | $\{0, 4, 8\} = \langle 4 \rangle$ | all of $\mathbb{Z}_4$ |
| $D_n \to \mathbb{Z}_2$, flipped? | the turns $\langle r \rangle$ | all of $\mathbb{Z}_2$ |
| $S_n \to \mathbb{Z}_2$, sign | the even permutations $A_n$ | all of $\mathbb{Z}_2$ |

A kernel is always a **normal** subgroup: if $\varphi(n) = e$ then
$\varphi(g n g^{-1}) = \varphi(g)\, e\, \varphi(g)^{-1} = e$.

## The first isomorphism theorem

> **First isomorphism theorem.** For a homomorphism $\varphi : G \to H$,
> $$G / \ker \varphi \cong \operatorname{im} \varphi.$$

A homomorphism "forgets" exactly its kernel, and what's left is the image. Check it on the
three examples:

```th
Z12 = Z(12)
D6 = D(6)
S4 = S(4)
check Z12 / subgroup(Z12, 4) == Z(4) "Z₁₂ / ⟨4⟩ ≅ Z₄"
check D6 / subgroup(D6, r) == Z(2) "Dₙ / turns ≅ Z₂"
check S4 / subgroup(S4, (1 2 3), (2 3 4)) == Z(2) "S₄ / A₄ ≅ Z₂"
```

## Isomorphisms

An **isomorphism** is a homomorphism that is one-to-one and onto: it pairs up the
elements of $G$ and $H$ exactly. Then $G$ and $H$ have the same Cayley table up to the
names of the elements, and we write $G \cong H$. For algebra they are the same group.

In Theorize, `==` between two groups means "isomorphic". Compare the tables of
$\mathbb{Z}_6$ and $\mathbb{Z}_2 \times \mathbb{Z}_3$: the elements are named differently
and listed in a different order, but the pattern is the same.

```th
Z6 = Z(6)
Z2Z3 = Z(2) × Z(3)
check Z6 == Z2Z3 "Z₆ ≅ Z₂ × Z₃"
check D(3) == S(3) "triangle symmetries ≅ shuffles of 3"
```

::: view {of="Z6" kind="table" height=300}
:::

::: view {of="Z2Z3" kind="table" height=300}
:::

The **Chinese remainder theorem** says when two clocks make one:
$\mathbb{Z}_m \times \mathbb{Z}_n \cong \mathbb{Z}_{mn}$ exactly when $\gcd(m, n) = 1$.

```th
check Z(3) × Z(4) == Z(12) "gcd(3, 4) = 1"
check Z(2) × Z(6) != Z(12) "gcd(2, 6) = 2"
```

## Telling groups apart

To show two groups are **not** isomorphic, find a property that an isomorphism would
preserve but that differs. Renaming elements can't change: the order of the group, whether
it is abelian, the orders of the elements, the number of subgroups, the number of
conjugacy classes, and so on.

```th
check Z(4) != V4 "Z₄ has an element of order 4, V₄ doesn't"
check exponent(Z(4)) == 4 "the largest element order in Z₄"
check exponent(V4) == 2 "every element of V₄ has order ≤ 2"
```

`exponent(G)` is the smallest $k$ with $x^k = e$ for every $x$ (for abelian groups, the
largest order of an element).

A harder pair: `D(4)` and `Q8` both have 8 elements, are both non-abelian, both have a
centre of size 2 and 5 conjugacy classes. But their subgroup lattices differ:

```th
D4 = D(4)
Q = Q8
check classes(D4) == classes(Q) "both have 5 conjugacy classes"
check order(center(D4)) == order(center(Q)) "both have a centre of size 2"
check D4 != Q "but they are not isomorphic"
```

::: view {of="D4" kind="lattice" height=340}
:::

::: view {of="Q" kind="lattice" height=340}
:::

::: exercise {#crt10 title="Two clocks or one?"}
Is $\mathbb{Z}_{10} \cong \mathbb{Z}_2 \times \mathbb{Z}_5$? Store `true` or `false` as
`z10`.
:::

```th {answer=crt10}
z10 = ???
```

```th {check=crt10 hide=code}
check z10 == (Z(10) == Z(2) × Z(5)) "whether Z₁₀ ≅ Z₂ × Z₅"
```

::: hint
Use the Chinese remainder theorem: what is $\gcd(2, 5)$?
:::

::: solution
$\gcd(2, 5) = 1$, so yes. Concretely, $(1, 1)$ has order $\operatorname{lcm}(2, 5) = 10$
and generates $\mathbb{Z}_2 \times \mathbb{Z}_5$, just as $1$ generates $\mathbb{Z}_{10}$.

```th
z10 = true
```
:::

::: exercise {#kernel3 title="A kernel"}
Reading a 12-hour clock modulo 3 is a homomorphism $\mathbb{Z}_{12} \to \mathbb{Z}_3$.
Find its kernel, as a subgroup of `Z12`, and store it as `Ker3`.
:::

```th {answer=kernel3}
Ker3 = ???
```

```th {check=kernel3 hide=code}
check order(Ker3) == 4 "the kernel has 12 / 3 = 4 elements"
check Ker3 == subgroup(Z12, 3) "the kernel is the multiples of 3"
check Z12 / Ker3 == Z(3) "first isomorphism theorem: Z₁₂ / kernel ≅ Z₃"
```

::: hint
Which hours have remainder 0 when divided by 3?
:::

::: solution
The kernel is $\{0, 3, 6, 9\}$, the subgroup generated by 3. It has $12 / 3 = 4$
elements, and the first isomorphism theorem says $\mathbb{Z}_{12} / \langle 3 \rangle
\cong \mathbb{Z}_3$.

```th
Ker3 = subgroup(Z12, 3)
```
:::

::: exercise {#three8 title="Three abelian groups of order 8"}
$\mathbb{Z}_8$, $\mathbb{Z}_2 \times \mathbb{Z}_4$ and
$\mathbb{Z}_2 \times \mathbb{Z}_2 \times \mathbb{Z}_2$ each have 8 elements and are
abelian. For each, find the largest order of an element, and store the three numbers in
that order as `largest = (…, …, …)`.
:::

```th {answer=three8}
largest = ???
```

```th {check=three8 hide=code}
check largest == (exponent(Z(8)), exponent(Z(2) × Z(4)), exponent(Z(2) × Z(2) × Z(2))) "the largest element orders"
```

::: hint
The order of a pair or triple is the lcm of the orders of its parts.
:::

::: solution
$\mathbb{Z}_8$: $1$ has order 8. $\mathbb{Z}_2 \times \mathbb{Z}_4$: $(1, 1)$ has order
$\operatorname{lcm}(2, 4) = 4$, and nothing does better. $\mathbb{Z}_2^3$: every element
has order 1 or 2. Since the numbers differ, no two of these groups are isomorphic.

```th
largest = (8, 4, 2)
```
:::

::: exercise {#d4q8 title="Telling D₄ from Q₈"}
Count the subgroups of `D(4)` and of `Q8` in the lattices above. Store the two numbers
as `nsub = (…, …)`.
:::

```th {answer=d4q8}
nsub = ???
```

```th {check=d4q8 hide=code}
check nsub == (subgroups(D4), subgroups(Q)) "the numbers of subgroups of D₄ and Q₈"
```

::: hint
In `D4`, every flip generates its own subgroup of size 2. In `Q8`, the only element of
order 2 is $-1$.
:::

::: solution
`D4`: $\{e\}$; five subgroups of size 2 ($\langle r^2 \rangle$ and one for each of the
four flips); three of size 4 ($\langle r \rangle$, $\langle r^2, s \rangle$,
$\langle r^2, sr \rangle$); and `D4`: 10 in all.

`Q8`: $\{1\}$; one of size 2, $\{\pm 1\}$; three of size 4, $\langle i \rangle$,
$\langle j \rangle$, $\langle k \rangle$; and `Q8`: 6 in all.

An isomorphism would carry subgroups to subgroups, so $D_4 \not\cong Q_8$.

```th
nsub = (10, 6)
```
:::

::: exercise {#z15 title="Splitting a clock"}
Write $\mathbb{Z}_{15}$ as a product of two smaller cyclic groups: store a group
`P15 = Z(…) × Z(…)` with `P15 == Z(15)`.
:::

```th {answer=z15}
P15 = ???
```

```th {check=z15 hide=code}
check P15 == Z(15) "P15 ≅ Z₁₅"
check abelian(P15) "P15 is abelian"
```

::: hint
The sizes must multiply to 15 and share no factor.
:::

::: solution
$15 = 3 \times 5$ and $\gcd(3, 5) = 1$, so $\mathbb{Z}_3 \times \mathbb{Z}_5 \cong
\mathbb{Z}_{15}$ by the Chinese remainder theorem.

```th
P15 = Z(3) × Z(5)
```
:::
