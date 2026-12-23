# Architecture

Four crates, each using only the ones above it:

| Crate | What it is |
|---|---|
| `tile` | How one map tile is packed into a `u32`, shared by the CPU and the GPU |
| `sim` | The rules, without any window or drawing |
| `shaders` | The map's GPU code in Rust, compiled by [rust-gpu](https://github.com/Rust-GPU/rust-gpu); uses `tile`, not `sim` |
| `game` | The window, the input and everything you see |

## A tick

Ten times a second, `game` hands `World::step` the player's orders. The computer players add theirs, then the world
moves on: troops grow, fronts advance, and ships, trains and nukes travel. `sim` never trusts an order. Whatever the
rules don't allow is ignored, whoever sent it.

What happened comes back in two lists: `changed`, the tiles to upload again, and `events`, what the player should hear
about.

## The same match everywhere

The same map, orders and settings must give the same match on every machine. That makes every bug repeatable, lets
`bench` prove that a cleanup changed nothing, and leaves the door open for multiplayer that only sends orders.

So `sim` has no clock and no outside randomness: dice are hashes of the player and the tick. Of the float functions it
only uses those that round the same everywhere, and `math.rs` has its own `pow`, `exp` and `ln`. The lints in
`crates/sim/clippy.toml` enforce this.

## Where things are

In `crates/sim/src`, each file is one topic:

| File | Topic |
|---|---|
| `world.rs` | The state of a match, and the order of a tick |
| `order.rs`, `player.rs` | What players can do, and who they are |
| `land.rs`, `combat.rs` | Who holds which tile, and how land changes hands |
| `units.rs`, `rail.rs`, `navy.rs`, `nukes.rs` | Buildings, trains, ships and bombs |
| `chart.rs` | Finding ways over the sea |
| `diplomacy.rs` | Alliances, gifts, embargoes and opinions |
| `map.rs` | Making the map |
| `ai/` | `simple.rs` for tribes and Easy nations, `planner.rs` for the harder ones |

In `crates/game/src`:

| Where | Topic |
|---|---|
| `app.rs` | The window and its events |
| `canvas.rs`, `render.rs` | Drawing a frame: the map first, then everything over it |
| `game/` | A match as one person plays it: camera, input, tools and event log |
| `ui/overlay.rs` | What's on the map: buildings, ships, names and front lines |
| `ui/hud/`, `ui/menu.rs` | The panels, and the round menu |
| `ui/paint.rs`, `ui/look.rs` | Shapes, text and icons, and each player's name and colors |

## Drawing

The map is one big buffer of tiles on the GPU, the same `u32`s the simulation uses. Only the ones that changed are
uploaded, and the shader works out land, borders and shading for each pixel. [Vello](https://github.com/linebender/vello)
draws everything else on top as vector shapes.

Whatever can be clicked is noted while it's drawn, so what you see and what you hit can't disagree.

## The AI

Computer players see the same world as you and act only through orders. The planner scans its borders once per decision,
then weighs each move by what it gains against what it costs. A harder nation looks at more kinds of moves and thinks
more often: every 4.5 seconds on Medium, 2.5 on Hard, and half a second on Impossible. How
each level judges is in the `Wits` tables in `planner.rs`.
