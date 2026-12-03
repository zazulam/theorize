---
theorize: 1
---
# Matrix multiplication is doing one map after another

Do one linear map, then another. The result is again a linear map (grid lines are still
straight, parallel and evenly spaced), so it has a matrix. That matrix is the **product**
of the two. This lesson is about computing it, and about why the order matters.

## Two steps, one at a time

First shear the plane with $H = \begin{pmatrix} 1 & 1 \\ 0 & 1 \end{pmatrix}$, then
turn it a quarter turn with $Q = \begin{pmatrix} 0 & -1 \\ 1 & 0 \end{pmatrix}$. Follow
the vector $x = (2, 1)$ through both steps:

```th
H = mat(1, 1; 0, 1)
Q = mat(0, -1; 1, 0)
x = mat(2; 1)
hx = H * x
check hx == mat(3; 1) "the shear slides (2, 1) to (3, 1)"
check Q * hx == mat(-1; 3) "the quarter turn takes (3, 1) to (-1, 3)"
```

Because the map that does "first $H$, then $Q$" is linear, it has a matrix, written
$QH$. Note the order: **the map done first is written on the right**, next to the
vector, just as in $Q(Hx)$.

```th
QH = Q * H
check QH * x == Q * (H * x) "one matrix does both steps"
```

::: view {of="QH" kind="linear-map" height=360}
:::

## Computing the product

What are the columns of $QH$? Column 1 is where $e_1$ ends up: first $H e_1$ (the first
column of $H$), then $Q$ of that. So

> **column $j$ of $QH$ is $Q$ times column $j$ of $H$.**

Worked out for our example:

$$Q \binom{1}{0} = \binom{0}{1}, \qquad Q \binom{1}{1} = \binom{-1}{1}, \qquad
\text{so}\quad QH = \begin{pmatrix} 0 & -1 \\ 1 & 1 \end{pmatrix}.$$

```th
check QH == mat(0, -1; 1, 1) "the columns are Q applied to H's columns"
```

There is also an entry-by-entry rule, which is the same computation arranged
differently: **the entry in row $i$, column $j$ of $AB$ is row $i$ of $A$ dotted with
column $j$ of $B$.**

$$\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}
\begin{pmatrix} 5 & 6 \\ 7 & 8 \end{pmatrix}
= \begin{pmatrix} 1\cdot5 + 2\cdot7 & 1\cdot6 + 2\cdot8 \\
3\cdot5 + 4\cdot7 & 3\cdot6 + 4\cdot8 \end{pmatrix}
= \begin{pmatrix} 19 & 22 \\ 43 & 50 \end{pmatrix}.$$

```th
check mat(1, 2; 3, 4) * mat(5, 6; 7, 8) == mat(19, 22; 43, 50) "row times column, four times"
```

## The order matters

Now do the quarter turn first and the shear second: that is $HQ$.

```th
HQ = H * Q
check HQ == mat(1, -1; 1, 0) "turn first, then shear"
check norm(HQ - QH) > 0 "HQ and QH are different maps"
```

::: view {of="HQ" kind="linear-map" height=360}
:::

Compare the two views: the unit square lands in different places. Putting on socks and
then shoes is not the same as shoes and then socks. For matrices, $AB$ and $BA$ are
usually different.

Some pairs do commute. Two rotations, for instance: turning by $\alpha$ and then by
$\beta$ is turning by $\alpha + \beta$, in either order. Move the sliders:

```th
al = param(0.4, 0, 3.14)
be = param(1.1, 0, 3.14)
Ra = mat(cos(al), -sin(al); sin(al), cos(al))
Rb = mat(cos(be), -sin(be); sin(be), cos(be))
Rab = Ra * Rb
check Rab ~= mat(cos(al + be), -sin(al + be); sin(al + be), cos(al + be)) "the angles add"
check Ra * Rb ~= Rb * Ra "rotations commute"
```

::: view {of="Rab" kind="linear-map" height=360}
:::

If you multiply out $R_\alpha R_\beta$ by hand you get
$\cos\alpha\cos\beta - \sin\alpha\sin\beta$ in the corner. Since it must equal
$\cos(\alpha + \beta)$, you have just proved the addition formula for cosine.

## Doing nothing, and doing it again

The **identity** matrix $I$ leaves every vector alone: its columns are $e_1$ and $e_2$.
Multiplying by it changes nothing. Repeating a map $n$ times is the power $A^n$.

```th
check I(2) == mat(1, 0; 0, 1) "the identity's columns are e1 and e2"
check H * I(2) == H "multiplying by I does nothing"
check Q^4 == I(2) "four quarter turns are a full turn"
check H^3 == mat(1, 3; 0, 1) "three shears are one shear three times as far"
```

Brackets don't matter, though order does: $(AB)C = A(BC)$, since both mean "do $C$, then
$B$, then $A$".

```th
check (Q * H) * Q == Q * (H * Q) "brackets don't matter"
```

## Exercises

::: exercise {#product title="Multiply two matrices"}
Compute $\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}
\begin{pmatrix} 0 & 1 \\ 1 & 0 \end{pmatrix}$ and store it as `P1`. Try it by hand
first.
:::

