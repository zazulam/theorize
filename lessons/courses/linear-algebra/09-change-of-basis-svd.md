---
theorize: 1
---
# Change of basis and the SVD

A matrix describes a map using the grid of $e_1$ and $e_2$. Choose a better grid and the
same map can look much simpler. This lesson shows how to change grid, why eigenvectors
make the best grid when there are enough of them, and how the **singular value
decomposition** (SVD) gives every matrix a simple form.

## Coordinates in another basis

In lesson 3 we reached $(5, 5)$ with 2 steps of $b_1 = (2, 1)$ and 1 step of
$b_2 = (1, 3)$. So in the basis $b_1, b_2$ the point $(5, 5)$ has **coordinates**
$(2, 1)$: same point, different grid.

Put the basis vectors in as the columns of a matrix $P$. Then $P$ turns new coordinates
into ordinary ones, and $P^{-1}$ turns ordinary ones into new coordinates:

```th
Pb = mat(2, 1; 1, 3)
check Pb * mat(2; 1) == mat(5; 5) "2 of b1 and 1 of b2 is the point (5, 5)"
check inv(Pb) * mat(5; 5) ~= mat(2; 1) "P⁻¹ reads off the new coordinates"
```

::: view {of="Pb" kind="linear-map" height=320}
:::

The view of $P$ shows the new grid: the image of the ordinary grid, with squares that
became parallelograms spanned by $b_1$ and $b_2$.

## The same map in a better basis

To apply a map $A$ to a point given in new coordinates: convert to ordinary coordinates
($P$), apply $A$, convert back ($P^{-1}$). So in the new basis the map's matrix is

$$P^{-1} A P.$$

Now pick the basis cleverly. For $A = \begin{pmatrix} 2 & 1 \\ 1 & 2 \end{pmatrix}$ from
lesson 8, use the eigenvectors $(1, 1)$ and $(1, -1)$:

```th
A = mat(2, 1; 1, 2)
Pe = mat(1, 1; 1, -1)
De = inv(Pe) * A * Pe
check De ~= mat(3, 0; 0, 1) "in the eigenvector basis A just stretches the axes"
check A ~= Pe * De * inv(Pe) "so A = P D P⁻¹"
```

In the eigenvector basis the map is **diagonal**: stretch the first axis by 3, leave the
second alone. This is called **diagonalising** $A$. It explains the trick for powers in
lesson 8: $A^n = P D^n P^{-1}$, and powers of a diagonal matrix are just powers of its
entries.

```th
check A^6 ~= Pe * mat(3^6, 0; 0, 1) * inv(Pe) "powers through the eigenbasis"
```

The catch: not every matrix has enough eigenvectors. A rotation has none (no real
ones), and a shear has only one line. The SVD works for every matrix.

## Every map is turn, stretch, turn

Look at what a matrix does to the **unit circle**: it always becomes an **ellipse**
(possibly squashed flat). An ellipse has a longest axis and a shortest axis, at right
angles. That picture is the whole of the SVD:

1. turn (or reflect) the plane so that two special perpendicular directions line up
   with the axes ($V^{\mathsf T}$),
2. stretch along the axes by $\sigma_1 \ge \sigma_2 \ge 0$ ($\Sigma$),
3. turn (or reflect) the result into place ($U$).

$$A = U\,\Sigma\,V^{\mathsf T}.$$

The stretch factors $\sigma_1, \sigma_2$ are the **singular values**: the half-lengths
of the ellipse's axes.

```th
Ms = mat(3, 0; 4, 5)
check svd(Ms) ~= (sqrt(45), sqrt(5)) "the ellipse's half-axes"
```

::: view {of="Ms" kind="linear-map" height=360}
:::

Where do $\sqrt{45}$ and $\sqrt 5$ come from? $M^{\mathsf T} M$ measures squared
lengths, $|Mv|^2 = v^{\mathsf T} M^{\mathsf T} M v$, and its eigenvalues are the
squared stretch factors:

```th
check eig(transpose(Ms) * Ms) ~= (45, 5) "the squares of the singular values"
check sqrt(45) * sqrt(5) ~= abs(det(Ms)) "the ellipse's area factor is |det|"
```

