# Architecture

Five crates, each using only the ones above it:

| Crate | What it is |
|---|---|
| `tile` | How one map tile is packed into a `u32`, shared by the CPU and the GPU |
| `sim` | The rules, without any window or drawing |
| `shaders` | The map's GPU code in Rust, compiled by [rust-gpu](https://github.com/Rust-GPU/rust-gpu); uses `tile`, not `sim` |
| `native` | Loads mods that are native libraries, the only place with unsafe code; uses `sim` |
| `game` | The window, the input and everything you see |

## Where things are

In `crates/sim/src`, each file is one topic:

| File | Topic |
|---|---|
| `world.rs` | The state of a match, and the order of a tick |
| `rules.rs`, `formula.rs` | Prices, sizes and abilities, read from `mods/base/rules.toml` and what mods put on top |
| `order.rs`, `player.rs` | What players can do, and who they are |
| `land.rs`, `combat.rs` | Who holds which tile, and how land changes hands |
| `units.rs`, `rail.rs`, `navy.rs`, `nukes.rs` | Buildings, trains, ships and bombs |
| `chart.rs` | Finding ways over the sea |
| `effects.rs` | What mods can make happen: gifts, boosts, blasts, markers, messages and panels |
| `script.rs` | What a mod's code can hook into, whether it's WebAssembly or native |
| `diplomacy.rs` | Alliances, gifts, embargoes and opinions |
| `map.rs` | Making the map |
| `ai/` | `look.rs` lists what a nation can do, `brain.rs` picks, `tribe.rs` runs tribes |

In `crates/game/src`:

| Where | Topic |
|---|---|
| `app.rs` | The window and its events |
| `canvas.rs`, `render.rs` | Drawing a frame: the map first, then everything over it |
| `mods.rs` | The mods folder: what's in it, what's on and in which order |
| `content.rs` | What else a mod's folder holds: looks, icons, sounds and a map, all checked once |
| `code.rs` | Runs WebAssembly mods and gives them their functions |
| `sound.rs` | Plays the sounds of mods |
| `game/` | A match as one person plays it: camera, input, tools and event log |
| `ui/overlay.rs` | What's on the map: buildings, ships, names and front lines |
| `ui/hud/`, `ui/menu.rs` | The panels, and the round menu |
| `ui/paint.rs`, `ui/look.rs` | Shapes, text and icons, and each player's name and colors |

`kit` has the functions of WebAssembly mods for Rust, and `mods` the base game's rules and the example mods.

## A tick

Ten times a second, `game` hands `World::step` the player's orders and the computer players add theirs. Then troops
grow, fronts advance, and ships, trains and nukes travel. `sim` checks every order, whoever sent it, and ignores the
ones that break the rules.

It reports back in two lists: `changed` has the tiles to upload again, and `events` has what the player should hear
about.

## The rules

`mods/base/rules.toml` has the base game's numbers and abilities, in the same format as a [mod](modding.md). `sim` asks
what a building can do (`harbor`, `launches`, `intercepts`) rather than which one it is, so those from mods work like
any other. A match keeps the rules it started with.

The AI is the exception: it only knows the base game's buildings, ships and nukes.

## The same match everywhere

The same map, rules, orders and settings must give the same match on every machine. Bugs can then be repeated, `bench`
can show that a cleanup changed nothing, and multiplayer could one day work by only sending orders.

So `sim` has no clock and no outside randomness. Its dice are hashes of the player and the tick. It only uses float
functions that round the same everywhere, and `math.rs` has its own `pow`, `exp` and `ln`. The lints in
`crates/sim/clippy.toml` enforce this.

## Drawing

The map is one big buffer of tiles on the GPU, the same `u32`s the simulation uses. The game only uploads the ones that
changed, and the shader works out land, borders and shading for each pixel. [Vello](https://github.com/linebender/vello)
draws everything else on top as vector shapes.

Anything you can click gets noted down as it's drawn, so clicks always land on what you see.

## Warships

Everyone's warships act the same, whether a person or the computer owns them. Each tick, `command` in `navy.rs` decides
two things for a ship: what to shoot at, and where to sail.

It shoots at the first of these in sight:

1. A boat headed for its owner's land, the one that lands first. One shell sinks a boat, so nobody fires at one that
   already has a shell on the way, or that would land before the shell does.
2. The warship the fleet can take out soonest, counting the shells on their way. Shells never miss and most ships see
   equally far, so sinking ships one by one is what weakens the other side fastest.
3. Any other enemy boat.

With no warship to fight in sight, it may sail somewhere, and keeps shooting meanwhile:

1. To a boat headed for its owner's land that no other ship stops, even when it's damaged. Boats don't shoot back.
2. To a fight of the fleet that it would win.
3. To where it can cut a trade ship off.

A fleet's strength is its health times its firepower. Ships only stay in a fight if theirs is `CLEAR_WIN` times the
other side's, and fall back to a port otherwise. That costs little, because they shoot on the way.

They stay near their post, which is where they were sent. For fights that's `patrol` in the rules, and for boats and trade
ships `LEASH`. A longer `LEASH` stops more landings, but takes ships further from where the player wants them. For
fights, going further lost more ships in tests.

## The AI

Computer players see the same world as you and act only through orders. Tribes follow fixed habits. When a nation
decides, `look.rs` turns the world into numbers about itself and lists its legal moves in three groups (war, money and
talk), each with numbers about the move and who it's aimed at. `brain.rs` has one small network per group that rates
every move, and picks one. The weights are in `brain.bin`, which `examples/train.rs` made
([how](development.md#training-the-ai)). Changing what the network sees or can do means training it again.
