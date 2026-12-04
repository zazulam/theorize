<p align="center">
  <img src="assets/readme/icon.png" width="96" alt="Theorize">
</p>

<h1 align="center">Theorize</h1>

<p align="center">
  <b>An integrated maths environment.</b><br>
  Write mathematics as live documents, see every object you make, check what you claim,<br>
  learn with built-in courses, and work with your AI agent alongside.
</p>

<p align="center">
  <a href="https://zazulam.github.io/theorize/"><b>Website and docs</b></a> ·
  <a href="https://github.com/zazulam/theorize/releases/latest"><b>Download</b></a> ·
  <a href="https://zazulam.github.io/theorize/courses"><b>Courses</b></a>
</p>

<p align="center">
  <img src="assets/readme/van-der-pol.gif" width="880" alt="The Van der Pol oscillator: dragging mu stretches its limit cycle from a circle into a relaxation oscillation, with trajectories winding onto it">
</p>

Theorize is a desktop app (macOS, Linux and Windows) for doing mathematics the way you'd do it on paper,
with a computer that understands what you wrote:

- **Live scratchpads**: Markdown with typeset maths and cells, in Theorize's own maths
  language (instant, no setup) or Python (NumPy, SymPy, PyTorch, JAX, Sage). Cells re-run
  as you type.
- **Every object has views**: phase planes, plots, surfaces, domain colouring, linear
  maps, spectra, Cayley graphs, subgroup lattices, character tables, models and their
  loss landscapes, all interactive and linked.
- **Claims you can trust**: `check` a statement and Theorize tests it on every run, across
  parameter sliders and sweeps, and records the result.
- **Lessons and quizzes**: six courses from first principles, with checked exercises,
  and quizzes your AI agent writes for you and adapts as you go.
- **Your agent, in the loop**: Claude Code, Codex, Gemini CLI or any ACP/MCP agent can
  read, run, query and propose edits you review.
- **History**: every run is recorded; reopen it, compare two, freeze a figure, export a
  self-contained HTML page. A Jupyter kernel can drive a scratchpad, too.

## Install

Download the latest build from [Releases](../../releases):

| | File | |
|---|---|---|
| **macOS** 13+, Apple silicon | `Theorize_<version>_arm64.dmg` | Open it and drag Theorize to Applications. Signed and notarized by Apple. |
| **Windows** 10/11, x64 | `Theorize_<version>_x64-setup.exe` | Run the installer. It isn't code-signed yet, so SmartScreen may warn: choose **More info → Run anyway**. |
| **Linux** x64 (Ubuntu 22.04+, Debian 12+, Fedora…) | `.deb`, `.rpm` or `.AppImage` | `sudo apt install ./Theorize_<version>_amd64.deb`, `sudo dnf install ./Theorize-<version>-1.x86_64.rpm`, or `chmod +x` the AppImage and run it. |

Shortcuts shown with ⌘ use Ctrl on Windows and Linux.

On first launch, choose **Lessons** to start learning, an **example**, or **New
workspace** (any folder; Theorize adds a `theorize.toml` and keeps its state in
`.theorize/`).

