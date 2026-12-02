# Theorize

An Integrated Math Environment: a desktop app where you write mathematical ideas as documents mixing prose, maths and live code, see every object you create in interactive views, test claims across parameters, and work alongside whatever AI agent you already use. Every run is recorded.

- **Engine:** Rust, one per workspace; owns documents, objects, parameters, queries and records; native maths compiled for the engine and to WebAssembly.
- **Hosts:** Python (PyTorch first, JAX optional, Sage for deep algebra) for values the engine can't hold itself.
- **Clients:** the desktop app (Tauri + TypeScript), the `theorize` CLI, and agents via MCP; the app embeds agents via ACP.

Status: **P1, agents.** The engine runs native scratchpads headlessly and serves them to any MCP agent; the Python host and the desktop app come next.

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

Permissions live in `theorize.toml` under `[agents]` (`edit = "never" | "propose" | "direct"`, `run = "never" | "ask" | "allowed"`), or per server with `theorize mcp --edit direct`. Native cells always run; `run` governs host code.

## Layout

| Crate | What |
|---|---|
| `theorize-schema` | every type that crosses a boundary; generates TypeScript and JSON Schema (`just codegen`) |
| `theorize-math` | native maths: groups, rings and number theory, linear algebra, ODEs, complex analysis |
| `theorize-expr` | the expression language: parser, `th` cells, evaluation, symbolic derivatives, LaTeX, GLSL |
| `theorize-native` | evaluates `th` cells into native objects and answers queries on them |
| `theorize-engine` | workspaces, documents, the cell graph, params, runs and claims (SQLite), agent sessions, proposals and activity, the socket server |
| `theorize-render` | headless views (phase planes, domain colouring, Cayley graphs, lattices…) as PNG plus a text description |
| `theorize-mcp` | the MCP server: tools, resources, permissions |
| `theorize-cli` | the `theorize` binary |
| `theorize-wasm` | WebAssembly bindings of the native runtime for the app |

`just test`, `just check` and `just example` run the usual tasks.

## Design documents
The design documents (decision log, product design, technical design, data model) are kept locally in `docs/` and are not committed.

## Reference
The v1 browser prototype (complex analysis, differential equations, linear & multivariable, groups, rings & number theory) lives in `../math-visualizer`. Its algorithms and tests are ported into `theorize-math`, and its renderers become the app's first view kinds.
