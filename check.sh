#!/usr/bin/env bash
# Everything that has to pass before a commit; GitHub runs the same.
# Needs cargo-deny and typos: cargo install --locked cargo-deny typos-cli
set -euo pipefail
cd "$(dirname "$0")"

# Leave the desktop usable: lowest priority, half the cores.
if [[ -z "${CI:-}" ]]; then
    renice -n 19 -p $$ >/dev/null
    if command -v taskset >/dev/null; then
        taskset -cp "0-$((($(nproc) + 1) / 2 - 1))" $$ >/dev/null
    fi
fi

step() {
    printf '\n== %s\n' "$*"
    "$@"
}

step cargo fmt --all --check
step typos
step cargo deny --log-level error check
step cargo clippy --release --locked --workspace --all-targets -- --deny warnings
step cargo test --release --locked --workspace --quiet
printf '\nAll good.\n'
