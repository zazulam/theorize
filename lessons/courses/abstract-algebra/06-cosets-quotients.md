---
theorize: 1
---
# Cosets, normal subgroups and quotients

Lagrange's theorem cut a group into equal pieces, one for each shifted copy of a
subgroup. Sometimes those pieces can themselves be combined like elements, and form a
smaller group: a **quotient**. This is how algebra "forgets" detail on purpose, the way
clock arithmetic forgets everything about a number except its remainder.

## Cosets

Let $H$ be a subgroup of $G$ and $g$ an element of $G$. The **left coset** of $H$ by $g$ is

$$gH = \{g h : h \in H\},$$

everything you get by doing an element of $H$ first and then $g$. The **right coset**
$Hg = \{h g : h \in H\}$ does $g$ first.

Worked example: in `D4` take $H = \langle s \rangle = \{e, s\}$. Using $rs = sr^3$:

| $g$ | left coset $gH$ | right coset $Hg$ |
|---|---|---|
| $e$ | $\{e, s\}$ | $\{e, s\}$ |
| $r$ | $\{r, rs\} = \{r, sr^3\}$ | $\{r, sr\}$ |
| $r^2$ | $\{r^2, sr^2\}$ | $\{r^2, sr^2\}$ |
| $r^3$ | $\{r^3, sr\}$ | $\{r^3, sr^3\}$ |

The left cosets cut the 8 elements into 4 pieces of 2, and so do the right cosets, but
the pieces are **different**: $rH \ne Hr$.

```th
D4 = D(4)
Flip = subgroup(D4, s)
check order(D4, r*s * inv(s*r^3)) == 1 "rs = sr³, so rH = {r, sr³}"
check order(D4, s*r * inv(r*s)) != 1 "but sr ≠ rs, so Hr = {r, sr} is a different piece"
check index(D4, Flip) == 4 "4 cosets of size 2"
```

In the Cayley graph below, $H = \{e, s\}$ is ringed and each left coset $gH$ has its own
colour. Click a dot to select it.

::: view {of="D4" kind="cayley" height=340}
selection: { subgroup: [0, 4] }
:::

## Normal subgroups

A subgroup $N$ is **normal** when its left and right cosets agree: $gN = Ng$ for every
$g$. Equivalently, $g n g^{-1}$ is in $N$ whenever $n$ is (conjugating by $g$ never
leads out of $N$).

- In an abelian group every subgroup is normal, since $gh = hg$.
- A subgroup with only **two** cosets (index 2) is always normal: one coset is $N$, the
  other is "everything else", on both sides.
- $\langle s \rangle$ in `D4` is not normal; we just saw $rH \ne Hr$.

```th
Rot = subgroup(D4, r)
Mid = subgroup(D4, r^2)
check normal(Flip) == false "⟨s⟩ is not normal in D₄"
check normal(Rot) "⟨r⟩ has index 2, so it is normal"
check normal(Mid) "⟨r²⟩ is normal: the half turn commutes with everything"
check normals(D4) == 6 "6 of D₄'s 10 subgroups are normal"
```

## Quotient groups

When $N$ is normal, you can multiply cosets: $(aN)(bN) = (ab)N$, and the answer doesn't
depend on which $a$ and $b$ you picked from the cosets. The cosets then form a group, the
**quotient** $G / N$ ("$G$ mod $N$"), with $[G : N] = |G| / |N|$ elements.

The model example is clock arithmetic. In $\mathbb{Z}_{12}$, take $N = \langle 4 \rangle
= \{0, 4, 8\}$. Its cosets are

$$\{0, 4, 8\},\quad \{1, 5, 9\},\quad \{2, 6, 10\},\quad \{3, 7, 11\},$$

the numbers sorted by their remainder modulo 4. Adding cosets is adding remainders
modulo 4, so $\mathbb{Z}_{12} / \langle 4 \rangle$ is $\mathbb{Z}_4$.

```th
Z12 = Z(12)
N4 = subgroup(Z12, 4)
check order(N4) == 3 "⟨4⟩ = {0, 4, 8}"
check Z12 / N4 == Z(4) "Z₁₂ / ⟨4⟩ = Z₄: keep only the remainder mod 4"
```

For the square, $D_4 / \langle r^2 \rangle$ forgets the difference between a symmetry and
the same symmetry followed by a half turn. Four cosets are left, and each one, done twice,
lands back in $\langle r^2 \rangle$:

```th
check D4 / Mid == V4 "D₄ / ⟨r²⟩ is the Klein four-group"
check D4 / Rot == Z(2) "D₄ / ⟨r⟩ only remembers: flipped or not?"
```

Below is `D4`'s table with the rows and columns grouped by the cosets of $\langle r^2
\rangle$. Each $2 \times 2$ block holds a single coset: the blocks *are* the table of the
quotient, with 4 elements.

::: view {of="D4" kind="table" height=380}
selection: { subgroup: [0, 2] }
order: gH
:::

Two more examples worth knowing:

```th
S4 = S(4)
V = subgroup(S4, (1 2)(3 4), (1 3)(2 4))
check normal(V) "the double swaps, with e, form a normal subgroup of S₄"
check S4 / V == S(3) "S₄ / V = S₃"
An = subgroup(S4, (1 2 3), (2 3 4))
check order(An) == 12 "the even permutations of S₄"
check S4 / An == Z(2) "S₄ / A₄ only remembers: even or odd?"
```

