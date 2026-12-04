---
title: Using definitions from another scratchpad
summary: Import functions, fields, groups and sliders from another scratchpad with `from lib/dynamics import F`, from libraries on GitHub, from your own library shared by all your workspaces, and your own Python modules.
keywords: [import, from, library, libraries, reuse, module, share, definitions, scratchpad, python import, slider copy, github, my library]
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
- Only native definitions are imported, so adding a library never runs its code on your
  computer.
- `theorize.toml` and `libraries.lock` say which libraries the workspace uses. Someone who
  clones the workspace gets them with **Download missing** (or
  `theorize library update --locked`), at the same commits.
- Inside a library, scratchpads import each other by their paths in it.
- From the terminal: `theorize library add github:someone/dynamics-lib --name dynamics`,
  `theorize library update`, `theorize library remove dynamics`, `theorize library`.

## Your library

Your library is a folder of your own scratchpads that every workspace can import from,
as `my/…`:

```text
from my/hopf import F
```

It lives in `~/Theorize Library` (set `THEORIZE_LIBRARY` to put it elsewhere). To add a
scratchpad, run **Add this scratchpad to your library** from the command bar (or
`theorize library mine hopf.md`): it is copied there, and `from my/hopf import …` works
in any workspace. The folder is an ordinary workspace: open it in Theorize to edit what's
in it. Scratchpads that import from it pick up changes the next time they run.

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
