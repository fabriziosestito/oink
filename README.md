![A pig knight reading a large red book](assets/logo.png)

# oink 🐽

[![CI](https://github.com/fabriziosestito/oink/actions/workflows/ci.yml/badge.svg)](https://github.com/fabriziosestito/oink/actions/workflows/ci.yml)
[![Docs](https://img.shields.io/badge/docs-oink-96292b)](https://fabriziosestito.github.io/oink/)

oink is a *librogame*
([gamebook](https://en.wikipedia.org/wiki/Gamebook)) engine for e-ink devices.
It brings branching stories, configurable dice pools, and data-driven rules to screens
that stay readable in sunlight. Think choose-your-own-adventure, with dice.
Desktop builds run today, and oink also runs on a Kobo e-reader and a Nintendo
3DS. Phones and more e-ink hardware are on the roadmap.

oink is in early development.

Read the [documentation](https://fabriziosestito.github.io/oink/) for the
rulebook, the YAML format, checks, and the engine API.

## 🐽 Features

- 📖 **Stories that branch.** Choices, consequences, and several endings. A
  decision can come back chapters later.
- 🎲 **Dice your way.** Roll 2d6 in the
  [Disco Elysium](https://en.wikipedia.org/wiki/Disco_Elysium) style, d20, percentile
  d100, or keep-highest and keep-lowest pools. Every ruleset declares its dice,
  roll direction, and outcome table in plain YAML, so doubles, naturals, and
  margins decide glory or disaster. White checks can be retried, red
  checks are one shot.
- 🧾 **Your world, your rules.** Define abilities, perks, conditions, and items
  in plain text. The engine tracks them and uses them in checks. See the
  [documentation](documentation.md).
- 🐽 **Built for e-ink.** E-ink devices are the main event, and the same engine
  runs on Linux, Windows, macOS, iOS, and Android.
## 🚧 Coming soon

- 📟 [M5Paper](https://docs.m5stack.com/en/core/m5paper) firmware, then
  more e-ink devices.
- 📱 iOS and Android builds.
- 🌍 Story and world state: flags and counters.

## 🚀 Quickstart

Play the demo story in your terminal, no hardware needed. You need Rust stable.

```sh
make run    # play The High Pass in the terminal
make test   # the engine walks the test story in milliseconds
```

`make run` builds the `oink` command and runs `oink run examples/high-pass`.
The game opens full screen in your terminal. Press a key from 1 to 9, move with
the arrow keys and press Enter, or click a choice to pick it. Press Esc or q to
quit. Terminals that speak the Kitty, iTerm2, or Sixel graphics protocol
(WezTerm, Kitty, Ghostty, iTerm2, foot) show the cover and the scene pictures
through it. Other terminals show alt text instead, and `--images text` or
`--images halfblocks` force one of the two.

See [CONTRIBUTING.md](CONTRIBUTING.md) for the full command list and the
flags that make `oink run` scriptable.

## 📖 Documentation

The pages live in [`docs/`](docs/). Run `make docs` to serve them on your
machine with hot reload.

The `convert-gamebook` skill converts an existing PDF or EPUB gamebook into
a playable bundle under your ruleset, then playtests it with the CLI. See
[Convert a gamebook](docs/converting.md).

## 📟 Kobo

oink also runs on a Kobo e-reader through [Cobalt](https://bandarlabs.github.io/Cobalt/),
a runtime for Kobo devices. The player lives in `players/kobo`, and the demo
story is built in. With the reader plugged in:

```sh
make kobo-install VOLUME=/run/media/$USER/KOBOeReader
```

See [Play on a Kobo](docs/kobo.md) for the rest, including how to send a game
to the reader.

## Nintendo 3DS

oink also runs on the Nintendo 3DS and 2DS family as homebrew. The player
lives in `players/3ds` and ships as a `.3dsx` file for the Homebrew Launcher.
The build uses a local devkitPro install with devkitARM, the Rust nightly
toolchain, and cargo-3ds:

```sh
make 3ds
```

Copy the result to the SD card with `make 3ds-copy SD=<mount>`. See
[Play on a Nintendo 3DS](docs/3ds.md) for the setup and the controls.

## 📜 License

[Apache-2.0](LICENSE).
