# Theorize task runner (https://just.systems)

target := "target"

# Run every test (the Python host tests create target/test-python with uv once).
test:
    cargo test --workspace
    target/test-python/bin/python -m unittest discover -s python/tests
    cd web && npm run typecheck && npm test

# Add torch to the test Python, so the torch tests run too.
test-torch:
    uv pip install --python target/test-python/bin/python torch

# Lints and formatting, as CI runs them.
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo build -p theorize-wasm --target wasm32-unknown-unknown

# Build the CLI (`target/release/theorize`).
build:
    cargo build --release -p theorize-cli

# Generate TypeScript types and JSON Schemas from theorize-schema.
codegen out="web/schema/generated":
    cargo run -q -p theorize-schema --example codegen -- {{out}}

# Run the example scratchpad headlessly.
example:
    cargo run -q -p theorize-cli -- run examples/basics/scratch/first.md

# Build the WebAssembly bindings and their JS glue for the app (needs wasm-bindgen-cli 0.2.130).
wasm:
    cargo build --release -p theorize-wasm --target wasm32-unknown-unknown
    wasm-bindgen --target web --out-dir web/src/wasm/pkg target/wasm32-unknown-unknown/release/theorize_wasm.wasm

# Build the macOS app bundle (Theorize.app and a .dmg under target/release/bundle).
app:
    cd crates/theorize-app && cargo tauri build

# A signed, notarized Theorize.app and DMG (see RELEASING.md).
release:
    scripts/macos-release.sh

# Signed but not notarized (a quick local check of signing).
sign:
    scripts/macos-release.sh --sign-only

# Run the app against the Vite dev server.
dev:
    cd web && (npx vite --port 5173 &) && cd ../crates/theorize-app && cargo run

# The app's core flows, end to end in Chrome (needs `cargo build -p theorize-cli`).
e2e:
    cargo build -p theorize-cli
    cd web && npx playwright test

# Regenerate the UI's TypeScript types from the schema crate.
types:
    cd web && npm run codegen

# The website (website/) with live reload: http://localhost:5173/theorize/ (needs `just wasm` once).
site:
    cd website && npm install && npm run dev

# Build the website into website/.vitepress/dist, as GitHub Pages does.
site-build:
    cd website && npm ci && npm run build

# Re-record the GIFs in assets/readme from examples/showcase (needs gifski and Google Chrome).
media:
    cargo build -p theorize-cli
    cd web && npx playwright test -c playwright.media.config.ts
