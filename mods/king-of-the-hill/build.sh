#!/usr/bin/env bash
# Makes code.wasm. Needs the target once: rustup target add wasm32-unknown-unknown
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown --target-dir ../../target/mods
cp ../../target/mods/wasm32-unknown-unknown/release/king_of_the_hill.wasm code.wasm
