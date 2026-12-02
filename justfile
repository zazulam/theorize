# Theorize task runner (https://just.systems)

target := "target"

# Run every test (the Python host tests create target/test-python with uv once).
test:
    cargo test --workspace
    target/test-python/bin/python -m unittest discover -s python/tests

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

# Build the WebAssembly bindings (needs wasm-bindgen-cli for JS glue).
wasm:
    cargo build --release -p theorize-wasm --target wasm32-unknown-unknown
