<div align="center">
  <img src="assets/icon.svg" width="96" alt="">
  <h1>Dreadfront</h1>
  <p>A real-time strategy game about swallowing the map.</p>
  <p>
    <a href="https://github.com/Gur0v/Dreadfront/actions/workflows/check.yml"><img src="https://github.com/Gur0v/Dreadfront/actions/workflows/check.yml/badge.svg" alt="Checks"></a>
  </p>
</div>

![A match seven minutes in: colored countries with cities, ports and silos, and a nuke going off in the corner](assets/screenshot.png)

You start as a dot among 70 nations and 400 tribes. Take land, build cities and ports, make friends, and betray them
when it pays. Own 80% of the land and you win.

- **One click attacks.** Click any land and your army goes there, by boat if it's across the sea.
- **Nations with a plan.** On Hard they pick useful allies, land from the sea and fire enough nukes to get past your SAMs.
  On Impossible they decide every second, gang up on the leader and stab weak friends in the back.
- **Everything on one map.** Trade ships, trains, warships, missile silos and MIRVs, on a new map each match.
- **Fast.** A native program, written in Rust down to the shaders.

Dreadfront is single-player and inspired by [OpenFront](https://openfront.io). The two aren't affiliated.

## Play

There are no downloads yet, so you build it yourself. You need:

- [rustup](https://rustup.rs), which fetches the right versions of Rust
- a C++ compiler
- a graphics card with Vulkan, Metal or DirectX 12
- on x86, a processor with AVX2, which most have had since 2015

```bash
git clone https://github.com/Gur0v/Dreadfront.git
cd Dreadfront
cargo run --release
```

The first build takes a while, because it also builds the compiler for the shaders. The game is developed on Linux, and
hasn't been tried on Windows or macOS.

Pick how strong the nations are, click where to start, and click the land next to yours to grow. The right mouse button
opens a menu with everything else. [How to play](docs/playing.md) has all the keys and rules, and
[Installing on Linux](docs/development.md#installing-on-linux) adds the game to your app menu.

## Docs

- [How to play](docs/playing.md): controls, buildings, nukes, alliances and difficulties
- [Development](docs/development.md): building, checks, tests and measuring the AI
- [Architecture](docs/architecture.md): how the code is laid out, and why

## License

The code is under [PolyForm Noncommercial 1.0.0](LICENSE.md): use and change it for any noncommercial purpose. Everything in
`assets/` is under [CC BY-NC-SA 4.0](assets/LICENSE.txt), except the IBM Plex fonts in `assets/fonts/`, which are under
the [SIL Open Font License 1.1](assets/fonts/OFL.txt).
