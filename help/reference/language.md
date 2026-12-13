---
title: The language of native cells
summary: How to write a native (th) cell: names, sliders, functions, vector fields, maps, claims and operators, with examples you can run.
keywords: [th, syntax, language, native, cell, define, function, claim, check, assume, assumption, family, for, counterexample, slack, operator, slider, param, map, vector field, anchor, cite, paper, "@"]
related: [reference/functions, reference/imports]
---
# The language of native cells

A native cell is a fenced block with the language `th`. Theorize runs it itself, instantly,
with no Python. Each line is one statement; `#` starts a comment, and `\` at the end of a
line continues it on the next. Every example here is a cell you can paste and run.

## Names and values

`name = expression` gives a value a name. Numbers, vectors (tuples), matrices and complex
numbers are written as you'd expect:

```th
n = 12
v = (3, 4)
A = mat(1, 2; 3, 4)       # rows separated by ;
z = 3 + 4i
check norm(v) == 5
check abs(z) == 5
```

Multiplication can be implicit (`2x`, `x y`), powers are `^` (or `**`), and Greek letters
can be written by name (`mu`, `lambda`) or as themselves (`μ`, `λ`).

## Sliders

`param(value, lo, hi)` makes a slider. Anything that uses it updates when you move it.
Add `log` for a logarithmic slider, or `int` for whole numbers.

```th
mu = param(0.3, -1, 1)
k = param(10, 1, 1000, log)
n = param(3, 1, 8, int)
check mu * n ~= 0.9
```

## Functions

Name a function with its variables. One variable gives a curve, two a surface; a variable
called `z` or `w` (or written `z: CC`) makes it complex.

```th
f(x) = sin(x) / x
g(x, y) = x^2 - y^2
h(z) = (z^2 - 1) / (z^2 + 1)
check f(pi) ~= 0, tol=1e-12
check g(2, 1) == 3
check h(0) == -1
```

Functions are values: call them, differentiate them (`d(f, x)`, `grad`, `jacobian`,
`hessian`), and use them in later cells.

```th
p(x) = x^3 - 2x
dp = d(p, x)
check dp(1) == 1
```

## Vector fields and maps

A function whose value is a tuple is a **vector field**; Theorize draws its phase portrait
and finds fixed points and cycles. Write a **map** (one step of an iteration) with `:=`.

```th
a = param(0.2, -1, 1)
F(x, y) = (a*x - y - x*(x^2 + y^2), x + a*y - y*(x^2 + y^2))
J = jacobian(F, (0, 0))
check tr(J) ~= 2*a "trace at the origin is 2a"
T(x) := 3.7*x*(1 - x)
check T(0.5) ~= 0.925
```

## Claims

`check` states something that should hold. It's re-checked on every run, and the
claims list shows which hold (✓) and which don't (✗).

| Write | Means |
|---|---|
| `check a == b` | equal (exactly, for whole numbers and groups) |
| `check a ~= b` | approximately equal; add `, tol=1e-6` to set how close |
| `check a < b`, `<=`, `>`, `>=` | comparisons |
| `check abelian(G)` | something true or false |
| `check … "a label"` | a label, shown in the claims list |

```th
A = mat(2, 1; 1, 2)
check eig(A) == (3, 1) "eigenvalues"
check det(A) > 0
check sqrt(2) ~= 1.41421, tol=1e-5
```

### Over a family

Add `for x in …` to check a claim for every member of a family: a list such as
`(1, 2, 3)`, the integers `ints(a, b)`, every small group `groups(n)`, or the elements
of a group. Add `if …` to keep only the members that meet a condition. The claim holds
if it holds for each member kept; if it fails, the claims list names the first member
it fails for (families list their small members first, so that's the smallest
counterexample). A bound (`<`, `<=`, `>`, `>=`) also shows its **slack**, how far it
was from failing, and the members where it's tight.

```th
check order(center(G)) >= 1 for G in groups(12) "the centre is never empty"
check classes(G) == order(G) for G in groups(15) if abelian(G)
check order(g) <= 4 for g in D(4)
check n^2 - n + 41 > 0 for n in ints(1, 50)
```

### Assumptions

`assume` states what makes this an example of what you're checking. If it holds, it's
shown with a ✓ like a claim. If it doesn't, it's marked **not an example** (–), and so
is every claim after it in the cell: they're about something that doesn't meet the
assumption, so they neither pass nor fail. A claim over a family uses `if …` instead.

```th
A = mat(2, 4; 1, 2)
assume det(A) == 0 "A is singular"
check rank(A) < 2
```

### Citing a paper

A claim or an assumption can cite the statements of a paper in the workspace (see
[Reading a paper](reading/papers)): write `@` and the statement's anchor at the end of the
line, after the label. Anchors don't change what's checked; they let the paper pane show
which statements have an example and which have claims that pass.

| Write | Means |
|---|---|
| `check … @lemma-2.1` | the claim checks Lemma 2.1 |
| `assume … @def-1.2 @eq-4` | several anchors |
| `check … @notes:lemma-2.1` | Lemma 2.1 of the paper `notes`, when several papers have one |
| `{@lemma-2.1}` (in prose) | a link to the statement |

An anchor is the statement's kind and number: `theorem-3`, `lemma-2.1`, `def-1.2`,
`eq-4`, `section-2`. One that names no statement is a warning; the claim still runs.

```th
A = mat(2, 1; 1, 2)
assume det(A) != 0 "A is invertible" @def-1.2
check rank(A) == 2 "full rank" @lemma-2.1
```

## Groups

Group families, products with `×` (or `xx`), subgroups and quotients with `/`. Groups
compare up to isomorphism. Elements use each family's generators: `r` and `s` for `D(n)`,
`i`, `j`, `k` for `Q8`, cycles like `(1 2 3)` for permutations.

```th
G = D(4)
H = subgroup(G, r^2)
check normal(H)
check G / H == Z(2) × Z(2)
check order(elem(G, r*s)) == 2
```

## Rules

- **A name is defined once per scratchpad**, in one cell. Cells can use names from other
  cells, in any order: Theorize works out which depends on which and runs them in that
  order.
- **Changing a cell re-runs the cells that use it**, so everything downstream stays current.
- **Definitions from another scratchpad** come in with `from lib/dynamics import F, G`
  (see [Using definitions from another scratchpad](reference/imports)); the sliders they
  use come along as your own copies.
- **Built-in names** (see [Functions](reference/functions)) stay available: a call like
  `det(A)` is always the built-in, even if you also name a value `det`. Clearer to pick
  another name, though.
