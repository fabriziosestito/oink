# Contributing to oink

Thanks for the interest. This page holds the setup steps, the commands, and the
commit rules. Agent guidance lives in [AGENTS.md](AGENTS.md).
The [architecture guide](docs/architecture.md) describes current ownership.
The [documentation index](documentation.md) links the public API references.

Update the relevant reference page with each API change. Keep future designs
in GitHub issues. Use plain Markdown so the pages can move into a documentation site.

## Requirements

You need only Rust stable, because the terminal player has no system
dependencies. To build the portable Linux AppImage or run its tests, you also
need Docker.

## Commands

```sh
make build   # build the workspace
make run     # play the demo in the terminal
make test    # run the tests
make check   # type-check the workspace
make fmt     # format the code
make lint    # clippy, with warnings as errors
```

Run `make test` after engine changes. Run `make fmt` and `make lint` before you
commit.

## The Kobo player

The Kobo player is its own crate and its own workspace, so the commands above
do not reach it:

```sh
make kobo-demo      # pack the demo story into the player's asset
make kobo-test      # validate every screen on a Clara BW
make kobo-lint      # formatting and clippy for the player
make kobo-sim       # run it in the Cobalt browser simulator
make kobo-package   # build target/kobo/KoboRoot.tgz with Cobalt and the app
make kobo-install VOLUME=/run/media/$USER/KOBOeReader
```

`make kobo-sim` needs the `kobo` command from a Cobalt checkout beside this
repository. The last two commands need the checkout too. The player ships inside
Cobalt, because the runtime accepts only signed Store packages and its own
built-in applications. `make kobo-install` builds that package and copies it to
the mounted reader. It needs `gcc-arm-linux-gnueabihf`, an ARM C cross-compiler,
or zig on the PATH. See
[Play on a Kobo](docs/kobo.md) for the full procedure.

## The 3DS player

The 3DS player is its own crate and its own workspace, so the commands above
do not reach it. It needs devkitPro with devkitARM, the Rust nightly toolchain,
and cargo-3ds. The dev container in `.devcontainer/` has all of them. With
a local install instead, set `DEVKITPRO` and `DEVKITARM` and put the devkitPro
tools on your `PATH` before you build:

```sh
make 3ds             # build the debug .3dsx
make 3ds-release     # build the release .3dsx
make 3ds-demo        # pack the demo into the romfs
make 3ds-dice        # convert the dice photos with tex3ds
make 3ds-marks       # convert the line marks with tex3ds
make 3ds-lint        # formatting and clippy
make 3ds-test        # compile the tests
make 3ds-copy SD=/run/media/$USER/<card>
```

See [Play on a Nintendo 3DS](docs/3ds.md) for the toolchain steps and the
console setup.

## The desktop player

The desktop player is its own crate and its own workspace, so the commands above
do not reach it. On Linux it needs WebKitGTK:

```sh
make tauri           # run the player
make tauri-test      # run the tests
make tauri-lint      # formatting and clippy
make tauri-package   # build the installers, needs the Tauri CLI
```

The page in `players/tauri/ui/` has no build step. Restart the player to see a
change. See [Play on a computer](docs/desktop.md) for the setup.

For a portable Linux build, the desktop player has an AppImage target and a
static terminal binary target. `make cli-static` needs Rust. The AppImage
targets and the tests need Docker. `ARCH` is `x86_64` or `aarch64` and defaults
to the host architecture. Building or testing the other architecture uses
emulation and is slow. On macOS, use Docker Desktop. Apple Silicon selects
`aarch64` natively and builds `x86_64` through emulation.

```sh
make tauri-appimage                 # build target/linux/ARCH/oink-VERSION-ARCH.AppImage
make tauri-appimage-test            # test the AppImage in clean containers
make tauri-appimage-test DISPLAY_SERVER=auto|wayland|x11|both
make cli-static                     # build the static musl oink binary
make cli-static-test                # test the static binary on Debian 11 and Alpine
```

`DISPLAY_SERVER=auto` follows the current session: Wayland on a Wayland
session, X11 on an X11 session, and both tests headless when there is no
graphical session. To test both before sharing an AppImage, run
`make tauri-appimage-test DISPLAY_SERVER=both`. The AppImage tests cover
Debian 11, Debian 12, Rocky Linux 9, Fedora, Arch, and Alpine; Arch is skipped
on `aarch64` because it has no official arm64 Docker image. See
[Play on a computer](docs/desktop.md) for the AppImage details and
[Play in a terminal](docs/terminal.md) for the static binary.

