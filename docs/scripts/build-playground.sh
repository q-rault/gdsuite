#!/bin/sh
# Builds the playground (docs/playground) as WebAssembly into
# public/playground.wasm, which the Playground page loads.
set -eu
cd "$(dirname "$0")/../playground"
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/gdsuite_playground.wasm ../public/playground.wasm
