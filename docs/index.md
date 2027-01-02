---
title: oink documentation
---

# oink documentation

oink is a gamebook engine for e-ink devices. You write the story in Ink and the
rules in YAML. The same game then runs in a terminal, in a window on a
computer, on a Kobo, and on a Nintendo 3DS.

oink is in development, so the file formats and the Rust API can change. These
pages describe the current code. Plans live in
[GitHub issues](https://github.com/fabriziosestito/oink/issues).

oink has no audio player and no built-in music. This is on purpose: we want you
to choose the soundtrack for your adventure. Dungeon synth fits well, and we
recommend the [Heimat der Katastrophe](https://heimatderkatastrophe.bandcamp.com/music)
label. We personally recommend
[HDK 60 - Lone Wolf EP 1: Flight from the Dark](https://heimatderkatastrophe.bandcamp.com/album/hdk-60-lone-wolf-ep-1-flight-from-the-dark).

## Play a game

- [Play in a terminal](terminal.md). Start here. It needs only Rust.
- [Play on a computer](desktop.md), as a book in a window.
- [Play on a Kobo](kobo.md).
- [Play on a Nintendo 3DS](3ds.md).

## Write a game

1. Build a small game with [Write your first game](first-game.md).
2. Read the [rulebook overview](rulebook.md) to learn how the files work
   together.
3. Look up the details in the reference:
   - [YAML](reference/yaml.md) for characters, items, enemies, and dice.
   - [Checks and modifiers](reference/checks.md) for how a roll is calculated.
   - [Character state](reference/state.md) for conditions, resources, and scene
     boundaries.
   - [Ink API](reference/ink-api.md) for the functions and tags that a story
     uses.
   - [UI configuration](reference/ui.md) for the bars, the portraits, and the
     maps.
   - [Extensions](reference/extensions.md) for a custom inventory, custom
     rules, and minigames.

To start from a book that you own, see [Convert a gamebook](converting.md).

## Work on oink

- Read the [architecture](architecture.md) before you change the engine or a
  player.
- Use the [Rust API](reference/rust-api.md) to run a story from your own
  program.
- Read [Write documentation](publishing.md) before you change these pages.
- Find the setup steps and the commit rules in the
  [contributing guide](https://github.com/fabriziosestito/oink/blob/main/CONTRIBUTING.md).
