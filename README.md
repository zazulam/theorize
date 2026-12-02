# Theorize

An Integrated Math Environment: a desktop app where you write mathematical ideas as documents mixing prose, maths and live code, see every object you create in interactive views, test claims across parameters, and work alongside whatever AI agent you already use. Every run is recorded.

- **Engine:** Rust, one per workspace; owns documents, objects, parameters, queries and records; native maths compiled for the engine and to WebAssembly.
- **Hosts:** Python (PyTorch first, JAX optional, Sage for deep algebra) for values the engine can't hold itself.
- **Clients:** the desktop app (Tauri + TypeScript), the `theorize` CLI, and agents via MCP; the app embeds agents via ACP.

Status: **design phase**. No application code yet.

## Design documents
The design documents (decision log, product design, technical design, data model) are kept locally in `docs/` and are not committed.

## Reference
The v1 browser prototype (complex analysis, differential equations, linear & multivariable, groups, rings & number theory) lives in `../math-visualizer`. Its algorithms and tests are ported into `theorize-math`, and its renderers become the app's first view kinds.
