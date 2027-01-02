---
title: Architecture
---

# Architecture

oink keeps rules, story, and presentation apart. The rules work on values in
memory. The engine connects them to the story. A player owns the display, the
input, and the files.

This split is why one game runs on very different devices. The engine never draws
and never opens a file, so a new device needs a new player and no engine change.
It also keeps tests fast, because they run the engine without a screen.

## Crates

| Crate | Owns |
| --- | --- |
| `oink-rulebook` | YAML models, validation, the character, modifiers, checks, and spells |
| `oink-core` | The story runtime, the Ink functions, fights, scene tags, emphasis, and saves |
| `oink-bundle` | Reading a game folder, and the `.oink` archive |
| `oink-ui` | The `ui` block, the panels, the pager, the wording for readers, and an `embedded-graphics` renderer |
| `oink-cli` | The `oink` command, with the terminal player and `pack` |
| `players/kobo` | The Kobo player |
| `players/3ds` | The Nintendo 3DS player |
| `players/tauri` | The desktop player |

```text
oink-core    -> oink-rulebook, bladeink, bladeink-compiler
oink-bundle  -> oink-core
oink-ui      -> oink-core

oink-cli      -> oink-bundle, oink-ui (no renderer)
players/kobo  -> oink-core, oink-bundle (no files), oink-ui (no renderer), Cobalt
players/3ds   -> oink-core, oink-bundle (no files), oink-ui (no renderer), libctru, citro2d
players/tauri -> oink-core, oink-bundle (no files), oink-ui (no renderer), Tauri
```

Two features keep the device builds small. The `fs` feature of `oink-bundle`
reads folders and compiles Ink. The `render` feature of `oink-ui` draws through
`embedded-graphics`. Both are on by default, and the players outside the workspace turn them
off.
`oink-core` never reads the `ui` block.

The Kobo, 3DS, and desktop players are outside the workspace, because each one
needs its own toolchain or system libraries. The Kobo player is also under another
license, AGPL-3.0-only, because
`kobo-sdk` is.

## Games and archives

On a computer, a game is a folder with two YAML files, a story, and optional
pictures. A device gets one `.oink` file instead. `oink pack` compiles the story
and puts everything into one versioned JSON file, with the pictures as base64.

One file suits devices for two reasons. The transfer is all or nothing, so a
device never sees half a game. And the device does not need the Ink compiler.

The content can be at most 24 MiB, and the finished file at most 32 MiB, which is
the download limit of the Kobo application shelf.

## One story step

1. The player calls `Engine::start()` or `Engine::choose(index)`.
2. bladeink, the Ink runtime, advances the story and calls the engine functions
   that the story uses.
3. Each function checks its arguments and runs a rulebook operation.
4. The operation changes the character, and the story can change Ink variables.
   The engine queues a `StateChange` for each change and a `CheckRecord` for
   each check.
5. The engine returns a scene, a fight, or an ending.
6. The player empties both queues and draws.

The queues let each player decide what to show. They are not a history. A story
that must remember something keeps it in an Ink variable. The engine exposes
those variables from Rust and queues a `StateChange` when one changes.

## Who owns the state

| State | Owner | Changes during play |
| --- | --- | --- |
| Title and rulebook | `GameData` | No |
| Character, dice, queues, and fight | `RuleState`, inside the engine | Yes |
| Ink variables, visit counts, and position | bladeink, exposed by the engine | Yes |
| Open panel, page, and log | The player | Yes |

Facts about the character belong in the rulebook, so every check can use them.
Facts about the story belong in Ink variables, such as
`VAR spoke_with_guard = false`. The engine reads and writes the flags,
counters, numbers, and text of those variables through `StoryValue`, and queues
a `StateChange` when one changes. Ink lists and divert targets stay internal.
oink has no third store for world flags.

