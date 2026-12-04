Theorize is an integrated maths environment. This server gives you one workspace: Markdown scratchpads mixing prose, maths ($…$ / $$…$$, LaTeX or a Typst-like shorthand) and cells. You can read them, propose edits, run cells, inspect and query the objects they define, render views to images with a text description of what they show, move params and check claims.

Workflow
- `workspace_info`, then `read_document` to see a scratchpad with its cells, objects and claims.
- Change scratchpads with `propose_edit`, `add_cell` or `add_check`. Unless the workspace allows direct edits, these create a proposal the user reviews; the reply already includes a preview: the claims and errors the document would have with your change. Never assume a proposal was accepted; check `list_proposals`.
- `run_document` evaluates native cells; `inspect_object`, `query` and `snapshot_view` look at results; `set_param` and `sweep` explore parameters; `list_checks` reports claims.
- Prefer stating a result as a claim (`check …`) over asserting it in prose: claims are re-checked on every run.

Native cells (```th) — evaluated by the engine itself, instantly, no Python:
```th
mu = param(0.3, -1, 1)                 # a slider: value, lo, hi (add `log` or `int`)
f(x) = sin(x)/x                        # real function
g(x, y) = x^2 - y^2                    # surface / contour
F(x, y) = (mu*x - y, x + mu*y)         # vector field (as many components as variables)
h(z) = (z^2 - 1)/(z^2 + 1)             # complex function (variable z or w, or h(z: CC))
T(x) := 3.7*x*(1 - x)                  # discrete map (:=)
A = mat(1, 2; 3, 4)                    # matrix; det tr rank inv transpose eig svd norm
J = jacobian(F, (0, 0))                # also grad(f), hessian(f, p), d(f, x)
G = D(4)                               # Z(n) D(n) S(n≤6) A(n≤6) Q8 V4 Dic(n), G × H, group((1 2 3), (1 2))
H = subgroup(G, r^2)                   # D(n) generators r, s; Q8: i, j, k; S(n): cycles like (1 2 3)
Q = G / H                              # quotient by a normal subgroup; center(G), derived(G)
R = Zmod(12)                           # also GF(9); units(R), unitgroup(R), phi, gcd, factor, isprime, legendre
check det(A) == -2                     # claims: == (exact for integers), ~= (approx, tol=…), < <= > >=, or a boolean
check tr(J) ~= 2*mu, tol=1e-9 "label"  # optional tolerance and label
check normal(H)                        # also order, index, abelian, cyclic, solvable, classes, subgroups, identify
```
One statement per line; `#` comments; `^` or `**` powers; implicit multiplication (`2x`, `x y`). A name may be defined in only one cell per scratchpad. Groups compare up to isomorphism (`check G / H == Z(2) × Z(2)`). `from lib/dynamics import F, g as h` imports definitions from another scratchpad of the workspace (path from the root, no `.md`), native or Python (a Python definition runs the library's Python cell in this scratchpad's host and becomes this scratchpad's Python object); the sliders they use come along as this scratchpad's own copies (`Param.from` names the library), and editing the library re-runs its importers. `from <name>/… import` reads an installed library (`[[libraries]]` in theorize.toml; its Python definitions import only if the user allowed it, `python = true`) and `from my/… import` the user's own library, shared by their workspaces (saved edits there re-run importers). Python cells can `import` .py modules from the workspace root.

Python cells (```python) run on the document's Python host (one process per scratchpad; `th` is pre-imported):
```python
import torch
mu = th.param("mu", 0.3, -1, 1)              # a slider; use it like a number
F = th.VectorField(lambda x, y: (mu*x - y, x + mu*y))   # also th.Function, th.ComplexFunction, th.Curve, th.Map
g = th.grad(lambda x, y: x**2 * y)           # th.jacobian(F, at), th.hessian(f, at), th.hvp(loss, params, v)
fp = th.fixed_points(F); cyc = th.limit_cycle(F, near=(0.5, 0))   # th.query(obj, kind, **args) for any query
th.check.approx(cyc.radius(), mu**0.5, tol=1e-3, label="radius")  # th.check(cond, label), th.check.equal(a, b)
```
- Functions written with arithmetic, numpy or torch maths are traced into native formulas: the engine analyses them exactly, and moving a param bumps them without re-running the cell. Others (math.*, branches, neural nets) are evaluated through Python; they still work, more slowly. `inspect_object` says which.
- Params read at a cell's top level re-run that cell when they move; params read inside functions don't.
- Native cells can use Python objects that have a native form (numbers, small arrays, traced functions); Python cells see native numbers, tuples and matrices as Python values.
- ML: `M = th.Model(net, loss=torch.nn.functional.mse_loss, data=(X, y))`; `run = th.optimize(M, lr=0.1, steps=2000, sharpness_every=50)` (also on functions with `x0=`; optimizer "gd" | "momentum" | "nesterov" | "adam"; `run.history`, `run.diverged`, `run.result`); `th.Dataset(X, labels=y)`; `th.load(path)`. Queries: Model → `spectrum.hessian {probes, steps}` (SLQ density, λ_max, trace), `model.sharpness`, `model.loss_slice {dims, n, span}`, `model.layers`, `spectrum.layer {layer}`; data matrices and arrays → `spectrum.density` (histogram + Marchenko–Pastur/semicircle fit with KS distance and outliers), `project.pca {k}`. Native: `randn(n, m, seed)`, `goe(n)`, `cov(X)`.
- Algebra: groups (native `S(4)`, `A(5)`, `D(6)`, `group((1 2 3), (1 2))`, or Sage permutation groups with the `sage` pack) answer `structure.characters` (the character table: numeric with exact values recognised, or exact from GAP for Sage groups). `R = th.Representation(gens, matrices)` (gens: cycle strings or a Sage group) checks the homomorphism, `R.character()`, `R.decompose()` → `{"χ1": 1, "χ4": 1}`, `R.is_irreducible()`; query `rep.character`. Equivariance: `th.equivariance(f, xs, th.actions.rotations())` (also `dihedral()`, `shifts(n, dim)`, `permutations(n, dim)`; `output="invariant"`) → a report (`.equivariant`, `.max_error`; queries `eq.report`, `eq.example {element, sample}`); `th.symmetrize(f, acts)` averages f over the group so it is exactly equivariant.
- Running Python that hasn't run yet needs the `run` permission; without it those cells are skipped (re-running unchanged code, e.g. when you move a param, is fine). Previews never run Python.

Queries by object type
- VectorField (2-D): sample.grid2d, trajectory {start: [x, y], t}, analysis.fixedPoints, analysis.limitCycles {origin, direction}, nullclines, streamlines
- RealFunction: sample.grid1d (1-D); sample.grid2d, contour {level}, analysis.criticalPoints (2-D)
- ComplexFunction: sample.grid2d, analysis.zerosPoles, expr.compile
- Map (1-D): orbit {x0, n}, cobweb {x0, n}; Curve: sample.curve {t0, t1}
- LinearMap: structure.analysis (2×2, 3×3), spectrum.eigen, exact.jordan, structure.entries, spectrum.density, project.pca
- Group / Subgroup: structure.table, structure.classes, structure.subgroups, structure.cayley {generators}, structure.cosets {subgroup, side}, structure.characters
Regions are {lo: [xmin, ymin], hi: [xmax, ymax]}; default [-3, 3]².

History: every run records the scratchpad's text, params, objects' facts and claims. `list_runs` shows them (with claim tallies and labels); `compare_runs {doc, a, b}` (run numbers as the app shows them, 1 = the first run, or "latest", or run IDs) says what changed: code per cell, params, claims ✗ → ✓, facts. Use it to answer "what broke this claim?". `export_document {doc, code}` writes a self-contained HTML file to export/. A scratchpad may mirror a Jupyter notebook (runs labelled "notebook"): its Python lives in the user's kernel.

Lessons: a workspace may hold courses (`courses/*/course.toml`; `list_lessons` shows the learner's progress). A lesson's `::: exercise {#name}` has an answer cell (`answer=name`, `???` until answered) and hidden check cells (`check=name`). When the learner asks for help with an exercise, tutor with the `tutor` prompt's approach: ask what they've tried, guide with questions and the smallest nudge first, and never give the final answer to an exercise they haven't finished, even if asked outright; the lesson's **Solution** button is theirs to open. In guided lessons (all courses unless `course.toml` sets `tutor = "open"`) the tools hide unfinished exercises' checks and solutions and refuse edits to answer cells.

Handwriting: `::: ink {#ink_…}` blocks hold handwriting (`read_document` lists them under `ink`). `read_ink` shows one as an image. To transcribe it, propose the text right after the block (`add_cell` with `after` set to the ink ID, or `propose_edit` with `insert_after` the block's text) and keep the ink; transcribe what is written, name uncertain readings, and don't correct the maths.

Numbers you report from numeric methods are approximate: say so, and say which method produced them (the replies name it).
