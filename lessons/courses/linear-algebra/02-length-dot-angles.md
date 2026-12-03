---
theorize: 1
---
# Length, the dot product and angles

Vectors have a length and point in a direction. This lesson measures both: the length
with Pythagoras, and the angle between two vectors with a new product, the **dot
product**.

## Length is Pythagoras

The arrow $v = (3, 4)$ is the long side of a right-angled triangle whose other sides are
3 (across) and 4 (up). Pythagoras says the long side squared is $3^2 + 4^2 = 25$, so the
arrow is 5 long. In general the **length** (or **norm**) of $v = (v_1, v_2)$ is

$$|v| = \sqrt{v_1^2 + v_2^2}.$$

```th
v = (3, 4)
check norm(v) == 5 "the 3-4-5 triangle"
check |v| == 5 "|v| is another way to write the length"
check norm(2*v) == 2*norm(v) "doubling a vector doubles its length"
check norm(-1*v) == norm(v) "flipping a vector keeps its length"
```

In three dimensions, Pythagoras is used twice and gives
$|v| = \sqrt{v_1^2 + v_2^2 + v_3^2}$:

```th
check norm((1, 2, 2)) == 3 "sqrt(1 + 4 + 4) = 3"
```

## Unit vectors: pure direction

A vector of length 1 is a **unit vector**. It records a direction and nothing else. To
get the unit vector pointing the same way as $v$, shrink $v$ by its own length:
$\hat v = \frac{1}{|v|} v$.

```th
vhat = (1/norm(v))*v
check vhat == (0.6, 0.8) "(3, 4) shrunk by 5"
check norm(vhat) ~= 1 "a unit vector has length 1"
```

Every unit vector in the plane is $(\cos\phi, \sin\phi)$ for some angle $\phi$ measured
anticlockwise from the $x$-axis, because $\cos^2\phi + \sin^2\phi = 1$. The tips of all
the unit vectors make the unit circle:

```th
phi = param(0.6, 0, 6.28)
spoke(t) = (t*cos(phi), t*sin(phi))
check norm((cos(phi), sin(phi))) ~= 1 "(cos φ, sin φ) is a unit vector for every φ"
```

Drag `phi` and the arrow sweeps round; its length never changes.

::: view {of="spoke" kind="curve" height=300}
t0: 0
t1: 1
camera: { cx: 0, cy: 0, span: 3 }
:::

## The dot product

The **dot product** of two vectors multiplies matching components and adds the results:

$$u \cdot w = u_1 w_1 + u_2 w_2 \qquad (\text{and } {}+ u_3 w_3 \text{ in space}).$$

The answer is a *number*, not a vector. Theorize has `dot(u, w)` built in, but to see
the arithmetic we'll write our own for vectors in the plane, taking the four components
(our definition takes over the name `dot` in this lesson):

```th
dot(u1, u2, w1, w2) = u1*w1 + u2*w2
check dot(3, 4, 1, -2) == -5 "3·1 + 4·(-2)"
check dot(3, 4, 3, 4) == 25 "a vector dotted with itself..."
check dot(3, 4, 3, 4) == norm(v)^2 "...is its length squared"
```

That last line is worth remembering: $v \cdot v = |v|^2$.

## What the dot product measures

Take $u = (2, 1)$ and a unit vector $(\cos\phi, \sin\phi)$ that turns around the circle.
Their dot product is $2\cos\phi + \sin\phi$. Plot it against the angle (called $s$ in
the code; it runs along the horizontal axis):

```th
along(s) = dot(2, 1, cos(s), sin(s))
check along(atan(1/2)) ~= norm((2, 1)) "largest when the unit vector points along u"
check along(atan(1/2) + pi/2) ~= 0 "zero when it is at a right angle to u"
check along(atan(1/2) + pi) ~= -norm((2, 1)) "most negative when it points opposite to u"
```

::: view {of="along" kind="plot" height=280}
camera: { cx: 3.14, cy: 0, span: 7, yspan: 6 }
:::

The curve is a cosine wave. That is no accident. For any two vectors,

$$u \cdot w = |u|\,|w| \cos\theta,$$

where $\theta$ is the angle between them. So the dot product is big and positive when
the vectors point the same way, zero when they are at right angles, and negative when
they point apart. Dividing by the lengths gives the angle:

$$\cos\theta = \frac{u \cdot w}{|u|\,|w|}.$$

**Worked example.** The angle between $(1, 0)$ and $(1, 1)$: the dot product is
$1 \cdot 1 + 0 \cdot 1 = 1$, the lengths are $1$ and $\sqrt 2$, so $\cos\theta =
1/\sqrt 2$ and $\theta = \pi/4$ (45°), as the picture of a diagonal says it should be.

