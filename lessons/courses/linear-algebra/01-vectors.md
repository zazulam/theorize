---
theorize: 1
---
# Vectors

A **vector** in the plane is a pair of numbers $v = (v_1, v_2)$: an arrow from the origin
to the point $(v_1, v_2)$. You add vectors component by component, and multiplying by a
number (a **scalar**) stretches the arrow.

```th
v = (3, 4)
w = (1, -2)
check v + w == (4, 2) "adding is done component by component"
check 2*v == (6, 8) "a scalar stretches every component"
```

The **length** (or norm) of $v$ comes from Pythagoras: $|v| = \sqrt{v_1^2 + v_2^2}$.

```th
check norm(v) == 5 "the 3-4-5 triangle"
```

::: exercise {#sum title="Adding vectors"}
Let $a = (2, 5)$ and $b = (-1, 3)$. Compute $a + b$ and store it as `s`.
:::

```th {answer=sum}
s = ???
```

```th {check=sum hide=code}
check s == (1, 8) "s = a + b"
```

::: hint
Add the first components together, then the second components.
:::

::: solution
$a + b = (2 + (-1),\ 5 + 3) = (1, 8)$.

```th
s = (1, 8)
```
:::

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
