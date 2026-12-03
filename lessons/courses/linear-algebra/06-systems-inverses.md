---
theorize: 1
---
# Systems of equations and inverse matrices

"Find $x$ and $y$ with $x + 2y = 5$ and $3x - y = 1$" is the oldest problem in linear
algebra. This lesson looks at it three ways: as two lines crossing, as a recipe of
columns, and as running a matrix backwards.

## Two lines crossing

Each equation on its own is a line in the plane: all the points $(x, y)$ that satisfy
it. A solution of both is a point on both lines, where they cross.

The curve below draws both lines through their crossing point. Move `b1` and `b2`, the
right-hand sides: the lines slide without turning, and the crossing moves with them.

```th
b1 = param(5, -10, 10)
b2 = param(1, -10, 10)
# the crossing point (we'll see below where this formula comes from)
xs = (b1 + 2*b2)/7
ys = (3*b1 - b2)/7
ramp(t) = min(max(t, 0), 1)
s1(t) = -2 + 4*ramp(t) - 2*ramp(t - 1)
s2(t) = 2*ramp(t - 2) - 4*ramp(t - 3)
# along line 1 (direction (2, -1)), then along line 2 (direction (1, 3))
lines(t) = (xs + 2*s1(t) + s2(t), ys - s1(t) + 3*s2(t))
check xs + 2*ys ~= b1 "the crossing is on line 1"
check 3*xs - ys ~= b2 "the crossing is on line 2"
```

::: view {of="lines" kind="curve" height=340}
t0: 0
t1: 4
:::

## Elimination by hand

**Worked example.** Solve $x + 2y = 5$ and $3x - y = 1$.

1. Get rid of $x$: take 3 times the first equation away from the second.
   $(3x - y) - 3(x + 2y) = 1 - 15$, which is $-7y = -14$.
2. So $y = 2$.
3. Put it back into the first equation: $x + 4 = 5$, so $x = 1$.
4. Check in both: $1 + 4 = 5$ and $3 - 2 = 1$.

```th
check 1 + 2*2 == 5 "(1, 2) satisfies the first equation"
check 3*1 - 2 == 1 "and the second"
```

## The matrix way of seeing it

Collect the coefficients in a matrix and the unknowns in a column. The two equations
become **one** equation between columns:

$$\begin{pmatrix} 1 & 2 \\ 3 & -1 \end{pmatrix} \begin{pmatrix} x \\ y \end{pmatrix}
= \begin{pmatrix} 5 \\ 1 \end{pmatrix}, \qquad\text{or}\qquad A\mathbf{x} = \mathbf{b}.$$

Read it with lesson 4's eyes: **which vector does the map $A$ send to $\mathbf b$?** Or
with lesson 3's eyes: **which recipe of the columns of $A$ makes $\mathbf b$?**

```th
A = mat(1, 2; 3, -1)
b = mat(5; 1)
check A * mat(1; 2) == b "A sends (1, 2) to b"
check 1*mat(1; 3) + 2*mat(2; -1) == b "1 of column 1 plus 2 of column 2 makes b"
```

::: view {of="A" kind="linear-map" height=340}
:::

## Running a map backwards: the inverse

If a map moves the plane without crushing it, you can undo it. The map that undoes $A$
is its **inverse** $A^{-1}$:

$$A^{-1} A = A A^{-1} = I.$$

With it, solving is one multiplication: from $A\mathbf x = \mathbf b$, apply $A^{-1}$ to
both sides to get $\mathbf x = A^{-1}\mathbf b$.

```th
Ai = inv(A)
check Ai * A == I(2) "the inverse undoes A"
check Ai * b == mat(1; 2) "the inverse finds the solution"
```

For a $2 \times 2$ matrix there is a formula. Swap the diagonal, negate the other two
entries, and divide by $ad - bc$:

$$\begin{pmatrix} a & b \\ c & d \end{pmatrix}^{-1} = \frac{1}{ad - bc}
\begin{pmatrix} d & -b \\ -c & a \end{pmatrix}.$$

For our $A$, $ad - bc = 1 \cdot (-1) - 2 \cdot 3 = -7$. That is where the $7$ in the
crossing-point formula at the top came from.

```th
check Ai ~= (1/(-7)) * mat(-1, -2; -3, 1) "the 2×2 formula"
```

## When there is no inverse

