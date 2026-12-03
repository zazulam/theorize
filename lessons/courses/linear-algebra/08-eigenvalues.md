---
theorize: 1
---
# Eigenvalues and eigenvectors: the directions a map keeps

Most vectors get knocked off their line by a linear map: they are turned as well as
stretched. But many maps have a few special directions that are only **stretched**.
Those directions, and the stretch factors, tell you more about a map than its four
entries do.

## Watching for special directions

Take $A = \begin{pmatrix} 2 & 1 \\ 1 & 2 \end{pmatrix}$ and try a few vectors:

```th
A = mat(2, 1; 1, 2)
check A * mat(1; 0) == mat(2; 1) "(1, 0) is knocked off its line"
check A * mat(1; 1) == mat(3; 3) "(1, 1) stays on its line, 3 times as long"
check A * mat(1; -1) == mat(1; -1) "(1, -1) doesn't move at all"
```

Open the view and switch it to **Both**: next to the grid it draws the two special
lines, along $(1, 1)$ and $(1, -1)$. Use the morph slider and watch vectors on those
lines slide along them while everything else turns.

::: view {of="A" kind="linear-map" height=380}
mode: Both
:::

## Hunting them with a picture

Send the unit vector at angle $s$ through $A$ and measure how much the image turns
away from it, using lesson 3's "on one line" expression $u_1 w_2 - u_2 w_1$: zero
exactly when the image lies on the same line.

```th
para(u1, u2, w1, w2) = u1*w2 - u2*w1
turn(s) = para(cos(s), sin(s), 2*cos(s) + sin(s), cos(s) + 2*sin(s))
check turn(pi/4) ~= 0 "no turning along (1, 1), at 45°"
check turn(3*pi/4) ~= 0 "no turning along (-1, 1), at 135°"
check turn(0) ~= 1 "(1, 0) is turned"
```

::: view {of="turn" kind="plot" height=260}
camera: { cx: 3.14, cy: 0, span: 7, yspan: 3 }
:::

The curve crosses zero four times between $0$ and $2\pi$: two lines, each hit once
pointing one way and once pointing the other.

## The definition

A nonzero vector $v$ is an **eigenvector** of $A$, with **eigenvalue** $\lambda$, when

$$A v = \lambda v.$$

The eigenvalue is the stretch factor along that line: $\lambda = 3$ for $(1, 1)$ and
$\lambda = 1$ for $(1, -1)$ above. A negative $\lambda$ means the arrow flips round but
stays on its line; $\lambda = 0$ means it is crushed to the origin. Any multiple of an
eigenvector is again one: it is the **line** that matters.

```th
check A * mat(5; 5) == 3 * mat(5; 5) "a multiple of an eigenvector is one too"
```

## Finding eigenvalues without guessing

$Av = \lambda v$ is the same as $(A - \lambda I)v = 0$. A nonzero $v$ being sent to zero
means $A - \lambda I$ crushes the plane, which (lesson 7) happens exactly when its
determinant is zero:

$$\det(A - \lambda I) = 0.$$

For $\begin{pmatrix} a & b \\ c & d \end{pmatrix}$ this is the quadratic
$(a - \lambda)(d - \lambda) - bc = 0$, or

$$\lambda^2 - (a + d)\lambda + (ad - bc) = 0.$$

The number $a + d$ is the **trace** (the sum of the diagonal). For our $A$:
$\lambda^2 - 4\lambda + 3 = (\lambda - 1)(\lambda - 3) = 0$.

```th
check det(A - 3*I(2)) == 0 "λ = 3 makes A - λI crush the plane"
check det(A - 1*I(2)) == 0 "and so does λ = 1"
check det(A - 2*I(2)) == -1 "but λ = 2 does not: the determinant is not zero"
check eig(A) == (3, 1) "Theorize lists the eigenvalues, largest first"
```

