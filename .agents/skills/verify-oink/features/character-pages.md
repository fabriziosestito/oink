# Character pages

The reader opens fixed pages over the scene: the character, the map, the pack,
and past notices. Closing a page shows the same scene again.

## Sub-features

- `pages-sheet` shows characteristics, abilities, and more over several pages.
- `pages-map` shows the map label and a legend: where the character is, and a
  number for each marked spot. With `--images halfblocks` the marked map
  picture draws above the legend.
- `pages-inventory` lists items, and Enter opens an item.
- `pages-log` lists past notices, newest first.
- `pages-click` opens a page from the top bar.

## How to get to it (user POV)

- Press `s`, `a`, `i`, or `l` on any scene.
- Click `Sheet`, `Map`, `Inventory`, or `Log` in the top bar.

## Driving it with drive.sh

Preconditions: the baseline in [README.md](./README.md), and no run named `pages`.

- **Reach the ravine.** Run `$D start pages --seed 7` and `$D wait pages "Take the veteran preset"`. Run `$D keys pages 1` and `$D wait pages "Shoulder the pack"`. Run `$D keys pages 1` and `$D wait pages "Climb the rockfall"`. Run `$D snap pages scene`.
- **Open the sheet.** Run `$D keys pages s` and `$D wait pages "Characteristics"`. The page shows `Intellect 5` and `Physique 4`, the values of the preset. Run `$D snap pages sheet`.
- **Turn the page.** Run `$D keys pages NPage` and `$D wait pages "< 2/5 >"`. Run `$D snap pages sheet-2`.
- **Go back.** Run `$D keys pages BSpace` and `$D wait pages "1. Climb the rockfall"`. The scene did not change.
- **Open the map.** Run `$D keys pages a` and `$D wait pages "You are here: Warning cairn"`. The title is `The Ravine`, and the next line is `1  The shrine`. Run `$D snap pages map`.
- **Open the inventory by mouse.** Run `$D click pages "Inventory"` and `$D wait pages "Rusty Cleaver (3)"`. The number is the weight. Run `$D snap pages inventory`.
- **Open an item.** Run `$D keys pages Down Enter` and `$D wait pages "Heavy, and not clean."`. The page shows the weight, the tags, and the modifiers. Run `$D snap pages item`.
- **Return to the scene.** Run `$D keys pages BSpace` and `$D wait pages "Climbing Rope (2)"`, then `$D keys pages BSpace` and `$D wait pages "1. Climb the rockfall"`.
- **Open the log.** Run `$D keys pages l` and `$D wait pages "Added to inventory: Climbing Rope"`. The cleaver is above the rope, because the newest entry is first. Run `$D snap pages log`.
- **Clean up.** Run `$D stop pages`.

## Gotchas

- The top bar shows the words `Sheet`, `Map`, `Inventory`, and `Log` on every scene. Do not wait for them: wait for the page content.
- Before the ravine, the map page shows `No map referenced yet.`. That is correct.
- The log keeps notices only. It does not keep the dice rolls.
