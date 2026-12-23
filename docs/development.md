# Development

## Building

`cargo run --release` builds and starts the game. rustup picks the toolchains: stable Rust for almost everything, and a
pinned nightly for the shaders in `crates/shaders`.

When you update rust-gpu, update the nightly in `crates/shaders/rust-toolchain.toml` with it. Each release works with
exactly one.

## Installing on Linux

From the project's folder, this adds the game and its icon to the app menu:

```bash
cargo install --locked --path crates/game
install -Dm644 assets/icon.svg ~/.local/share/icons/hicolor/scalable/apps/dreadfront.svg
install -Dm644 assets/dreadfront.desktop -t ~/.local/share/applications
sed -i "s|^Exec=.*|Exec=$HOME/.cargo/bin/dreadfront|" ~/.local/share/applications/dreadfront.desktop
```

The last line is for desktops that don't look for programs in `~/.cargo/bin`. On Wayland the taskbar icon comes from
these files too. After changing the code, run the first line again.

## Checks

`./check.sh` runs everything that has to pass: formatting, spelling, dependencies, lints and tests. It runs at low
priority on half the cores, and GitHub runs the same on every push to `main`. It needs two tools:

```bash
cargo install --locked cargo-deny typos-cli
```

The settings are in `rustfmt.toml`, `typos.toml`, `deny.toml`, `clippy.toml` and the `[workspace.lints]` part of
`Cargo.toml`.

## Tests

`cargo test --release --workspace` runs them all. The ones for the game play through the real mouse and key handlers and
draw real frames, so they need a graphics driver. To keep the pictures:

```bash
mkdir -p target/shots && DREADFRONT_SHOTS=$PWD/target/shots cargo test --release -p dreadfront draws
```

## Measuring the simulation

This plays 12 minutes on map 1 with Impossible nations (0 is Easy, 3 is Impossible). It prints how long ticks take, and
a checksum of the match:

```bash
cargo run --release -p sim --example bench 12 1 3
```

A change that shouldn't affect the rules has to keep the checksum.

This plays two difficulties against each other with equal bonuses, on 20 maps for 15 minutes each, and swaps sides:

```bash
cargo run --release -p sim --example arena impossible hard 20 15
```

Use it for any change to the AI. The results vary a lot from map to map, so mind the "give or take", and check a new
setting on maps you didn't tune it on.

## Commits

They follow [Conventional Commits](https://www.conventionalcommits.org), such as `fix: keep boats off lakes`.
