---
theorize: 1
---
# Matrices: transformations of the plane

So far vectors have sat still. Now we move them. A **linear map** takes every vector in
the plane to a new vector, in a way that keeps the grid straight. A **matrix** is the
four numbers that tell you exactly which map it is.

## A map you can watch

Here is a map that stretches everything across by a factor of 2 and leaves the up-down
direction alone: $(x, y) \mapsto (2x, y)$.

```th
stretch(x, y) = (2*x, y)
check stretch(3, 4) == (6, 4) "across doubles, up stays"
check stretch(0, 0) == (0, 0) "the origin doesn't move"
```

The same map as a matrix, shown as a picture of what it does to the plane: the grid,
the unit square and the unit circle before and after, and where the two basis arrows
$e_1 = (1, 0)$ and $e_2 = (0, 1)$ land. Use the morph slider in the view to watch the
plane move from where it was to where it goes.

```th
Sx = mat(2, 0; 0, 1)
```

::: view {of="Sx" kind="linear-map" height=360}
:::

## What "linear" means

A map $f$ is **linear** when it respects the two things we can do with vectors:

$$f(u + w) = f(u) + f(w), \qquad f(k u) = k\,f(u).$$

In pictures: grid lines stay straight, parallel and evenly spaced, and the origin stays
put. Rotations, stretches, reflections and shears are linear. Shifting everything one
step to the right is not (the origin moves), and nor is bending the grid.

```th
g(x, y) = (2*x + y, x + 3*y)
check g((1, 2) + (3, -1)) == g(1, 2) + g(3, -1) "g respects adding"
check g(5*(1, 2)) == 5*g(1, 2) "g respects scaling"
```

## The big idea: watch where the basis goes

Every vector is a combination of $e_1$ and $e_2$: $(x, y) = x\,e_1 + y\,e_2$. A linear
map respects combinations, so

$$f(x, y) = x\,f(e_1) + y\,f(e_2).$$

So **once you know where $e_1$ and $e_2$ land, you know the whole map.** For $g$ above:

```th
check g(1, 0) == (2, 1) "e1 lands on (2, 1)"
check g(0, 1) == (1, 3) "e2 lands on (1, 3)"
check g(4, -2) == 4*(2, 1) - 2*(1, 3) "everything else follows"
```

A **matrix** records exactly these two landing spots, written as **columns**:

$$G = \begin{pmatrix} 2 & 1 \\ 1 & 3 \end{pmatrix}
\quad\text{column 1} = g(e_1),\ \text{column 2} = g(e_2).$$

In Theorize a matrix is written row by row, rows separated by `;`. So the matrix of $g$
is `mat(2, 1; 1, 3)`: first row $2, 1$, second row $1, 3$.

## Matrix times vector

To apply a matrix to a vector, write the vector as a **column**, $\binom{x}{y}$, and
take $x$ of the first column plus $y$ of the second:

$$\begin{pmatrix} a & b \\ c & d \end{pmatrix} \begin{pmatrix} x \\ y \end{pmatrix}
= x \begin{pmatrix} a \\ c \end{pmatrix} + y \begin{pmatrix} b \\ d \end{pmatrix}
= \begin{pmatrix} a x + b y \\ c x + d y \end{pmatrix}.$$

Each entry of the answer is a row of the matrix dotted with the vector. In Theorize a
column vector is a matrix with one column, `mat(x; y)`, and the product is `*`.

```th
G = mat(2, 1; 1, 3)
check G * mat(4; -2) == mat(6; -2) "4 of column 1 plus -2 of column 2"
check G * mat(1; 0) == mat(2; 1) "G e1 is the first column"
check G * mat(0; 1) == mat(1; 3) "G e2 is the second column"
```

(A matrix can't multiply a pair like `(4, -2)` directly here; write the column
`mat(4; -2)`.)

::: view {of="G" kind="linear-map" height=360}
:::

## A gallery of maps

**Rotation.** Turning the plane anticlockwise by an angle $\theta$ sends $e_1$ to
$(\cos\theta, \sin\theta)$ and $e_2$ to $(-\sin\theta, \cos\theta)$ (a quarter turn
further round). Those are the columns:

```th
ang = param(0.5, 0, 6.28)
Rot = mat(cos(ang), -sin(ang); sin(ang), cos(ang))
check norm(Rot * mat(3; 4)) ~= 5 "a rotation keeps lengths"
check Rot * mat(1; 0) ~= mat(cos(ang); sin(ang)) "e1 turns by the angle"
```

::: view {of="Rot" kind="linear-map" height=360}
:::

**Shear.** Slide each horizontal line sideways by an amount proportional to its
height: $e_1$ stays, $e_2$ goes to $(s, 1)$. Squares become slanted parallelograms.

```th
sh = param(1, -2, 2)
Shear = mat(1, sh; 0, 1)
check Shear * mat(1; 0) == mat(1; 0) "the x-axis doesn't move"
check Shear * mat(0; 1) == mat(sh; 1) "e2 slides sideways by sh"
```

::: view {of="Shear" kind="linear-map" height=360}
:::

**Reflection** in the line $y = x$ swaps the axes, and **projection** onto the $x$-axis
flattens the whole plane onto a line:

```th
Swap = mat(0, 1; 1, 0)
Flat = mat(1, 0; 0, 0)
check Swap * mat(3; 4) == mat(4; 3) "reflection in y = x swaps the components"
check Flat * mat(3; 4) == mat(3; 0) "projection forgets the height"
check rank(Flat) == 1 "the projection squashes the plane onto a line"
```

