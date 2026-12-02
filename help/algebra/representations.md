---
title: Representations
summary: Define a representation by its generators' matrices; Theorize checks it, computes its character and decomposes it into irreducibles.
keywords: [representation, th.Representation, character, decomposition, irreducible, multiplicity, homomorphism, faithful, permutation representation, standard representation]
related: [algebra/characters, views/representation, algebra/equivariance]
---
# Representations

`th.Representation(group, images)` is a representation $rho: G -> "GL"(d)$ given by the
matrices of $G$'s generators. The group is a list of permutations in cycle notation
(`"(1 2 3 4)"`), or a Sage permutation group, whose generators are used in order.

```python
import numpy as np
from theorize.algebra import parse_perm

def perm_matrix(p, n=4):
    M = np.zeros((n, n))
    for i in range(n):
        M[p[i] if i < len(p) else i, i] = 1
    return M

gens = ["(1 2 3 4)", "(1 2)"]
P = th.Representation(gens, [perm_matrix(parse_perm(g, 4)) for g in gens])
P.decompose()        # {"χ1": 1, "χ4": 1}: ℝ⁴ = trivial ⊕ standard
```

Theorize enumerates the group (up to 5000 elements) by multiplying generators. This
gives every element's matrix, and it checks that $rho$ is a homomorphism: if two words
for the same element give different matrices, the object says *not a homomorphism*, with
the largest inconsistency.

## What you can ask

| | |
|---|---|
| `R.character()` | $chi_rho$ on each conjugacy class (traces) |
| `R.decompose()` | multiplicities $angle.l chi_rho, chi_i angle.r$ of the irreducibles, by name |
| `R.is_irreducible()` | whether $angle.l chi_rho, chi_rho angle.r = 1$ |
| `R.character_table()` | the group's table (GAP's for Sage groups, the engine's otherwise) |
| `R(g)` | the matrix of an element, e.g. `R("(1 3)")` |

The object's facts also show the degree, the group order, whether $rho$ is faithful, and
$angle.l chi, chi angle.r$. Open it in the **representation** view to see $chi_rho$ under
the group's character table, with the multiplicities.

Names $chi_i$ refer to the rows of the group's character table, in its canonical order
(see [character tables](characters.md)).
