# Theorize task runner (https://just.systems)

target := "target"

# Run every test.
test:
    cargo test --workspace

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
