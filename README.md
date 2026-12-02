# Theorize

An Integrated Math Environment: a desktop app where you write mathematical ideas as documents mixing prose, maths and live code, see every object you create in interactive views, test claims across parameters, and work alongside whatever AI agent you already use. Every run is recorded.

- **Engine:** Rust, one per workspace; owns documents, objects, parameters, queries and records; native maths compiled for the engine and to WebAssembly.
- **Hosts:** Python (PyTorch first, JAX optional, Sage for deep algebra) for values the engine can't hold itself.
- **Clients:** the desktop app (Tauri + TypeScript), the `theorize` CLI, and agents via MCP; the app embeds agents via ACP.

Status: **P4, the agent panel.** A macOS desktop app over the engine: live scratchpads, views, params, claims, runs, Explore, and your agent in a side panel with reviewable proposals.

## The app

```sh
just app            # build the web UI and the macOS app bundle (target/release/bundle/macos/Theorize.app)
just dev            # or: run it against the Vite dev server (hot reload)
```

The launcher opens a folder, makes a new workspace, or copies an example (Hopf bifurcation; a tour of native maths). In a workspace:
- **Scratchpads:** live-rendered Markdown with typeset maths (`$…$`, LaTeX or shorthand), and `th` and Python cells.
  - Native cells re-run as you type. Python runs on ⇧↵ or **Run**.
  - Below each cell: object chips, output, claims and errors.
- **Views** of every object, opened from a chip, the Objects list, or automatically for a scratchpad's first object; or embedded in the text with `::: view`. Kinds:
  - phase plane, plot, contour, surface, curve, cobweb, orbit;
  - domain colouring, linear map, matrix, spectrum;
  - Cayley graph, multiplication table, subgroup lattice, with selection linked between them.
- **Parameters** as sliders: animate, sweep (claims across a range).
- **Inspector** for the selection; **Claims** and **Runs** (open one, or ⇧-click two to compare).
- **Explore:** the maths modules with a formula box and presets, computed in the page by WebAssembly. **Open as scratchpad** turns one into a scratchpad.

**Agent panel** (⌘I): pick an agent found on this machine, ask it something, and watch it work in the transcript.
- Agents: Claude Code, Codex, Gemini CLI, or any ACP command under `[[acp]]` in `theorize.toml`. Each runs with your own sign-in.
- The transcript shows the agent's plan, one line per tool call, and snapshots.
- The agent gets Theorize's tools automatically.
- **Edits** arrive as proposals. They show as cards in the transcript and as inline diffs in the scratchpad; accept or reject each hunk.
- **Running Python** it hasn't run before asks you first: allow once, for the session, or deny.
- **File writes:** writes to scratchpads become proposals; writes to other workspace files ask you; nothing outside the workspace is allowed.
- **History** shows each session's activity: reads, queries, runs, proposals, decisions.

The engine runs inside the app and also serves the workspace socket, so `theorize proposals`, `theorize mcp` clients and agents attach to the same engine.

For browser development: `theorize serve --http 127.0.0.1:7357` in a workspace, `cd web && npx vite`, then open `http://localhost:5173/?ws=ws://127.0.0.1:7357&token=$(cat .theorize/engine.token)`. `?gallery` shows every view kind on sample objects; `?explore` is Explore.

## Try it

```sh
cargo run -p theorize-cli -- run examples/basics/scratch/first.md
```

A scratchpad is Markdown with `th` cells: native maths that the engine evaluates itself.

````markdown
```th
mu = param(0.3, -1, 1)
F(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))
G = D(4)
check G / subgroup(G, r^2) == Z(2) × Z(2)
```
````

`theorize run` prints the objects, params and claims; `theorize check` fails when a claim fails; `theorize serve` holds the workspace for clients on `.theorize/engine.sock`.

## Python cells

````markdown
```python
mu = th.param("mu", 0.3, -1, 1)
F = th.VectorField(lambda x, y: (mu*x - y - x*(x**2 + y**2),
                                 x + mu*y - y*(x**2 + y**2)))
```

```python
cyc = th.limit_cycle(F, near=(0.5, 0))
th.check.approx(cyc.radius(), mu**0.5, tol=1e-3, label="radius = sqrt(mu)")
```
````

