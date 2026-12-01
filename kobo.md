# Plan: the Kobo player (Cobalt app)

This document is a plan. It describes the work, the order, and the risks.
Milestone M1 was already executed in this worktree and is uncommitted.
Read the status section below before you change anything.

The goal is a new player that runs on a Kobo e-reader through Cobalt.
Cobalt is an independent runtime for Kobo devices (project: BandarLabs/Cobalt).
A Cobalt app is a Rust program that implements the `KoboApp` trait from the
`kobo-sdk` crate. The runtime owns the screen, the input, and the files.
The app draws screens with `ScreenBuilder` and answers named actions.

Sources for every Cobalt fact below:

- SDK reference: https://bandarlabs.github.io/Cobalt/sdk.html
- Developer start: https://bandarlabs.github.io/Cobalt/developers.html
- Install: https://bandarlabs.github.io/Cobalt/install/
- App contribution: https://github.com/BandarLabs/Cobalt/blob/main/docs/CONTRIBUTING_APPS.md
- Companion commands: https://github.com/BandarLabs/Cobalt/blob/main/docs/companion-cli.md
- Device matrix: https://github.com/BandarLabs/Cobalt/blob/main/docs/DEVICES.md

## Status and handover (read first)

State of the work at handover:

1. M1, M2, M3 (except pictures and dice), and M5 are done in the worktree.
   Nothing is committed. M4 (the reader) and the device cross-build are not
   done.
2. The reader is a Kobo Libra 2, a tested model. The `kobo` CLI 0.3.40 is in
   `~/.local/bin`, and the Cobalt checkout is beside this repository at
   `~/wrk/Cobalt` (commit 32f2d57). No device command was run: no reader was
   connected.
3. The player builds, passes 25 tests, passes clippy with `-D warnings`, and
   plays end to end in the Cobalt browser simulator: library, demo, choices,
   panels, save, load, empty-slot notice, autosave restore.

What is not done, and why:

1. The device build is done, installed, and running on the reader: zig supplies the
   ARM C compiler, `RUSTUP_TOOLCHAIN=stable` supplies the compiler that
   bladeink needs, and `kobo package` produced a 30 MB `KoboRoot.tgz` whose
   `bin/kobo-oink` is a static ARMv7 executable. `make kobo-build` was the
   wrong command: it builds the app alone, and the runtime only admits a
   signed package or a built-in. Section 5, M4 says what changed.
2. M4 needs the reader: `kobo setup`, `make kobo-device DEVICE=<address>`,
   then `players/kobo/scripts/push.sh bundle.oink <address>`.
3. Every picture the plan named is drawn: the `# image:` scene picture with
   the `# alt:` fallback, the dialog portrait with the speaker name, the item
   picture on its own page, and the dice overlay with one generated picture
   per rolled die.

Changed files (git status at handover):

```text
M  AGENTS.md                  # layout, roadmap, the Cobalt rule
M  Cargo.lock                 # bladeink pinned to 2.0.0
M  Cargo.toml                 # oink-bundle member, base64, bladeink pin
M  README.md                  # the Kobo section
M  Makefile                   # kobo-demo, kobo-sim, kobo-test, kobo-build, kobo-device
M  docs/architecture.md       # crate graph and the Kobo player
M  docs/index.md              # link to the Kobo guide
M  docs/reference/rust-api.md # bundles and the archive
M  documentation.md           # link to the Kobo guide
M  oink-cli/*                 # uses oink-bundle, new `pack` subcommand
?? docs/kobo.md               # the user guide
?? kobo.md                    # this plan
?? oink-bundle/               # the shared bundle crate
?? oink-cli/tests/pack.rs     # packs the demo through the binary
?? players/kobo/              # the Cobalt app
```

The `players/kobo` crate, in one paragraph: `main.rs` is the state machine
(library, loading, reading, panels, menu) and the `KoboApp` callbacks;
`view.rs` builds every screen; `story.rs` owns one open bundle and turns an
engine event into scene blocks plus a log; `pages.rs` paginates blocks with
the SDK's own prose measure and maps the paginated pieces back to their
emphasis spans. The bundle arrives as one `.oink` file on the app shelf and
`oink-bundle::Archive` decodes it. Saves are store keys: `save.auto`,
`save.1` to `save.3`, and `last.bundle`.

