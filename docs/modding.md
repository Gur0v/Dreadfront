# Modding

A mod is a folder with one or two text files in it. It can change the game's numbers, take abilities away, and add
buildings, ships, nukes and things to buy. You don't have to know how to program.

The game is in pre-alpha, so any new version can break your mods. A mod only works with the version it says it's made
for.

- [Install a mod](#install-a-mod)
- [Make your first mod](#make-your-first-mod)
- [Change the rules](#change-the-rules)
- [Use a formula](#use-a-formula)
- [Add something new](#add-something-new)
- [What mods can't do yet](#what-mods-cant-do-yet)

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
error until both are on and the other one is above.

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
   gives = { troops = "most / 10" }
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

## What mods can't do yet

- Change how nations behave. They only use the base game's buildings, ships and nukes, and no actions. They do play by
  the numbers you change.
- Change how the game looks or sounds, or bring their own icons.
- Add maps.
- Run code.