Each scratchpad gets its own Python process, started on its first Python cell. `th` is pre-imported:
- `th.param` gives a slider;
- `th.VectorField`, `th.Function`, `th.ComplexFunction`, `th.Curve` and `th.Map` declare what a callable is;
- `th.grad`, `th.jacobian`, `th.hessian` and `th.hvp` take derivatives;
- `th.query`, `th.fixed_points` and `th.limit_cycle` ask the engine's analyses;
- `th.check` records claims.

Functions written with arithmetic, NumPy or torch maths are **traced into native formulas**. The engine then analyses them exactly, and moving `mu` re-evaluates `F` without re-running its cell. Other functions (`math.*`, branches, neural networks) are evaluated in Python, in batches. Tensors, models, SymPy and Sage values become objects too.

The engine looks for Python in this order:
- `THEORIZE_PYTHON`, then `[python] executable` in `theorize.toml`, for example an existing torch environment.
- Otherwise it creates an environment with [uv](https://docs.astral.sh/uv/) from `[python] packs`. The default is `core` (numpy, sympy, python-flint); you can add `torch`, `jax` or `sage` (passagemath), or any PyPI requirement.
- The environment is shared by every workspace with the same packs.

`theorize env` shows what a workspace uses, and `theorize env install` sets it up ahead of time.

## Use it with an agent

```sh
cargo build --release -p theorize-cli
target/release/theorize init my-ideas && cd my-ideas
../target/release/theorize mcp install          # writes .mcp.json for Claude Code
```

The agent can then read scratchpads, add cells and claims, run them, query objects, render views to images with a precise description of what they show, move params and sweep them. Edits arrive as **proposals** you review, each previewed with the claims it would make pass or fail:

```sh
theorize proposals                 # open proposals
theorize proposals show pr_…       # the diff and its preview
theorize proposals accept pr_…     # or reject; --hunks 0,2 for part of one
theorize activity                  # everything agents did
```

Permissions live in `theorize.toml` under `[agents]` (`edit = "never" | "propose" | "direct"`, `run = "never" | "ask" | "allowed"`), or per server with `theorize mcp --edit direct`. Native cells always run. `run` governs Python: without it, an agent can re-run unchanged code that already ran (for example by moving a param) but not new code, and previews never run Python.

## Layout

| Crate | What |
|---|---|
| `theorize-schema` | every type that crosses a boundary; generates TypeScript and JSON Schema (`just codegen`) |
| `theorize-math` | native maths: groups, rings and number theory, linear algebra, ODEs, complex analysis |
| `theorize-expr` | the expression language: parser, `th` cells, evaluation, symbolic derivatives, LaTeX, GLSL |
| `theorize-native` | evaluates `th` cells into native objects and answers queries on them |
| `theorize-engine` | workspaces, documents, the cell graph, params, runs and claims (SQLite), Python hosts and environments, agent sessions, proposals and activity, the socket server |
| `theorize-pyast` | static analysis of Python cells (names defined and read), for the cell graph |
| `theorize-render` | headless views (phase planes, domain colouring, Cayley graphs, lattices…) as PNG plus a text description |
| `theorize-mcp` | the MCP server: tools, resources, permissions |
| `theorize-cli` | the `theorize` binary |
| `theorize-wasm` | WebAssembly bindings of the native runtime for the app |
| `theorize-app` | the macOS app (Tauri 2): the engine in-process, launcher, Python setup |
| `theorize-agents` | the agent panel's backend: an ACP client for agents, MCP over local HTTP for their tools, permission prompts |
| `python/theorize` | the Python host and the `th` API (embedded in the engine; no install needed) |
| `web/` | the app's UI (React 19, TypeScript, CodeMirror 6, KaTeX; Canvas2D/WebGL views), generated types in `web/src/schema/generated` |

`just test`, `just check` and `just example` run the usual tasks; `just e2e` runs the app's core flows in Chrome against a real engine. The Python tests make `target/test-python` with uv the first time; `just test-torch` adds torch to it.

## Design documents
The design documents (decision log, product design, technical design, data model) are kept locally in `docs/` and are not committed.

## Reference
The v1 browser prototype (complex analysis, differential equations, linear & multivariable, groups, rings & number theory) lives in `../math-visualizer`. Its algorithms and tests are ported into `theorize-math`, and its renderers become the app's first view kinds.