Comparing with $(\lambda - \lambda_1)(\lambda - \lambda_2)$ gives two handy checks: the
eigenvalues **add up to the trace** and **multiply to the determinant**.

```th
check tr(A) == 3 + 1 "trace = sum of the eigenvalues"
check det(A) == 3 * 1 "determinant = product of the eigenvalues"
```

**Then the eigenvectors.** For $\lambda = 3$:
$A - 3I = \begin{pmatrix} -1 & 1 \\ 1 & -1 \end{pmatrix}$. Its first row says
$-x + y = 0$, so $y = x$: the line through $(1, 1)$.

```th
check (A - 3*I(2)) * mat(1; 1) == mat(0; 0) "(1, 1) solves (A - 3I)v = 0"
```

## Maps with no special directions

A rotation turns **every** vector (unless it is a half or full turn), so it has no real
eigenvectors. The quadratic has no real roots; its roots are complex numbers. The
**spectrum** view plots the eigenvalues in the complex plane. Move the angle and watch
the pair travel round the unit circle. (Click an eigenvalue in the view to see its eigenvector,
which has complex entries.)

```th
ang = param(0.8, 0, 3.14)
Rot = mat(cos(ang), -sin(ang); sin(ang), cos(ang))
check eig(mat(0, -1; 1, 0)) == (i, -i) "a quarter turn has eigenvalues ±i"
check tr(Rot) ~= 2*cos(ang) "the pair is cos(ang) ± i sin(ang)"
```

::: view {of="Rot" kind="spectrum" height=300}
:::

A shear has only **one** special line (the $x$-axis), with eigenvalue 1 counted twice:

```th
check eig(mat(1, 1; 0, 1)) == (1, 1) "a shear: eigenvalue 1, twice"
```

## Why care: doing a map many times

Along an eigenvector, applying $A$ $n$ times just multiplies by $\lambda^n$, with no
matrix multiplication at all. And any vector can be split into eigenvector pieces that
each behave this simply. For example $(2, 0) = (1, 1) + (1, -1)$, so

$$A^n \binom{2}{0} = 3^n \binom{1}{1} + 1^n \binom{1}{-1}.$$

```th
check A^5 * mat(2; 0) == 3^5 * mat(1; 1) + mat(1; -1) "five steps, worked out by eigenvectors"
```

As $n$ grows, the $3^n$ piece swamps the other: repeated maps line everything up with
the eigenvector of the largest eigenvalue. That fact runs Google's PageRank, population
models and the stability of numerical methods.

## Exercises

