# oink verification map

This directory is the maintained source for verifying what a reader sees in the
oink terminal player and the 3DS player. Read this index, then follow the file of the feature.

## Baseline preconditions

- Run from the repository root, with `D=.agents/skills/verify-oink/scripts/drive.sh`.
- Run `$D build` after the last code change.
- Each file uses its own run name and starts from a fresh copy of
  `examples/high-pass` with `--seed 7`.
- If a run name is in use, run `$D stop <run>` first, but only for a run that you
  started.

## Driving conventions

- Run the steps of a file in order. Each step starts where the last one ended.
- Commands are literal. A changed pick changes every later dice roll.
- After each key or click, wait for text that only the next screen shows.
- If a step fails, run `$D doctor <run>`, then `$D screen <run>`.

## Proof and skip reporting

- Keep the snapshots from before and after the action, and `actions.log`.
- Name the feature ID (for example `save-restart`) and the entry point (key,
  mouse, or transcript) with each artifact.
- Report each path that you did not reach, with the command and the reason. A pass
  through the keyboard does not prove the mouse.

## Feature entry contract

Each file has a title, one paragraph, and four sections in this order:
`Sub-features`, `How to get to it (user POV)`, `Driving it with drive.sh`, and
`Gotchas`. Each step pairs a user action with a command and a visible result.

## Features

- [Play a story](./play-story.md): picks by key, highlight, and mouse, the dice
  overlay, level-up, the ending, and the exit.
- [Fight](./fight.md): the combat screen, all five actions, and the return to the story.
- [Character pages](./character-pages.md): sheet, map, inventory, item, and log.
- [Map](./map.md): the legend, the place and the marks after the story moves,
  and the marked map picture.
- [Save and load](./save-and-load.md): slots, empty slots, and a new process.
- [Transcript](./transcript.md): scripted runs, debug details, and errors.
- [3DS player](./3ds-player.md): views, choices, dice, pictures, paging, and saves
  in the Azahar emulator, with its own driver.

These surfaces are not mapped yet:

- `oink pack`
- the cover screen, because the demo has no `cover.png`
- drawn pictures
- the `--debug` hover
- the scroll of long prose
- a fight that a story trigger ends
