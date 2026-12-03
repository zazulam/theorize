# Agents and the command line

## In the app

The agent panel (⌘I) runs Claude Code, Codex, Gemini CLI or any ACP agent on the open
workspace, with a transcript, inline proposals and permission prompts. The agent can read
scratchpads, add cells and claims, run them, query objects, render views to images with a
precise description of what they show, move parameters and sweep them.

Edits arrive as **proposals** you review, each previewed with the claims it would make
pass or fail.

## Permissions

Permissions live in `theorize.toml` under `[agents]`:

```toml
[agents]
edit = "propose"   # "never" | "propose" | "direct"
run = "ask"        # "never" | "ask" | "allowed"
```

Native cells always run. `run` governs Python: without it, an agent can re-run unchanged
code that already ran (for example by moving a parameter) but not new code, and previews
never run Python.

## The command line

The app doesn’t put a `theorize` command on your PATH. To use it from a terminal, build it
from a source checkout (you need [Rust](https://rustup.rs)):

```sh
cargo install --locked --path crates/theorize-cli   # installs ~/.cargo/bin/theorize
theorize init my-ideas && cd my-ideas
theorize mcp install                                 # writes .mcp.json for Claude Code
```

Then any MCP agent can use the workspace from a terminal, the same way the panel does:

```sh
theorize proposals                 # open proposals
theorize proposals show pr_…       # the diff and its preview
theorize proposals accept pr_…     # or reject; --hunks 0,2 for part of one
theorize activity                  # everything agents did
```

Other commands:

| Command | What it does |
|---|---|
| `theorize run doc.md` | Run a scratchpad headlessly |
| `theorize check` | Run every scratchpad and fail if any claim fails (for CI) |
| `theorize runs doc.md` | Its run history ([Runs](/help/history/runs)) |
| `theorize export doc.md` | A self-contained HTML page ([Export](/help/history/export)) |
| `theorize env` | The workspace’s Python environment; `env install`, `env list`, `env prune` |
| `theorize env jupyter` | Register a Jupyter kernel ([Jupyter](/help/interop/jupyter)) |
| `theorize lessons check` | Check a course’s exercises ([Writing lessons](/help/lessons/authoring)) |
| `theorize serve` | Serve the workspace to other clients while the app is closed |

In a Lessons workspace the agent also has the **quiz** skill: the MCP prompt `quiz` (in
Claude Code, `/mcp__theorize__quiz`) runs the same adaptive quizzes as **Quiz me**.
