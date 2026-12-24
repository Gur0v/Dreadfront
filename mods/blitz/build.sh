#!/usr/bin/env bash
# Makes the library for this system. The game has to come from the same sources and compiler.
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --package blitz
case "$(uname)" in
    Darwin) cp ../../target/release/libblitz.dylib native.dylib ;;
    Linux) cp ../../target/release/libblitz.so native.so ;;
    *) cp ../../target/release/blitz.dll native.dll ;;
esac