The formula divides by $ad - bc$. When that is $0$ the columns lie on one line (lesson
3's test), the map crushes the whole plane onto that line, and there is no way back:
many points land on the same spot.

```th
Crush = mat(1, 2; 2, 4)
check rank(Crush) == 1 "the plane is crushed onto a line"
check Crush * mat(2; -1) == mat(0; 0) "a nonzero vector is sent to zero"
check Crush * mat(0; 0) == mat(0; 0) "so is zero: two points meet, so no inverse"
```

::: view {of="Crush" kind="linear-map" height=320}
:::

In the line picture the two lines are **parallel**. Then either they never meet (no
solution), or they are the same line (infinitely many solutions).

## Bigger systems

Three equations in three unknowns are three planes in space, and the same algebra
works: a $3 \times 3$ matrix, a column of three, and its inverse when there is one.

```th
A3 = mat(1, 1, 1; 0, 2, 5; 2, 5, -1)
b3 = mat(6; -4; 27)
check inv(A3) * b3 ~= mat(5; 3; -2) "x = 5, y = 3, z = -2"
check A3 * mat(5; 3; -2) == b3 "and it really satisfies all three equations"
```

## Exercises

::: exercise {#solve2 title="Solve a system"}
Solve $x + y = 10$ and $x - y = 2$. Store the solution as a column `sol1 = mat(x; y)`.
:::

```th {answer=solve2}
sol1 = ???
```

```th {check=solve2 hide=code}
check mat(1, 1; 1, -1) * sol1 == mat(10; 2) "sol1 satisfies both equations"
```

::: hint
Add the two equations: the $y$'s cancel.
:::

::: solution
Adding gives $2x = 12$, so $x = 6$, and then $y = 10 - 6 = 4$. Check: $6 - 4 = 2$.

```th
sol1 = mat(6; 4)
```
:::

::: exercise {#inverse2 title="An inverse by the formula"}
Use the $2 \times 2$ formula to find the inverse of
$\begin{pmatrix} 2 & 1 \\ 5 & 3 \end{pmatrix}$, and store it as `Binv`. (Type its
entries; don't use `inv`.)
:::

```th {answer=inverse2}
Binv = ???
```

```th {check=inverse2 hide=code}
check Binv * mat(2, 1; 5, 3) ~= I(2) "Binv undoes the matrix"
```

::: hint
First $ad - bc = 2 \cdot 3 - 1 \cdot 5$.
:::

::: hint
It is $1$, so the inverse is just the swapped-and-negated matrix.
:::

::: solution
$ad - bc = 6 - 5 = 1$, so the inverse is
$\begin{pmatrix} 3 & -1 \\ -5 & 2 \end{pmatrix}$. Check one entry of the product: row 1
times column 1 is $3 \cdot 2 + (-1) \cdot 5 = 1$.

```th
Binv = mat(3, -1; -5, 2)
```
:::

::: exercise {#solve3 title="Three equations"}
Solve

$$2x + y + z = 7, \qquad x + 3y + 2z = 13, \qquad x = 1.$$

Store the solution as a column `sol3 = mat(x; y; z)`. You may use `inv`.
:::

```th {answer=solve3}
sol3 = ???
```

```th {check=solve3 hide=code}
check mat(2, 1, 1; 1, 3, 2; 1, 0, 0) * sol3 ~= mat(7; 13; 1) "sol3 satisfies all three equations"
```

::: hint
Write the coefficient matrix row by row, one row per equation:
`mat(2, 1, 1; 1, 3, 2; 1, 0, 0)`.
:::

::: hint
By hand: $x = 1$ leaves $y + z = 5$ and $3y + 2z = 12$.
:::

::: solution
With the matrix: $\mathbf x = A^{-1}\mathbf b$. By hand: $x = 1$, so $y + z = 5$ and
$3y + 2z = 12$; subtracting twice the first from the second gives $y = 2$, then $z = 3$.

```th
sol3 = inv(mat(2, 1, 1; 1, 3, 2; 1, 0, 0)) * mat(7; 13; 1)
```
:::

::: exercise {#singular title="When does it break?"}
For which number $k$ does $\begin{pmatrix} 2 & k \\ 3 & 6 \end{pmatrix}$ have no
inverse? Store it as `ks`. Then describe what the map does to the plane for that $k$.
:::

```th {answer=singular}
ks = ???
```

```th {check=singular hide=code}
check rank(mat(2, ks; 3, 6)) == 1 "for this ks the matrix crushes the plane"
```

::: hint
There is no inverse exactly when $ad - bc = 0$.
:::

::: solution
$ad - bc = 2 \cdot 6 - 3k = 12 - 3k$, which is zero for $k = 4$. Then the columns
$(2, 3)$ and $(4, 6)$ lie on one line, and the map crushes the whole plane onto that
line, the line through $(2, 3)$.

```th
ks = 4
```
:::

::: exercise {#socks title="Socks and shoes"}
Let $H = \begin{pmatrix} 1 & 1 \\ 0 & 1 \end{pmatrix}$ (a shear) and
$Q = \begin{pmatrix} 0 & -1 \\ 1 & 0 \end{pmatrix}$ (a quarter turn). The map $QH$
shears and then turns. Write its inverse **as a product of `inv(H)` and `inv(Q)`**, in
the right order, and store it as `U`.
:::

```th {answer=socks}
U = ???
```

```th {check=socks hide=code}
check U * mat(0, -1; 1, 0) * mat(1, 1; 0, 1) ~= I(2) "U undoes the shear-then-turn"
```

::: hint
To undo "socks, then shoes" you take off the shoes first.
:::

::: hint
To undo "shear, then turn", first un-turn, then un-shear. The step done first goes on
the right.
:::

::: solution
Undo the last step first: un-turn ($Q^{-1}$), then un-shear ($H^{-1}$). The un-shear is
done second, so it goes on the left: $(QH)^{-1} = H^{-1} Q^{-1}$. The other order,
$Q^{-1} H^{-1}$, is a different matrix and doesn't work.

```th
U = inv(mat(1, 1; 0, 1)) * inv(mat(0, -1; 1, 0))
```
:::