## The pieces, by hand

The eigenvectors of $M^{\mathsf T} M = \begin{pmatrix} 25 & 20 \\ 20 & 25
\end{pmatrix}$ are $(1, 1)$ and $(1, -1)$: these (made unit length) are the columns of
$V$. The columns of $U$ are where they land, $M v_i / \sigma_i$.

```th
V = (1/sqrt(2)) * mat(1, 1; 1, -1)
Sig = mat(sqrt(45), 0; 0, sqrt(5))
U = (1/sqrt(10)) * mat(1, 3; 3, -1)
check U * Sig * transpose(V) ~= Ms "U Σ Vᵀ rebuilds the matrix"
check transpose(U) * U ~= I(2) "U keeps lengths and angles"
check transpose(V) * V ~= I(2) "and so does V"
```

The native language gives the singular values but not $U$ and $V$; numpy computes the
whole decomposition:

```python 
import numpy as np
M = np.array(Ms, dtype=float)
U_, S_, Vt_ = np.linalg.svd(M)
th.check(np.allclose(U_ @ np.diag(S_) @ Vt_, M), label="numpy's U Σ Vᵀ rebuilds the matrix")
th.check(np.allclose(S_, [np.sqrt(45), np.sqrt(5)]), label="numpy agrees on the singular values")
```

## What the singular values tell you

- $\sigma_1$ is the most the map can stretch any vector: the **norm** of the matrix.
- $\sigma_1 \sigma_2 = |\det A|$: the area factor.
- The number of nonzero $\sigma$'s is the rank: a zero singular value means the ellipse
  is squashed flat.
- If $\sigma_2$ is tiny compared with $\sigma_1$, the map is nearly a squash onto a
  line. Throwing the small singular values away is how images are compressed and how
  principal component analysis finds the main directions in data.

Change the corner entry and watch the singular values (the bars in the **spectrum**
view) and the ellipse. At $q = 15/4$ the matrix crushes the plane and $\sigma_2$ hits 0.

```th
q = param(1, -5, 5)
Mq = mat(3, q; 4, 5)
check abs(det(Mq)) ~= abs(15 - 4*q) "the area factor is 15 - 4q (up to sign)"
check svd(Mq) ~= (norm(Mq), abs(det(Mq))/norm(Mq)) "σ₁ is the norm, and σ₁σ₂ = |det|"
```

::: view {of="Mq" kind="spectrum" height=300}
:::

## Exercises