The Ink functions change the character while the story runs, so the engine and the
functions share one `RuleState` through `Rc<RefCell<...>>`. For this reason, drop
any borrow from `Engine::character()` before you advance the story. The types are
in [`engine.rs`](https://github.com/fabriziosestito/oink/blob/main/oink-core/src/engine.rs)
and [`data.rs`](https://github.com/fabriziosestito/oink/blob/main/oink-core/src/data.rs).

`SystemDice` seeds itself from the clock and the process ID. It is the one place
where the rules read the host. Tests use `SeededDice` instead.

The engine does not guess when a scene ends. The story calls `end_scene()`, so
writers can split a scene into many knots without using up a timed condition.

## Saves

`Engine::snapshot()` returns one JSON text, and `Engine::restore()` reads it back
and returns the saved scene. The text holds the story state, including the Ink
variables, the character, the dice, the last event, and the state of any fight.
A seeded game continues with the same rolls after a load.

A save holds only what changes during play. The compiled story and the rulebook
stay in the engine, so a save works only with the game that made it. The save has
a version number and a checksum. The engine refuses a file with another version or
a wrong checksum before it reads the story state.

The player decides where the text goes. The notices and the log are not saved.

## How the players differ

All players share the panels and the wording from `oink-ui`, and the emphasis
parser from `oink-core`. Each one draws in its own way.

### Terminal

The terminal player draws with ratatui and shows pictures through ratatui-image.
It is the only player that reads a game folder and compiles Ink, so it is the
fastest way to test a story. When the output is not a terminal, it prints a
transcript. Automated tests and scripts use that.

### Kobo

The Kobo player is a Cobalt application. Cobalt owns the screen, the input, and
the files, and four of its rules shape the player:

- **An application describes screens and does not draw them.** Cobalt measures and
  lays out the page. Its prose is always as wide as the page, so a portrait sits
  above the text and not beside it.
- **A callback must return within 250 ms.** Opening a game happens in one callback,
  and a test checks that the demo fits in that time.
- **An application reads only its own storage.** It has no access to the card, so
  there is no `/oink` folder to copy games into over USB. Games arrive over SSH as
  single files, and saves are entries in the Cobalt store.
- **Cobalt runs only signed Store packages and its own built-in applications.** A
  local build has no signature, so the install builds a whole Cobalt with oink
  inside.

Cobalt takes taps on its own controls and not on a picture. The player therefore
paints the board of an extension page as one picture with numbered pieces, puts a
key for each number under it, and sends a new picture only when the board changes.

The dice photos are compiled into the program, so the reader needs no loose
picture files. A die without a photo uses a generated picture.

### Nintendo 3DS

The 3DS player draws with citro2d through a small set of handwritten bindings in
`src/c2d.rs`. Rust has no prebuilt standard library for this console, so the build
compiles it with the nightly toolchain.

The top screen is 240 by 400 pixels in memory, and the console turns it sideways.
The player does not turn it back. That is why you hold the console like a book.

Decoding a PNG is slow on this hardware, so pictures take one of two paths:

- The built-in game, and a game with an `art` folder, use textures that the
  computer converted with tex3ds. The console loads each one in a single step.
- Other games carry PNG files. The player decodes them on a separate thread,
  shrinks large ones to at most twice the page size, and converts them to the
  texture layout of the console.

An extension page is split over the two screens: what answers a tap goes on the touch
page, and the rest on the reading page. The GPU filter breaks thin lines when a large
picture draws in a small piece, so the decode thread shrinks each PNG to the size of
its piece. A converted texture has one size and looks rougher there.

The built-in game keys its saves by a fingerprint of its story, so two builds with
different games never share saves.

### Desktop

The desktop player is a Tauri application. Rust runs the engine, and a page of
plain HTML, CSS, and JavaScript in `ui/` draws the book in the web view of the
system. There is no JavaScript build step.

The engine shares its state through `Rc`, so it cannot move between threads. One
thread owns the library and the open story. Each command from the page sends that
thread a closure and waits for the answer.

After each step, Rust sends the page one description of the screen, with the
text, the choices, the fight, the panels, and the rolls. The page keeps no game
state. It splits the text into pages with CSS columns, and it converts the pictures
to greys, sepia, black ink, or screen colours on a canvas.

A theme is an entry in `ui/themes.js` and a set of rules for its `data-look`
value. `style.css` holds the shared layout with the Old book and E-ink themes, and
each other theme has its own file.

Saves are keyed by a fingerprint of the story, as on the 3DS.

### New devices

A device without its own interface toolkit can use the renderer in `oink-ui`. The
device supplies the screen size, the input, and the storage. The renderer reports
its touch targets, and it reports which parts of the page changed, so an e-ink
screen can refresh only those.
