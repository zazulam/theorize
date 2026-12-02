---
id: doc_01M8VSB21T7H38FKWJ7CMMACH4
theorize: 1
---
# Hopf bifurcation, in Python

For $mu < 0$ the origin is a stable spiral; at $mu = 0$ the eigenvalues $mu +- i$ cross the
imaginary axis and a limit cycle of radius $sqrt(mu)$ is born.

```python {#c_01M8VSB21TY5RWNTY5FHYE62Q0}
mu = th.param("mu", 0.3, -1, 1)
F = th.VectorField(lambda x, y: (mu*x - y - x*(x**2 + y**2),
                                 x + mu*y - y*(x**2 + y**2)))
```

The lambda is traced into a native expression, so the engine analyses `F` itself and
moving $mu$ re-evaluates it without re-running the cell above.

```python {#c_01M8VSB21TRR82JE9154XA8ZBP}
cyc = th.limit_cycle(F, near=(0.5, 0))
print(cyc)
th.check.approx(cyc.radius(), mu**0.5, tol=1e-3, label="radius = sqrt(mu)")
```

Native cells can use Python objects that have a native form:

```th {#c_01M8VSB21TGCP6WZ4KZBVE7P1G}
check tr(jacobian(F, (0, 0))) ~= 2*mu "trace is 2 mu"
```
