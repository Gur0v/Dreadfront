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

Nations think with a small neural network, and `crates/sim/examples/train.rs` trains it by having it play itself. It runs
on the processor only, so a graphics card doesn't help. All it needs is [Rust](https://rustup.rs) and this repository.
It has only been tried on Linux.

**This is experimental.** Training runs have made the network worse instead of better, so check the scores as
described below before believing in one.

### Running it

Run this from the root of the repository. The last three words are a folder to work in, how many minutes to run and how
many threads to use:

```bash
cargo run --release -p sim --example train play brains 600 22
```

Leave a thread or two free if you want to use the computer meanwhile. On Linux, put `nice -n 19` in front. A round
plays six matches per thread, so more threads mean more matches in each round rather than shorter rounds.

It starts from the network the game ships with. Stop it whenever you like. The same command carries on from the last
finished round, with any number of threads.

### Reading the output

Each round prints a line with the share of the land the network holds against each kind of opponent, where 50 is even.
These are noisy. What counts is the `GAUNTLET` line every 60 rounds, played on maps it doesn't train on:

```text
GAUNTLET 59: shipped 52.0% (±3.4), Spam 90.0% (±4.0), ...
```

`shipped` is the score against the network in the game. It should reach 50 and keep rising. If it's far below 50, or
falls from one gauntlet to the next, the run has gone wrong: stop it, delete the folder and try other settings. The
network doesn't change before round 30, so scores until then tell you nothing.

### Sharing a network

`brains/brain.bin` is the latest network and `brains/best.bin` the best one any gauntlet has seen. Each is a small file
that only works with the same version of the code, so say which commit you trained on. To check one, play it against
the shipped network over 40 maps, here on 22 threads:

```bash
mkdir check && cp brains/best.bin check/brain.bin
cargo run --release -p sim --example train test check 40 22 0 crates/sim/src/ai/brain.bin
```

To ship it, copy it to `crates/sim/src/ai/brain.bin`, run the [tests](#tests), and check the difficulties against each
other with `arena`.

### Settings

These are environment variables:

| Variable | What it sets | Default |
|---|---|---|
| `RATE` | How fast the network changes | `1e-4` |
| `UNSURE` | How much to reward trying different war, money and diplomacy moves | `0.004,0.004,0.008` |
| `TARGET` | A network file to train against alone, to find what beats it | |

To see what nations waste, such as gold they never spend:

```bash
cargo run --release -p sim --example train stats brains 16 22
```
