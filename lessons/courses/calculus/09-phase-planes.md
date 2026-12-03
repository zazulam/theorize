---
theorize: 1
---
# Systems and phase planes

Rabbits and foxes, two competing species, the position and speed of a swinging
pendulum: often **two** quantities change together, each affecting the other. That
gives a *system* of differential equations,
$$x' = f(x, y), \qquad y' = g(x, y).$$
This lesson draws such systems as flows in the plane, finds their resting points, and
uses derivatives (the Jacobian) to tell whether those points are stable.

## The phase plane

At any moment the state of the system is a point $(x, y)$. The equations give its
velocity $(x', y') = (f, g)$: an arrow telling the point which way to move and how
fast. Draw the arrows everywhere and you have a **vector field**; the state flows along
it. This picture is the **phase plane**. Time isn't drawn: you watch the point move.

The simplest example: $x' = -y$, $y' = x$. At $(1, 0)$ the arrow is $(0, 1)$, straight
up; at $(0, 1)$ it is $(-1, 0)$, to the left. Everything goes round and round.

```th
rotate(x, y) = (-y, x)
check rotate(1, 0) == (0, 1) "at (1, 0): straight up"
check rotate(0, 1) == (-1, 0) "at (0, 1): to the left"
```

::: view {of="rotate" kind="phase" height=340}
trajectories: [[1, 0], [0.5, 0]]
:::

Click to start more trajectories: they are all circles. Indeed $x = \cos t$,
$y = \sin t$ is a solution: $x' = -\sin t = -y$ and $y' = \cos t = x$.

```th
circle(t) = (cos(t), sin(t))
check jacobian(circle, 0.9) == mat(-sin(0.9); cos(0.9)) "the velocity of the circle..."
check rotate(cos(0.9), sin(0.9)) == (-sin(0.9), cos(0.9)) "...is what the field says"
```

## A damped spring

A mass on a spring, with position $x$ and velocity $v$. The spring pulls back with force
$-x$, friction drags with force $-c\,v$, so
$$x' = v, \qquad v' = -x - c\,v.$$
Move the friction $c$. With $c = 0$ the orbits are closed loops (it oscillates for
ever). With a little friction they **spiral** in to rest at the origin. With a lot
($c > 2$) they stop spiralling and creep straight in.

```th
c = param(0.5, 0, 3)
spring(x, v) = (v, -x - c*v)
check spring(0, 0) == (0, 0) "the origin is a resting point"
```

::: view {of="spring" kind="phase" height=360}
camera: {cx: 0, cy: 0, span: 5}
trajectories: [[2, 0], [-1.5, 1.5]]
:::

## Fixed points

A **fixed point** (or equilibrium) is a point where both rates are zero: put the state
there and it stays for ever. To find them, solve $f(x, y) = 0$ and $g(x, y) = 0$
together.

**Worked example: two species competing** for the same food:
$$x' = x(3 - x - 2y), \qquad y' = y(2 - x - y).$$
Each grows logistically on its own, and each crowds out the other. $x' = 0$ when
$x = 0$ or $x + 2y = 3$; $y' = 0$ when $y = 0$ or $x + y = 2$. Combining the options:

- $x = 0, y = 0$: $(0, 0)$, neither species;
- $x = 0, x + y = 2$: $(0, 2)$, only $y$;
- $y = 0, x + 2y = 3$: $(3, 0)$, only $x$;
- $x + 2y = 3, x + y = 2$: $(1, 1)$, both together.

```th
compete(x, y) = (x*(3 - x - 2*y), y*(2 - x - y))
check compete(0, 0) == (0, 0) "nobody"
check compete(0, 2) == (0, 0) "only y"
check compete(3, 0) == (0, 0) "only x"
check compete(1, 1) == (0, 0) "coexistence"
```

The phase plane marks fixed points and their type (the legend explains the glyphs);
the dashed and solid curves are the **nullclines**, where $x' = 0$ or $y' = 0$. Fixed
points are where nullclines of different kinds cross.

::: view {of="compete" kind="phase" height=380}
camera: {cx: 1.6, cy: 1.2, span: 4}
nullclines: true
trajectories: [[0.5, 0.4], [0.4, 0.6], [2.5, 2], [2, 2.5]]
:::

Trajectories end at $(3, 0)$ or $(0, 2)$: one species always wins, which one depends on
where you start. The coexistence point $(1, 1)$ is a balance that the slightest nudge
destroys. How can we tell that without drawing?

## Zooming in: the Jacobian

