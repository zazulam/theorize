---
title: Character table view
summary: A finite group's character table with exact values, class sizes, element orders and Frobenius–Schur indicators; click a row for a character, a column for a class.
keywords: [character table, characters, irreducible, conjugacy class, class size, centraliser, frobenius-schur indicator, real, complex, quaternionic, kernel, faithful, burnside, gap, orthogonality]
related: [algebra/characters, algebra/representations, views/representation]
---
# Character table view

Shows the character table of a finite group: one column per conjugacy class, one row per
irreducible character. It opens on any group, native (`S(4)`, `A(5)`, `D(6)`, `Z(6)`,
`Dic(2)`, `group((1 2 3), (1 2))`) or a Sage permutation group.

## Try it

```th
G = S(4)
A = A(5)
Z6 = Z(6)
```

Click `G` in the Objects list, then pick **Character table** in the view header's "Show as" menu.

## Reading it

- **Header rows**: each class's representative ($e$, $(1 2)(3 4)$, …), its **size**
  (number of elements) and the **order** of its elements. Hover a column for the
  centraliser order $abs(C_G(g)) = abs(G) / "size"$ and the class of $g^2$.
- **Rows** $chi_1, chi_2, …$: the trivial character first, then by degree. The first
  column is the degree $chi(1)$.
- **Values** are typeset exactly when they are known exactly: integers, $(1 + sqrt(5))/2$
  in $A_5$, $-1/2 + sqrt(3)/2 i$ in $ZZ_6$. A value without a recognised exact form shows
  its digits with ≈. **Numeric** (N) shows every value as digits.
- **Indicator** (the glyph after the name): the Frobenius–Schur indicator $nu(chi)$.
  Ring: real ($nu = 1$, the representation can be written over $RR$). Half disc: complex
  ($nu = 0$, $chi$ is not real-valued). Diamond: quaternionic ($nu = -1$, real-valued
  but not realisable over $RR$; e.g. the 2-dimensional character of `Dic(2)`, the
  quaternion group). Tables from GAP don't carry indicators; the view computes them from
  the power map, $nu = 1/abs(G) sum_g chi(g^2)$.
- **Colour** (C) tints each cell: for real tables a diverging heat by $chi(g) / chi(1)$
  (warm positive, sky negative); for tables with complex values a phase wheel (hue = the
  argument, strength = $abs(chi(g)) / chi(1)$). The legend (top right) shows which.
- **Footer**: the checks $sum chi(1)^2 = abs(G)$ and "as many irreducibles as classes",
  the count of real, complex and quaternionic characters, and the method:
  *GAP (exact)* for Sage groups, or *Burnside, numeric, values recognised exactly* with
  the orthogonality residual (around $10^(-15)$) for native ones.

Up to about ten classes fit; bigger tables scroll, with the header rows and the names
staying in place.

## Selecting

Clicking a row (its name or any value) selects the character; the inspector shows its
degree, indicator, kernel (as classes, with its order), whether it is faithful (kernel
$= {e}$), the order of its centre $Z(chi)$ (where $abs(chi(g)) = chi(1)$), whether it is
linear, and $angle.l chi, chi angle.r$ (1 for an irreducible). Clicking a column header
selects the class: representative, size, element order, centraliser order, the class of
$g^2$, whether every character is real on it, and the column orthogonality sum
$sum_chi abs(chi(g))^2$, which equals $abs(C_G(g))$.

## Controls and keys

| Control / key | Action |
|---|---|
| hover a cell | the value (exact and ≈ digits), the class's size, order, centraliser and square, in a card and the status bar |
| click a row, ↑ / ↓ | select a character |
| click a column header, ← / → | select a class |
| Exact / Numeric, N | typeset exact values, or digits |
| Colour, C | heat or phase colouring of the cells |
| Esc | clear the selection |

From Python: `th.query(G, "structure.characters")`.
