# Characters of S₄

The engine computes a group's character table numerically (Burnside's method) and
recognises the values as exact numbers. Open the **character table** view on $G$.

```th
G = S(4)
A = A(5)
```

With the `sage` pack, Sage's groups work too: the table comes exactly from GAP, and the
group still gets the Cayley graph, multiplication table and subgroup lattice.

```python
from sage.all__sagemath_gap import SymmetricGroup, AlternatingGroup
S4 = SymmetricGroup(4)
A5 = AlternatingGroup(5)
```

## A representation

$S_4$ permutes the coordinates of $mathbb{R}^4$. That representation fixes the vector
$(1,1,1,1)$, so it is the trivial one plus a 3-dimensional one, the standard
representation.

```python
import numpy as np
def perm_matrix(p, n=4):
    M = np.zeros((n, n))
    for i in range(n):
        M[p[i] if i < len(p) else i, i] = 1
    return M
from theorize.algebra import parse_perm
gens = ["(1 2 3 4)", "(1 2)"]
P = th.Representation(gens, [perm_matrix(parse_perm(g, 4)) for g in gens])
th.check(P.decompose() == {"χ1": 1, "χ4": 1}, label="ℝ⁴ = trivial ⊕ standard")
```

The standard representation on its own, on the plane $x_1 + x_2 + x_3 + x_4 = 0$:

```python
B = np.array([[1, -1, 0, 0], [0, 1, -1, 0], [0, 0, 1, -1]]).T   # a basis of the plane
proj = np.linalg.pinv(B)
Std = th.Representation(gens, [proj @ perm_matrix(parse_perm(g, 4)) @ B for g in gens])
th.check(Std.is_irreducible(), label="the standard representation is irreducible")
```
