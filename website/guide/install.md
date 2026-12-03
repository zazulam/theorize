# Install

Download the latest build from [Releases](https://github.com/zazulam/theorize/releases/latest).

| | File | |
|---|---|---|
| **macOS** 13+, Apple silicon | `Theorize_<version>_arm64.dmg` | Open it and drag Theorize to Applications. Signed and notarized by Apple. |
| **Windows** 10/11, x64 | `Theorize_<version>_x64-setup.exe` | Run the installer. It isn’t code-signed, so SmartScreen may warn: choose **More info → Run anyway**. |
| **Linux** x64 (Ubuntu 22.04+, Debian 12+, Fedora…) | `.deb`, `.rpm` or `.AppImage` | `sudo apt install ./Theorize_<version>_amd64.deb`, `sudo dnf install ./Theorize-<version>-1.x86_64.rpm`, or `chmod +x` the AppImage and run it. |

Shortcuts shown with ⌘ use Ctrl on Windows and Linux.

## First launch

Choose **Lessons** to start learning, an **example**, or **New workspace**. A workspace
is any folder: Theorize adds a `theorize.toml` and keeps its state in `.theorize/`.

## Python

Python is only needed for Python cells. The first time a workspace runs one, Theorize
sets up an environment for you with [uv](https://docs.astral.sh/uv/), shared by
workspaces with the same packages. Install uv once:

::: code-group

```sh [macOS]
brew install uv
```

```sh [Linux]
curl -LsSf https://astral.sh/uv/install.sh | sh
```

```sh [Windows]
winget install astral-sh.uv
```

:::

To use an environment you already have, set it in the workspace’s `theorize.toml`:

```toml
[python]
executable = "/path/to/venv/bin/python"   # or: packs = ["core", "torch", "sage"]
```

The engine looks for Python in this order:

- `THEORIZE_PYTHON`, then `[python] executable` in `theorize.toml`;
- otherwise an environment made with uv from `[python] packs`. The default is `core`
  (NumPy, SymPy, python-flint); you can add `torch`, `jax`, `sage` (passagemath),
  `boost` (scikit-learn, XGBoost, LightGBM), or any PyPI requirement.

`theorize env` shows what a workspace uses, and `theorize env install` sets it up ahead
of time (see [the command line](/guide/agents#the-command-line)).