```th {answer=product}
P1 = ???
```

```th {check=product hide=code}
check P1 == mat(2, 1; 4, 3) "P1 is the product"
```

::: hint
Column 1 of the answer is $\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix} \binom{0}{1}$:
that is the second column of the first matrix.
:::

::: solution
The second matrix sends $e_1 \mapsto e_2$ and $e_2 \mapsto e_1$, so the product's
columns are the first matrix's columns swapped:
$\begin{pmatrix} 2 & 1 \\ 4 & 3 \end{pmatrix}$.

```th
P1 = mat(1, 2; 3, 4) * mat(0, 1; 1, 0)
```
:::

::: exercise {#swap-order title="The other order"}
Now compute the product the other way round,
$\begin{pmatrix} 0 & 1 \\ 1 & 0 \end{pmatrix}
\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}$, and store it as `P2`. What did the swap
matrix do this time: to the rows, or to the columns?
:::

```th {answer=swap-order}
P2 = ???
```

```th {check=swap-order hide=code}
check P2 == mat(3, 4; 1, 2) "P2 is the product in the other order"
```

::: hint
Use row times column: row 1 of the swap matrix is $(0, 1)$, which picks out the second
row of the other matrix.
:::

::: solution
Row 1 of the swap matrix, $(0, 1)$, dotted with each column picks the second entry, so
row 1 of the answer is $(3, 4)$; row 2 is $(1, 2)$. Multiplying on the **left** swapped
the **rows**; multiplying on the right (previous exercise) swapped the columns.

```th
P2 = mat(3, 4; 1, 2)
```
:::

::: exercise {#recipe title="Stretch, then turn"}
Find the single matrix that first stretches the plane across by a factor of 3 (up-down
unchanged), and then turns it a quarter turn anticlockwise. Store it as `C`.
:::

```th {answer=recipe}
C = ???
```

```th {check=recipe hide=code}
check C * mat(1; 0) == mat(0; 3) "e1 is stretched to (3, 0) and then turned to (0, 3)"
check C * mat(0; 1) == mat(-1; 0) "e2 is not stretched, only turned"
```

::: hint
The stretch is $\begin{pmatrix} 3 & 0 \\ 0 & 1 \end{pmatrix}$ and the turn is $Q$. The
one done first goes on the right.
:::

::: solution
$C = Q \begin{pmatrix} 3 & 0 \\ 0 & 1 \end{pmatrix} = \begin{pmatrix} 0 & -1 \\ 3 & 0
\end{pmatrix}$. Check on $e_1$: stretched to $(3, 0)$, then turned to $(0, 3)$, which is
the first column. The other order,
$\begin{pmatrix} 0 & -3 \\ 1 & 0 \end{pmatrix}$, stretches after turning and sends
$e_1$ to $(0, 1)$.

```th
C = Q * mat(3, 0; 0, 1)
```
:::

::: exercise {#sixty title="Two turns of thirty degrees"}
Let $R_{30}$ be the rotation by $30° = \pi/6$. Without multiplying, write down the matrix
of $R_{30} R_{30}$ using `cos` and `sin`, and store it as `R60`.
:::

```th {answer=sixty}
R60 = ???
```

```th {check=sixty hide=code}
check R60 ~= mat(cos(pi/6), -sin(pi/6); sin(pi/6), cos(pi/6))^2 "R60 is R30 done twice"
```

::: hint
Turning by $30°$ twice turns by $60°$.
:::

::: solution
Two turns of $30°$ make one turn of $60° = \pi/3$:

$$R_{60} = \begin{pmatrix} \cos 60° & -\sin 60° \\ \sin 60° & \cos 60° \end{pmatrix}
= \begin{pmatrix} 1/2 & -\sqrt3/2 \\ \sqrt3/2 & 1/2 \end{pmatrix}.$$

```th
R60 = mat(cos(pi/3), -sin(pi/3); sin(pi/3), cos(pi/3))
```
:::

::: exercise {#undo title="A map that undoes itself"}
Find a $2 \times 2$ matrix `M2` with $M_2 M_2 = I$ that is **neither** $I$ **nor** $-I$.
Think geometrically first: which maps, done twice, put everything back where it was?
:::

```th {answer=undo}
M2 = ???
```

```th {check=undo hide=code}
check M2 * M2 ~= I(2) "doing M2 twice does nothing"
check norm(M2 - I(2)) > 0.001 "M2 is not the identity"
check norm(M2 + I(2)) > 0.001 "M2 is not minus the identity"
```

::: hint
Look in a mirror, then look at the reflection in a mirror.
:::

::: solution
Any reflection works: reflecting twice in the same mirror puts every point back. For
example the reflection in the line $y = x$, which swaps the components:

```th
M2 = mat(0, 1; 1, 0)
```

The reflection in the $x$-axis, $\begin{pmatrix} 1 & 0 \\ 0 & -1 \end{pmatrix}$, works
too. (So does a half turn, $-I$, but the exercise rules it out.)
:::