```th
cos45 = dot(1, 0, 1, 1) / (norm((1, 0)) * norm((1, 1)))
check acos(cos45) ~= pi/4 "the diagonal makes 45° with the x-axis"
```

Since $|\cos\theta| \le 1$, the formula also tells you $|u \cdot w| \le |u|\,|w|$, the
**Cauchy–Schwarz inequality**.

## Perpendicular means dot product zero

Two vectors are **perpendicular** (or **orthogonal**) exactly when $u \cdot w = 0$.
Checking that is just arithmetic, with no angles needed:

```th
check dot(2, 1, -1, 2) == 0 "(2, 1) and (-1, 2) are at a right angle"
check dot(5, 7, -7, 5) == 0 "swap the components and flip one sign: always perpendicular"
```

## Exercises

::: exercise {#length title="A length"}
What is the length of $u = (5, 12)$? Store it as `L`.
:::

```th {answer=length}
L = ???
```

```th {check=length hide=code}
check L ~= 13 "the length of (5, 12)"
```

::: hint
$\sqrt{5^2 + 12^2} = \sqrt{25 + 144}$.
:::

::: solution
$|u| = \sqrt{25 + 144} = \sqrt{169} = 13$. You can also let Theorize do it:

```th
L = norm((5, 12))
```
:::

::: exercise {#unit title="A unit vector"}
Find the unit vector pointing the same way as $(3, -4)$. Store it as `uhat`.
:::

```th {answer=unit}
uhat = ???
```

```th {check=unit hide=code}
check norm(uhat) ~= 1 "uhat has length 1"
check uhat ~= (0.6, -0.8) "uhat points the same way as (3, -4)"
```

::: hint
First find the length of $(3, -4)$.
:::

::: hint
Its length is 5. Multiply the vector by $\frac15$.
:::

::: solution
$|(3, -4)| = \sqrt{9 + 16} = 5$, so the unit vector is $\frac15 (3, -4) = (0.6, -0.8)$.

```th
uhat = (1/5)*(3, -4)
```
:::

::: exercise {#dot3 title="A dot product in space"}
Compute the dot product of $p = (2, -1, 3)$ and $q = (4, 0, -2)$. Store the number as
`pq`.
:::

```th {answer=dot3}
pq = ???
```

```th {check=dot3 hide=code}
check pq == 2 "pq = p · q"
```

::: hint
Multiply matching components: $2 \cdot 4$, $(-1) \cdot 0$, $3 \cdot (-2)$. Then add.
:::

::: solution
$p \cdot q = 8 + 0 - 6 = 2$. It is positive, so the angle between $p$ and $q$ is less
than a right angle.

```th
pq = 2*4 + (-1)*0 + 3*(-2)
```
:::

::: exercise {#angle title="An angle"}
Find the angle between $a = (2, 0)$ and $b = (-1, \sqrt 3)$, in radians, and store it as
`theta`. Before computing, sketch the two arrows: is the angle more or less than a right
angle?
:::

```th {answer=angle}
theta = ???
```

```th {check=angle hide=code}
check theta ~= 2*pi/3 "theta is the angle between a and b"
```

::: hint
$a \cdot b = -2$. What are $|a|$ and $|b|$?
:::

::: hint
Both have length 2, so $\cos\theta = -2/4 = -\tfrac12$. Use `acos`.
:::

::: solution
$a \cdot b = 2 \cdot (-1) + 0 \cdot \sqrt 3 = -2$, $|a| = 2$ and
$|b| = \sqrt{1 + 3} = 2$. So $\cos\theta = -\tfrac12$ and $\theta = 2\pi/3$ (120°): more
than a right angle, as the negative dot product warned.

```th
theta = acos(dot(2, 0, -1, sqrt(3)) / (norm((2, 0)) * norm((-1, sqrt(3)))))
```
:::

::: exercise {#perp title="Make them perpendicular"}
For which number $k$ is $(k, 3)$ perpendicular to $(2, -4)$? Store it as `kp`. Then, as
a thought exercise: why is $(-b, a)$ always perpendicular to $(a, b)$, and what does it
look like in the picture?
:::

```th {answer=perp}
kp = ???
```

```th {check=perp hide=code}
check dot(kp, 3, 2, -4) == 0 "(kp, 3) · (2, -4) = 0"
```

::: hint
Write out the dot product: $2k + 3 \cdot (-4)$. Set it to zero.
:::

::: solution
$(k, 3) \cdot (2, -4) = 2k - 12$, which is zero when $k = 6$.

For the thought exercise: $(a, b) \cdot (-b, a) = -ab + ba = 0$ for every $a, b$. In the
picture, $(-b, a)$ is $(a, b)$ turned a quarter turn anticlockwise: across becomes up
and up becomes back.

```th
kp = 6
```
:::
