---
title: Using definitions from another scratchpad
summary: Import functions, fields, groups and sliders from another scratchpad with `from lib/dynamics import F`, and your own Python modules from the workspace.
keywords: [import, from, library, reuse, module, share, definitions, scratchpad, python import, slider copy]
related: [reference/language, reference/functions]
---
# Using definitions from another scratchpad

Write a definition once, in a scratchpad of its own, and use it anywhere in the workspace.

## A library is an ordinary scratchpad

Any scratchpad can be a library. Say `lib/dynamics.md` holds a model:

```th
mu = param(0.3, -1, 1)
F(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))
r(mu) = sqrt(mu)            # radius of the limit cycle
check r(0.25) == 0.5
```

## Importing

In a native cell of another scratchpad, name the library by its path from the workspace
folder (without `.md`) and list what you want:

```th
from lib/dynamics import F, r
J = jacobian(F, (0, 0))
check tr(J) ~= 2*mu "trace at the origin is 2μ"
check r(mu) ~= sqrt(mu)
```

`from lib/dynamics import F as hopf` gives a name of your own. Brackets and a line per
name work too, as in Python.

- **Only what you list comes in.** Helpers the library uses stay in the library; its
  claims are checked there, not in your scratchpad.
- **Changes reach you.** Edit the library and the cells that import from it re-run, in
  every open scratchpad.
- **Libraries can import from other libraries.** Two scratchpads that import each other
  in a circle are an error.
- **Only native (`th`) definitions can be imported for now.** A name a Python cell
  defines can't be, nor anything that depends on one.

## Sliders come along, as your own copy

`F` uses the slider `mu`, so importing `F` brings `mu` into your scratchpad too: it
appears with your parameters, marked "from lib/dynamics", and your cells can use it.

It is your scratchpad's own copy:

- Moving it changes your scratchpad only, not the library and not other scratchpads that
  import the same thing. So two scratchpads can look at `mu = 0.3` and `mu = -0.5` side by
  side.
- It starts at the library's value. Until you move it, it follows the library: change the
  default in the library and your copy changes too.
- Its ⋯ menu's **Reset to library value** puts it back.

A slider keeps its name, so it can't be renamed with `as`, and a name your scratchpad
already defines can't be taken by an imported slider: rename one of them.

## Your own Python modules

Python cells run with the workspace folder as their working directory, so Python files
there import as usual:

```python
import mytools                 # mytools.py at the top of the workspace
from lib.fitting import fit    # lib/fitting.py
```

Python keeps a module once it is imported: after editing `mytools.py`, run
`importlib.reload(mytools)` (with `import importlib`) to pick up the change.
