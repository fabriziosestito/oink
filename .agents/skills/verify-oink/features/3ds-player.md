# 3DS player

The Nintendo 3DS player shows the story on two screens and takes taps and
buttons. This page drives the release `.3dsx` in the Azahar emulator.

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

Preconditions: the Azahar emulator in `~/Applications`, and a release build from
`make 3ds-release`. The dev container in `.devcontainer/` can make the build.
Run these lines from the repository root first:

```sh
T=.agents/skills/verify-oink/scripts/drive3ds.py
cargo run -p oink-cli -- pack .agents/skills/verify-oink/edge-game -o target/edge.oink
$T start target/edge.oink
```

- **Views.** Run `$T tap 1 3`, then `$T press L` and `$T expect 3`. One press goes from Text back to Saves. Run `$T press R` and `$T expect 2`.
- **Map.** Run `$T tap 1`, `$T tap 1`, `$T press R`, `$T press R`, and `$T snap map`. The page shows `Now: The Ravine`. Run `$T press L` and `$T press L`.
- **Speaker.** Run `$T tap 2` and `$T snap speaker`. The page starts with `The Shrine-Keeper`.
- **Picture.** Run `$T tap 3`, `$T expect 1`, and `$T snap picture`. Run `$T tap 1`.
- **Saves.** Run `$T press L`, `$T tap 2`, and `$T saves`. The list has `slot-1.json` and `auto.json`, and no `.tmp` file. Run `$T tap 5` and `$T expect 3`. The load returns to the scene.
- **Long list.** Run `$T press SELECT`, `$T tap 3 3`, `$T tap 5`, and `$T expect 6`. The middle page has both More and Previous. Run `$T tap 6` and `$T expect 5`.
- **Five dice.** Run `$T tap 2 1`, `$T expect 1`, and `$T snap dice`. All five dice fit on the page. Run `$T tap 1` and `$T tap 1`.
- **Damaged picture.** Run `$T tap 1`, `$T tap 2 1`, and `$T snap damaged`. The box shows `No picture` below the title bar. Run `$T tap 1` and `$T tap 1`.
- **Long ending.** Run `$T tap 3`, `$T expect 1`, `$T tap 1`, `$T expect 2`, and `$T snap ending`. The last page has Previous and Restart.
- **Look once.** Run `$T sheet all map speaker picture dice damaged ending`, then open `target/verify-oink/3ds/evidence/all.png`.
- **Clean up.** Run `$T stop`.

## Gotchas

- Each picture that an agent opens costs tokens. Use `expect` and `saves` for facts, then open one sheet for the feature that you changed. Run the full page only for a full pass.
- The player has no seed, so the dice change on each run. Do not compare screenshots with stored pictures.
- If the console font is missing, Azahar uses its own font. Some symbols then show as a question mark.
- `start` uses a private home folder, so the settings and saves of the user stay as they are.
- The emulator does not prove speed, memory limits, or the touch panel of a real console.
