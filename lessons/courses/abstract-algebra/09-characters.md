---
theorize: 1
---
# A first look at representations and characters

We started with symmetries you can see: moving a square in the plane. Moving the plane is
something matrices do. Writing a group's elements as matrices, a **representation**,
turns group theory into linear algebra, and the traces of those matrices, the
**characters**, carry a surprising amount of information in a small table.

This lesson is a preview. It uses $2 \times 2$ matrices; if they are new, read
"matrix × vector" as "where the map sends that arrow".

## The square, as matrices

The quarter turn $r$ moves the point $(x, y)$ to $(-y, x)$, and the flip $s$ in the
horizontal axis moves it to $(x, -y)$. As matrices:

$$R = \begin{pmatrix} 0 & -1 \\ 1 & 0 \end{pmatrix}, \qquad
F = \begin{pmatrix} 1 & 0 \\ 0 & -1 \end{pmatrix}.$$

```th
R = mat(0, -1; 1, 0)
F = mat(1, 0; 0, -1)
```

The view shows what $R$ does to the plane: the grid turns by a quarter. (Open `F` the same
way to see the flip.)

::: view {of="R" kind="linear-map" height=320}
:::

These matrices obey the same rules as $r$ and $s$ in `D(4)`: $r^4 = e$, $s^2 = e$ and
$rs = sr^3$.

```th
check R^4 == I(2) "R⁴ = I, like r⁴ = e"
check F^2 == I(2) "F² = I, like s² = e"
check R*F == F*R^3 "RF = FR³, like rs = sr³"
check R^2 != I(2) "R has order exactly 4"
```

So sending $r \mapsto R$, $s \mapsto F$ (and so $sr^k \mapsto F R^k$) is a homomorphism
from `D(4)` to the invertible $2 \times 2$ matrices. That is a **representation** of
dimension 2.

## Characters

The **trace** of a matrix is the sum of its diagonal entries. The **character** $\chi$ of
a representation sends each element to the trace of its matrix:

```th
check tr(I(2)) == 2 "χ(e) = 2, the dimension"
check tr(R) == 0 "χ(r) = 0"
check tr(R^2) == -2 "χ(r²) = −2: the half turn is −I"
check tr(F) == 0 "χ(s) = 0"
check tr(F*R) == 0 "χ(sr) = 0"
```

Traces don't change when you conjugate, $\operatorname{tr}(A B A^{-1}) =
\operatorname{tr}(B)$, so a character is constant on each **conjugacy class**: the sets
$\{g x g^{-1} : g \in G\}$. `D(4)` has 5 classes: $\{e\}$, $\{r^2\}$, $\{r, r^3\}$,
$\{s, sr^2\}$, $\{sr, sr^3\}$.

```th
D4 = D(4)
check classes(D4) == 5 "D₄ has 5 conjugacy classes"
check tr(R^3) == tr(R) "r and r³ are in the same class"
check tr(F*R^2) == tr(F) "s and sr² are in the same class"
```

## The character table

Some representations can't be split into smaller ones; they are **irreducible**. Every
representation is built from irreducible ones, and two facts make them easy to list:

1. The number of irreducible characters equals the number of conjugacy classes.
2. The squares of their dimensions add up to the order of the group:
   $\sum \chi(e)^2 = |G|$.

For `D(4)`: 5 classes, so 5 irreducible characters, with $1^2 + 1^2 + 1^2 + 1^2 + 2^2 = 8$.
Our $R, F$ representation is the one of dimension 2. Here is the whole table: one row per
irreducible character, one column per class. Click a row or a column for its facts.

::: view {of="D4" kind="character-table" height=320}
:::

```th
check 1^2 + 1^2 + 1^2 + 1^2 + 2^2 == order(D4) "the dimensions of D₄'s irreducibles"
```

The table of `Q8` is **the same**, though `Q8` and `D(4)` are different groups (lesson 7).
The table is a powerful summary, but not the whole story.

```th
Q = Q8
check classes(Q) == classes(D4) "Q₈ also has 5 classes"
```

::: view {of="Q" kind="character-table" height=320}
:::

For an abelian group, every class is a single element, so there are $|G|$ irreducible
characters, all of dimension 1. For $\mathbb{Z}_n$ they are the $n$-th roots of unity.

```th
Z6 = Z(6)
check classes(Z6) == 6 "Z₆ has 6 classes, so 6 characters of dimension 1"
```

::: view {of="Z6" kind="character-table" height=320}
:::

::: exercise {#irr4 title="How many characters?"}
How many irreducible characters does $S_4$ have? Store the number as `irr4`. (Hint: you
know how to count conjugacy classes.)
:::

```th {answer=irr4}
irr4 = ???
```

```th {check=irr4 hide=code}
check irr4 == classes(S(4)) "the number of irreducible characters of S₄"
```

::: hint
In $S_n$, two permutations are conjugate exactly when they have the same cycle shape. List
the cycle shapes of $S_4$.
:::

::: solution
The cycle shapes in $S_4$ are: $e$; a swap $(1\ 2)$; two swaps $(1\ 2)(3\ 4)$; a 3-cycle
$(1\ 2\ 3)$; a 4-cycle $(1\ 2\ 3\ 4)$. That's 5 classes, so 5 irreducible characters.

```th
irr4 = 5
```
:::

::: exercise {#s3deg title="The dimensions for S₃"}
$S_3$ has 3 conjugacy classes, and two of its irreducible characters have dimension 1
(the trivial one, and the sign). What is the dimension of the third? Store it as `deg3`.
:::

```th {answer=s3deg}
deg3 = ???
```

```th {check=s3deg hide=code}
check 1^2 + 1^2 + deg3^2 == order(S(3)) "1² + 1² + deg² = |S₃|"
check deg3 > 0 "deg3 is a dimension"
```

::: hint
$1 + 1 + \text{deg}^2 = 6$.
:::

::: solution
$\text{deg}^2 = 6 - 2 = 4$, so $\text{deg} = 2$. It is the triangle's symmetries acting
on the plane, just as $R$ and $F$ do for the square.

```th
deg3 = 2
```
:::

::: exercise {#half title="The half turn"}
In the representation above, what is the character of the half turn, $\chi(r^2)$? Store
it as `chi2`.
:::

```th {answer=half}
chi2 = ???
```

```th {check=half hide=code}
check chi2 ~= tr(R^2) "χ(r²) = tr(R²)"
```

::: hint
Turning by 180° sends $(x, y)$ to $(-x, -y)$. What matrix is that?
:::

::: solution
$R^2 = \begin{pmatrix} -1 & 0 \\ 0 & -1 \end{pmatrix}$, whose trace is $-1 + (-1) = -2$.

```th
chi2 = -2
```
:::

::: exercise {#s4last title="The last dimension"}
$S_4$ has irreducible characters of dimensions $1, 1, 2, 3$ and one more, $d$. Find $d$ and store it as `dlast`.
:::

```th {answer=s4last}
dlast = ???
```

```th {check=s4last hide=code}
check 1^2 + 1^2 + 2^2 + 3^2 + dlast^2 == order(S(4)) "the squares of the dimensions add up to |S₄|"
check dlast > 0 "dlast is a dimension"
```

::: hint
$1 + 1 + 4 + 9 + d^2 = 24$.
:::

::: solution
$d^2 = 24 - 15 = 9$, so $d = 3$. The two 3-dimensional ones are the symmetries of a cube
that turn it (which form $S_4$) acting on space, and that representation times the sign.
Open the character table view on `S(4)` to see all five.

```th
dlast = 3
```
:::