**Python** is only needed for Python cells. The first time a workspace runs one,
Theorize sets up an environment for you with [uv](https://docs.astral.sh/uv/), shared by
workspaces with the same packages. Install uv once: `brew install uv` on macOS,
`curl -LsSf https://astral.sh/uv/install.sh | sh` on Linux, or `winget install astral-sh.uv`
on Windows. To use an environment
you already have, set it in the workspace's `theorize.toml`:

```toml
[python]
executable = "/path/to/venv/bin/python"   # or: packs = ["core", "torch", "sage"]
```

## Learn with lessons

<p align="center">
  <img src="assets/readme/exercise.gif" width="880" alt="Answering an exercise: a wrong answer is marked, the right one turns the exercise done">
</p>

**Launcher → Lessons** creates a Lessons workspace with six courses, each starting
from the beginning:

| Course | Lessons | From → to |
|---|---|---|
| Linear algebra | 9 | vectors → eigenvalues and the SVD |
| Calculus and differential equations | 9 | functions and limits → phase planes |
| Abstract algebra | 9 | symmetry → quotients, rings and characters |
| Probability and the maths of machine learning | 9 | counting → backpropagation |
| Transformers | 9 | tokens and learned embeddings → training a small transformer |
| Gradient boosting and tree ensembles | 7 | decision trees → XGBoost, LightGBM and reading a model |

Every lesson is live: change the examples, drag the sliders, add cells. Each exercise has
an answer cell (replace `???`), a hidden check that marks it as you type without giving
the answer away, hints, and a worked solution. The **Lessons** panel tracks your
progress.

**More courses** come from GitHub or a folder: **+** in the Lessons panel, or
`theorize lessons add github:owner/repo`. To write and share your own, see
[Write your first course](https://zazulam.github.io/theorize/help/lessons/first-course) and
[Publishing a course](https://zazulam.github.io/theorize/help/lessons/publishing).

<p align="center">
  <img src="assets/readme/lesson.png" width="880" alt="A linear algebra lesson: a matrix shown as a map of the plane">
</p>

**Quiz me** asks your AI agent for a quiz on a lesson. It reads the lesson and your past
attempts, writes fresh questions (calculations and concept questions), and Theorize checks
every question before you see it. Submit for your score; the agent then goes through what
you missed like an oral exam, and the next quiz leans into it.

<p align="center">
  <img src="assets/readme/quiz.png" width="880" alt="A submitted quiz: the score, a question marked wrong, and its solution">
</p>

## A tour

<p align="center">
  <img src="assets/readme/complex-poles.gif" width="880" alt="Domain colouring of (z^3 - 1)/(z^2 - c): dragging c moves two poles past the cube roots of unity">
</p>

<table>
<tr>
<td width="50%"><img src="assets/readme/scratchpad.png" alt="A native scratchpad with a phase plane, claims and parameters"></td>
<td width="50%"><img src="assets/readme/algebra.png" alt="The symmetries of a square and their Cayley graph"></td>
</tr>
<tr>
<td><b>Scratchpads.</b> A Hopf bifurcation in four lines: the vector field, its Jacobian, claims about it, and a phase plane that finds the limit cycle.</td>
<td><b>Algebra.</b> Groups, subgroups, quotients, rings and character tables, native and exact; Cayley graphs, tables and lattices linked by selection.</td>
</tr>
<tr>
<td colspan="2"><img src="assets/readme/transformer.png" alt="A tiny transformer trained in a lesson, with its learned attention and model view"></td>
</tr>
<tr>
<td colspan="2"><b>Machine learning.</b> Models, data and optimizers are objects too: loss slices, Hessian spectra, the edge of stability, equivariance tests; tree ensembles from scikit-learn, XGBoost and LightGBM with their training curves, trees, partial dependence and per-prediction attributions. Here a small transformer learns to reverse sequences, and its attention shows how.</td>
</tr>
</table>

### The maths language

````markdown
```th
mu = param(0.3, -1, 1)                       # a slider
F(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))
J = jacobian(F, (0, 0))
check tr(J) ~= 2*mu "trace at the origin is 2μ"
G = D(4)
check G / subgroup(G, r^2) == Z(2) × Z(2)    # groups compare up to isomorphism
```
````

### Python cells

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

### Agents from the terminal

The app doesn't put a `theorize` command on your PATH. To use it from a terminal, build it
from a source checkout (you need [Rust](https://rustup.rs); see
[Build from source](#build-from-source) for the rest):

```sh
cargo install --locked --path crates/theorize-cli   # installs ~/.cargo/bin/theorize
theorize init my-ideas && cd my-ideas
theorize mcp install                                 # writes .mcp.json for Claude Code
```

The agent can then read scratchpads, add cells and claims, run them, query objects, render views to images with a precise description of what they show, move params and sweep them. Edits arrive as **proposals** you review, each previewed with the claims it would make pass or fail:

```sh
theorize proposals                 # open proposals
theorize proposals show pr_…       # the diff and its preview
theorize proposals accept pr_…     # or reject; --hunks 0,2 for part of one
theorize activity                  # everything agents did
```

Permissions live in `theorize.toml` under `[agents]` (`edit = "never" | "propose" | "direct"`, `run = "never" | "ask" | "allowed"`), or per server with `theorize mcp --edit direct`. Native cells always run. `run` governs Python: without it, an agent can re-run unchanged code that already ran (for example by moving a param) but not new code, and previews never run Python.

In a Lessons workspace the agent also has the **quiz** skill: the MCP prompt `quiz` (in
Claude Code, `/mcp__theorize__quiz`) runs the same adaptive quizzes as **Quiz me**.

Inside the app, the agent panel (⌘I) runs the same agents with a transcript, inline
proposals and permission prompts.

## Build from source

On macOS 13+ with [Homebrew](https://brew.sh):

```sh
xcode-select --install                     # Apple's compilers, codesign, notarytool
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust (stable)
brew install node just uv                  # Node 22+, the task runner, Python environments
rustup target add wasm32-unknown-unknown
cargo install tauri-cli --version "^2" --locked
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cd web && npm ci && cd ..
```

On **Linux**, install Rust, Node 22+, [just](https://just.systems) and uv the same way
(your package manager or their installers), plus the WebKitGTK libraries Tauri needs, e.g. on
Ubuntu/Debian:

```sh
sudo apt install build-essential libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev
```

On **Windows**, install the [Visual Studio C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
("Desktop development with C++") and [Git for Windows](https://git-scm.com/download/win), then
`winget install Rustlang.Rustup OpenJS.NodeJS.LTS Casey.Just astral-sh.uv`. Run `just` from
Git Bash: its recipes are shell commands.
Then, on both, the same `rustup target add` / `cargo install` / `npm ci` steps as above.
`just app` builds the platform's installers (`.deb`, `.rpm` and AppImage on Linux; an
installer `.exe` and `.msi` on Windows) under `target/release/bundle/`.

`just e2e` also drives [Google Chrome](https://www.google.com/chrome/), which must be
installed. If you'll commit, turn on the secret scan as well:

```sh
brew install gitleaks
git config core.hooksPath .githooks        # refuses commits that add secrets
```

Then:

```sh
just app      # the app and its installers, under target/release/bundle/
just dev      # the app against the Vite dev server, with hot reload
just build    # the CLI: target/release/theorize
```

`just test` runs the Rust, Python and TypeScript tests, `just e2e` the app's flows in
Chrome against a real engine, and `just check` the lints. Signed, notarized releases:
see [RELEASING.md](RELEASING.md).

For the web UI in a browser (with `theorize` installed as above): `theorize serve --http 127.0.0.1:7357` in a workspace,
`cd web && npx vite`, then open
`http://localhost:5173/?ws=ws://127.0.0.1:7357&token=$(cat .theorize/engine.token)`.

### Layout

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
| `theorize-app` | the desktop app (Tauri 2) for macOS, Linux and Windows: the engine in-process, launcher, Python setup |
| `theorize-agents` | the agent panel's backend: an ACP client for agents, MCP over local HTTP for their tools, permission prompts |
| `python/theorize` | the Python host and the `th` API (embedded in the engine; no install needed) |
| `web/` | the app's UI (React 19, TypeScript, CodeMirror 6, KaTeX; Canvas2D/WebGL views), generated types in `web/src/schema/generated` |

`just test`, `just check` and `just example` run the usual tasks; `just e2e` runs the app's core flows in Chrome against a real engine. The Python tests make `target/test-python` with uv the first time; `just test-torch` adds torch to it.

## Documentation

The [website](https://zazulam.github.io/theorize/) has the guide, the course list and every
help page. It is built from `website/`, with the help pages and courses generated from
`help/` and `lessons/courses/`: `just site` runs it locally.

## License

[MIT](LICENSE).