Decisions made during the build, beyond this plan:

1. `bladeink` and `bladeink-compiler` are pinned to `=2.0.0` in the workspace.
   2.1.0 moved `StoryError` to another module and breaks `oink-core`, so a
   fresh resolve of another workspace failed. Move the pin and the import
   together.
2. The reader also depends on `kobo-ui`, not just `kobo-sdk`, because
   `Face`, `paginate`, and `Chrome` are not re-exported by the SDK. The plan
   said `kobo-ui` for config only.
3. The fixed-page buttons do not fit an action bar: Clara allows three
   destinations, and the demo config lists five. One top-bar action, Panels,
   opens a list of the configured pages in their configured order. The demo
   config leaves the buttons out entirely, so the full set is the fallback.
4. The sheet values from `ui.top_bar` and `ui.bottom_bar` are the first block
   of the page, not a bar. A block is measured with the prose, so nothing runs
   off the panel, and it shows values from both bars.
5. Saves use the store, not the shelf: a snapshot is far below the 256 KiB
   store limit. The shelf path in section 3.3 is not implemented.
6. The choices appear on the last page of a scene as numbered rows, and the
   page is measured with their height reserved so they never overflow.
7. The ending screen has no button of its own: the runtime already draws Back,
   and two controls with one meaning is a layout warning.
8. `# mode: dialog` and `# mode: image` scenes render as prose. The speaker,
   mood, portrait, side, image, map, and dice tags are parsed by the engine
   and carried in the scene, but only `map` is drawn, as the map panel.

Verification already run, all green:

```sh
make test                                   # root workspace
make lint                                   # root workspace
cd players/kobo && cargo test               # 25 tests, every screen validated
cd players/kobo && cargo clippy --all-targets -- -D warnings
cd players/kobo && kobo dev                 # simulator, then kobo drive
# opening the demo takes well under the 250 ms callback deadline
```

The simulator run used `kobo drive` with a script: tap the demo, read the
scene, open Panels, open the Sheet, save to slot 1, try the empty slot 2, and
load slot 1 back. Screenshots are in `/tmp/oink-shots5` on the machine that
ran it.

Bugs the simulator caught, both fixed and covered by tests:

1. The menu named its rows `save.1` to `save.3` while the handler compared
   `save.0` to `save.2`, so saving to slot 1 wrote slot 2.
2. The menu showed the "saved" banner instead of the notice when a load
   found an empty slot.

## 1. Facts that shape the design

Read these facts before you design any part of the app. They come from the
SDK reference and they change what oink can reuse.

1. The UI is declarative. The app builds a `Screen` with `ScreenBuilder`
   (headings, text, rows, buttons, pictures, modal sheets). The runtime
   renders it. There is no `DrawTarget` and no framebuffer access, so the
   `oink-ui` render module and `embedded-graphics` do not apply here.
2. Callbacks have a 250 ms deadline. `on_start`, `on_action`, `on_task`,
   `on_store`, and the other callbacks must return fast. Slow work goes
   through brokered requests (`Context::spawn`, shelf transfers), not
   through threads or closures. The app cannot spawn its own work.
3. File access is brokered. Apps do not open shared paths, sockets, or
   processes. Small state goes through `store()` (keyed, bounded values).
   Large blobs go through `shelf()` (app-private files, chunked transfer,
   32 MiB download limit). The `shared-files` capability is reserved and
   has no public API call today.
4. The SDK crates are not on crates.io. An app builds against a Cobalt
   checkout with path dependencies, or inside the Cobalt repository.
5. The license is AGPL-3.0-only with no linking exception. An app that
   links `kobo-sdk` is AGPL-3.0 as a whole. The Apache-2.0 oink crates can
   feed into it, but the new player crate must declare AGPL-3.0-only.
6. The device binary is a static ARMv7 hard-float executable
   (`armv7-unknown-linux-musleabihf`). `bladeink`, `serde_yaml`, and the
   oink crates are pure Rust with `std`, so they cross-compile. Prove this
   early, in M2, not at the end.