::: exercise {#check-ev title="Is it an eigenvector?"}
Let $E = \begin{pmatrix} 3 & 1 \\ 2 & 2 \end{pmatrix}$. The vector $(1, -2)$ is an
eigenvector of $E$. Find its eigenvalue and store it as `lam1`.
:::

```th {answer=check-ev}
lam1 = ???
```

```th {check=check-ev hide=code}
check mat(3, 1; 2, 2) * mat(1; -2) == lam1 * mat(1; -2) "E (1, -2) = lam1 (1, -2)"
```

::: hint
Compute $E \binom{1}{-2}$ and compare it with $\binom{1}{-2}$.
:::

::: solution
$E \binom{1}{-2} = \binom{3 - 2}{2 - 4} = \binom{1}{-2}$: the vector doesn't move, so
$\lambda = 1$.

```th
lam1 = 1
```
:::

::: exercise {#charpoly title="Eigenvalues from the quadratic"}
Find both eigenvalues of $M = \begin{pmatrix} 4 & 1 \\ 2 & 3 \end{pmatrix}$ by hand.
Store the larger as `lbig` and the smaller as `lsmall`.
:::

```th {answer=charpoly}
lbig = ???
lsmall = ???
```

```th {check=charpoly hide=code}
check lbig ~= 5 "lbig is the larger eigenvalue"
check lsmall ~= 2 "lsmall is the smaller eigenvalue"
```

::: hint
The trace is $4 + 3 = 7$ and the determinant is $12 - 2 = 10$.
:::

::: hint
Solve $\lambda^2 - 7\lambda + 10 = 0$. Which two numbers add to 7 and multiply to 10?
:::

::: solution
$\lambda^2 - 7\lambda + 10 = (\lambda - 5)(\lambda - 2)$, so the eigenvalues are 5 and 2.
Check: $5 + 2 = 7$ is the trace and $5 \cdot 2 = 10$ is the determinant.

```th
lbig = 5
lsmall = 2
```
:::

::: exercise {#eigvec title="Find an eigenvector"}
Find an eigenvector of $M = \begin{pmatrix} 4 & 1 \\ 2 & 3 \end{pmatrix}$ for the
eigenvalue $5$. Store it as a column `ev`. Any nonzero multiple is fine.
:::

```th {answer=eigvec}
ev = ???
```

```th {check=eigvec hide=code}
check mat(4, 1; 2, 3) * ev ~= 5 * ev "M ev = 5 ev"
check norm(ev) > 0.000001 "ev is not the zero vector"
```

::: hint
Solve $(M - 5I)v = 0$, with $M - 5I = \begin{pmatrix} -1 & 1 \\ 2 & -2 \end{pmatrix}$.
:::

::: hint
The first row says $-x + y = 0$.
:::

::: solution
$M - 5I = \begin{pmatrix} -1 & 1 \\ 2 & -2 \end{pmatrix}$. Both rows say $y = x$ (the
second is $-2$ times the first, as it must be, since the determinant is zero). So
$(1, 1)$ works: $M \binom11 = \binom55$.

```th
ev = mat(1; 1)
```
:::

::: exercise {#triangular title="Triangular matrices"}
Find the eigenvalues of $\begin{pmatrix} 2 & 7 \\ 0 & -3 \end{pmatrix}$ without a
calculator. Store the larger as `tl1` and the smaller as `tl2`. What is the pattern for
triangular matrices, and why?
:::

```th {answer=triangular}
tl1 = ???
tl2 = ???
```

```th {check=triangular hide=code}
check (tl1, tl2) ~= eig(mat(2, 7; 0, -3)) "tl1 and tl2 are the eigenvalues, larger first"
```

::: hint
Write out $\det(A - \lambda I)$. The zero in the corner kills the $bc$ term.
:::

::: solution
$\det \begin{pmatrix} 2 - \lambda & 7 \\ 0 & -3 - \lambda \end{pmatrix} =
(2 - \lambda)(-3 - \lambda)$, which is zero for $\lambda = 2$ and $\lambda = -3$. For a
triangular matrix the determinant is the product of the diagonal, so the eigenvalues
are the **diagonal entries**.

```th
tl1 = 2
tl2 = -3
```
:::

::: exercise {#powers title="Ten steps at once"}
Compute $A^{10} \binom{2}{0}$ for $A = \begin{pmatrix} 2 & 1 \\ 1 & 2 \end{pmatrix}$
(the lesson's matrix) **using its eigenvectors**, not by multiplying ten times. Store
the answer as a column `p10`. Which direction does it point in, nearly?
:::

```th {answer=powers}
p10 = ???
```

```th {check=powers hide=code}
check p10 == A^10 * mat(2; 0) "p10 is A^10 applied to (2, 0)"
```

::: hint
$(2, 0) = (1, 1) + (1, -1)$, and these are eigenvectors with eigenvalues 3 and 1.
:::

::: hint
Each piece is multiplied by its eigenvalue ten times: $3^{10}$ and $1^{10}$.
:::

::: solution
$A^{10} \binom20 = 3^{10} \binom11 + 1^{10} \binom{1}{-1} = \binom{59049 + 1}{59049 - 1}
= \binom{59050}{59048}$. That points almost exactly along $(1, 1)$, the eigenvector with
the larger eigenvalue.

```th
p10 = 3^10 * mat(1; 1) + mat(1; -1)
```
:::
