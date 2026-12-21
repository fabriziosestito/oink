# Map

The map page shows the picture of the active map. A bullseye marks where the
character is, and a numbered disc marks each spot the story marked. A legend
under the picture names the place and each number. The story sets the map with
the `# map:` tag, the place with the `# at:` tag, and the marks with
`mark_spot` and `unmark_spot`. With `--images text`, the driver's default,
the page shows the legend only.

## Sub-features

- `map-none` shows `No map referenced yet.` before a scene names a map.
- `map-legend` shows the map label, `◉ You are here: <spot>`, and one
  numbered line for each marked spot.
- `map-moves` shows a new place and new marks after the story moves on.
- `map-picture` draws the marked map picture above the legend, with
  `--images halfblocks`.

## How to get to it (user POV)

- Press `a` on any scene.
- Click `Map` in the top bar.
- Press `BSpace` to close the page.

## Driving it with drive.sh

Preconditions: the baseline in [README.md](./README.md), and no runs named
`map` or `map-pic`.

- **No map yet.** Run `$D start map --seed 7` and `$D wait map "Take the veteran preset"`. Run `$D keys map a` and `$D wait map "No map referenced yet."`. Run `$D keys map BSpace` and `$D wait map "Take the veteran preset"`.
- **Reach the ravine.** Run `$D keys map 1` and `$D wait map "Shoulder the pack"`. Run `$D keys map 1` and `$D wait map "Climb the rockfall"`.
- **Open the map.** Run `$D keys map a` and `$D wait map "You are here: Warning cairn"`. The title is `The Ravine`, and the next line is `1  The shrine`. Run `$D snap map ravine`.
- **Move on.** Run `$D keys map BSpace` and `$D wait map "1. Climb the rockfall"`. Run `$D keys map 1` and `$D wait map "Leave an offering"`. The story reached the shrine, and the keeper mentioned the eyrie.
- **Open the map again.** Run `$D keys map a` and `$D wait map "You are here: The shrine"`. The next line is `1  The eyrie`. The shrine is no longer marked. Run `$D snap map shrine`, then `$D stop map`.
- **Draw the picture.** Run `$D start map-pic --seed 7 --images halfblocks` and `$D wait map-pic "Take the veteran preset"`. Run `$D keys map-pic 1`, `$D wait map-pic "Shoulder the pack"`, `$D keys map-pic 1`, and `$D wait map-pic "Climb the rockfall"`. Run `$D keys map-pic a` and `$D wait map-pic "You are here: Warning cairn"`. Run `$D snap map-pic map`. In the `.txt` snapshot, the rows above the legend are `▀` cells. View the `.ansi` file with `cat` to see the bullseye at the cairn and the disc with `1` at the shrine. Run `$D stop map-pic`.

## Gotchas

- The map key is `a`. The `m` key opens the save menu.
- Wait for the legend text, not for `The Ravine` or `Map`. The top bar shows
  `Map` on every scene.
- Half blocks give a coarse picture of about 42 by 32 cells. Kitty, iTerm2, and
  Sixel output draws the map at full size, but it needs a person with such a
  terminal.
- The legend numbers follow the spot IDs in alphabetical order, not the order
  of the `mark_spot` calls.