::: exercise {#coords title="Coordinates in a new basis"}
Find the coordinates of $(4, 7)$ in the basis $(1, 1), (1, 2)$: numbers $c_1, c_2$ with
$c_1 (1, 1) + c_2 (1, 2) = (4, 7)$. Store them as `cb1` and `cb2`.
:::

```th {answer=coords}
cb1 = ???
cb2 = ???
```

```th {check=coords hide=code}
check cb1*(1, 1) + cb2*(1, 2) == (4, 7) "cb1 (1, 1) + cb2 (1, 2) = (4, 7)"
```

::: hint
Subtract the first component equation $c_1 + c_2 = 4$ from the second $c_1 + 2c_2 = 7$.
:::

::: solution
Subtracting gives $c_2 = 3$, then $c_1 = 1$. With matrices: the coordinates are
$P^{-1}\binom47$ with $P = \begin{pmatrix} 1 & 1 \\ 1 & 2 \end{pmatrix}$.

```th
cb1 = 1
cb2 = 3
```
:::

::: exercise {#diagonalise title="Diagonalise a matrix"}
$N = \begin{pmatrix} 4 & 1 \\ 2 & 3 \end{pmatrix}$ has eigenvalues 5 and 2 (lesson 8).
Find a matrix `Pd` whose columns are eigenvectors of $N$, so that $P^{-1} N P$ is
diagonal.
:::

```th {answer=diagonalise}
Pd = ???
```

```th {check=diagonalise hide=code}
check abs(det(Pd)) > 0.000001 "the columns of Pd are a basis"
check transpose(mat(0; 1)) * inv(Pd) * mat(4, 1; 2, 3) * Pd * mat(1; 0) ~= mat(0) "the lower corner of P⁻¹NP is zero"
check transpose(mat(1; 0)) * inv(Pd) * mat(4, 1; 2, 3) * Pd * mat(0; 1) ~= mat(0) "the upper corner of P⁻¹NP is zero"
```

::: hint
For $\lambda = 5$ lesson 8 found $(1, 1)$. Solve $(N - 2I)v = 0$ for the other.
:::

::: hint
$N - 2I = \begin{pmatrix} 2 & 1 \\ 2 & 1 \end{pmatrix}$, so $2x + y = 0$.
:::

::: solution
For $\lambda = 2$: $2x + y = 0$, so $(1, -2)$. With $P = \begin{pmatrix} 1 & 1 \\ 1 & -2
\end{pmatrix}$, $P^{-1} N P = \begin{pmatrix} 5 & 0 \\ 0 & 2 \end{pmatrix}$. (Putting
the columns the other way round gives $\mathrm{diag}(2, 5)$, which is just as good.)

```th
Pd = mat(1, 1; 1, -2)
```
:::

::: exercise {#diag-sv title="Singular values of a diagonal matrix"}
What are the singular values of $\begin{pmatrix} 3 & 0 \\ 0 & -2 \end{pmatrix}$? Store
the larger as `sv1` and the smaller as `sv2`. Why is $-2$ not one of them?
:::

```th {answer=diag-sv}
sv1 = ???
sv2 = ???
```

```th {check=diag-sv hide=code}
check (sv1, sv2) ~= svd(mat(3, 0; 0, -2)) "sv1 and sv2 are the singular values"
```

::: hint
What does the matrix do to the unit circle? How long are the ellipse's half-axes?
:::

::: solution
It stretches across by 3 and stretches up-down by 2 while flipping. The circle becomes an
ellipse with half-axes 3 and 2, so the singular values are 3 and 2. Singular values are
lengths, so never negative: the flip belongs to $U$ (or $V$), here
$U = \begin{pmatrix} 1 & 0 \\ 0 & -1 \end{pmatrix}$.

```th
sv1 = 3
sv2 = 2
```
:::

::: exercise {#biggest title="The biggest stretch"}
What is the most that $\begin{pmatrix} 3 & 0 \\ 4 & 5 \end{pmatrix}$ stretches any
vector? That is, the largest value of $|Mv|$ over unit vectors $v$. Store it as
`stretch`.
:::

```th {answer=biggest}
stretch = ???
```

```th {check=biggest hide=code}
check stretch ~= norm(mat(3, 0; 4, 5)) "stretch is the largest |Mv| with |v| = 1"
```

::: hint
It is the long half-axis of the ellipse: the largest singular value.
:::

::: solution
The largest singular value, $\sigma_1 = \sqrt{45} = 3\sqrt5 \approx 6.71$, reached at
$v = (1, 1)/\sqrt2$: $M v = (3, 9)/\sqrt 2$, which has length $\sqrt{90/2} = \sqrt{45}$.

```th
stretch = sqrt(45)
```
:::

::: exercise {#ellipse title="The area of the ellipse"}
A $2 \times 2$ matrix has singular values 6 and $0.5$. What is the area of the ellipse
that it makes from the unit disc? Store it as `ell`. Then, what is $|\det|$ of the
matrix?
:::

```th {answer=ellipse}
ell = ???
```

```th {check=ellipse hide=code}
check ell ~= 3*pi "ell is the area of the ellipse"
```

::: hint
An ellipse with half-axes $a$ and $b$ has area $\pi a b$. Or: the disc has area $\pi$,
and the map multiplies areas by $|\det|$.
:::

::: solution
The half-axes are 6 and $0.5$, so the area is $\pi \cdot 6 \cdot 0.5 = 3\pi$. Both
routes agree because $|\det| = \sigma_1 \sigma_2 = 3$: the rotations in $U$ and $V$
don't change area, and $\Sigma$ multiplies it by $\sigma_1 \sigma_2$.

```th
ell = pi * 6 * 0.5
```
:::
