---
title: Architecture
sidebar_position: 4
---

# Architecture

oink separates game rules, story execution, and presentation.
Rules operate on in-memory values. The engine connects them to the story.
The host application owns display, input, and file access.

## Crates

```text
oink-cli
  -> oink-bundle
       -> oink-core
            -> bladeink / bladeink-compiler
            -> oink-rulebook
       -> bladeink-compiler (optional, `fs` feature, pack only)
  -> oink-ui (config only, no renderer)

players/kobo (a Cobalt app, outside this workspace)
  -> oink-core, oink-bundle (no `fs`), oink-ui (no `render`)
  -> kobo-sdk and kobo-ui from the Cobalt checkout

oink-ui
  -> oink-core (rulebook ids in the ui block)
  -> embedded-graphics (optional, `render` feature)
```

`oink-rulebook` defines YAML models, validation, character operations,
modifiers, checks, and spell resolution. It contains no database,
file-storage, display, or Ink runtime integration. `SystemDice` is the current
host default and reads the clock and process ID; tests can inject `SeededDice`.

`oink-core` loads the engine inputs, creates the runtime, and binds Ink external
functions. It owns the live character, dice source, and notification queues.
Rulebook operations perform the character mutations.

`oink-bundle` holds the game bundle code shared by every player. A bundle is
one directory with `config.yaml`, `rulebook.yaml`, and `story.ink` or a
precompiled `story.ink.json`, plus optional pictures. `Bundle::open` reads
that directory and `game::load` builds the engine from it. Both sit behind
the default `fs` feature when they touch files. The bytes-only path always
builds: `game::load_parts` takes the two YAML strings and the story, and
`Archive` packs or reads one versioned JSON envelope, the `.oink` archive.
The envelope carries the YAML documents, the story compiled to JSON, and
every referenced picture as base64. The raw content stays under a 24 MiB
limit, and the serialized envelope stays under the 32 MiB shelf download
limit. A player with brokered file access, like the Kobo app, downloads one
envelope and calls `Archive::decode` and `Archive::load`; it never reads a
directory and never runs the Ink compiler.

`oink-cli` is the first player. It builds the `oink` command. The `run`
subcommand reads a game bundle from disk through `oink-bundle` and plays it
in the terminal. The `pack` subcommand compiles the story on the host and
writes one `.oink` archive for device players.
In a terminal the player draws a full-screen page with ratatui: the prose in a
centered column, the check records and state notices under it, the choices
below, and the two bars with the typed values and the fixed-page buttons.
Picks come from keys 1 to 9, the arrow keys with Enter, or mouse clicks.
The keys `s`, `a`, `i`, and `l` open the character sheet, the map, the
inventory, and the session log as paged panels over the page. Backspace closes
the open panel, and the wheel or PgUp/PgDn turn its pages. In the inventory the
arrow keys select an item, and Enter or a click opens its detail page with the
description, weight, tags, consumable flag, modifiers, and picture.
The scene layout comes from the `# mode:` tag. A `prose` scene draws text
only. A `dialog` scene draws the speaker name above the prose and the speaker
portrait in a column on the `# side:` side of the prose, with the mood style
on the prose. An `image` scene draws the scene picture above the prose. The map
is a fixed page rather than a layout: the `# map:` tag sets its active map,
and the page draws the map label above the locations of the current scene and
marks each one with a location glyph.
The cover, the portraits, and the scene and item pictures show through
ratatui-image: through the Kitty, iTerm2, or Sixel graphics protocol when the
terminal has one, and as alt text otherwise. The alt text of a scene picture
comes from the `# alt:` tag; the game title, the speaker name, and the item
name stand in for the other pictures. `--images text` forces the alt text,
and `--images halfblocks` draws every picture as Unicode half blocks.
When stdin or stdout is not a terminal, or with `--plain`, the player prints a
transcript and reads one pick per line.
The `--seed` and `--choices` flags make a run repeatable without input.
`--debug` reveals the diagnostics: the check calculations and the internal
state changes, on hover in the player and inline in the transcript. The
compact passive results and the reader notices come from `oink-ui/src/reader.rs`,
so the transcript, the full-screen player, and the Kobo player share one
wording.

