# Modding

A mod is a folder with one or two text files in it. It can change the game's numbers, take abilities away, and add
buildings, ships, nukes and things to buy. You don't have to know how to program.

The game is in pre-alpha: every version may break mods. A mod only works with the version it says it's made for.

## Where mods go

| System | Folder |
|---|---|
| Linux | `~/.local/share/dreadfront/mods` |
| macOS | `~/Library/Application Support/dreadfront/mods` |
| Windows | `%APPDATA%\dreadfront\mods` |

The game doesn't create the folder, so make it if it isn't there. On Linux it's in `$XDG_DATA_HOME` if you've set that.
To use another folder, start the game with `DREADFRONT_MODS` set to it.

Each mod is a folder of its own in there. The game reads up to 64 of them, and skips those whose names start with a dot.

## Turning them on

Click **Mods** on the start screen to see the list. New ones are off and at the bottom. Turn on the ones you want, and
move them up if the order matters: where two mods change the same setting, the lower one wins. The game remembers both.

A mod that can't be used says why. If it's on, it's left out and the others still count. A mod that's off is tried on
its own, so one that builds on another mod shows an error until both are on, with the other one above it.

If a mod replaces a setting that a mod above it had changed too, the list says which. That's no error, but one of the
two won't do all it promises.

## Your first mod

This one lets you buy troops. It's also in `mods/reinforcements` in the game's source code.

1. In the mods folder, make a folder called `reinforcements`.
2. In it, make a text file called `mod.toml`:

   ```toml
   name = "Reinforcements"
   about = "Buy 25K troops when you need them most"
   author = "Your name"
   game = "0.1.0"
   ```

3. Next to it, make one called `rules.toml`:

   ```toml
   [actions.reinforcements]
   name = "Reinforcements"
   about = "25K more troops right away"
   icon = "swords"
   price = 500_000
   cooldown_seconds = 60
   gives = { troops = 250_000 }
   ```

4. Turn it on on the start screen and start a match.

Now change the price and try again. If you make a mistake, the list of mods says what's wrong.

Watch out for editors that add `.txt` to the end of file names, and save the files as UTF-8.

## mod.toml

| Setting | What it is |
|---|---|
| `name` | What the list calls it, up to 40 letters |
| `about` | One line on what it does, up to 200 letters. You can leave it out |
| `author` | Who made it, up to 40 letters. You can leave it out |
| `game` | The version of the game it's made for, exactly, such as `"0.1.0"` |

## How rules.toml works

The base game's own rules are in [`mods/base/rules.toml`](../mods/base/rules.toml). Your file has the same tables and
names in it, but only what you want to change. Everything else stays as it is.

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

The ones in quotes count from what the mods above left, so they get along with other mods. They work on formulas too,
but not on a setting that isn't there yet. A setting written as a whole number stays whole, so write `9.0` instead of
`9` if someone may want half of it.

`false` takes away `guards`, `sends_trains`, `intercepts`, `splits` and `highest_level`, and switches off abilities that
are `true` or `false` anyway. It also takes out a whole building, ship, nuke or action that another mod added, as in
`actions.reinforcements = false`. You can change what the base game has, but not remove it.

### Units

- Troops are ten times what the game shows: `250_000` is 25K. That goes for everything that counts troops.
- Gold is what the game shows. The `_` in numbers is only there to make them easier to read.
- Times are in seconds, except `time_limit_minutes`. The game moves in tenths of a second, so shorter times are rounded.
- Distances are in tiles.

### Settings by difficulty

In `players.human`, `players.nation` and `players.tribe`, a setting is either one number or four, for Easy, Medium, Hard
and Impossible:

```toml
[players.nation]
start_troops = [10_000, 20_000, 30_000, 40_000]
growth = "x1.1"
```

## Formulas

Some settings can be a formula in quotes instead of a number. This price starts at 100K and doubles with each one you
buy, up to 800K:

```toml
[buildings.city]
price = "100_000 * 2 ^ min(owned, 3)"
```

You can use `+`, `-`, `*`, `/`, `^` for powers, brackets, and these functions: `min(a, b)`, `max(a, b)`, `floor(a)` to
round down, and `exp(a)`. Each setting knows only its own names:

| Setting | Names |
|---|---|
| `price` of a building | `owned`: how many levels of it the player bought and still has |
| `price` of a ship | `owned`: how many of them the player has |
| `price` of a nuke | `launched`: how many of them anyone has launched in this match |
| `price` of an action | `used`: how often the player has bought it |
| `intercepts.range` | `level`: the building's level |
| `troops.most` | `tiles`: the player's land |
| `troops.growth` | `tiles`, `troops`: the player's army, `most`: the most it can be |
| `gold.trade_ship` | `distance`: how far the ship sailed |

A formula can be up to 300 letters long. Prices are rounded down and never go below 0.

## Adding things

Pick a name for the table that isn't taken, such as `buildings.fort`. Whatever has no default in the tables below has to
be there. `name` can have up to 24 letters and `about` up to 80. You can add as many as you like until there are 60
buildings, ships, nukes or actions of each sort, with the base game's.

For now, `icon` is the name of one of the game's own: `city`, `port`, `factory`, `post`, `silo`, `sam`, `warship`,
`atom`, `hydrogen`, `mirv`, `missile`, `swords`, `boat`, `coin`, `crown`, `target` or `lock`. Any other name shows a
hammer.

### Buildings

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

| Setting | What it is | Limits |
|---|---|---|
| `badge` | The shape behind the icon. `corners` is 0 for a circle, and `size` is next to a city's | Corners 0 or 3 to 12, size 0.5 to 2 |
| `price` | A number or a formula | |
| `build_seconds` | How long it takes to build | 0 to 3600 |
| `shares_price_with` | Other buildings that count as `owned`, too, such as `["port"]` | None by default |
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

### Ships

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

### Nukes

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
| `warning` | What someone it's aimed at hears is coming | Up to 24 letters, `"a nuke"` by default |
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

### Actions

An action is something players can buy at any time. The one from [your first mod](#your-first-mod) is complete.

| Setting | What it is | Limits |
|---|---|---|
| `price` | A number or a formula | 0 by default |
| `cooldown_seconds` | How long until the player can buy it again | 0 to 36,000, 0 by default |
| `gives` | `troops`, `gold` or both | At least one above 0 |

Troops only fill the room there is. The rest is lost.

## Limits of the other settings

| Setting | Limits |
|---|---|
| `match.win_share` | 1 to 99, whole numbers |
| `match.time_limit_minutes` | 1 to 10,000 |
| `match.truce_seconds` | 0 to 36,000 |
| `match.building_gap` | 10 to 100 |
| `match.demolition_seconds` | 0.1 to 3600 |
| `match.boats` | 0 to 100 |
| `troops.lost_in_retreat` | 0 to 1. A quarter is 0.25 |
| `players.….start_troops` | At least 1 |
| `players.….most_troops` | 0.001 to 1000, as a share of `troops.most` and what buildings hold |
| `players.….growth` | 0 to 1000 times `troops.growth` |
| `terrain.….losses` | 0 to 1 million |
| `terrain.….time` | 0.1 to 1 million |

No amount of troops or gold can be above a trillion, and none can be below 0. Each file can be up to 256 KB.

## What mods can't do yet

- Change how nations behave. They only use the base game's buildings, ships and nukes, and no actions. They do play by
  the numbers you change.
- Change how the game looks or sounds, or bring their own icons.
- Add maps.
- Run code.
