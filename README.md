<p align="center">
  <img src="assets/logo.png" alt="A pig knight reading a large red book" width="260">
</p>

<h1 align="center">oink 🐽</h1>

<p align="center">A gamebook engine for e-ink devices, written in Rust.</p>

<p align="center">
  <a href="https://github.com/fabriziosestito/oink/actions/workflows/ci.yml"><img src="https://github.com/fabriziosestito/oink/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <a href="https://fabriziosestito.github.io/oink/"><img src="https://img.shields.io/badge/docs-oink-96292b" alt="Documentation"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue" alt="Apache-2.0 license"></a>
</p>

oink plays [gamebooks](https://en.wikipedia.org/wiki/Gamebook), the kind of
book where you choose what happens next and the dice decide if it works. Write
the story in [Ink](https://www.inklestudios.com/ink/) and the rules in YAML.
The same game then runs in a terminal, in a window on a computer, on a Kobo
e-reader, and on a Nintendo 3DS.

| A scene with a portrait | A dice check |
| --- | --- |
| ![The shrine-keeper scene of the demo, with a portrait and two choices](assets/player-scene.png) | ![Two dice on the check screen, with the total and the outcome](assets/player-dice.png) |
| ![The shrine-keeper scene in the desktop player, as an open book drawn in pencil](assets/player-desktop-oink.jpg) | ![A two-dice check in the desktop player, on a framed card over the open book](assets/player-desktop-dice.jpg) |
| ![The shrine-keeper portrait on a Kobo, with her name as a heading and the sheet values at the bottom of the page](assets/player-kobo-scene.png) | ![A two-dice check on a Kobo, with the total and the outcome marked in grey](assets/player-kobo-dice.png) |
| ![The same shrine-keeper portrait on a 3DS held like a book, with Back to text on the touch screen](assets/player-3ds-scene.png) | ![An endurance check on a 3DS, with two dice, the faces and the total, and the outcome marked in grey on the top screen, and Continue on the touch screen](assets/player-3ds-dice.png) |

The pictures show the demo game, The High Pass. From top to bottom, it runs in the
terminal player in Ghostty, in the desktop player with the Oink theme, in the
Kobo player in the Cobalt simulator, and in the 3DS player in the Azahar emulator.

oink is in early development, so the file formats and the Rust API can change.

## Quickstart

You need stable Rust and no reading device.

```sh
git clone https://github.com/fabriziosestito/oink.git
cd oink
make run
```

The demo opens full screen. Press a number to pick a choice, or click it. Press
`m` to save or load, and `q` to quit. Kitty, WezTerm, Ghostty, iTerm2, and foot
draw the pictures in full detail. [CONTRIBUTING.md](CONTRIBUTING.md) lists every
key and flag.

## Features

- Stories with branches, several endings, portraits, scene pictures, and a map
  page.
- Dice pools that you define: 2d6, d20, percentile, or keep the highest or the
  lowest. An outcome table turns each roll into a success, a failure, or a
  critical result.
- Characters with abilities, perks, conditions, items, spells, and levels. The
  engine applies their modifiers to each check.
- Turn-based fights. The reader can attack, use an item, cast a spell, flee, or
  bribe the enemy. A story event can interrupt the fight.
- Three save slots for each game.

oink has no audio player and no built-in music. This is on purpose: we want you
to choose the soundtrack for your adventure. Dungeon synth fits well, and we
recommend the [Heimat der Katastrophe](https://heimatderkatastrophe.bandcamp.com/music)
label. We personally recommend
[HDK 60 - Lone Wolf EP 1: Flight from the Dark](https://heimatderkatastrophe.bandcamp.com/album/hdk-60-lone-wolf-ep-1-flight-from-the-dark).

## Write a game

A game is a directory with three files. This one has a single check.

`config.yaml` holds the title and the screen layout:

```yaml
title: The Cellar
```

`rulebook.yaml` holds the rules:

```yaml
characteristics:
  body: { name: Body, min: 1, max: 12, default: 7, bonus: direct }

abilities:
  strength: { name: Strength, characteristic: body }

items:
  lantern: { name: Lantern, description: A brass lantern. }
```

`story.ink` holds the story:

```ink
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL add_item(id)
VAR outcome = ""

The cellar door is stuck.
+ [Push it]
    ~ outcome = roll_check("strength", 15, "", 0)
    { outcome == "success" or outcome == "critical_success":
        It opens, and a lantern hangs inside.
        ~ add_item("lantern")
    - else:
        It does not move.
    }
    -> END
```

To play it, run `cargo run -p oink-cli -- run path/to/game`. The
[rulebook overview](docs/rulebook.md) explains the files, and
[`examples/high-pass`](examples/high-pass) is a complete game.

If you own a gamebook as a PDF or an EPUB, the `convert-gamebook` agent skill
can turn it into an oink game and playtest it. See
[Convert a gamebook](docs/converting.md).

When a game needs a page, a minigame, or a fight of its own, an
[extension](docs/reference/extensions.md) adds it with a script inside the game.
[`examples/sealed-tower`](examples/sealed-tower) has a backpack with slots, a lock to
pick, and a duel. The `write-extension` agent skill writes and tests one from your
description.

## Play on a computer

The desktop player opens a game as a book, with pages that turn. It has six
themes, which include a modern book, a flat e-ink page, and a pair of old computer
screens. It keeps an autosave and three save slots for each game. To start it with
the demo, run `make tauri`. It is tested on macOS.

[Play on a computer](docs/desktop.md) describes the setup for each system and how
to add your own games.

## Play on a Kobo

The Kobo player runs on [Cobalt](https://bandarlabs.github.io/Cobalt/), an
application runtime for Kobo e-readers. It includes the demo and keeps an
autosave and three save slots. It is tested on a Libra 2. During a fight, it
cannot use items or cast spells yet.

[Play on a Kobo](docs/kobo.md) describes how to install the player and how to
send your own game to the reader.

## Play on a Nintendo 3DS

The 3DS player runs as homebrew on the whole 3DS and 2DS family. You hold the
console sideways like a book. You read the story on the top screen, on the right,
and tap your choices on the touch screen.

The player ships with the demo built in, picks up more games from the SD card,
and keeps an autosave plus three save slots per game. The dev container in
`.devcontainer/` has the whole toolchain, and
[Play on a Nintendo 3DS](docs/3ds.md) walks through the build and getting it
onto a console.

## Roadmap

- iOS and Android players.

## Documentation

Read the [documentation site](https://fabriziosestito.github.io/oink/), or run
`make docs` to serve it on your machine. These pages are a good start:

- [YAML reference](docs/reference/yaml.md) for the rules.
- [Ink API](docs/reference/ink-api.md) for the functions and the scene tags.
- [Architecture](docs/architecture.md) for the crates and the players.

To work on oink itself, read [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[Apache-2.0](LICENSE)
