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
# The crates for WebAssembly aren't in the workspace.
for crate in kit mods/king-of-the-hill; do
    step cargo fmt --check --manifest-path "$crate/Cargo.toml"
    step cargo clippy --locked --manifest-path "$crate/Cargo.toml" --target-dir target/mods -- --deny warnings
done
step cargo test --release --locked --workspace --quiet
printf '\nAll good.\n'
