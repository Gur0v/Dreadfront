# Modding

A mod is a folder. With text files it can change the game's numbers, add buildings, ships, nukes and things to buy,
and make things happen in a match. With pictures and sounds it can change how the game looks and sounds, and bring its
own map. You don't have to know how to program for any of that. If you do, a mod can also bring code, for new ways to
play.

The game is in pre-alpha, so any new version can break your mods. A mod only works with the version it says it's made
for.

- [Install a mod](#install-a-mod)
- [Make your first mod](#make-your-first-mod)
- [Change the rules](#change-the-rules)
- [Use a formula](#use-a-formula)
- [Add something new](#add-something-new)
- [Make things happen](#make-things-happen)
- [Change the looks and sounds](#change-the-looks-and-sounds)
- [Make a map](#make-a-map)
- [Write code](#write-code)
- [Change everything with native Rust](#change-everything-with-native-rust)
- [Example mods](#example-mods)

Every setting and its limits are in the [modding reference](modding-reference.md).

## Install a mod

1. Put the mod's folder in your mods folder. If that isn't there yet, make it:

   | System | Mods folder |
   |---|---|
   | Linux | `~/.local/share/dreadfront/mods` |
   | macOS | `~/Library/Application Support/dreadfront/mods` |
   | Windows | `%APPDATA%\dreadfront\mods` |

2. Start the game and click **Mods** on the start screen.
3. Click the mod to turn it on. The game remembers what's on and in which order.

If two mods change the same setting, the lower one in the list wins, and the list says so. Both still work, but the
upper one won't do everything it promises. The arrows change the order.

If a mod doesn't work, the list says why, and the game plays without it. Some mods build on another one. They show an
error until both are on and the other one is above. If yours does, name the other's folder in `mod.toml`, as in
`needs = ["archipelago"]`, so that the list can say what's missing.

To use another folder, start the game with `DREADFRONT_MODS` set to it. On Linux the game also follows `$XDG_DATA_HOME`.

## Make your first mod

This one lets you buy troops. It's also in [`mods/reinforcements`](../mods/reinforcements).

1. In the mods folder, make a folder called `reinforcements`.
2. In it, make a text file called `mod.toml`:

   ```toml
   name = "Reinforcements"
   about = "Buy a tenth of your maximum army, once a minute"
   author = "Your name"
   game = "0.1.0"
   ```

3. Next to it, make one called `rules.toml`:

   ```toml
   [actions.reinforcements]
   name = "Reinforcements"
   about = "Troops for a tenth of your maximum army"
   icon = "swords"
   price = 100_000
   cooldown_seconds = 60
   does = [{ troops = "most / 10" }]
   ```

4. Turn it on on the start screen and start a match.

`most` is the most troops your land and buildings can hold, so the bigger you are, the more you get.

Now change the price and try again. If you make a mistake, the list of mods says what's wrong.

Watch out for editors that add `.txt` to the end of file names, and save the files as UTF-8.

## Change the rules

The base game's own rules are in [`mods/base/rules.toml`](../mods/base/rules.toml). Your `rules.toml` uses the same
tables and names, but only has what you want to change:

```toml
[match]
win_share = 60

[buildings.city]
price = "x0.5"
holds_troops = "+50_000"

[buildings.silo]
reload_seconds = "-2"

[buildings.sam]
intercepts = false
```

| You write | What happens |
|---|---|
| `60` | It's 60 now |
| `"x0.5"` | Half of what it was |
| `"+50"`, `"-50"` | 50 more, 50 less |
| `false` | The ability is gone |

The ones in quotes start from the value the mods above left, so they still work when another mod changes the same
setting. You can use them on formulas too. The [reference](modding-reference.md#changing-values) has the fine print.

You can take abilities away from the base game's buildings, ships and nukes, but not remove them. What another mod added
can go completely, as in `actions.reinforcements = false`.

Troops are ten times what the game shows, so `250_000` is 25K. The [reference](modding-reference.md#units) has the other
units.

Nations and tribes can have one number, or four for Easy, Medium, Hard and Impossible:

```toml
[players.nation]
start_troops = [10_000, 20_000, 30_000, 40_000]
growth = "x1.1"
```

## Use a formula

Some settings can be a formula in quotes instead of a number. This price starts at 100K and doubles with each one you
buy, up to 800K:

```toml
[buildings.city]
price = "100_000 * 2 ^ min(owned, 3)"
```

`owned` is how many the player has. The reference lists [which names each setting knows](modding-reference.md#formulas).

## Add something new

Make a table with a name that isn't taken. This adds a building called `fort`:

```toml
[buildings.fort]
name = "Fort"
about = "Holds troops and guards the land around it"
icon = "post"
badge = { corners = 6, size = 1.2 }
price = "200_000 * (owned + 1)"
build_seconds = 8
highest_level = 3
holds_troops = 100_000
guards = { radius = 20, losses = 3, time = 2 }
```

The reference has every setting, and an example of a ship and a nuke:

- [Buildings](modding-reference.md#buildings)
- [Ships](modding-reference.md#ships)
- [Nukes](modding-reference.md#nukes)
- [Actions](modding-reference.md#actions), which are things players can buy at any time

Nations and tribes only use the base game's buildings, ships and nukes, and no actions. They do play by the numbers you
change.

## Make things happen

What an action does is a list, `does`. Each entry can give troops or gold, boost something for a while, put up a
building, set off a nuke, put a marker on the map, write a message or play a sound. This one needs a click on someone
else's land first:

```toml
[actions.storm]
name = "Storm"
about = "Slows someone's growth for 30 seconds"
icon = "target"
price = 150_000
cooldown_seconds = 45
aim = "enemy"
does = [
    { to = "target", boost = { what = "growth", times = 0.5, seconds = 30 } },
    { to = "target", say = "{self} sent a storm over you" },
    { mark = { icon = "target", text = "Storm", seconds = 30 } },
]
```

The same list also works on its own, when something happens in the match:

```toml
[events.spoils]
when = "conquest"
does = [{ gold = 50_000, say = "You took {target} and their gold" }]

[events.fishing]
when = "timer"
seconds = 60
does = [{ gold = "tiles * 4" }]
```

An effect can be for more than one player, depend on something, or happen only sometimes:

```toml
[events.betrayed]
when = "betrayal"
does = [
    { to = "others", say = "{self} can't be trusted" },
    { to = "target", troops = "most / 20", if = "troops < most / 2" },
    { gold = "-gold / 4", chance = 0.5 },
]
```

See [what an effect can do](modding-reference.md#effects) and [what an event can wait for](modding-reference.md#events).

## Change the looks and sounds

Next to `rules.toml`, make a file called `looks.toml`:

```toml
[names]
nations = ["Coral League", "Saltmarsh", "Port Ember"]

[colors]
water = "#1fa3a8"
nations = ["#c2410c", "#4d7c0f", "#7e22ce"]

[sounds]
launch = "horn"
```

- **Icons** are SVG files in a folder called `icons`. `icons/storm.svg` is the icon `storm`. If the game has an icon
  with that name, yours replaces it. The game picks the color, so only the shape matters.
- **Sounds** are WAV files in a folder called `sounds`. `sounds/horn.wav` is the sound `horn`. Players can mute them with
  `M`.

## Make a map

Put a picture called `map.png` in the folder. Each pixel is a tile. Blue, see-through and very dark pixels are water.
The rest is land, and the lighter it is, the higher: dark is plains, medium is highland and light is mountains.

If you only want a different world every time, leave the picture out and change the settings in `rules.toml`:

```toml
[map]
width = 1536
height = 768
land = -20
nations = 40
```

## Write code

For what the text files can't do, a mod can have a [WebAssembly](https://webassembly.org) file called `code.wasm`. It can
read the whole match and change it, turn down what people order, show panels with buttons, and end the match with a
winner. It can't reach the player's files or the internet.

In Rust, use the [`kit`](../kit/src/lib.rs) from this repository. This mod gives everyone gold once a minute and shows a
panel with a button:

```rust
use kit::{Mod, Panel};

#[derive(Default)]
struct Payday {
    paid: u32,
}

impl Mod for Payday {
    fn tick(&mut self) {
        if kit::tick() % 600 == 0 {
            self.paid += 1;
            for player in kit::alive() {
                kit::give_gold(player.id, 10_000);
            }
        }
        if kit::tick() % 10 == 0 {
            Panel::new().value("Paydays", &self.paid.to_string()).button(1, "Wave").show(1, "Payday");
        }
    }

    fn press(&mut self, player: u32, _button: u32) {
        kit::say(kit::NOBODY, &format!("{} waves", kit::name(player)));
    }
}

kit::play!(Payday);
```

The person playing is player 1. To build a mod:

1. Copy [`mods/king-of-the-hill`](../mods/king-of-the-hill), which is a complete example, to another folder in `mods` in
   your clone of this repository. It has to be there to find `kit`.
2. Change its name in `Cargo.toml`, `build.sh` and `mod.toml`. In `build.sh`, write `_` for each `-` in the name.
3. Put your code in `src/lib.rs`, run `rustup target add wasm32-unknown-unknown` once, and then `build.sh`.
4. Copy the folder to your mods folder. The game only needs `mod.toml` and `code.wasm`.

In other languages, use the [functions](modding-reference.md#code) themselves.

If the code crashes or takes too long, the game turns it off and says so, and the match goes on. `kit::log` writes to the
terminal you started the game from, and so does a crash.

## Change everything with native Rust

A native mod is a Rust library that becomes part of the game. It can do whatever the simulation can, including changing
how nations think. [`mods/blitz`](../mods/blitz) does that.

It can also do anything else on the player's computer. The game asks before it turns one on, and
again whenever its file has changed. **Only turn one on if you
trust whoever made it.**

It has to be built from the same source code and with the same compiler as the game, or the game won't load it. So
native mods are for people who build the game themselves:

1. Copy `mods/blitz` in your clone of this repository to another folder in `mods`, and change its name in `Cargo.toml`
   and `build.sh`.
2. Add it to `members` in the main `Cargo.toml`.
3. Implement [`sim::Script`](../crates/sim/src/script.rs) and run `build.sh`.
4. Copy the folder to your mods folder.

A native mod that crashes is turned off like any other, but one that never ends freezes the game. If the game ends while
it loads a native mod, that mod is off the next time, and the game asks again before it turns it on.

## Example mods

| Mod | What it shows |
|---|---|
| [`reinforcements`](../mods/reinforcements) | An action, in one text file |
| [`archipelago`](../mods/archipelago) | An aimed action, an event, map settings, names, colors and an icon |
| [`king-of-the-hill`](../mods/king-of-the-hill) | A new way to win, in WebAssembly, with a panel and a button |
| [`blitz`](../mods/blitz) | Nations that think differently, in native Rust. Run its `build.sh` first |
