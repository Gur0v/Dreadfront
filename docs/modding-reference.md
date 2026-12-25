# Modding reference

Every setting a mod can use, and its limits. If you're new to this, start with the [guide](modding.md).

- [mod.toml](#modtoml)
- [Units](#units)
- [Changing values](#changing-values)
- [Formulas](#formulas)
- [Match, troops, gold, players and terrain](#match-troops-gold-players-and-terrain)
- [What new things need](#what-new-things-need)
- [Buildings](#buildings)
- [Ships](#ships)
- [Nukes](#nukes)
- [Actions](#actions)
- [Effects](#effects)
- [Events](#events)
- [Map](#map)
- [looks.toml](#lookstoml)
- [Code](#code)
- [Files and folders](#files-and-folders)

## mod.toml

| Setting | What it is |
|---|---|
| `name` | What the list calls it, up to 40 letters |
| `about` | One line on what it does, up to 200 letters. You can leave it out |
| `author` | Who made it, up to 40 letters. You can leave it out |
| `game` | The version of the game it's made for, exactly, such as `"0.1.0"` |
| `needs` | The folders of the mods it builds on, such as `["archipelago"]`. They have to be on and above it. You can leave it out |

## Units

- Troops are ten times what the game shows: `250_000` is 25K. That goes for everything that counts troops.
- Gold is what the game shows. The `_` in numbers is only there to make them easier to read.
- Times are in seconds, except `time_limit_minutes`. The game moves in tenths of a second, so shorter times are rounded.
- Distances are in tiles.

No amount of troops or gold can be above a trillion, and none can be below 0.

## Changing values

The [guide](modding.md#change-the-rules) shows how to write `"x0.5"`, `"+50"`, `"-50"` and `false`.

You can't use the ones in quotes on a setting that isn't there yet. A setting written as a whole number stays whole, so
write `9.0` instead of `9` if someone may want half of it.

`false` works on `guards`, `sends_trains`, `intercepts`, `splits` and `highest_level`, and on abilities that are `true`
or `false` anyway. It also takes out a whole building, ship, nuke, action or event that another mod added.

## Formulas

You can use `+`, `-`, `*`, `/`, `^` for powers, brackets, and these functions: `min(a, b)`, `max(a, b)`, `floor(a)` to
round down, and `exp(a)`. `<`, `>`, `<=` and `>=` give 1 if they're true and 0 if not, so `(tiles > 500) * 1000` is 1000
for anyone with more than 500 tiles. Each setting knows only its own names:

| Setting | Names |
|---|---|
| `price` of a building | `owned`: how many levels of it the player bought and still has |
| `price` of a ship | `owned`: how many of them the player has |
| `price` of a nuke | `launched`: how many of them anyone has launched in this match |
| `price` of an action | `used`: how often the player has bought it |
| `troops`, `gold` and `if` of an [effect](#effects) | About whoever it's for: `troops`, `gold`, `tiles`, and `most`, the most troops they can have. About the match: `land`, how many tiles of land there are, and `time`, the seconds since it began |
| `intercepts.range` | `level`: the building's level |
| `troops.most` | `tiles`: the player's land |
| `troops.growth` | `tiles`, `troops`: the player's army, `most`: the most it can be |
| `gold.trade_ship` | `distance`: how far the ship sailed |

A formula can be up to 300 letters long. Prices are rounded down and never go below 0.

## Match, troops, gold, players and terrain

| Setting | What it is | Limits |
|---|---|---|
| `match.win_share` | How much of the land you need to win, in percent | 1 to 99, whole numbers |
| `match.time_limit_minutes` | When the largest player wins | 1 to 10,000 |
| `match.truce_seconds` | How long nobody can launch nukes, and you and the nations can't attack each other | 0 to 36,000 |
| `match.building_gap` | How far apart buildings have to be | 10 to 100 |
| `match.demolition_seconds` | How long it takes to tear a building down | 0.1 to 3600 |
| `match.boats` | How many boats each player can have at sea | 0 to 100 |
| `troops.most` | The most troops a player's land holds, without buildings | A formula |
| `troops.growth` | How many troops a player gains, ten times a second | A formula |
| `troops.lost_in_retreat` | The share of troops lost in a retreat | 0 to 1. A quarter is 0.25 |
| `gold.trade_ship` | What a trade ship earns | A formula |
| `gold.train_at_own`, `gold.train_at_ally`, `gold.train_at_other` | What a train earns at your own station, an ally's or someone else's | |

These are in `players.human`, `players.nation` and `players.tribe`. Each is one number, or four for Easy, Medium, Hard
and Impossible:

| Setting | What it is | Limits |
|---|---|---|
| `start_troops` | Troops at the start | At least 1 |
| `most_troops` | The share of `troops.most` and what buildings hold that they get | 0.001 to 1000 |
| `growth` | The share of `troops.growth` they get | 0 to 1000 |
| `gold_per_second` | Gold they get without doing anything | |

These are in `terrain.plains`, `terrain.highland` and `terrain.mountain`:

| Setting | What it is | Limits |
|---|---|---|
| `losses` | How many troops a tile costs, compared to the other terrains | 0 to 1 million |
| `time` | How long a tile takes, compared to the other terrains | 0.1 to 1 million |

## What new things need

Each new building, ship, nuke or action is a table with a name that isn't taken, such as `buildings.fort`. If the tables
below give no default for a setting, you have to fill it in. All of them have these three:

| Setting | What it is |
|---|---|
| `name` | What the game calls it, up to 24 letters |
| `about` | One line on what it does, up to 80 letters |
| `icon` | An icon by name: the game's own, or one from a mod |

The icons are `city`, `port`, `factory`, `post`, `silo`, `sam`, `warship`, `atom`, `hydrogen`, `mirv`, `missile`,
`swords`, `boat`, `coin`, `crown`, `target`, `lock`, `info`, `ally`, `broken`, `trash`, `cross`, `pause`, `play`, `back`
and `build`. Any other name shows a hammer.

There can be 60 buildings, 60 ships, 60 nukes, 60 actions and 60 events in all, and the base game's count too.

## Buildings

There's an example in the [guide](modding.md#add-something-new).

| Setting | What it is | Limits |
|---|---|---|
| `badge` | The shape behind the icon. `corners` is 0 for a circle, and `size` is next to a city's | Corners 0 or 3 to 12, size 0.5 to 2 |
| `price` | A number or a formula | |
| `build_seconds` | How long it takes to build | 0 to 3600 |
| `shares_price_with` | Other buildings that also count as `owned`, such as `["port"]` | None by default |
| `highest_level` | How far it can be upgraded | 1 to 1000, no limit by default |
| `razed_when_taken` | Whether it's gone when the land changes hands | `false` by default |

A building can have any of these abilities, and as many as you like:

| Setting | What it does | Limits |
|---|---|---|
| `holds_troops` | Room for this many more troops with each level | |
| `gold_per_second` | Each level earns this much | |
| `harbor = true` | Has to stand on a coast, trades with other harbors, and sends out warships | |
| `sends_trains = { radius }` | Lays rails to stations in range and sends trains | 15 to 200 |
| `pays_trains = true` | Is a station where trains bring gold | |
| `guards = { radius, losses, time }` | Attackers nearby lose `losses` times the troops and take `time` times as long | Radius 1 to 100, losses 0 to 1000, time 0.01 to 1000 |
| `launches = true` | Launches nukes, one for each level before it reloads | |
| `intercepts = { range }` | Shoots down nukes in range, one for each level before it reloads. `range` can be a formula | 1000 at most |
| `reload_seconds` | Needed for `launches` and `intercepts` | 0.1 to 3600 |

## Ships

```toml
[ships.gunboat]
name = "Gunboat"
about = "Small, fast and cheap"
icon = "warship"
price = "50_000 * (owned + 1)"
health = 300
damage = 60
reload_seconds = 1
sight = 80
patrol = 30
speed = 2
```

| Setting | What it is | Limits |
|---|---|---|
| `health` | The damage it can take | 1 to 1 billion |
| `damage` | What a shot does. Up to half more by chance | 0 to 1 billion |
| `reload_seconds` | Time between shots | 0.1 to 3600 |
| `sight` | How far it sees others | 1 to 500 |
| `patrol` | How far it strays from where you sent it, also for a fight. It goes up to 100 tiles to stop a boat or catch a trade ship, and any distance for repairs | 1 to 500 |
| `speed` | Tiles in a tenth of a second, a whole number. It's twice as fast in a chase | 1 to 10 |
| `captures` | Whether it takes trade ships | `false` by default |

## Nukes

```toml
[nukes.cluster]
name = "Cluster bomb"
about = "Splits into twenty small bombs"
icon = "mirv"
size = 3
price = "5_000_000 + 1_000_000 * launched"
splits = { into = "bomblet", count = 20, spread = 100, gap = 15 }

[nukes.bomblet]
name = "Bomblet"
about = "One part of a cluster bomb"
icon = "atom"
size = 1
sold = false
blast = { all = 5, half = 8, betrayal = 50 }
kills_share = 3
```

| Setting | What it is | Limits |
|---|---|---|
| `warning` | What the target is told is coming | Up to 24 letters, `"a nuke"` by default |
| `size` | How big it's drawn, in tiles | 0.5 to 10 |
| `price` | A number or a formula | 0 by default |
| `sold` | Whether players can buy it. `false` for the parts of others | `true` by default |
| `blast` | How far it hits everything (`all`) and about half (`half`), and how many of an ally's tiles it can hit before that ends the alliance (`betrayal`) | `half` up to 200, `all` up to `half`, `betrayal` up to 1 million. All 0 by default |
| `speed` | Tiles in a tenth of a second | 3 to 100, 10 by default |
| `kills_share` | Each tile hit kills the share of its owner's troops that this many tiles hold | 0 to 1 million, 0 by default |
| `kills_most` | Each tile hit kills up to this many troops, fewer when the army is small | 0 by default |
| `draws_fire` | Whether SAMs shoot at it first | `false` by default |
| `splits` | Splits over the target's land into `count` nukes of the kind `into`, up to `spread` from the middle and at least `gap` apart | `count` 1 to 1000, `spread` 1 to 5000, `gap` 0 to 5000 |

A nuke that splits doesn't use its own `blast` and `speed`, and its parts can't split again. The bigger the blast of the
parts, the fewer there can be: `count` times `blast.half` times `blast.half` can't be more than 2 million.

## Actions

An action is something players can buy at any time. The one from [your first mod](modding.md#make-your-first-mod) is
complete.

| Setting | What it is | Limits |
|---|---|---|
| `price` | A number or a formula | 0 by default |
| `cooldown_seconds` | How long until the player can buy it again | 0 to 36,000, 0 by default |
| `aim` | Where the player has to click first: `"spot"` for anywhere, `"own"`, `"enemy"` or `"ally"` for that land | Nowhere by default |
| `does` | A list of [effects](#effects) | Up to 10. `[]` is for actions that a mod's [code](#code) carries out |

## Effects

Each entry in `does` can have any of these, and they happen in the order of the list:

| Setting | What it does | Limits |
|---|---|---|
| `to` | Whom it's for: `"self"`, `"target"` for the other side, `"allies"` of the first, `"others"` for everyone but the first, or `"everyone"` | `"self"` by default |
| `if` | A formula. Nothing in this entry happens if it's 0 | |
| `chance` | How likely this entry is to happen | 0 to 1, 1 by default |
| `troops`, `gold` | Gives that much, or takes it if it's below 0. A number or a formula | |
| `boost = { what, times, seconds }` | Multiplies something for a while | `times` 0.01 to 100, `seconds` 0.1 to 36,000 |
| `build` | Starts a building for free, by its name in the rules, such as `"city"` | Needs a place |
| `blast` | Sets off a nuke there at once, by its name | Needs a place, 20 in a tick |
| `mark = { icon, text, seconds }` | Puts a marker on the map that everyone sees | Needs a place, 80 letters, 1 hour |
| `say` | A line in the log | 80 letters |
| `sound` | Plays a sound from the folder `sounds` | |

Troops only fill the room there is. The rest is lost.

With `allies`, `others` or `everyone`, `if`, `chance` and the formulas go for each of them on their own, and there can't
be a `build`, `blast` or `mark`. Such effects reach 20,000 players in a tick, counting each as often as it's reached.

`boost.what` is one of these. Several boosts multiply each other:

| Name | What it changes |
|---|---|
| `growth` | How fast troops grow |
| `most_troops` | How many troops there's room for |
| `income` | Gold from land, trade ships and trains |
| `attack` | How many tiles the same losses take |
| `defense` | What a tile costs whoever takes it |
| `speed` | How fast attacks move |

In `say` and `mark.text`, `{self}` and `{target}` are the names of the two.

An action has a place if it has an `aim`, and a target if that's anything but `"own"`.

## Events

```toml
[events.spoils]
when = "conquest"
does = [{ gold = 50_000 }]
```

| `when` | What happened | `self` | `target` | Has a place |
|---|---|---|---|---|
| `start` | The match begins | Each player | | |
| `timer` | Every so many `seconds`, from 1 to 36,000 | Each player | | |
| `attack` | Someone attacks | The attacker | The defender | |
| `conquest` | Someone loses their last land | Who took it, or no one if a nuke did it | Who's out | |
| `launch` | A nuke starts | Who launched it | Whose land it's for | Yes |
| `blast` | A nuke hits | Who launched it | Whose land it hits | Yes |
| `intercept` | A nuke is shot down | Whose SAM it was | Who launched it | Yes |
| `ship_sunk` | A boat or warship is sunk, also by a nuke | Who sank it | Whose it was | Yes |
| `building_started` | A building is started | Who builds it | | Yes |
| `building_lost` | A building is destroyed by an attack or a nuke | Who did it | Whose it was | Yes |
| `building_taken` | A building changes hands | The new owner | The old one | Yes |
| `alliance` | Two become allies | One | The other | |
| `betrayal` | Someone ends an alliance | Who ended it | Their ally | |
| `gift` | Someone gives troops or gold | Who gave | Who got it | |
| `action` | Someone buys an action | Who bought it | Whose land they aimed at | |
| `alliance_ended` | An alliance runs out | One | The other | |

`of` makes an event only for one thing, by its name in the rules. It works for `launch` and `blast` with a nuke, for
`building_started`, `building_lost` and `building_taken` with a building, and for `action` with an action:

```toml
[events.fallout]
when = "blast"
of = "hydrogen"
does = [
    { to = "others", say = "{self} used a hydrogen bomb" },
    { to = "target", gold = "gold / 10", if = "tiles < land / 20", chance = 0.5 },
]
```

An event has from 1 to 10 effects. `start` and `timer` happen for each player anyway, so their effects can only be for
`self`.

If there's no one on the other side, as with a nuke on free land, nothing happens for them. Whoever is out can still get a
message or hear a sound. What an event does can't set off other events, except through the parts of a nuke that splits:
they land later, like any others.

## Map

These are in `[map]`. A `map.png` replaces all of them but `nations`, `tribes` and `seed`:

| Setting | What it is | Limits |
|---|---|---|
| `width`, `height` | The size in tiles | 128 to 4096, and 4,194,304 tiles in all |
| `land` | More raises the land, less sinks it. The game raises it if a map would have almost none | -40 to 40 |
| `continents` | How large they are, in percent | 25 to 400 |
| `nations`, `tribes` | How many there are | Up to 200 and 1000 |
| `seed` | A number that makes the same map every time | A new one for each match by default |

A `map.png` has the same limits for its size. The two outermost rows of pixels become water.

## looks.toml

| Setting | What it is |
|---|---|
| `names.nations`, `names.tribes` | Lists of names, given out in this order. Up to 24 letters each |
| `colors.humans`, `colors.nations`, `colors.tribes` | Lists of colors, given out in this order |
| `colors.water`, `colors.shore`, `colors.plains`, `colors.highland`, `colors.mountain` | The colors of the map |
| `sounds.*` | Which sound to play when, by its file name without the ending |

Colors are written like `"#1fa3a8"`. The sounds are `start`, `attack`, `conquest`, `launch`, `blast`, `intercept`,
`ship_sunk`, `building_lost`, `alliance`, `betrayal`, `gift`, `win` and `lose`. They play for what happens to the player,
and for blasts and interceptions on the screen.

## Code

`code.wasm` exports its `memory` and at least one of these functions:

| Function | When the game calls it |
|---|---|
| `start()` | Once, as the match begins |
| `tick()` | Ten times a second |
| `event(when, by, target, at, what)` | After something happened. `at` is -1 if it has no place. `what` is the number of the building, nuke or action, the troops of an attack, or the gold of a conquest |
| `order(what, player, a, b, c)` | A person gave an order. Return 0 to turn it down, or anything else to let it through |
| `press(player, button)` | A player pressed a button on one of the mod's panels |

What it can call, the numbers of events and lists, and how they work is all in [`kit/src/lib.rs`](../kit/src/lib.rs).
The functions are in the module `game`. A file called `code.wat`, in the text format of WebAssembly, works too.

- `start` can take 100 million steps, and everything in one tick 5 million together. That's fuel as
  [wasmi](https://docs.rs/wasmi) counts it, about one for each instruction. Asking the game for a lot costs more. It
  can call the game's functions 2 million times in `start` and 100,000 times in a tick.
- `log` writes up to 20 lines in a tick.
- `order` only gets what people do, not what nations, tribes or other mods do.
- For a button with a price, a cooldown and an aim, add an [action](#actions) with `does = []` to `rules.toml`, and wait
  for its event.
- It can use 64 MB of memory.
- Use `kit::random` for chance. There's no clock and no other source of it, so a match plays out the same way every time.
- A panel can have 12 lines. The game shows as many panels as fit on the screen.

## Files and folders

- The game reads up to 64 mods, and skips folders whose names start with a dot.
- A mod can have 200 icons and sounds, and 64 MB in all.

| File | What it is | Limits |
|---|---|---|
| `mod.toml` | Name and version, the only one that has to be there | 256 KB, UTF-8 text |
| `rules.toml`, `looks.toml` | See above | 256 KB, UTF-8 text |
| `map.png` | A map | 16 MB |
| `icons/*.svg` | Icons, without `<use>`, `<marker>`, `<pattern>`, `<mask>`, `<clipPath>`, `<filter>` and text | 64 KB, 5000 lines and curves, and 50 groups inside each other |
| `sounds/*.wav` | Sounds, mono or stereo, with 4,000 to 192,000 samples a second | 16 MB and a minute of stereo each, three minutes together |
| `code.wasm` or `code.wat` | Code | 16 MB |
| `native.so`, `native.dylib` or `native.dll` | A native mod for Linux, macOS or Windows | 64 MB |
