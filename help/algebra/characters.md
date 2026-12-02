---
title: Character tables
summary: Every finite group's character table, numerically with exact values recognised, or exactly from GAP for Sage groups.
keywords: [character table, characters, irreducible, conjugacy class, class function, frobenius-schur indicator, burnside, gap, sage, representation theory, group]
related: [algebra/representations, views/character-table, views/representation]
---
# Character tables

Any finite group in Theorize has a character table: open the **character table** view on
it, or ask for `structure.characters`.

```th
G = S(4)
A = A(5)
Q = Q8
```

## Where the table comes from

- **Native groups** (`S(n)`, `A(n)`, `D(n)`, `Z(n)`, `Q8`, products, `group((1 2 3), (1 2))`):
  Burnside's method. The class sums span the centre of the group algebra; the
  characters are the common eigenvectors of its multiplication matrices, computed
  numerically. Each value is then recognised as an exact number where it has a simple
  form: integers, fractions, $(a + b sqrt(d))/c$, and complex combinations of these
  (roots of unity of small order). The view says so: *Burnside, numeric, values
  recognised exactly*, with the residual of the orthogonality relations (around
  $10^(-15)$).
- **Sage groups** (with the `sage` pack): the table comes exactly from GAP. Sage
  permutation groups of order up to 2048 also get a native copy, so the Cayley graph,
  multiplication table and subgroup lattice views work on them too.

```python
from sage.all__sagemath_gap import SymmetricGroup
S4 = SymmetricGroup(4)
```

Both orders agree. Classes run by element order, then class size. Rows start with the
trivial character, then go by degree, real before complex. So $chi_4$ means the same
character in the native and the GAP table.

## What each row tells you

| | |
|---|---|
| degree $chi(1)$ | the dimension of the representation; $sum chi(1)^2 = abs(G)$ |
| indicator | Frobenius–Schur: 1 real, 0 complex, −1 quaternionic |
| kernel | the classes where $chi(g) = chi(1)$; the character is faithful when only the identity's class is in it |

Per class: a representative, its size, its elements' order, and the order of its
centraliser $abs(C_G(g)) = abs(G) / "size"$.

## Limits

Native tables are for groups the engine tabulates (order up to its tabulation limit) and
use floating point, which is reliable to a few hundred classes. For bigger groups, or for
exact arithmetic in cyclotomic fields, use a Sage group.
