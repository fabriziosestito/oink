# 3DS player

The 3DS player splits each scene across two screens: the story on top, the
choices on the touch screen. This page drives the release `.3dsx` in the Azahar
emulator, using a small edge-case game that the demo can't cover on its own.

## Sub-features

- `3ds-views` cycles the views with L and R.
- `3ds-play` picks choices, names the speaker, and marks the active map.
- `3ds-dice` shows the dice overlay, with five dice on one page.
- `3ds-pictures` shows a converted texture, and a placeholder for a damaged picture.
- `3ds-paging` turns the pages of a long choice list and of a long ending.
- `3ds-saves` saves to a slot and loads it.
- `3ds-extension` taps the pieces of a board and the page that a game adds.

## How to get to it (user POV)

- Open oink from the Homebrew Launcher and tap a title in the library.
- Tap the rows on the touch page. Press SELECT to return to the library.

## Driving it with drive3ds.py

You need Azahar, the `.app` bundle in `~/Applications` on macOS or the
`Azahar.AppImage` there on Linux (`AZAHAR=/path/to/azahar` names another one),
and a fresh `make 3ds-release` (the dev container in `.devcontainer/` can build
it). From the repository root:

```sh
T=.agents/skills/verify-oink/scripts/drive3ds.py
cargo run -p oink-cli -- pack .agents/skills/verify-oink/edge-game -o target/edge.oink
$T start target/edge.oink
```

The library lists the built-in game first, so `edge` is its second row. Every step below says how many rows the touch page has after it.

- **Views.** Run `$T expect 2`, `$T tap 2 3`, and `$T expect 5`: the edge game opens on a list of four choices and More choices. Run `$T press L` and `$T expect 4`: one press goes from Text back to Saves, with three slots and the dice switch. Run `$T press R` and `$T expect 5`.
- **Long list.** Run `$T tap 5` and `$T expect 6`: the middle page has both More and Previous. Run `$T tap 6` and `$T expect 5`.
- **No map.** Run `$T press R`, `$T press R`, and `$T snap map`. The edge game names no map, so the page shows `No map referenced yet.` Run `$T press L` and `$T press L`.
- **Five dice.** Run `$T tap 2 1`, `$T expect 1`, and `$T snap dice`. All five dice fit on the page, and Continue is the only row. Run `$T tap 1`, `$T expect 1`, and `$T tap 1`: Continue leaves the Back choice, and Back returns to the list.
- **Damaged picture.** Run `$T tap 1 1`, `$T expect 2`, `$T tap 2 1`, and `$T snap damaged`. The image scene offers Back and Show picture; the picture page shows a `No picture` box and Back to text. Run `$T tap 1`, `$T expect 2`, and `$T tap 1`.
- **Long ending.** Run `$T tap 3`, `$T expect 1`, `$T tap 1`, `$T expect 2`, and `$T snap ending`. The first page has only Next page; the last page has Restart and Previous page.
- **Saves.** Run `$T press L`, `$T expect 5`, and `$T tap 1`: the Saves view has three slots, Load autosave, and the dice switch, and the tap saves into slot 1. Run `$T expect 6`, `$T saves`, and `$T tap 5`. The list has `slot-0.json` and `auto.json`, and no `.tmp` file. Load from slot 1 returns to the first page of the ending: `$T expect 1`.
- **Library.** Run `$T press SELECT` and `$T expect 3`: Back to game comes before the two titles. Run `$T tap 1` and `$T expect 1`.
- **Look once.** Run `$T sheet all map dice damaged ending`, then open `target/verify-oink/3ds/evidence/all.png`.
- **Clean up.** Run `$T stop`.
- **Extension pages.** Pack `examples/sealed-tower` to `target/sealed-tower.oink`, and run `$T start target/sealed-tower.oink`. `tap` cannot find the pieces of a board, so this step uses `touch X Y`. Run `$T tap 2 3`, `$T touch 50 194 1`, `$T touch 50 137 1`, and `$T tap 1 1`. Run `$T touch 128 304 2`, then `$T touch 90 170` and `$T snap rod`. The rod has a thick frame, the slot of the right hand has a dark one, and the touch page offers `Wear it`. Run `$T touch 90 260` and `$T snap worn`. The rod is in the slot. Run `$T touch 175 304` and `$T expect 3`. The Spells page lists three spells. Run `$T stop`.
- **Demo map and speaker.** Run `$T start` with no archive, `$T expect 1`, and `$T tap 1 1.5` to open The High Pass. Run `$T tap 1` (the veteran preset) and `$T tap 1` (Shoulder the pack). Run `$T press R` and `$T press R`, then `$T snap demo-map`. The top screen shows the map picture, with a bullseye at the cairn and a disc with `1` at the shrine. The touch screen shows `You are here: Warning cairn` and `The shrine`, each after a small copy of its marker; `rows` counts the legend as one row. Run `$T press L`, `$T press L`, and `$T tap 1` (Climb the rockfall) to reach the shrine-keeper. Run `$T snap demo-keeper`: the dialog names The Shrine-Keeper. Run `$T stop`.

## Gotchas

- Every picture you open costs tokens. Lean on `expect` and `saves` for facts, and open a single sheet for the feature you touched; save the full run for a full pass.
- The player has no seed, so dice differ between runs. Don't diff screenshots against stored images.
- Without the console's system font, Azahar falls back to its own, and a few symbols render as question marks.
- `start` runs Azahar under a private home folder, so the user's own settings and saves are never touched.
- An emulator run says nothing about speed, memory limits, or the real touch panel.
