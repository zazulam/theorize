---
title: Representation view
summary: A representation's decomposition into irreducibles, its character under the group's character table, and the multiplicities as bars, with warnings when the matrices are not a homomorphism.
keywords: [representation, th.Representation, character, decomposition, irreducible, multiplicity, inner product, homomorphism, permutation representation, standard representation]
related: [algebra/representations, algebra/characters, views/character-table]
---
# Representation view

Shows a `th.Representation` $rho$: how it splits into irreducible representations, and
the numbers behind the split.

## Try it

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
```

Click `P` in the Objects list; it opens in this view.

## Reading it

- **Headline**: the decomposition, e.g. $rho tilde.equiv chi_1 plus.circle chi_4$
  (multiplicities as coefficients, $2 chi_3$), and under it the degrees adding up,
  `dim 4 = 1 + 3`, then whether $rho$ is a **homomorphism** (with the largest error of
  $rho(g) rho(h) = rho(g h)$) and whether the **multiplicities are integral**. A single
  constituent with multiplicity 1 is marked *irreducible*.
- **The table** is the group's character table (see the
  [character table view](views/character-table)) with one more row, $chi_rho$, in blue:
  the trace of $rho(g)$ on each class. Rows of the constituents have blue names.
- **$m_i$ column**: the multiplicity $m_i = angle.l chi_rho, chi_i angle.r$ of each
  irreducible, as a bar and a number. Integers show plainly; anything else shows with ≈
  and an amber bar (red when negative). The $chi_rho$ row's cell gives
  $sum m_i chi_i(1)$, which must equal $dim rho$.
- **Warnings**: if the matrices don't satisfy the group's relations, a red card says so
  (then $chi_rho$ is not a character and the multiplicities mean nothing). If they are a
  homomorphism but the multiplicities aren't non-negative integers, an amber card says so,
  and the headline reads "no decomposition into irreducibles".

## Controls and keys

| Control / key | Action |
|---|---|
| click an irreducible's row, ↑ / ↓ | select it: the character's facts plus its multiplicity in $rho$ |
| click the $chi_rho$ row, R | select $rho$: degree, homomorphism error, decomposition, $angle.l chi_rho, chi_rho angle.r = sum m_i^2$, $chi_rho$'s values |
| click a column header | mark a class |
| hover a cell | the value and the class in a card and the status bar |
| Exact / Numeric, N | typeset exact values, or digits |
| Colour, C | heat or phase colouring of the cells |
| Esc | clear the selection |

From Python: `P.decompose()`, `P.character()`, `th.query(P, "rep.character")`.
