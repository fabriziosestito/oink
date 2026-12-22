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

## How to get to it (user POV)

- Open oink from the Homebrew Launcher and tap a title in the library.
- Tap the rows on the touch page. Press SELECT to return to the library.

## Driving it with drive3ds.py

You need Azahar in `~/Applications` and a fresh `make 3ds-release` (the dev
container in `.devcontainer/` can build it). From the repository root:

```sh
T=.agents/skills/verify-oink/scripts/drive3ds.py
cargo run -p oink-cli -- pack .agents/skills/verify-oink/edge-game -o target/edge.oink
$T start target/edge.oink
```

- **Views.** Run `$T tap 1 3`, then `$T press L` and `$T expect 3`. One press goes from Text back to Saves. Run `$T press R` and `$T expect 2`.
- **No map.** Run `$T tap 1`, `$T tap 1`, `$T press R`, `$T press R`, and `$T snap map`. The edge game names no map, so the page shows `No map referenced yet.`. Run `$T press L` and `$T press L`.
- **Speaker.** Run `$T tap 2` and `$T snap speaker`. The page starts with `The Shrine-Keeper`.
- **Picture.** Run `$T tap 3`, `$T expect 1`, and `$T snap picture`. Run `$T tap 1`.
- **Saves.** Run `$T press L`, `$T tap 2`, and `$T saves`. The list has `slot-1.json` and `auto.json`, and no `.tmp` file. Run `$T tap 5` and `$T expect 3`. The load returns to the scene.
- **Long list.** Run `$T press SELECT`, `$T tap 3 3`, `$T tap 5`, and `$T expect 6`. The middle page has both More and Previous. Run `$T tap 6` and `$T expect 5`.
- **Five dice.** Run `$T tap 2 1`, `$T expect 1`, and `$T snap dice`. All five dice fit on the page. Run `$T tap 1` and `$T tap 1`.
- **Damaged picture.** Run `$T tap 1`, `$T tap 2 1`, and `$T snap damaged`. The box shows `No picture` below the title bar. Run `$T tap 1` and `$T tap 1`.
- **Long ending.** Run `$T tap 3`, `$T expect 1`, `$T tap 1`, `$T expect 2`, and `$T snap ending`. The last page has Previous and Restart.
- **Look once.** Run `$T sheet all map speaker picture dice damaged ending`, then open `target/verify-oink/3ds/evidence/all.png`.
- **Clean up.** Run `$T stop`.
- **Demo map.** Run `$T start` with no archive, then `$T tap 1 1.5` to open The High Pass. Run `$T tap 1`, `$T tap 1`, `$T press R`, `$T press R`, and `$T snap demo-map`. The top screen shows the map picture, with a bullseye at the cairn and a disc with `1` at the shrine. The touch screen shows `You are here: Warning cairn` and `The shrine`, each after a small copy of its marker. Run `$T stop`.

## Gotchas

- Every picture you open costs tokens. Lean on `expect` and `saves` for facts, and open a single sheet for the feature you touched; save the full run for a full pass.
- The player has no seed, so dice differ between runs. Don't diff screenshots against stored images.
- Without the console's system font, Azahar falls back to its own, and a few symbols render as question marks.
- `start` runs Azahar under a private home folder, so the user's own settings and saves are never touched.
- An emulator run says nothing about speed, memory limits, or the real touch panel.