## Run the player

[Play in a terminal](docs/terminal.md) is the guide for readers.

`make run` builds the `oink` command and runs `oink run examples/high-pass`.
Pass flags with `ARGS`, for example `make run ARGS="--seed 7"`.

A game bundle is one directory with `config.yaml`, `rulebook.yaml`, and
`story.ink`. A precompiled `story.ink.json` works in place of the source. An
optional `cover.png` opens the game on a cover screen.

In a terminal, `oink run` takes the whole window. The scene text sits in a
centered column, the dice checks and the character notices follow it, and the
choices come after one blank line. When the text does not fit, it scrolls and
the choices stay at the bottom. The top and bottom bars show the values and the
fixed-page buttons that the `ui` block sets.

Press a key from 1 to 9 to pick a choice at once. Move the highlight with the
arrow keys, or with j and k, and press Enter to take it. Click a choice to pick
it. Scroll long text with PageUp, PageDown, Home, End, or the mouse wheel.
Press `s`, `a`, `i`, or `l` to open the sheet, the map, the inventory, or the
log, and `m` for the save and load slots. Page an open panel with PageUp and
PageDown, and press Backspace to close it. In the inventory, move the highlight with
the arrow keys and press Enter or click an item to open its detail page.
Page the detail page with PageUp and PageDown, and press Backspace to return
to the list. Press Esc, q, or Ctrl-C to quit. The player
captures the mouse, so plain drag selection does not work. Hold Shift while
you drag to select text.

The menu lists one save row and one load row for each slot. A save writes
`saves/slot-<n>.json` beside the bundle and reports the slot. A load returns
to the scene the slot holds. A failed save or load shows a message above the
rows, and Backspace closes the menu.

The player uses a fixed set of terminal colors. If `NO_COLOR` is set to a
non-empty value, the player keeps bold, italic, and dim text and drops the
colors. Terminals that speak the Kitty,
iTerm2, or Sixel graphics protocol show the cover and the scene pictures
through it. Other terminals show alt text instead. The title replaces
the cover, and the `# alt:` tag names a scene picture. `--images text` forces
the alt text on every terminal, and `--images halfblocks` draws every picture
as Unicode half blocks.

Story text can carry emphasis markup: `**bold**`, `*italic*`, and `_italic_`.
The [Ink API reference](docs/reference/ink-api.md#emphasis-in-prose) has the
rules.

When stdin or stdout is not a terminal, or when you pass `--plain`, the player
prints each scene as a transcript without markup and waits at a `>` prompt.
Type a number and press Enter to pick a choice, or type q to quit:

```sh
printf '1\n1\n' | oink run examples/high-pass
```

Two flags make a run repeatable, which CI uses:

```sh
oink run examples/high-pass --seed 7 --choices 1,1,1,1,1,1,1
```

`--seed N` makes every dice roll the same on every run. `--choices` plays the
listed picks, numbered from 1, without waiting for input. The run stops when
the picks run out, and a pick outside the current scene is an error.

`--debug` shows the diagnostics that the reader never sees by default. These are the
check calculations and the internal state changes. In the full-screen
player, a hover over a compact passive line or a reader notice reveals its
raw detail in a tooltip, and the environment and tag lines draw on the
page. In the transcript, the detail prints under each reader line.

## Commits

- Use Conventional Commits: `feat: add map renderer`, `fix: clamp inventory
  size`, `docs: update tag contract`.
- Keep the subject line under 100 characters. Do not add a body, a bullet list,
  or a tool credit. A `Signed-off-by:` trailer is allowed. In CI, commitlint
  checks only the commit format, not the length or the body.
- Do not add co-author trailers or tool bylines. The author is the author.

## Code

- Keep `oink-core` free of display and IO code. It must build and test on the
  host.
- Device rendering goes through the `embedded-graphics` `DrawTarget` trait.
  Never call the e-ink driver from shared code.
- Tests never read the demo game. `oink-core/tests/fixtures/` holds a
  synthetic rulebook and story for tests, and `oink-rulebook` uses inline
  YAML. The CLI integration tests are the only tests that run
  `examples/high-pass`.