A non-abelian group can still have only normal subgroups:

```th
Q = Q8
check normals(Q) == subgroups(Q) "every subgroup of Q₈ is normal"
check abelian(Q) == false "though Q₈ is not abelian"
```

::: exercise {#turncosets title="Cosets of the turns"}
How many cosets does $\langle r \rangle$ have in `D(5)`? Store the number as `nc`.
:::

```th {answer=turncosets}
nc = ???
```

```th {check=turncosets hide=code}
check nc == index(D(5), subgroup(D(5), r)) "the number of cosets of ⟨r⟩ in D₅"
```

::: hint
How many elements does $\langle r \rangle$ have, and how many does `D(5)` have?
:::

::: solution
$\langle r \rangle$ has the 5 turns and `D(5)` has 10 symmetries, so there are
$10 / 5 = 2$ cosets: the turns, and the flips.

```th
nc = 2
```
:::

::: exercise {#mirror title="Is a mirror normal?"}
In `D(4)`, is $\langle sr \rangle$ a normal subgroup? ($sr$ is the flip whose mirror line is at
45° to the mirror line of $s$.) Store `true`
or `false` as `sn`.
:::

```th {answer=mirror}
sn = ???
```

```th {check=mirror hide=code}
check sn == normal(subgroup(D4, s*r)) "whether ⟨sr⟩ is normal in D₄"
```

::: hint
Conjugate the flip by a quarter turn: $r (sr) r^{-1}$. Is the result $e$ or $sr$?
:::

::: solution
$r (sr) r^{-1} = (rs) r r^{-1} = s r^3$, using $rs = sr^3$. That's the flip in the mirror line
at right angles to that of $sr$, and it is not in $\langle sr \rangle = \{e, sr\}$. So
the subgroup is not normal. Geometrically: turning the square by 90° swaps those two
mirror lines.

```th
sn = false
```
:::

::: exercise {#z12mod3 title="A quotient of a clock"}
Which group is $\mathbb{Z}_{12} / \langle 3 \rangle$? Store it as `Q3`, e.g. `Q3 = Z(5)`.
:::

```th {answer=z12mod3}
Q3 = ???
```

```th {check=z12mod3 hide=code}
check Q3 == Z12 / subgroup(Z12, 3) "Q3 = Z₁₂ / ⟨3⟩"
```

::: hint
List $\langle 3 \rangle$. How many cosets does it have? Sort $0, \ldots, 11$ by their
remainder modulo 3.
:::

::: solution
$\langle 3 \rangle = \{0, 3, 6, 9\}$ has 4 elements, so there are $12 / 4 = 3$ cosets:
the numbers with remainder 0, 1 and 2 modulo 3. Adding them is adding remainders
modulo 3, so the quotient is $\mathbb{Z}_3$.

```th
Q3 = Z(3)
```
:::

::: exercise {#flipped title="Flipped or not"}
Find a normal subgroup `N2` of `D4` with $D_4 / N_2 \cong \mathbb{Z}_2$, other than
$\langle r \rangle$. Use `subgroup(D4, …)`.
:::

```th {answer=flipped}
N2 = ???
```

```th {check=flipped hide=code}
check normal(N2) "N2 is normal in D₄"
check D4 / N2 == Z(2) "D₄ / N2 = Z₂"
check N2 != Rot "N2 is not ⟨r⟩"
```

::: hint
$D_4 / N_2$ has 2 elements, so $N_2$ has 4. Look at the subgroups with 4 elements in the
lattice of `D4` (lesson 5).
:::

::: hint
Index 2 subgroups are always normal.
:::

::: solution
`D4` has three subgroups of size 4: $\langle r \rangle$, $\langle r^2, s \rangle$ and
$\langle r^2, sr \rangle$. Each has index 2, so each is normal and the quotient has 2
elements, which must be $\mathbb{Z}_2$. Either of the last two works.

```th
N2 = subgroup(D4, r^2, s)
```
:::

::: exercise {#qcentre title="Forgetting the sign"}
The **centre** of a group is the set of elements that commute with everything; it is
always a normal subgroup. In `Q8` the centre is $\{1, -1\}$ (Theorize: `center(Q)`).
Which group is $Q_8 / \{1, -1\}$? Store it as `QZ`.
:::

```th {answer=qcentre}
QZ = ???
```

```th {check=qcentre hide=code}
check order(center(Q)) == 2 "the centre of Q₈ is {1, −1}"
check QZ == Q / center(Q) "QZ = Q₈ / {±1}"
```

::: hint
The quotient has $8 / 2 = 4$ elements: $\{\pm 1\}, \{\pm i\}, \{\pm j\}, \{\pm k\}$. What
is the square of each coset?
:::

::: solution
The cosets are $\{\pm 1\}, \{\pm i\}, \{\pm j\}, \{\pm k\}$. Since $i^2 = j^2 = k^2 = -1$,
every coset squared is $\{\pm 1\}$, the identity of the quotient. A group of order 4 in
which every element has order at most 2 is the Klein four-group.

```th
QZ = V4
```
:::
