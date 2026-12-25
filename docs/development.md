# Development

## Building

`cargo run --release` builds and starts the game. rustup picks the toolchains. That's stable Rust for almost everything,
and a pinned nightly for the shaders in `crates/shaders`.

Each rust-gpu release works with exactly one nightly. When you update rust-gpu, change the nightly in
`crates/shaders/rust-toolchain.toml` too.

With [Nix](https://nixos.org), `nix develop` opens a shell with everything on Linux: rustup, the libraries, and the
tools for the checks.

Without Nix, sound on Linux needs the ALSA headers: `libasound2-dev` on Debian and Ubuntu, `alsa-lib-devel` on Fedora.

After a change to `kit` or to King of the Hill, run `mods/king-of-the-hill/build.sh` and commit the new `code.wasm`.

## Installing on Linux

From the project's folder, this adds the game and its icon to the app menu:

```bash
cargo install --locked --path crates/game
install -Dm644 assets/icon.svg ~/.local/share/icons/hicolor/scalable/apps/dreadfront.svg
install -Dm644 assets/dreadfront.desktop -t ~/.local/share/applications
sed -i "s|^Exec=.*|Exec=$HOME/.cargo/bin/dreadfront|" ~/.local/share/applications/dreadfront.desktop
```

The last line is for desktops that don't look for programs in `~/.cargo/bin`. On Wayland the taskbar icon comes from
these files too. If you change the code, run the first line again to update the installed game.

## Checks

`./check.sh` checks formatting, spelling, dependencies and lints, and runs the tests. It all has to pass. It runs at low
priority on half the cores, so you can keep working. GitHub runs the same checks on every push to `main` and every pull
request. You need two tools:

```bash
cargo install --locked cargo-deny typos-cli
```

The settings are in `rustfmt.toml`, `typos.toml`, `deny.toml`, `clippy.toml` and the `[workspace.lints]` part of
`Cargo.toml`.

## Tests

`cargo test --release --workspace` runs them all. The game's tests use the real mouse and key handlers and draw real
frames, so they need a graphics driver. To keep the pictures:

```bash
mkdir -p target/shots && DREADFRONT_SHOTS=$PWD/target/shots cargo test --release -p dreadfront draws
```

## Measuring the simulation

This plays 12 minutes on map 1 with Impossible nations (0 is Easy, 3 is Impossible). It prints how long ticks take, and
a checksum of the match:

```bash
cargo run --release -p sim --example bench 12 1 3
```

If your change shouldn't affect the rules, the checksum has to stay the same.

This plays two difficulties against each other with equal bonuses, on 20 maps for 15 minutes each, and swaps sides:

```bash
cargo run --release -p sim --example arena impossible hard 20 15
```

Use it for any change to the AI. Results vary a lot from map to map, so look at the "give or take" too. If you tuned a
setting, check it on maps you didn't tune it on.

## Training the AI

This trains the nations' network for 600 minutes on 11 threads, in the folder `brains`. It starts from the shipped
`brain.bin`, and carries on where it left off if you run it again:

```bash
cargo run --release -p sim --example train play brains 600 11
```

Every 60 rounds it plays the shipped network and a few strategies that are easy to fall for, on maps it doesn't train
on, and keeps the best one in `brains/best.bin`. To compare that with another network over 24 maps, or to see what
nations waste:

```bash
cargo run --release -p sim --example train test brains 24 11 0 other/brain.bin
cargo run --release -p sim --example train stats brains 16 11
```

`test` and `gauntlet` use `brains/brain.bin`. To ship a network, copy it to `crates/sim/src/ai/brain.bin`, then check the
difficulties against each other with `arena`. `RATE` sets the learning rate, `UNSURE` how much war, money and talk moves
get explored, and `TARGET` names a network to train against alone, to find what beats it.
