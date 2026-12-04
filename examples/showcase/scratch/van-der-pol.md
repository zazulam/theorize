---
id: doc_01M8ZA5YP89H8YDA6T8EPH6MPB
theorize: 1
---
# The Van der Pol oscillator

A circuit with negative damping near the origin and positive damping far from it. Every
trajectory, from inside or outside, winds onto one closed orbit: a limit cycle. Drag $mu$
to stretch it from a circle into a relaxation oscillation.

```th {#c_01M8ZA5YP9JBA2P0BS06ATM2NW}
mu = param(0.5, 0.1, 4)
F(x, y) = (y, mu*(1 - x^2)*y - x)
J = jacobian(F, (0, 0))
check tr(J) ~= mu "trace at the origin is μ"
check det(J) == 1 "determinant at the origin is 1"
```