7. Firmware 5.x is refused. Tested models include Clara BW, Clara Colour,
   Clara HD, Elipsa 2E, Libra 2, Libra Colour, Libra H2O, and Nia. Other
   models run after the owner accepts an untested-device notice.
8. Long content is paginated, never scrolled. The SDK provides measurement
   helpers (`paginate_rows_under` and friends). This matches the oink
   pager model, but the oink code must measure with the SDK helpers.

## 2. Bundle delivery: the chosen route

The original request was an `/oink` folder at the root of the Kobo, so
the owner can drag and drop bundles over USB. The decision is to follow
Track A, the route that works today: the owner sends each bundle from
the computer with one command, and the app reads it from its private
shelf.

The public SDK does not allow this today. Fact 3 above is the blocker:
an app can read only its private store and shelf. The built-in Books app
reads the `Books` folder on the card because the runtime itself owns that
import pipeline. Third-party apps have no equivalent call.

The route, end to end:

1. Pack a bundle into one archive file on the computer (section 4).
2. Send the archive into the app's private shelf. The reference pattern
   is the Parser app: `kobo parser push story.z5` writes into
   `/mnt/onboard/.adds/cobalt/data/parser` over the SSH connection that
   `kobo setup` created. The oink app uses
   `/mnt/onboard/.adds/cobalt/data/oink`.
3. The app lists the shelf, downloads one archive in chunks, unpacks it
   in memory, and builds the engine.

For the first device tests we do not need a Cobalt CLI change. A script
in this repository runs the same transfer through `kobo shell --device IP`
(base64 payload, atomic rename, SHA-256 check, `sync`). Later, a
`kobo oink push BUNDLE_DIR` companion command in the Cobalt CLI makes the
flow official for the Store (section 5, M6).

Do not promise USB drag and drop in any oink document. A folder source
needs a public `shared-files` API from upstream, and that work is out of
scope for this plan.

