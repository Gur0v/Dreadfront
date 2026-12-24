<p align="center">
  <img src="assets/banner.png" alt="Dreadfront. Start as a dot. Take the whole map.">
</p>

<p align="center">
  <a href="#play">Play</a> ·
  <a href="docs/playing.md">How to play</a> ·
  <a href="docs/modding.md">Modding</a> ·
  <a href="CONTRIBUTING.md">Contribute</a> ·
  <a href="https://github.com/Gur0v/Dreadfront/discussions">Discussions</a>
</p>

<p align="center">
  <a href="https://github.com/Gur0v/Dreadfront/actions/workflows/check.yml"><img src="https://github.com/Gur0v/Dreadfront/actions/workflows/check.yml/badge.svg" alt="Checks"></a>
</p>

# Dreadfront

Dreadfront is a real-time strategy game. You start as a dot among 70 nations and 400 tribes. Take land, build cities and
ports, make friends, and betray them when it pays. Own 80% of the land and you win.

Click any land and your army goes there, by boat if it's across the sea. Later you get trade ships, trains, warships,
missile silos and MIRVs. Every match has a new map.

On Hard, nations pick useful allies, raid your trade and fire enough nukes to get past your SAMs. On Impossible they
decide twice a second, cut off your trade and stab weak friends in the back.

Dreadfront is single-player. It's a fast native program, written in Rust down to the shaders. It's inspired by
[OpenFront](https://openfront.io), but the two aren't affiliated.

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

On Debian and Ubuntu, install `libasound2-dev` first. The first build takes a while because it also builds the shader compiler. I make the game on Linux and haven't tried it
on Windows or macOS.

Pick a difficulty and click where you want to start. Then click the land next to yours to grow. Everything else is in
the right-click menu. [How to play](docs/playing.md) has all the keys and rules. To get the game into your app menu, see
[Installing on Linux](docs/development.md#installing-on-linux).

## Docs

- [How to play](docs/playing.md): first steps, controls and rules
- [Modding](docs/modding.md): installing mods and making your own, with a [reference](docs/modding-reference.md) of every
  setting
- [Development](docs/development.md): building, checks, tests and measuring the AI
- [Architecture](docs/architecture.md): how the code is laid out and why

## Contribute

Found a bug, have an idea or want to fix something small? Go ahead. For anything bigger, ask in an issue first.
[Contributing](CONTRIBUTING.md) has the details.

## License

The code is under [PolyForm Noncommercial 1.0.0](LICENSE.md), so you can use and change it for any noncommercial
purpose. Everything in `assets/` is under [CC BY-NC-SA 4.0](assets/LICENSE.txt), except the IBM Plex fonts in
`assets/fonts/`, which are under the [SIL Open Font License 1.1](assets/fonts/OFL.txt).