The **rank** of a matrix is the dimension of what comes out: 2 if the image is the
whole plane, 1 if it is a line.

## Exercises

::: exercise {#apply title="Apply a matrix"}
Let $A = \begin{pmatrix} 2 & -1 \\ 1 & 3 \end{pmatrix}$. Compute $A \binom{4}{1}$ and
store the answer as a column vector `Ax` (written `mat(… ; …)`).
:::

```th {answer=apply}
Ax = ???
```

```th {check=apply hide=code}
check Ax == mat(7; 7) "Ax = A times (4, 1)"
```

::: hint
Take 4 of the first column $(2, 1)$ plus 1 of the second column $(-1, 3)$.
:::

::: hint
Or row by row: $2 \cdot 4 + (-1) \cdot 1$, then $1 \cdot 4 + 3 \cdot 1$.
:::

::: solution
$4 \binom{2}{1} + 1 \binom{-1}{3} = \binom{8 - 1}{4 + 3} = \binom{7}{7}$.

```th
Ax = mat(2, -1; 1, 3) * mat(4; 1)
```
:::

::: exercise {#mirror title="A mirror"}
Write the matrix of the reflection in the $x$-axis (up becomes down, across stays) and
store it as `Mx`.
:::

```th {answer=mirror}
Mx = ???
```

```th {check=mirror hide=code}
check Mx * mat(1; 0) == mat(1; 0) "e1 stays where it is"
check Mx * mat(0; 1) == mat(0; -1) "e2 flips to point down"
```

::: hint
Where do $e_1$ and $e_2$ go? Those are the columns.
:::

::: solution
$e_1 = (1, 0)$ lies on the mirror and stays. $e_2 = (0, 1)$ flips to $(0, -1)$. So the
columns are $\binom10$ and $\binom{0}{-1}$.

```th
Mx = mat(1, 0; 0, -1)
```
:::

::: exercise {#build title="Build a matrix from its columns"}
Find the matrix of the linear map that sends $e_1$ to $(3, -1)$ and $e_2$ to $(2, 5)$.
Store it as `B`. Open a **linear-map** view on it (or look at the unit square in your
head): what happens to the square?
:::

```th {answer=build}
B = ???
```

```th {check=build hide=code}
check B * mat(1; 0) == mat(3; -1) "B sends e1 to (3, -1)"
check B * mat(0; 1) == mat(2; 5) "B sends e2 to (2, 5)"
```

::: hint
The first column is where $e_1$ goes; the second column is where $e_2$ goes. Then write
the matrix row by row.
:::

::: solution
The columns are $\binom{3}{-1}$ and $\binom{2}{5}$, so the rows are $3, 2$ and $-1, 5$.
The unit square becomes the parallelogram with sides $(3, -1)$ and $(2, 5)$.

```th
B = mat(3, 2; -1, 5)
```
:::

::: exercise {#quarter title="A quarter turn"}
Write the matrix that rotates the plane a quarter turn ($90°$) anticlockwise and store
it as `Q`. Use only whole numbers.
:::

```th {answer=quarter}
Q = ???
```

```th {check=quarter hide=code}
check Q * mat(1; 0) == mat(0; 1) "e1 turns to point up"
check Q * mat(0; 1) == mat(-1; 0) "e2 turns to point left"
```

::: hint
After a quarter turn anticlockwise, $e_1$ (pointing right) points up, and $e_2$ (pointing
up) points left.
:::

::: hint
Or put $\theta = \pi/2$ in the rotation matrix: $\cos = 0$, $\sin = 1$.
:::

::: solution
$e_1 \mapsto (0, 1)$ and $e_2 \mapsto (-1, 0)$, so

$$Q = \begin{pmatrix} 0 & -1 \\ 1 & 0 \end{pmatrix}.$$

```th
Q = mat(0, -1; 1, 0)
```
:::

::: exercise {#deduce title="Detective work"}
A linear map $f$ sends $(1, 1)$ to $(3, 1)$ and $(1, -1)$ to $(1, -1)$. We are not told
where $e_1$ and $e_2$ go. Find the matrix of $f$ anyway and store it as `F`.
:::

```th {answer=deduce}
F = ???
```

```th {check=deduce hide=code}
check F * mat(1; 1) == mat(3; 1) "F sends (1, 1) to (3, 1)"
check F * mat(1; -1) == mat(1; -1) "F sends (1, -1) to (1, -1)"
```

::: hint
Write $e_1$ as a combination of $(1, 1)$ and $(1, -1)$: $e_1 = \tfrac12 (1, 1) +
\tfrac12 (1, -1)$. What is $e_2$?
:::

::: hint
Linearity: $f(e_1) = \tfrac12 f(1, 1) + \tfrac12 f(1, -1)$.
:::

::: solution
$e_1 = \tfrac12 (1, 1) + \tfrac12 (1, -1)$ and $e_2 = \tfrac12 (1, 1) - \tfrac12 (1, -1)$.
Because $f$ is linear,

$$f(e_1) = \tfrac12 (3, 1) + \tfrac12 (1, -1) = (2, 0), \qquad
f(e_2) = \tfrac12 (3, 1) - \tfrac12 (1, -1) = (1, 1).$$

Those are the columns, so $F = \begin{pmatrix} 2 & 1 \\ 0 & 1 \end{pmatrix}$. Knowing
where *any* basis goes determines a linear map, not only the standard basis.

```th
F = mat(2, 1; 0, 1)
```
:::