Design rule: the app reads bundles through one small interface (list
bundles, fetch one bundle's bytes). The shelf source is the only
implementation in this plan. If upstream later opens a folder API, a
folder source can implement the same interface without touching the
player.

## 3. Architecture

### 3.1 Crate layout

```
oink/
├── oink-bundle/          # shared bundle packing and engine setup (done, M1)
│   └── src/              # moved from oink-cli: bundle.rs, game.rs
├── oink-cli/             # uses oink-bundle, has `oink pack` (done, M1)
└── players/
    └── kobo/             # NEW: the Cobalt app, AGPL-3.0-only
        ├── Cargo.toml    # own workspace, outside the root workspace
        ├── cobalt-app.json
        └── src/
```

`oink-bundle` follows the AGENTS.md rule: extract shared host code when a
second player needs it. It holds:

- The bundle file names and the `Bundle`/`Story` types (from `bundle.rs`).
- A bytes-only loader: `load_parts(config, rulebook, story) -> Engine`,
  with no file IO, so the Kobo app can feed it shelf bytes.
- The filesystem reader (`Bundle::open`) and the archive packer, behind
  the default `fs` feature, for host players. The engine setup and the
  `THE_END` line build without the feature.
- The archive format: pack and unpack (section 4).

`oink-cli` depends on `oink-bundle` and keeps its behavior. `make test`
must stay green after the move.

`players/kobo` stays outside the root workspace, like the planned
M5Paper crate. It needs path dependencies into a Cobalt checkout and its
own target and lockfile. Dependencies:

- `oink-core` (no features), `oink-bundle` with
  `default-features = false` (no `fs`), and `oink-ui` with
  `default-features = false` (config and content modules, no renderer),
  all by relative path.
- `kobo-sdk` from a sibling Cobalt checkout, for example
  `path = "../../../Cobalt/crates/kobo-sdk"`. The Makefile documents the
  expected location and a `COBALT_DIR` override.
- `kobo-image` for pictures: decode PNG/JPEG, fit, and dither to panel
  grays before `put_picture`.

Reuse map:

| oink piece | Kobo app use |
|---|---|
| `oink-core` engine, events, tags, markup | unchanged, the whole game logic |
| `oink-rulebook` | unchanged, through `oink-core` |
| `oink-ui::config` | the `ui:` block: bars, characters, maps |
| `oink-ui` render, metrics, layout | not used, Cobalt owns rendering |
| `oink-cli` bundle/game code | moves to `oink-bundle` |
| `oink-cli` saves.rs | pattern only, Kobo saves use store/shelf |
| `oink-core` markup parser | emphasis runs for SDK rich text |

### 3.2 App state and screens

The app is one `KoboApp` implementation with a state enum:

1. `Library`: the shelf list of bundles, plus the embedded demo. Rows
   open a bundle. An empty state explains the push command.
2. `Loading`: a `ShelfDownload` runs across `on_store` callbacks. The
   screen shows progress. Unpack and engine setup happen in small steps
   (section 7, risk 2).
3. `Reading`: the scene page. Prose paragraphs as paginated text,
   numbered choices as rows, check records and notices as text lines or
   banners. The top bar carries the game title, the bottom bar carries
   the typed stat values from `oink-ui::config`.
4. `Panel`: sheet, inventory, log, and menu, as separate screens with a
   Back action. They mirror the terminal player panels.
5. `Ended`: the `TheEnd` text with the house line.

Input mapping:

| Cobalt callback | oink meaning |
|---|---|
| `on_action` (choice row) | `Engine::choose(index)` |
| `on_action` (bar button) | open a panel |
| `on_page_turn` | pager forward/back inside the scene |
| `on_action` (Back) | close panel, or library from reading |
| `on_background` / `on_suspend` | autosave the snapshot |
| `on_store` / `on_shelf` | drive downloads, saves, and loads |

Scene tags map to SDK components:

| Tag | Kobo rendering |
|---|---|
| `mode: prose` | plain paginated text screen |
| `mode: dialog` | speaker heading, portrait picture, prose |
| `mode: image` | `put_picture` above the prose |
| `dice: overlay` | modal sheet with the dice pictures and outcome |
| `map: <id>` | a map panel screen with the label and markers |

Dice pictures: reuse the generated pixel art idea from the terminal
player only if it fits `kobo-image` bounds. Otherwise render the dice
result as a bounded picture built on the host side of the SDK (a small
PNG encoder) or as styled text. Decide in milestone 3 with a screenshot.

### 3.3 Saves

`Engine::snapshot()` returns a JSON string. Store it through `store()`
under a numbered slot key when it fits `MAX_STORE_VALUE`. If a snapshot
exceeds the bound, write it to the shelf instead. Check the bound in
milestone 3 and pick one path for all slots. Keep the versioned envelope
that `snapshot()` already writes. Autosave on background and suspend.
Show save failures with a retry, per the SDK storage contract.

## 4. The bundle archive

One bundle becomes one file, `NAME.oink`. The format is a versioned JSON
envelope, so the device needs no new parser:

```json
{
  "format": "oink-bundle",
  "version": 1,
  "title": "The High Pass",
  "config": "<config.yaml text>",
  "rulebook": "<rulebook.yaml text>",
  "story_json": "<precompiled story.ink.json text>",
  "images": { "cover.png": "<base64>", "art/door.png": "<base64>" }
}
```

Rules:

1. `oink pack BUNDLE_DIR [-o NAME.oink]` (new `oink-cli` subcommand)
   compiles `story.ink` with `bladeink-compiler` on the computer and
   writes the envelope. The device never compiles Ink. This is the
   existing `Engine::from_json` firmware path.
2. The packer collects `cover.png` and every picture the rulebook or the
   story references, relative to the bundle directory.
3. The unpacker in `oink-bundle` validates the version and the bounds
   before it builds the engine. The shelf download limit is 32 MiB, and
   base64 adds one third, so the packer refuses archives over 24 MiB of
   content and says so.
4. The app embeds the packed demo (`examples/high-pass`) with
   `include_bytes!`, so the first run plays offline. A Makefile step
   packs the demo before the app build. This mirrors Parser's bundled
   First Light story.

## 5. Milestones

Each milestone ends with a testable result. Do them in order.

### M0: device and toolchain readiness

Status: partly done. The reader is a Kobo Libra 2 and the `kobo` CLI is
installed. Cobalt is not installed on the reader, and no device command
was run.

1. Confirm the owner's Kobo model and firmware against the device matrix.
   If the firmware is 5.x, stop and report it.
2. Install Cobalt on the reader (browser installer or
   `curl -fsSL https://bandarlabs.github.io/Cobalt/install.sh | sh`).
   The terminal route also enables SSH, which the push script needs.
3. Clone Cobalt beside this repository. The `kobo` CLI is already
   installed in `~/.local/bin`. If the checkout is newer than the
   installed CLI, reinstall it with `cargo install --path crates/kobo-cli`.
   Then, in a scratch directory: `kobo new counter`, `cd counter`,
   `kobo dev`. The simulator must show the counter.
4. `kobo doctor` and `kobo devices` must see the reader.

Result: the simulator runs and the reader answers.

### M1: `oink-bundle` and `oink pack`

Status: done in the worktree, uncommitted. The exact changes, the API,
and the verification results are in "Status and handover" above. The
steps below are the original specification.

1. Move `bundle.rs` and `game.rs` into `oink-bundle`, add the bytes-only
   loader, and switch `oink-cli` to it. `make test` and `make lint` pass.
2. Add the envelope pack/unpack with round-trip unit tests (fixtures,
   not the demo).
3. Add `oink pack` and pack `examples/high-pass`.

Result: `oink pack examples/high-pass -o high-pass.oink` produces a file
that the bytes-only loader turns into a playable engine on the host.

### M2: app skeleton in the simulator

Status: done, except the device cross-build (blocked on an ARM C compiler,
see the handover section). The first choice page opens in the simulator.

1. Create `players/kobo` with the manifest, the AGPL license, and the
   library screen over the embedded demo.
2. Cross-compile early: `kobo build --device` must produce a verified
   static ARMv7 binary. This proves fact 6 before more code exists.
3. `kobo dev` plays the demo to the first choice in the simulator.
4. Host tests with `AppRunner`/`build_checked` validate the screens.

Result: the demo loads and renders in the simulator, and the ARM binary
builds.

### M3: the full reading loop

Status: done, dice overlay included. Item 4 is done for the scene picture:
the picture is decoded once per bundle with `kobo-image`, fitted to the prose
width, drawn on the first page of the scene only, and measured with
`kobo_ui::paginate_tagged_below` so its room is taken off the first page
alone. The `# alt:` text is the fallback when the picture is missing.
The dice overlay draws one generated picture per rolled die (a tiny shape and
digit renderer in `dice_art.rs`), the total, the outcome, and a Continue
button that walks the queue. A dialog scene appends the speaker name as a
block and its portrait as the page picture. The inventory is a row list, and
a row opens an item page with the picture, weight, tags, and description. Opening the demo and decoding a picture both measure well
inside the 250 ms callback deadline, and tests assert it. Note that this is
post-rebase: upstream main moved the demo art from `.pgm` to `.png` and added
the `# alt:` tag, which this player uses.

1. Scenes, pagination, choices, checks, notices, emphasis markup.
2. The two bars from `oink-ui::config`, the panels, the map screen.
3. Saves and loads (section 3.3), autosave, failure retry.
4. Pictures and the dice presentation decision.
5. Measure the worst callback: unpack plus `GameData::from_yaml` plus
   `Engine::from_json` for the demo. If a step passes 250 ms, split it
   across callbacks with an activity screen between steps.

Result: the demo plays end to end in the simulator, including a save,
a load, and a failed-write retry.

### M4: the owner's Kobo

Status: done. The package was built, copied to the Libra 2 (firmware
4.38.23852), verified byte for byte on the drive, and installed by a reboot.
The owner reports oink running on the e-ink panel, with the demo playing.
The route is automated now: `make kobo-install VOLUME=<mount>` builds and
copies, and `install-package.sh` refuses a drive that is not really mounted. The route is
automated now: `make kobo-install VOLUME=<mount>` builds and copies, and
`install-package.sh` refuses a drive that is not really mounted. The package
is reproducible: two builds produced the same SHA-256:
`players/kobo/scripts/install-on-kobo.sh` copies the player into a Cobalt
checkout as `apps/oink`, adds it to the package and to the launcher, and
`kobo package` writes a `KoboRoot.tgz` that holds `bin/kobo-oink`. Copying
that file to `.kobo` over USB installs the runtime and the player together.
`kobo deploy` does the same over Wi-Fi. The app cannot be side-loaded alone:
the runtime verifies the Cobalt release signature on anything under
`apps/<id>`, and a local build has none.

1. `kobo build --device`, then `kobo deploy --device IP`.
2. Push the demo and one converted bundle with the transfer script.
   The script lives in `players/kobo/scripts/push.sh` and uses
   `kobo shell`.
3. Play on the panel. Capture evidence with `kobo shot --device IP` and
   `kobo logs --device IP`.
4. Verify page-turn keys, touch targets at the largest text size, sleep
   and resume, and the untested-device notice if the model needs it.

Result: the owner plays a pushed bundle on the real device. This is the
"loadable on my Kobo" requirement, met without the Store.

### M5: documentation

Status: done: `docs/kobo.md`, the architecture page, the archive section in
the Rust API page, the AGENTS.md rules and roadmap, the README section, the
Makefile targets, and `players/kobo/README.md`.

Deliverables, all in plain English per the `simple-english` skill:

1. `docs/kobo.md`: the user guide. Install Cobalt, install the app, pack
   and push a bundle, play, controls, saves, troubleshooting.
2. `docs/architecture.md`: the new crate boundaries and the bundle
   source interface.
3. `docs/reference/`: document `oink pack` and the envelope format.
4. `AGENTS.md` and `README.md`: the new player, the AGPL note, the
   roadmap entry.
5. `Makefile`: `kobo-build`, `kobo-sim`, `kobo-push` targets.
6. `players/kobo/README.md`: build setup, the Cobalt checkout location,
   the license, and third-party content licenses.

### M6 (later, optional): Store publication

Publication is a pull request to BandarLabs/Cobalt, not an upload from
this repository. The steps, from the contribution guide:

1. Add `apps/oink/` in a Cobalt fork: `cobalt-app.json` (id `oink`,
   package `kobo-oink`, a unique glyph), `Cargo.toml`, `src/main.rs`.
   The oink crates enter as git dependencies or vendored sources.
   Confirm with the maintainers which form the review accepts.
2. Add the `kobo oink push` companion command (the push flow made
   official).
3. Run `node tools/app-contribute.mjs --manifest apps/oink/cobalt-app.json --dry-run`.
4. Open the PR against `beta` with tests, a clean panel screenshot, and
   device evidence from M4. Review covers purpose, licensing, and
   capabilities. After merge, automation signs and publishes to the
   Store. Stable promotion is a separate tested merge.

The app requests no capabilities at first (like Parser). Everything it
needs is shelf, store, and display.

## 6. What we explicitly do not do

1. No emulator work of our own. The Cobalt simulator is the test bed.
2. No `embedded-graphics` in the Kobo app. Cobalt owns rendering.
3. No Ink compilation on the device. The pack step compiles.
4. No direct reads of `/mnt/onboard/oink` until upstream grants an API.
5. No changes to the engine API. The Kobo player consumes it as is.

## 7. Risks and open questions

1. The push needs Wi-Fi and the one-time USB setup that enables SSH.
   A plain USB copy into `/oink` cannot work until upstream ships a
   shared-files API. That is out of scope, and the user guide must say
   so plainly.
2. The 250 ms callback budget. YAML parsing and story loading for large
   bundles can exceed it. Mitigation: precompiled story, chunked
   loading, measurement in M3. If a single unavoidable step is too
   slow, raise it with upstream before working around it.
3. The firmware version of the Libra 2 is unknown. Confirm it in M0.
   Firmware 5.x stops the whole plan.
4. License: the app crate is AGPL-3.0-only. The rest of oink stays
   Apache-2.0. Bundled demo content needs a redistribution license
   named in the README and THIRD-PARTY.md.
5. Store review can refuse external git dependencies. The fallback is
   vendoring the oink crates into the Cobalt PR, which adds a sync
   burden. Decide with the maintainers before M6.
6. Snapshot size versus `MAX_STORE_VALUE` is unmeasured. M3 picks the
   store or shelf path for saves.
7. The SDK moves fast (protocol versions gate components). Pin one
   Cobalt commit for development and record it in the player README.
