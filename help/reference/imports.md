---
title: Using definitions from another scratchpad
summary: Import functions, fields, groups, sliders and Python definitions from another scratchpad with `from lib/dynamics import F`, from libraries on GitHub, from your own library shared by all your workspaces, and your own Python modules.
keywords: [import, from, library, libraries, reuse, module, share, definitions, scratchpad, python import, python definitions, slider copy, github, my library, allow python]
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

## Python definitions

Names a Python cell defines import the same way. Say `lib/fit.md` has

```python
import numpy as np
a = th.param("a", 0.5, 0, 1)
def g(x):
    return np.tanh(a * x)
```

Then `from lib/fit import g` in a native cell of another scratchpad runs that Python cell
in your scratchpad's Python (in a namespace of the library's own, so its other names
don't mix with yours) and `g` becomes your scratchpad's own Python object:

- Native cells use it like any Python function: `plot g`, `check g(0) == 0`.
- Your Python cells can call it too: `y = g(2.0)`.
- Its slider `a` comes along as your own copy, like a native one.
- The library's Python isn't run again each time: only when its code, or a value it
  uses from the library's native cells, changes. Moving a slider it reads only inside
  functions just changes what they return.

Its printed output isn't shown in your scratchpad, and its claims are checked in the
library, not here.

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

## Libraries from GitHub or a folder

Someone's collection of scratchpads (a GitHub repository, or a folder) can be added to a
workspace as a library. Open **Libraries…** from the command bar (⌘K), give the source
(`github:someone/dynamics-lib`, a github.com link, or a folder) and, if you like, the name
to import it by; then:

```text
from dynamics/hopf import F
```

imports `F` from the library's `hopf.md`. The Libraries dialog lists each library's
scratchpads with what they define; click one to copy its import line.

- A library is pinned to the commit it was fetched at (recorded in `libraries.lock`) and
  kept in `.theorize/libraries/`, apart from your scratchpads, so it can't be changed by
  mistake. **Update** fetches the newest version, and the scratchpads that import from it
  re-run.
- Adding a library never runs its code on your computer by itself. Native definitions are
  safe to import. Python definitions would run the library's Python here, so they import
  only once you **Allow Python** for that library in Libraries (or `theorize library
  allow-python dynamics`). Only allow it for code you trust: like any Python, it can
  read and change your files.
- `theorize.toml` and `libraries.lock` say which libraries the workspace uses. Someone who
  clones the workspace gets them with **Download missing** (or
  `theorize library update --locked`), at the same commits.
- Inside a library, scratchpads import each other by their paths in it.
- From the terminal: `theorize library add github:someone/dynamics-lib --name dynamics`
  (add `--allow-python` to allow its Python), `theorize library update`,
  `theorize library remove dynamics`, `theorize library`.

## Your library

Your library is a folder of your own scratchpads that every workspace can import from,
as `my/…`:

```text
from my/hopf import F
```

It lives in `~/Theorize Library` (set `THEORIZE_LIBRARY` to put it elsewhere). To add a
scratchpad, run **Add this scratchpad to your library** from the command bar (or
`theorize library mine hopf.md`): it is copied there, and `from my/hopf import …` works
in any workspace. The folder is an ordinary workspace: open it in Theorize (or any
editor) to edit what's in it. When you save a change there, the open scratchpads that
import it re-run. Its Python definitions import without asking: it's your own code.

A scratchpad that imports from `my/…` only works where that library is: to share it
with someone, share the library too (as a GitHub repository they add as a library).

## Your own Python modules

Python cells run with the workspace folder as their working directory, so Python files
there import as usual:

```python
import mytools                 # mytools.py at the top of the workspace
from lib.fitting import fit    # lib/fitting.py
```

Python keeps a module once it is imported: after editing `mytools.py`, run **Restart
Python** from the command bar (or `importlib.reload(mytools)`) to pick up the change.
