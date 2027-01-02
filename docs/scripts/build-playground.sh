#!/bin/sh
# Builds the playground (docs/playground) as WebAssembly into
# public/playground.wasm, which the Playground page loads.
set -eu
cd "$(dirname "$0")/../playground"
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/gdsuite_playground.wasm ../public/playground.wasm
# The reference pages about Godot (warnings, versions), from the same
# gdanalyzer: fails when a warning's example no longer gives its warning.
# Not in release: it runs once, for a second, and takes 40 s to build so.
cargo run --example reference -- ../lib/generated/godot-reference.json
