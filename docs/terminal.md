---
title: Play in a terminal
---

# Play in a terminal

The `oink run` command plays a game in your terminal. You need stable Rust and a
checkout of the oink repository.

## Start a game

To play the demo, The High Pass, run:

```sh
make run
```

To play another game, give the path to its folder:

```sh
cargo run -p oink-cli -- run path/to/game
```

The folder holds `config.yaml`, `rulebook.yaml`, and `story.ink`. A compiled
`story.ink.json` works in place of `story.ink`. If the folder has a `cover.png`,
the game opens on its cover.

## Use the keys and the mouse

| Key | Action |
| --- | --- |
| `1` to `9` | Take that choice |
| Up and Down, or `k` and `j` | Move the highlight |
| Enter or Space | Take the highlighted choice |
| Page Up, Page Down, Home, End | Scroll long text, or turn the pages of a panel |
| `s` | Open the character sheet |
| `a` | Open the map |
| `i` | Open the inventory |
| `l` | Open the log, which lists the last 50 notices with the newest first |
| `m` | Open the save menu |
| Backspace | Close a panel |
| `q`, Esc, or Ctrl-C | Quit |

You can also click a choice or a button, and scroll with the mouse wheel. The
player captures the mouse, so hold Shift while you drag to select text.

In the inventory, highlight an item and press Enter, or click it, to see its
details. Press Backspace to return to the list.

## Save and load

1. Press `m`. The menu has three slots, each with a save row and a load row.
2. Highlight a row and press Enter, or click it.

After a save, the menu stays open and names the slot. After a load, the game
returns to the saved scene. If a save or a load fails, the menu stays open and
shows the reason.

The player writes `saves/slot-1.json` to `saves/slot-3.json` in the game folder.
Each file holds the engine save and the map that the map page shows. The player
has no autosave. A save needs the same story and rulebook that made it.

## Choose how pictures look

Terminals with the Kitty, iTerm2, or Sixel graphics protocol draw pictures in
full detail. WezTerm, Kitty, Ghostty, iTerm2, and foot are examples. Other
terminals show text in place of each picture.

| Flag | Result |
| --- | --- |
| `--images auto` | Uses the graphics protocol when the terminal has one. This is the default. |
| `--images halfblocks` | Draws every picture with Unicode half blocks, in any terminal. |
| `--images text` | Shows text in place of every picture. |

The colors are fixed. To turn them off, set the `NO_COLOR` environment variable
to a value that is not empty. Bold, italic, and dim text stay.

A symbol in front of each line says what the line is about:

- a die for a check
- crossed swords for a fighter
- a box for an item, a star for a perk, and a spark for an ability
- a half circle for a condition, an arrow for a resource, and a gear for a
  rules note

Ghostty, Rex, WezTerm, and kitty ship the [Nerd Font](https://www.nerdfonts.com)
icons, so oink shows the icons in those terminals. Other terminals get Unicode
symbols. A terminal does not tell oink which font it uses. If your terminal font
is a Nerd Font, set `OINK_NERD_FONT=1` to get the icons. To turn the icons off,
set `OINK_NERD_FONT=0`.

## Read the map

Press `a` to open the map page. It shows the picture of the active map. A
ringed dot marks where the character is. A numbered circle marks each spot the
story marked, and the list under the map names each number. With
`--images text`, in a terminal that draws no pictures, or for a map without a
picture, the page shows the list only.

![The map of the demo in Ghostty, with a ringed dot on the shrine and a circle with the number 1 on the eyrie](../assets/player-map.png)

## Read the dice

Some scenes open a dice page after a roll. It shows one picture for each die, the
total, and the outcome. Press any key or click to close it. The story author
chooses these scenes with the [`# dice: overlay` tag](reference/ink-api.md#scene-tags).
In other scenes, the story text tells you the outcome.

The player draws photos of the dice. Three dice have no photos yet. The d2
uses the photos of the d4, the d8 uses the d10, and the d12 uses the d20. A d%
roll shows two d10 dice, one for the tens and one for the units. A terminal
without a graphics protocol, or `--images text`, shows drawn dice instead. Dice
that the roll drops look faded.

A passive check has no dice. It shows one line, such as
`Logic check: passed (7 vs 5)`.

## See the calculations

To see how a check was calculated, add `--debug`:

```sh
make run ARGS="--debug"
```

This flag also shows changes that readers do not normally see, such as a new
environment or character tag. In the full-screen player, move the mouse over a
check line or a notice to see its details.

The full-screen player shows no calculation for a roll in a fight or for a roll
that the dice overlay shows. The transcript prints the fight rolls.

## Script a run

Give the picks on the command line to play a game without input:

```sh
cargo run -p oink-cli -- run examples/high-pass --seed 7 --choices 1,1,1
```

- `--seed N` makes every dice roll the same on every run.
- `--choices` takes picks numbered from 1. The run stops when the picks run out,
  even if the story has not ended. A pick that the scene does not have is an
  error.

The player prints plain text when you use `--choices` or `--plain`, or when the
input or the output is not a terminal. Without `--choices`, it reads one pick
from each line of input:

```sh
printf '1\n1\nq\n' | cargo run -p oink-cli -- run examples/high-pass
```

Plain text has no panels, no save menu, and no dice page.

## Build a static binary

To build `oink` as a static musl binary for Linux, run:

```sh
make cli-static
```

This writes `target/linux/<arch>/oink-<arch>-musl`, where `<arch>` is
`x86_64` or `aarch64`. The architecture defaults to the host architecture. Use
`ARCH=...` to choose the other one:

```sh
make cli-static ARCH=aarch64
```

The binary is statically linked and does not use the system glibc or any
other system library. You can run it on systems with glibc or musl, for example:

```sh
./target/linux/x86_64/oink-x86_64-musl run examples/high-pass --seed 7 --choices 1,1,1,1,1,1,1
```

To check that the binary is static and run the demo on Debian 11 and Alpine,
run:

```sh
make cli-static-test
```

This needs Docker. Results are saved in
`target/linux/<arch>/test-results/static/`. Testing `aarch64` on an `x86_64`
host, or the reverse, uses emulation and is slow.
