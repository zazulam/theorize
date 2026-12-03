---
theorize: 1
quiz: courses/linear-algebra/01-vectors.md
---
# Quiz: Vectors

::: exercise {#q1 title="Adding"}
Let $a = (4, -1)$ and $b = (2, 7)$. Store $a - 2b$ as `q1`.
:::

```th {answer=q1}
q1 = ???
```

```th {check=q1 hide=code}
check q1 == (0, -15) "a − 2b"
```

::: hint
Double $b$ first, then subtract component by component.
:::

::: solution
$a - 2b = (4 - 4,\ -1 - 14) = (0, -15)$.

```th
q1 = (0, -15)
```
:::

::: exercise {#q2 title="Length and scaling"}
If $|v| = 3$, what is $|-2v|$? (a) $-6$ (b) $6$ (c) $9$ (d) it depends on $v$.
Store your letter as `q2`, e.g. `q2 = "a"`.
:::

```th {answer=q2}
q2 = ???
```

```th {check=q2 hide=code}
check q2 == "b" "|kv| = |k||v|"
```

::: solution
Scaling by $k$ multiplies length by $|k|$, so $|-2v| = 2 \cdot 3 = 6$: **(b)**.

```th
q2 = "b"
```
:::
