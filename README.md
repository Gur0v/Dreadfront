# Dreadfront

A real-time strategy game about swallowing the map. Native desktop, written in Rust down to the shaders.

```bash
cargo run --release
```

To install it on Linux with its icon and an entry in the app menu:

```bash
cargo install --locked --path crates/game
install -Dm644 assets/icon.svg ~/.local/share/icons/hicolor/scalable/apps/dreadfront.svg
install -Dm644 assets/dreadfront.desktop -t ~/.local/share/applications
sed -i "s|^Exec=.*|Exec=$HOME/.cargo/bin/dreadfront|" ~/.local/share/applications/dreadfront.desktop
```

The last line is for desktops that don't look for programs in `~/.cargo/bin`. On Wayland the taskbar icon comes from these files too.

Pick how strong the nations are, click where to start, then own 80% of the land.

| Control | What it does |
|---|---|
| Left click | Attack the land you click, by boat if it's across water |
| Right click | The round menu: attack, build, boats, alliances, nukes |
| Drag, scroll | Pan, zoom at the mouse; also `WASD` or arrows, `Q` and `E` |
| Slider, `Shift`+scroll, `T` and `Y` | How much of your army each attack sends |
| `1` to `0` | City, factory, port, defence post, silo, SAM, warship, atom bomb, hydrogen bomb, MIRV |
| Building near one of the same kind | Adds a level to it; hold `H` to build a new one |
| `U` | Flip a nuke's arc |
| Click a warship, then the sea | Move it; `X` picks all of them |
| `B`, `G` | Send a boat, attack |
| `K`, `L`, `N` | Offer an alliance, break it, mark a target |
| `J`, `O` | Give a third of your troops or gold |
| `Shift`+`R` | Strike back at the last attacker |
| `C`, `Space` | Go home, show who's friend or foe |
| `P`, `,` and `.` | Pause, slower, faster |
| `Esc` | Put away the tool, the menu, the ships |

You need `rustup` (it fetches stable Rust, and a pinned nightly just for the shaders), a C++ compiler, a Vulkan, Metal or DX12 GPU and, on x86, a CPU with AVX2.
The first build is slow because it also builds the shader compiler. When you update rust-gpu, update the nightly in
`crates/shaders/rust-toolchain.toml` with it: each release works with exactly one.

| Crate | What it is |
|---|---|
| `tile` | How one map tile is packed into a `u32`, shared by the CPU and the GPU |
| `sim` | The deterministic game rules, nations and tribes |
| `shaders` | GPU code, compiled from Rust with rust-gpu by `shaders/builder`, on its own toolchain |
| `game` | The window, input and renderer (winit + wgpu), and the HUD (Vello) |

Tests: `cargo test --workspace`. Commits follow [Conventional Commits](https://www.conventionalcommits.org).

## License

Code: [PolyForm Noncommercial 1.0.0](LICENSE.md). Everything in `assets/`: [CC BY-NC-SA 4.0](assets/LICENSE.txt),
except the IBM Plex fonts in `assets/fonts/`: [SIL Open Font License 1.1](assets/fonts/OFL.txt).
