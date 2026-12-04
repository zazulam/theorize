# A tour

## Scratchpads

A scratchpad is Markdown with typeset maths and cells. Cells re-run as you type, every
object they make gets views, and `check` turns a statement into a claim Theorize tests
on every run.

![A native scratchpad with a phase plane, claims and parameters](/readme/scratchpad.png)

A Hopf bifurcation in a few lines, in Theorize’s maths language:

```th
mu = param(0.3, -1, 1)                       # a slider
F(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))
J = jacobian(F, (0, 0))
check tr(J) ~= 2*mu "trace at the origin is 2μ"
G = D(4)
check G / subgroup(G, r^2) == Z(2) × Z(2)    # groups compare up to isomorphism
```

The same in Python, where `th` is pre-imported:

```python
mu = th.param("mu", 0.3, -1, 1)
F = th.VectorField(lambda x, y: (mu*x - y - x*(x**2 + y**2),
                                 x + mu*y - y*(x**2 + y**2)))
cyc = th.limit_cycle(F, near=(0.5, 0))
th.check.approx(cyc.radius(), mu**0.5, tol=1e-3, label="radius = sqrt(mu)")
```

- `th.param` gives a slider.
- `th.VectorField`, `th.Function`, `th.ComplexFunction`, `th.Curve` and `th.Map` declare
  what a callable is.
- `th.grad`, `th.jacobian`, `th.hessian` and `th.hvp` take derivatives.
- `th.query`, `th.fixed_points` and `th.limit_cycle` ask the engine’s analyses.
- `th.check` records claims.

Functions written with arithmetic, NumPy or torch maths are **traced into native
formulas**: the engine analyses them exactly, and moving `mu` re-evaluates `F` without
re-running its cell. Other functions (`math.*`, branches, neural networks) are evaluated
in Python, in batches. Tensors, models, SymPy and Sage values become objects too.

## Complex functions

A complex function gets a domain-colouring view: the hue is the argument and the brightness
the modulus, with its zeros and poles marked. Here `c` moves the two poles of
$f(z) = (z^3 - 1)/(z^2 - c)$ past the cube roots of unity.

![Domain colouring of (z^3 - 1)/(z^2 - c): dragging c moves two poles past the cube roots of unity](/readme/complex-poles.gif)

## Algebra

Groups, subgroups, quotients, rings and character tables, native and exact. Cayley graphs,
multiplication tables and subgroup lattices are linked by selection.

![The symmetries of a square and their Cayley graph](/readme/algebra.png)

See [Character tables](/help/algebra/characters), [Representations](/help/algebra/representations)
and [Equivariance](/help/algebra/equivariance).

## Machine learning

Models, data and optimizers are objects too: loss slices, Hessian spectra, the edge of
stability, equivariance tests. Tree ensembles from scikit-learn, XGBoost and LightGBM come
with their training curves, trees, partial dependence and per-prediction attributions.

![A tiny transformer trained in a lesson, with its learned attention and model view](/readme/transformer.png)

See [Models](/help/ml/models), [Data](/help/ml/data), [the optimizer lab](/help/ml/optimizer-lab)
and [the ensemble view](/help/views/ensemble).

## Lessons and quizzes

Every lesson is live: change the examples, drag the sliders, add cells. Each exercise has an
answer cell, a hidden check that marks it as you type without giving the answer away, hints,
and a worked solution.

![Answering an exercise: a wrong answer is marked, the right one turns the exercise done](/readme/exercise.gif)

**Quiz me** asks your AI agent for a quiz on a lesson. Theorize checks every question
before you see it; after you submit, the agent goes through what you missed, and the next
quiz leans into it. See [the courses](/courses) and [Quizzes](/help/lessons/quizzes).

## History

Every run is recorded: reopen it, compare two, freeze a figure, or export a self-contained
HTML page. See [Runs](/help/history/runs), [Figures](/help/history/figures) and
[Export](/help/history/export).
