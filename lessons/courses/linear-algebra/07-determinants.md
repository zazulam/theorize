---
theorize: 1
---
# Determinants: how much a map scales area

A linear map stretches some directions and squashes others. Yet one number tells you how
much it changes **areas**, and whether it **flips** the plane over. That number is the
determinant.

## The unit square and its image

The unit square has sides $e_1$ and $e_2$ and area 1. A matrix sends those sides to its
two columns, so the square becomes the **parallelogram** spanned by the columns.

Take $A = \begin{pmatrix} 3 & 1 \\ 0 & 2 \end{pmatrix}$. The square becomes a
parallelogram with base 3 (along the $x$-axis) and height 2, so its area is
$3 \times 2 = 6$.

```th
A = mat(3, 1; 0, 2)
check det(A) == 6 "the image of the unit square has area 6"
```

::: view {of="A" kind="linear-map" height=360}
:::

Because the map keeps grid lines parallel and evenly spaced, **every** little grid
square becomes the same parallelogram. So every shape, not just the square, has its
area multiplied by the same factor. A disc of area $\pi$ becomes an ellipse of area
$6\pi$.

## The formula

For $\begin{pmatrix} a & b \\ c & d \end{pmatrix}$ the area of the parallelogram comes
out as

$$\det \begin{pmatrix} a & b \\ c & d \end{pmatrix} = ad - bc.$$

You have met this expression twice already: as the "on one line" test in lesson 3 and
in the inverse formula of lesson 6. Now it has a meaning.

```th
check det(mat(2, 1; 1, 3)) == 2*3 - 1*1 "ad - bc"
check |mat(2, 1; 1, 3)| == 5 "|A| is another way to write det(A)"
```

Shears slide the square sideways without changing its base or height, so they keep
area. Move the slider: the parallelogram leans, but its determinant stays 1.

```th
sh = param(1, -3, 3)
Shear = mat(1, sh; 0, 1)
check det(Shear) == 1 "a shear keeps every area"
```

::: view {of="Shear" kind="linear-map" height=320}
:::

## The sign: flipping the plane over

The determinant can be negative. A negative determinant means the map **flips** the
plane, like turning a page over: going from $e_1$ to $e_2$ was anticlockwise, and after
the map it is clockwise. The area scales by $|\det A|$.

```th
check det(mat(0, 1; 1, 0)) == -1 "a reflection flips, and keeps areas"
th_turn = param(0.7, 0, 6.28)
check det(mat(cos(th_turn), -sin(th_turn); sin(th_turn), cos(th_turn))) ~= 1 "a rotation neither flips nor changes area"
```

## Zero: the plane is crushed

When $\det A = 0$ the parallelogram has no area: the columns lie on one line, and the
whole plane is crushed onto that line (or onto the origin). These are exactly the
matrices with no inverse. Slide `k` to 6 and watch the parallelogram collapse.

```th
k = param(4, 0, 8)
Squash = mat(2, k; 1, 3)
check det(Squash) ~= 6 - k "the area is 6 - k"
```

::: view {of="Squash" kind="linear-map" height=320}
:::

## Determinants multiply

Doing $B$ and then $A$ scales areas first by $\det B$ and then by $\det A$. So

$$\det(AB) = \det A \cdot \det B.$$

That one picture gives a handful of facts for free:

```th
B = mat(1, 4; -1, 2)
check det(A * B) == det(A) * det(B) "scale by det B, then by det A"
check det(inv(A)) ~= 1/det(A) "undoing A shrinks areas back"
check det(2*A) == 4*det(A) "doubling both sides of the square quadruples its area"
```

## In space: volume

A $3 \times 3$ matrix sends the unit cube to a slanted box (a parallelepiped) spanned
by its columns, and its determinant is the box's signed **volume**. When the matrix is
**triangular** (zeros below the diagonal), the determinant is just the product of the
diagonal entries, for the same reason as $3 \times 2$ above: base times height.

```th
C3 = mat(2, 1, 5; 0, 3, 7; 0, 0, 4)
check det(C3) == 2*3*4 "triangular: multiply the diagonal"
check det(mat(1, 2, 3; 4, 5, 6; 7, 8, 9)) ~= 0 "the columns lie in one plane: no volume"
```

