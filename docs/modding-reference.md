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
- [Files and folders](#files-and-folders)

## mod.toml

| Setting | What it is |
|---|---|
| `name` | What the list calls it, up to 40 letters |
| `about` | One line on what it does, up to 200 letters. You can leave it out |
| `author` | Who made it, up to 40 letters. You can leave it out |
| `game` | The version of the game it's made for, exactly, such as `"0.1.0"` |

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
or `false` anyway. It also takes out a whole building, ship, nuke or action that another mod added.

## Formulas

You can use `+`, `-`, `*`, `/`, `^` for powers, brackets, and these functions: `min(a, b)`, `max(a, b)`, `floor(a)` to
round down, and `exp(a)`. Each setting knows only its own names:

| Setting | Names |
|---|---|
| `price` of a building | `owned`: how many levels of it the player bought and still has |
| `price` of a ship | `owned`: how many of them the player has |
| `price` of a nuke | `launched`: how many of them anyone has launched in this match |
| `price` of an action | `used`: how often the player has bought it |
| `gives.troops` of an action | `most`: the most troops the player can have |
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
| `match.truce_seconds` | How long nobody can launch nukes, and you can't attack nations | 0 to 36,000 |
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
| `icon` | One of the game's own icons, by name |

The icons are `city`, `port`, `factory`, `post`, `silo`, `sam`, `warship`, `atom`, `hydrogen`, `mirv`, `missile`,
`swords`, `boat`, `coin`, `crown`, `target` and `lock`. Any other name shows a hammer.

There can be 60 buildings, 60 ships, 60 nukes and 60 actions in all, and the base game's count too.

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
| `patrol` | How far it strays from where you sent it | 1 to 500 |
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
| `gives` | `troops`, `gold` or both. `troops` can be a formula | At least one above 0 |

Troops only fill the room there is. The rest is lost.

## Files and folders

- The game reads up to 64 mods, and skips folders whose names start with a dot.
- Each file can be up to 256 KB and has to be UTF-8 text.