The emphasis markup in story and choice text, `**bold**`, `*italic*`, and
`_italic_`, is parsed in `oink-core/src/markup.rs`, as described in the
[Ink API reference](reference/ink-api.md#emphasis-in-prose). The engine passes
the text through unchanged, and every player applies the same parser.

`oink-ui` is the shared reader layout for device players. It owns the three
zones, the pager, and the sheet, inventory, and log views. It draws through
`embedded-graphics` `DrawTarget` and has no file, network, or terminal access.
Ports supply screen metrics, input events, and storage. A page without a bar
gives its space to the center, and `DirtyZones` reports the zones whose
geometry changed between two frames for a partial e-ink refresh.

The `oink-ui::config` module is always compiled. It parses the optional `ui`
block of `config.yaml` into the two bars, the characters with their portraits
and mood variants, and the map labels. Each bar holds a list of typed stat
values, a list of fixed-page buttons, and a hidden flag. The stat types are
`resource`, `characteristic`, `level`, and `conditions`. The parser validates
the structure, and a second pass validates the rulebook ids, because the first
pass has no rulebook. Page sizes, the sheet order, and the palettes are fixed
player choices, so the block does not carry them. The drawing modules sit
behind the default `render` feature, so a player that needs only the
presentation settings can use `oink-ui` without `embedded-graphics`.
The terminal player does that: it reads the two bars, the characters, and the
maps, and draws with ratatui. `oink-core` never reads the `ui` block.
See the [UI configuration reference](reference/ui.md).

The `oink-ui::content` module is always compiled too. It turns an engine event
into wrapped lines through the shared markup parser, keeps the scene mode,
the speaker, mood, portrait, side, map, and image values, puts check records
before the numbered choices, and paginates the result with `Pager`. It also
reads the bar values from the character sheet and builds the character-sheet
panel in the fixed group order, the inventory panel with a fixed item count,
and the log panel from a host-side ring buffer. The renderer uses
ProFont and `Metrics` to fit the lines in the center zone, fills each bar with
its configured values on the left and its configured buttons on the right, and
draws the page controls. A hidden bar has no zone and draws nothing. The
focused button draws inverted. Every draw reports its touch targets: the choice rows,
the page arrows, the bar buttons, and the back label. The terminal player
keeps its ratatui drawing and reuses the panels, the pager, and the log from
`content`. A device player uses both modules.

Each player is a separate crate with its own binary. Device players live
under `players/`, with the Kobo player first. Their shared layout is `oink-ui`.
The terminal player draws with ratatui and uses only the `config` and
`content` modules.

The Kobo player, `players/kobo`, is a Cobalt application. Cobalt is a runtime
for Kobo e-readers: it owns the panel, the input, and the files, and an
application describes screens with the SDK's `ScreenBuilder`. So this player
uses no `embedded-graphics` and draws nothing itself. It reads no directory:
a bundle arrives as one `.oink` archive on the application's shelf,
`oink-bundle` decodes it, and the engine loads the
precompiled story. The scene page paginates with the SDK's own prose measure,
so the last paragraph of a page never falls off the panel; the choices are
rows under the last page. A scene picture is decoded with `kobo-image`,
fitted to the prose width, and handed to the runtime once per bundle. When
the picture is missing, the `# alt:` text is the first block of the page. The
fixed pages come from `oink-ui::content`, the same panels the terminal player
shows, and the inventory opens an item page with its picture. A dialog names
its speaker above the prose and shows the portrait there, because the runtime
lays prose out at the full page width and has no column beside it. A scene
tagged `# dice: overlay` shows each active check as one real face photo per
die. The photos live in `players/assets/dice`, the same folder the terminal
player embeds. `players/kobo/src/dice_faces.rs` maps a roll onto one file and
embeds it with `include_bytes!`, `kobo-image` decodes it onto white paper, and
the player fits it inside the die tile before the upload: a photo smaller than
the tile keeps its own size. A face with no photo, or one that does not decode
or fit, keeps the generated greys of `players/kobo/src/dice_art.rs`.

The Nintendo 3DS/2DS player, `players/3ds`, is a homebrew application built
outside the workspace with the devkitARM toolchain through cargo-3ds and the
nightly toolchain (the 3DS target ships no prebuilt std, so the build
compiles it with `-Z build-std`). The player runs the engine on hardware
with the same crates the Kobo player uses: `oink-core`, `oink-bundle`
without `fs`, and `oink-ui` without `render`. It draws with citro2d through
a hand-written bindings layer (`src/c2d.rs`): only the functions the player
uses are declared, and the C statics of the headers get Rust helpers. The
3DS framebuffer is natively portrait (240 wide, 400 tall on the top
screen), and the LCD scans it sideways for the landscape hold, so the
framebuffer coordinates are the book coordinates and the player applies no
view rotation: the console reads held with the hinge on the right, reading
page right and touch page left. The touch page carries the story choices,
the picture entries, and the panel interactions. The shoulder buttons cycle
the views (scene, sheet, map, inventory, log, saves), SELECT opens the
library, and the descriptions always show on the reading page. Text wraps
with the real metrics of the system shared font through
`C2D_TextGetDimensions`. Saves live on the SD card in
`sdmc:/3ds/oink/saves/<game>/`, three slots plus an autosave written on
every scene change. The library lists the embedded game plus every `.oink`
archive in `sdmc:/3ds/oink/`, and each game keys its own save directory.
The dice photos reach the console as tex3ds textures (`make 3ds-dice`),
loaded from the romfs with `C2D_SpriteSheetLoadFromMem`.

Scene and item pictures take one of two paths. The built-in game and a game
that ships an `art` folder beside its archive carry tex3ds textures, and
`src/images.rs` imports each one in a single call with the
`image_tex_import` helper (`make 3ds-art` converts the folder). A game
packed with its pictures inside the archive carries PNGs instead. The
player decodes them with the vendored lodepng in `c/`, runs the decode on
its own thread, shrinks a large picture to at most twice the page size, and
uploads RGBA5551 in the 3DS texture layout: 8x8 tiles in row-major order,
Morton order inside each tile. The player checks the upload against a
tex3ds texture of the same picture. The C helpers in `c/images.c` drive the
citro3d texture init and upload, and a picture that does not decode stays
off the page.

The build uses a local devkitPro install: the devkitARM toolchain through
cargo-3ds, Rust nightly with the rust-src component (the 3DS target ships no
prebuilt std, so cargo-3ds compiles it with `-Z build-std`), and clang with
libclang for the bindgen bindings of ctru-sys. The make targets `3ds`,
`3ds-release`, `3ds-game`, `3ds-demo`, `3ds-art`, `3ds-logo`, `3ds-dice`,
`3ds-fetch`, `3ds-lint`, `3ds-test`, and `3ds-copy` wrap it.

Four Cobalt rules shape that code, and they are worth knowing before changing
it. Screens are descriptions: the runtime measures, lays out, and refreshes,
so nothing in the player draws. A lifecycle callback must return within
250 ms, so bundle decoding and story loading happen in one step and a test
asserts the demo fits. Files are brokered: an application reads its own store
and shelf, never a directory or a socket, which is why a bundle is one archive
on the shelf and saves are store keys (`save.1` to `save.3`, `save.auto`, and
`last.bundle`). And the runtime only admits signed Store packages or
applications built into it, so the player reaches a reader inside a locally
built Cobalt package rather than as a file of its own. That build copies this
crate to `apps/oink` in the Cobalt checkout and the dice photos to
`apps/assets/dice` beside it, which is the folder the copied source embeds.
The photos travel inside the compiled binary, so the reader needs no loose
picture files.

The crate is outside the workspace, because it needs the Cobalt checkout and
its toolchain, and it is AGPL-3.0-only, because `kobo-sdk` is.

## Fixed definitions and live state

The current implementation uses these names and fields:

```rust
pub struct Config {
    pub title: String,
}

pub struct GameData {
    pub config: Config,
    pub rulebook: Rc<Rulebook>,
    pub warnings: Vec<String>,
}

pub(crate) struct RuleState {
    pub(crate) rulebook: Rc<Rulebook>,
    pub(crate) character: Character,
    pub(crate) dice: Box<dyn Dice>,
    pub(crate) changes: Vec<StateChange>,
    pub(crate) checks: Vec<CheckRecord>,
}

pub(crate) type Shared = Rc<RefCell<RuleState>>;

pub struct Engine {
    story: Story,
    pub data: GameData,
    state: Shared,
}
```

`Config` and `Rulebook` are fixed inputs during play.
The two `Rc<Rulebook>` handles point to the same allocation, not two copies.
`Character`, the dice position, and both queues change during play.
These structs show the current code; the proposed naming cleanup is not implemented.

`Rc` shares ownership within one thread. `RefCell` permits checked mutable
borrows at runtime. Bound closures need these handles because the story invokes
them while it advances. Do not retain a character borrow while advancing the engine.

## One story step

1. The host calls `Engine::start()` or `Engine::choose(index)`.
2. Bladeink advances story execution and invokes declared external functions.
3. A binding validates its arguments and calls rulebook operations.
4. Mutations update the live character and append `StateChange` records.
5. Active, passive, and spell checks append `CheckRecord` values.
6. The engine returns scene text and choices, or an ending.
7. The host drains queues and renders the output it needs.

The terminal player drains both queues after every step and prints check
records and state changes under the scene text. Other hosts can do the same
to show item, perk, resource, or condition notices.
The queues are transient output, not an ordered history for later story queries.

## Story memory

`Story` is `bladeink::story::Story`. It owns Ink variables, visit counts,
execution position, and current choices. A variable such as
`VAR spoke_with_guard = false` can persist across the whole story.

The rulebook owns character-sheet semantics. Inventory and Health belong on the
character, while narrative facts can stay in Ink variables. A separate world
flags store is not implemented and is not needed merely to remember a conversation.

## Scenes and persistence

The story calls `end_scene()` to advance condition durations. The engine does
not infer scene boundaries from choices, knots, or output chunks.
This keeps story structure independent of condition lifetime.

`Engine::snapshot()` writes one JSON save envelope. It holds the bladeink story
state, the `Character` (including environments and resources), the dice state,
the last `Event`, and the fight state: the running fight, the last fight with
its outcome, the finished-screen flag, and the combat triggers registered but
not yet given to a fight. `Engine::restore()` loads the
envelope into the same engine and returns the saved event, so the player can
redraw the scene, including a fight saved mid-round or a scene saved between a
trigger registration and `start_combat`.

The envelope carries `SAVE_VERSION`, which is 4 today. A file with another
version is rejected. Restoring needs the same bundle and story source: the
engine keeps its compiled story, rulebook, and Ink bindings, and only replaces
state. The dice state keeps a seeded run repeatable across a save.

The host owns the files. The terminal player writes `saves/slot-<n>.json`
beside the bundle, with one file per numbered slot up to the fixed count of
three slots. Each file wraps the engine envelope with the active map, because the
engine does not know the map page. UI notification queues are not part of the
save; the session log and the notices restart empty on load.

Story facts that must survive a save belong in Ink variables. Pending changes
and checks are drained before a save in the normal player loop.

## Design records

This page documents current architecture. Proposed systems and unresolved
decisions belong in [GitHub issues](https://github.com/fabriziosestito/oink/issues).
Update the reference when an exposed API or behavior changes.