Calculus' central trick again: **zoom in until things look linear**. Near a fixed point
$p$, write the state as $p + u$ with $u$ small. Each rate is approximately linear in
$u$, with coefficients given by **partial derivatives**: $\partial f/\partial x$ is the
derivative of $f$ in $x$, holding $y$ fixed. Collected into a matrix, they form the
**Jacobian**:
$$J = \begin{pmatrix} \partial f/\partial x & \partial f/\partial y \\ \partial g/\partial x & \partial g/\partial y \end{pmatrix}, \qquad u' \approx J\,u.$$

For the competition model,
$f = 3x - x^2 - 2xy$ gives $\partial f/\partial x = 3 - 2x - 2y$ and
$\partial f/\partial y = -2x$; similarly for $g$. At $(1, 1)$:

```th
J_both = jacobian(compete, (1, 1))
check J_both == mat(-1, -2; -1, -1) "by hand: (3 − 2 − 2, −2; −1, 2 − 1 − 2)"
```

## Eigenvalues decide

For a linear system $u' = Ju$, look for solutions that keep their direction:
$u = e^{\lambda t} v$. Then $u' = \lambda u$, and we need $Jv = \lambda v$: $v$ is an
**eigenvector** of $J$ and $\lambda$ its **eigenvalue**. Along $v$ the system grows
($\lambda > 0$) or decays ($\lambda < 0$) exponentially, just like $y' = ky$.

```th
M_demo = mat(1, 1; 4, 1)
v_up = mat(1; 2)
v_down = mat(1; -2)
check M_demo*v_up == 3*v_up "eigenvalue 3: grows along (1, 2)"
check M_demo*v_down == -1*v_down "eigenvalue −1: shrinks along (1, −2)"
check eig(M_demo) ~= (3, -1)
```

The eigenvalues of the Jacobian classify a fixed point:

| eigenvalues | picture | stable? |
|---|---|---|
| both negative | **node**: everything flows straight in | stable |
| both positive | node, flowing out | unstable |
| opposite signs | **saddle**: in along one direction, out along the other | unstable |
| complex, real part $< 0$ | **spiral** inwards | stable |
| complex, real part $> 0$ | spiral outwards | unstable |
| purely imaginary | **centre**: loops (in the linear picture) | neither |

A shortcut uses the **trace** $\operatorname{tr} J$ (sum of the diagonal = sum of the
eigenvalues) and the **determinant** $\det J$ (product of the eigenvalues):

- $\det J < 0$: a saddle;
- $\det J > 0$ and $\operatorname{tr} J < 0$: stable; $\operatorname{tr} J > 0$: unstable;
- it spirals when $(\operatorname{tr} J)^2 < 4 \det J$ (complex eigenvalues).

Back to the competition model:

```th
check det(J_both) < 0 "(1, 1) is a saddle: coexistence is unstable"
J_x_wins = jacobian(compete, (3, 0))
check eig(J_x_wins) ~= (-1, -3) "(3, 0): both negative, a stable node"
J_y_wins = jacobian(compete, (0, 2))
check eig(J_y_wins) ~= (-1, -2) "(0, 2): a stable node too"
J_none = jacobian(compete, (0, 0))
check eig(J_none) ~= (3, 2) "(0, 0): an unstable node"
```

And the damped spring: its Jacobian is the same everywhere, with trace $-c$ and
determinant $1$. So it is stable for any $c > 0$, and spirals while $c^2 < 4$, that is
$c < 2$: exactly what the slider showed.

```th
J_spring = jacobian(spring, (0, 0))
check tr(J_spring) ~= -c "trace −c"
check det(J_spring) ~= 1 "determinant 1"
```

## Exercises