::: view {of="C3" kind="linear-map" height=360}
:::

## Exercises

::: exercise {#det2 title="A determinant"}
Compute $\det \begin{pmatrix} 4 & 1 \\ 2 & 3 \end{pmatrix}$ by hand and store it as
`d1`.
:::

```th {answer=det2}
d1 = ???
```

```th {check=det2 hide=code}
check d1 == det(mat(4, 1; 2, 3)) "d1 is the determinant"
```

::: hint
$ad - bc$ with $a = 4$, $b = 1$, $c = 2$, $d = 3$.
:::

::: solution
$4 \cdot 3 - 1 \cdot 2 = 12 - 2 = 10$. The map multiplies every area by 10 and doesn't
flip.

```th
d1 = 10
```
:::

::: exercise {#para title="Area of a parallelogram"}
Find the area of the parallelogram with sides $(3, 1)$ and $(1, 4)$ and store it as
`area1`.
:::

```th {answer=para}
area1 = ???
```

```th {check=para hide=code}
check area1 == 11 "area1 is the area of the parallelogram"
```

::: hint
Put the two sides in as the columns of a matrix.
:::

::: solution
The matrix with columns $(3, 1)$ and $(1, 4)$ is
$\begin{pmatrix} 3 & 1 \\ 1 & 4 \end{pmatrix}$, with determinant $12 - 1 = 11$. The
area is the absolute value, 11.

```th
area1 = abs(det(mat(3, 1; 1, 4)))
```
:::

::: exercise {#triangle title="Area of a triangle"}
Find the area of the triangle with corners $(1, 1)$, $(4, 2)$ and $(2, 5)$. Store it
as `tri`.
:::

```th {answer=triangle}
tri = ???
```

```th {check=triangle hide=code}
check tri ~= 5.5 "tri is the area of the triangle"
```

::: hint
The two edges leaving the corner $(1, 1)$ are $(4, 2) - (1, 1)$ and $(2, 5) - (1, 1)$.
:::

::: hint
A triangle is half of the parallelogram on two of its edges.
:::

::: solution
The edges from $(1, 1)$ are $(3, 1)$ and $(1, 4)$: the parallelogram of the previous
exercise, with area 11. The triangle is half of it: $5.5$.

```th
tri = 0.5*abs(det(mat(3, 1; 1, 4)))
```
:::

::: exercise {#scale3 title="Scaling a whole matrix"}
A $2 \times 2$ matrix $M$ has $\det M = 5$. What is $\det(3M)$? Store it as `d3M`.
Explain it with a picture before you compute anything.
:::

```th {answer=scale3}
d3M = ???
```

```th {check=scale3 hide=code}
check d3M == 45 "d3M is det(3M)"
```

::: hint
$3M$ is "do $M$, then multiply everything by 3". What does multiplying by 3 do to the
area of a square?
:::

::: solution
Multiplying every vector by 3 makes both sides of each square 3 times as long, so areas
grow by $3 \times 3 = 9$. So $\det(3M) = 9 \cdot 5 = 45$, not 15. (In space it would be
$3^3 = 27$ times.) A check with a matrix of determinant 5:

```th
d3M = det(3*mat(5, 0; 0, 1))
```
:::

::: exercise {#volume title="A box in space"}
Find the volume of the box spanned by $(1, 0, 0)$, $(1, 2, 0)$ and $(1, 1, 3)$, and
store it as `vol`. Why is no expansion formula needed here?
:::

```th {answer=volume}
vol = ???
```

```th {check=volume hide=code}
check vol ~= 6 "vol is the volume of the box"
```

::: hint
Put the three vectors in as the columns of a $3 \times 3$ matrix. Where are the zeros?
:::

::: solution
With the vectors as columns,
$\begin{pmatrix} 1 & 1 & 1 \\ 0 & 2 & 1 \\ 0 & 0 & 3 \end{pmatrix}$ is triangular, so
the determinant is $1 \cdot 2 \cdot 3 = 6$. Geometrically: the base in the $xy$-plane
is a parallelogram of area $1 \cdot 2$, and the third vector rises to height 3.

```th
vol = det(mat(1, 1, 1; 0, 2, 1; 0, 0, 3))
```
:::
