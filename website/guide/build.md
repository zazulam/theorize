# Build from source

::: code-group

```sh [macOS]
xcode-select --install                     # Apple's compilers, codesign, notarytool
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust (stable)
brew install node just uv                  # Node 22+, the task runner, Python environments
```

```sh [Linux (Ubuntu, Debian)]
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust (stable)
sudo apt install build-essential libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev libxdo-dev libssl-dev
# plus Node 22+, just and uv from your package manager or their installers
```

```sh [Windows]
# First: Visual Studio C++ Build Tools ("Desktop development with C++") and Git for Windows
winget install Rustlang.Rustup OpenJS.NodeJS.LTS Casey.Just astral-sh.uv
# Run just from Git Bash: its recipes are shell commands.
```

:::

Then, on every platform:

```sh
rustup target add wasm32-unknown-unknown
cargo install tauri-cli --version "^2" --locked
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cd web && npm ci && cd ..
```

## Build and run

```sh
just app      # the app and its installers, under target/release/bundle/
just dev      # the app against the Vite dev server, with hot reload
just build    # the CLI: target/release/theorize
```

`just test` runs the Rust, Python and TypeScript tests, `just e2e` the app’s flows in
Chrome against a real engine (Google Chrome must be installed), and `just check` the
lints.

If you’ll commit, turn on the secret scan as well:

```sh
brew install gitleaks                      # or your package manager
git config core.hooksPath .githooks        # refuses commits that add secrets
```

## This website

The site is built with [VitePress](https://vitepress.dev) from `website/`. The help pages
and the course list are generated from `help/` and `lessons/courses/`, so the app and the
site share one source:

```sh
just wasm                     # the maths shorthand compiler the site uses
cd website && npm ci
npm run dev                   # http://localhost:5173/theorize/
```
