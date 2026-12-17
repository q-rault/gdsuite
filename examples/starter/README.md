# Lantern Keep, the GDSuite example project

A tiny Godot 4.6 platformer (a knight, slimes, coins, a chest and a HUD) with
a few problems left in on purpose, so you can see each part of GDSuite find
one. [First steps](https://q-rault.github.io/gdsuite/first-steps)
walks through it.

## Get it

- **With the addon in it:** download
  [gdsuite-example.zip](https://github.com/q-rault/gdsuite/releases/latest/download/gdsuite-example.zip),
  unzip it and open `lantern-keep/project.godot` in Godot. GDSuite offers to
  download itself, then checks the project.
- **From this repository:** with `gdsuite` installed, run `gdsuite init` in
  this folder, then open it in Godot or run `gdsuite check`.

## What GDSuite should find

Spoilers, if you want to look for them yourself first.

| Where | Problem | Found by |
| --- | --- | --- |
| `pickups/chest.gd` | Not formatted | Formatting, fixed by `gdsuite check --fix` |
| `levels/level.gd` | `else` after `return` (`no-else-return`) | Lint, fixed by `gdsuite check --fix` |
| `pickups/coin.gd` | Calls `GameState.add_coin()`, which doesn't exist (it's `add_coins`) | Compile check: an error |
| `enemies/slime.gd` | A variable that is never used | Compile check: a warning |
| `levels/level.gd` | `_on_slime_defeated()` nests four `if`s deep | Code health: a warning |
| `game_state.gd`, `ui/hud.gd` | Each uses the other: a dependency loop | Code health: a warning |
| `player/player.gd` | `heal()` can go over `MAX_HEALTH` | Tests: `test_heal_stops_at_max_health` fails |

To fix the last one, `heal()` needs `health = mini(health + amount, MAX_HEALTH)`.
