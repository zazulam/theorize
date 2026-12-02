---
id: doc_01M8TEXAMP1E0000000000001
theorize: 1
---
# First native scratchpad

Native cells (```` ```th ````) run in the engine itself, with no Python. Run this with
`theorize run examples/basics/scratch/first.md`.

## A Hopf bifurcation

For $mu < 0$ the origin is a stable spiral; at $mu = 0$ the eigenvalues $mu +- i$ cross the imaginary axis.

```th {#c_01M8TEXAMP1E0000000000002}
mu = param(0.3, -1, 1)
F(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))
J = jacobian(F, (0, 0))
check tr(J) ~= 2*mu "trace at the origin is 2μ"
check det(J) ~= mu^2 + 1
```

::: view {#v_01M8TEXAMP1E0000000000003 of="F" kind="phase" height=360}
trajectories: [[0.1, 0]]
:::

## Linear maps and a complex function

```th {#c_01M8TEXAMP1E0000000000004}
A = mat(1, 2; 3, 4)
check det(A) == -2
check eig(mat(2, 0; 0, 3)) ~= (3, 2)
f(z) = (z^2 - 1)/(z^2 + 1)
check f(i/2) ~= -5/3
```

## Groups and rings

```th {#c_01M8TEXAMP1E0000000000005}
G = D(4)
H = subgroup(G, r^2)
check index(G, H) == 4
check normal(H)
check G / H == Z(2) × Z(2) "D₄/⟨r²⟩ is the Klein four-group"
check subgroups(S(4)) == 30
check classes(S(5)) == 7
R = Zmod(8)
check units(R) == 4
check order((1 2 3)(4 5)) == 6
```