::: exercise {#find-fixed title="Find the fixed point"}
Find the fixed point of $x' = x - y$, $y' = x + y - 2$ and store it as a pair `fp`,
like `fp = (2, 3)`.
:::

```th {answer=find-fixed}
fp = ???
```

```th {check=find-fixed hide=code}
check fp ~= (1, 1) "both rates vanish at fp"
```

::: hint
$x - y = 0$ means $y = x$. Put that into the second equation.
:::

::: solution
$y = x$ and $2x - 2 = 0$, so $x = y = 1$.

```th
fp = (1, 1)
```
:::

::: exercise {#jacobian title="A Jacobian"}
Find the Jacobian of $G(x, y) = (2x + y^2,\ x - 3y + x^2)$ at the origin. Store it as
`J1`, written like `mat(a, b; c, d)` (rows separated by `;`).
:::

```th
G2(x, y) = (2*x + y^2, x - 3*y + x^2)
```

```th {answer=jacobian}
J1 = ???
```

```th {check=jacobian hide=code}
check J1 ~= mat(2, 0; 1, -3) "the Jacobian of G at (0, 0)"
```

::: hint
First row: $\partial/\partial x$ and $\partial/\partial y$ of $2x + y^2$, i.e. $2$ and
$2y$. Then put in $y = 0$.
:::

::: solution
$J = \begin{pmatrix} 2 & 2y \\ 1 + 2x & -3 \end{pmatrix}$, which at $(0, 0)$ is
$\begin{pmatrix} 2 & 0 \\ 1 & -3 \end{pmatrix}$. Check with `jacobian(G2, (0, 0))`.

```th
J1 = mat(2, 0; 1, -3)
```
:::

::: exercise {#classify title="Classify it"}
What kind of fixed point is the origin for $G$ above: `"stable node"`,
`"unstable node"`, `"saddle"`, `"stable spiral"`, `"unstable spiral"` or `"centre"`?
Store your answer as the text `kind1`, e.g. `kind1 = "centre"`.
:::

```th {answer=classify}
kind1 = ???
```

```th {check=classify hide=code}
check kind1 == "saddle" "the type of the fixed point"
```

::: hint
Compute $\det J_1$. Or look at the eigenvalues of a triangular matrix: they are its
diagonal entries.
:::

::: solution
$\det J_1 = 2 \cdot (-3) - 0 = -6 < 0$; the eigenvalues are $2$ and $-3$, of opposite
signs. A saddle.

```th
kind1 = "saddle"
```
:::

::: exercise {#critical-damping title="Critical damping"}
A stiffer spring: $x' = v$, $v' = -4x - c\,v$. For which friction $c > 0$ does the
motion stop spiralling? Store the borderline value as `c_crit`.
:::

```th {answer=critical-damping}
c_crit = ???
```

```th {check=critical-damping hide=code}
check c_crit^2 ~= 4*4 "the eigenvalues are equal at c_crit"
check c_crit > 0 "c is positive"
```

::: hint
The Jacobian is $\begin{pmatrix} 0 & 1 \\ -4 & -c \end{pmatrix}$. What are its trace and
determinant?
:::

::: hint
It spirals while $(\operatorname{tr})^2 < 4\det$.
:::

::: solution
$\operatorname{tr} = -c$ and $\det = 4$, so it spirals while $c^2 < 16$. The borderline
(**critical damping**, what car suspensions aim for) is $c = 4$.

```th
c_crit = 4
```
:::

::: exercise {#predator-prey title="Predators and prey"}
Rabbits $x$ and foxes $y$:
$$x' = x(2 - y), \qquad y' = y(x - 3).$$
Rabbits grow unless there are foxes; foxes starve unless there are rabbits. Find the
fixed point with both species present and store it as `coex`. Its Jacobian has purely
imaginary eigenvalues $\pm i\omega$; near it the populations oscillate with period
$2\pi/\omega$. Store that period as `period`.
:::

```th
hunt(x, y) = (x*(2 - y), y*(x - 3))
```

::: view {of="hunt" kind="phase" height=360}
camera: {cx: 3, cy: 2.5, span: 6}
trajectories: [[3.5, 2], [5, 2]]
:::

```th {answer=predator-prey}
coex = ???
period = ???
```

```th {check=predator-prey hide=code}
check hunt(coex) ~= (0, 0) "coex is a fixed point"
check coex ~= (3, 2) "with both species present"
check period ~= 2*pi/sqrt(6) "the period of small oscillations"
```

::: hint
Both present: $x, y \neq 0$, so $2 - y = 0$ and $x - 3 = 0$.
:::

::: hint
The Jacobian is $\begin{pmatrix} 2 - y & -x \\ y & x - 3 \end{pmatrix}$. At the fixed
point it is $\begin{pmatrix} 0 & -3 \\ 2 & 0 \end{pmatrix}$; its eigenvalues satisfy
$\lambda^2 + 6 = 0$.
:::

::: solution
The fixed point is $(3, 2)$, where $J = \begin{pmatrix} 0 & -3 \\ 2 & 0 \end{pmatrix}$
with trace $0$ and determinant $6$: eigenvalues $\pm i\sqrt 6$, a centre. The period is
$2\pi/\sqrt 6 \approx 2.57$. In the phase plane the orbits are closed loops: rabbits
boom, then foxes boom, then rabbits crash, then foxes crash, and round again.

```th
coex = (3, 2)
period = 2*pi/sqrt(6)
```
:::
