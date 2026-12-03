---
title: Jupyter notebooks as hosts
summary: Attach a Jupyter kernel to a scratchpad, so the notebook's objects, sliders and claims appear in Theorize, and Theorize evaluates the notebook's own functions and models.
keywords: [jupyter, notebook, ipykernel, kernel, %load_ext, %theorize, attach, host, vs code, jupyterlab, interop]
related: [history/runs, ml/models, views/optimizer]
---
# Jupyter notebooks as hosts

Keep working in a notebook and still get Theorize's views, analyses and claims. The
notebook's kernel becomes the Python side of one scratchpad.

## Set up once per workspace

You need Jupyter itself (JupyterLab, Jupyter Notebook, or VS Code with its Jupyter
extension) and the `theorize` command-line tool, which isn't installed with the app:
build it from a source checkout with [Rust](https://rustup.rs),
`cargo install --locked --path crates/theorize-cli`. Then:

```sh
theorize env jupyter
```

This adds the `jupyter` pack (ipykernel) to the workspace's Python and registers a
kernel named **Theorize (*workspace name*)** for JupyterLab, Jupyter Notebook and VS Code.
Pick that kernel in your notebook. It loads the extension by itself. (On another
kernel, with the `theorize` package importable, run `%load_ext theorize` first.)

## Attach

The Theorize app (or `theorize serve`) must be open on the workspace. Then in the
notebook:

```python
%theorize attach scratch/notebook.md
```

From then on:

- **Each cell you run** is mirrored into `scratch/notebook.md` as a Python cell and
  recorded as a run labelled *notebook*. Magics (`%time …`) and shell lines (`!ls`) are
  kept as comments.
- **Objects** the cell defines or changes appear in Theorize's object list with their views:
  a `th.VectorField` gets a phase plane, a `th.Model` gets the Hessian view, a big array gets
  its spectrum, and so on.
- **`th.param`** declares a slider in the app. Moving it changes the value the notebook
  sees, and objects that depend on it update in the app.
- **`th.check`** claims are recorded with the run, and appear in the claims list and run
  comparisons.
- **The engine uses the kernel as the scratchpad's Python host.** Views and queries
  evaluate the notebook's own functions, models and arrays (nothing is copied or
  pickled). Running the scratchpad in the app runs its cells in the notebook's namespace.

`%theorize status` shows the connection; `%theorize detach` stops it (the kernel keeps
running, and the scratchpad keeps what was recorded).

## Good to know

- One notebook per scratchpad. Attaching another kernel to the same scratchpad replaces the
  first one as its host.
- Re-running a notebook cell updates its mirrored cell in place: cells keep their identity
  by Jupyter's cell ID.
- Interrupting the kernel (■ in Jupyter) interrupts the notebook. Requests from the app are
  answered on a background thread and finish on their own.
- If the app closes, the next cell you run says it couldn't record it. Run `%theorize attach`
  again once the app is back.
