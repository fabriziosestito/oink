# AGENTS.md

Guidance for AI agents (and humans) working on **oink**.

## What is oink

**oink — gamebooks for e-ink.** A librogame (gamebook) engine for e-ink
devices, written in Rust. The first target is the M5Paper (ESP32 + 960x540
16-level grayscale e-ink + touch); more e-ink hardware, iOS, and Android come
later. The name is a pun: **oink** (pig, the mascot) / **Ink** (the narrative
language) / **e-ink** (the display). Stylized forms like "o·ink" may appear in
branding only — the canonical name for repo, crates, and binaries is `oink`.

## Core design decisions

These were deliberate choices. Do not revisit them without a strong reason.

1. **Ink for narrative, YAML for data.**
   - Story, scenes, branching, choices, skill-check flow: **Ink**
     (`story.ink` in a game bundle).
   - Rule definitions and starting character: **YAML** (`rulebook.yaml`).
     The game title lives in `config.yaml`.
   - A game bundle is one directory with those three fixed file names.
     An optional `ui:` block in `config.yaml` sets presentation: the two
     bars and their values, the fixed-page buttons, the characters (name,
     portrait, mood variants), and the map labels. Page sizes and palettes
     are fixed player choices. The engine never reads the block. The demo
     game is `examples/high-pass/`.
   - Checks use configurable dice profiles from YAML. The default profile rolls
     2d6 over with margin degrees and passive 6. Profiles can use d2 through
     d20 and d%, roll over or under, and define their own outcome table.
   - Ink references data by ID; rich item/perk structure never lives in Ink
     (Ink has no structs). Runtime state (inventory, HP) lives in the engine
     and is exposed to Ink via external functions.

2. **Rust, not Go, not Arduino/C++.**
   - Go/TinyGo has immature Xtensa/ESP32 support — rejected.
   - Target the `std` route via **esp-idf** (`esp-idf-hal`/`esp-idf-svc`) so
     `serde_yaml`, heap, threads, and FS work on device. Toolchain: `espup`.

3. **No emulator; players instead.**
   - There is no M5Paper emulator. The desktop test bed is the terminal
     player, `oink run` in `oink-cli`. In a terminal it draws a full-screen
     page with `ratatui`: prose column, check records and notices, choices,
     and a status bar. It takes keys and mouse clicks and shows the cover
     through `ratatui-image` (Kitty, iTerm2, Sixel, or alt text on other
     terminals).
     Pipes, `--choices`, and `--plain` get a plain transcript instead.
     No SDL, no system dependencies.
   - Each player is its own crate with its own binary. Device players go
     under `players/` when they exist, because they need their own
     toolchains and cannot share one crate with the CLI. The Kobo player is
     the first, and it is a Cobalt app in `players/kobo`.
   - On an e-ink device with its own runtime (Cobalt on Kobo), the runtime
     owns the panel and the app describes screens. There is no `DrawTarget`
     in that player. Shared device layout still comes from `oink-ui`.
   - Device rendering for the M5Paper goes through `embedded-graphics`'s
     `DrawTarget` trait. The shared device layout lives in `oink-ui`; the
     terminal player uses its `config` and `content` modules and draws with
     ratatui.
   - On the M5Paper the target is the IT8951 e-ink driver (`it8951` crate).
   - The engine core is a plain Rust crate, unit-testable with `cargo test` —
     faster iteration than any emulator.

4. **Ink runtime: `bladeink` (2.x).**
   - Pure-Rust port of inkle's reference runtime; full language support
     (threads, flows, external functions, choice tags, save/load state).
   - Compiled with `bladeink-compiler`: when a bundle is loaded from
     `story.ink` (`Engine::new`), at build time for firmware
     (`Engine::from_json` loads a precompiled `story.ink.json`).
   - Replaced `inkling` (0.12, unmaintained since 2020, no external
     functions/tags). Keep engine code runtime-agnostic where cheap.

5. **Not published to crates.io.** This is an application (players +
   firmware), not a library. The crate name `oink` is taken on crates.io
   (pig latin crate) — irrelevant since we distribute via git/releases/flash.
   The CLI crate is `oink-cli` and its binary is `oink`. If the core is ever
   extracted as a library, publish as `oink-engine` or similar, not `oink`.

## Workspace layout

```
oink/
├── Cargo.toml           # workspace (resolver 2); shared deps in [workspace.dependencies]
├── Makefile             # build / run / test / check / fmt / lint / docs / clean / m5paper
├── documentation.md    # entry point to user documentation
├── docs/index.md       # documentation navigation
├── docs/reference/     # YAML, checks, state, Ink API, Rust API, and UI config
├── docs/architecture.md # current crate boundaries and runtime ownership
├── website/             # Docusaurus site: theme and build config
├── oink-core/           # engine core: Ink runtime wrapper + YAML data model
│   ├── src/
│   │   ├── lib.rs
│   │   ├── data.rs      # Config, GameData (rulebook-backed)
│   │   ├── engine.rs    # Engine, Event, Choice + tests
│   │   ├── combat.rs    # the fight state machine: rounds, actions, outcomes
│   │   ├── external.rs  # external function bindings
│   │   ├── tags.rs      # scene tag parsing: mode id from `# mode: <id>`
│   │   └── markup.rs    # emphasis markup shared by players
│   └── tests/fixtures/  # synthetic config, rulebook, and story for tests
├── oink-ui/             # shared reader layout and UI config for device players
│   ├── src/             # `config` and `content` always build; drawing needs `render`
│   │   ├── lib.rs
│   │   ├── config.rs    # the ui block of config.yaml: schema, defaults, and validation
│   │   ├── content.rs   # scene lines, panels, markup, wrapping, pager
│   │   ├── metrics.rs   # screen measurements and font sizes
│   │   ├── layout.rs    # top, center, and bottom zones, page bar heights, dirty zones
│   │   ├── theme.rs     # Gray4 palette
│   │   ├── input.rs     # actions, views, and focus
│   │   └── render.rs    # zone chrome, top values, center page, buttons
│   └── tests/           # Gray4 framebuffer and PGM snapshots
├── oink-rulebook/       # rulebook crate: checks, modifiers, resources, character state
│   └── src/
│       ├── lib.rs
│       ├── model.rs     # resource definitions from rulebook.yaml
│       ├── loader.rs    # YAML loading and validation
│       ├── modifiers.rs # modifier stacking and breakdowns
│       ├── check.rs     # active and passive checks with dice profiles
│       ├── dice.rs      # Dice trait, notation parser, seeded dice for tests
│       ├── names.rs     # renameable display labels
│       ├── spell.rs     # cost and cast resolution
│       └── state.rs     # Character state and change events
├── oink-bundle/         # shared bundle code: directory reading, engine setup, .oink archive
│   └── src/
│       ├── lib.rs
│       ├── bundle.rs    # Bundle, Story, file names; directory reading needs `fs`
│       ├── game.rs      # engine setup from parts, THE_END line
│       └── archive.rs   # the .oink JSON envelope: pack, encode, decode, load
├── oink-cli/            # the `oink` command: `run` plays a bundle, `pack` writes a .oink archive
│   ├── src/
│   │   ├── main.rs      # clap: oink run <BUNDLE_DIR> [--seed N] [--choices 1,3,2] [--plain] [--debug]; oink pack <BUNDLE_DIR> [-o FILE] [--no-images]
│   │   ├── saves.rs     # numbered save slots in a `saves` directory beside the bundle
│   │   ├── markup.rs    # emphasis markup in prose: **bold**, *italic*, _italic_
│   │   ├── wrap.rs      # word wrap over styled fragments
│   │   ├── player.rs    # the transcript: stdin lines and scripted picks, --plain
│   │   ├── picture.rs   # pictures through ratatui-image: protocol probe, --images flag, alt text verdict
│   │   └── tui/         # the full-screen player (ratatui)
│   │       ├── mod.rs   # event loop, key and mouse mapping, terminal setup
│   │       ├── app.rs   # state: page, highlight, scroll, status, panels, actions
│   │       ├── view.rs  # layout: header, prose column, choices, bars
│   │       ├── dice.rs  # dice overlay art: generated pixel pictures, half blocks
│   │       ├── text.rs  # styled lines for prose, checks, notices, choices
│   │       └── theme.rs # semantic styles from a fixed palette, NO_COLOR
│   └── tests/
│       ├── run.rs       # plays examples/high-pass through the binary
│       └── docs.rs      # runs the Ink examples in docs/ against the demo rulebook
├── players/             # device players, one crate each
│   ├── assets/dice/     # the dice face photos both players embed
│   ├── 3ds/             # the Nintendo 3DS/2DS player: homebrew, own workspace
│   │   ├── Cargo.toml   # own workspace, Apache-2.0, ctru-rs from git
│   │   ├── romfs/       # the built-in game pack, the art, dice, and logo .t3x
│   │   ├── c/           # vendored lodepng and the citro3d texture helpers
│   │   └── src/         # main (play loop), story, c2d (bindings),
│   │                    # images (runtime PNG), dice (tex3ds faces), saves
│   └── kobo/            # the Kobo player: a Cobalt app, outside the workspace
│       ├── Cargo.toml   # own workspace, AGPL-3.0-only, kobo-sdk from ../Cobalt
│       ├── cobalt-app.json # the Cobalt app manifest
│       ├── assets/high-pass.oink # the packed demo, made by `make kobo-demo`
│       ├── scripts/push.sh # copies one .oink into the app shelf over SSH
│       └── src/         # main (state machine), view (screens), story, pages,
│                        # dice_faces (embedded photos), dice_art (fallback art)
├── examples/
│   └── high-pass/       # demo game bundle: The High Pass
│       ├── config.yaml  # game title
│       ├── rulebook.yaml # rulebook: characteristics, abilities, perks, checks
│       └── story.ink    # the story
├── assets/
│   └── logo.png         # mascot (hi-res in logo-hires.png), branding only
└── .agents/skills/      # project skills: simple-english, convert-gamebook
```

## Engine API (oink-core)

- `GameData::from_yaml(config, rulebook)` — parse the two YAML docs.
- `Engine::new(ink_source, data)` — compile ink, load the story, build the
  starting character from `rulebook.starting_character`, and bind the
  external functions.
- `Engine::from_json(story_json, data)` — load precompiled `.ink.json`
  (build-time compile path for firmware).
- `Engine::character()` — read the character sheet. `Engine::take_changes()`
  drains the `StateChange` queue. `Engine::take_checks()` returns the checks
  since the last call, dice and breakdown included, for the UI.
  `Engine::set_seed(seed)` makes rolls deterministic.
- `Engine::start() -> Result<Event, EngineError>` /
  `Engine::choose(index) -> Result<Event, EngineError>`. While a fight runs,
  `choose(index)` resolves one action of the combat menu instead; on the last
  screen of a finished fight, any pick hands the story back.
  `Engine::combat_use_item(id)` / `Engine::combat_cast_spell(id)` resolve the
  pick actions; `Engine::combat_item_ids()` lists the consumables of the
  inventory and `Engine::combat_spell_ids()` the spells.
- `Event::Scene { mode, text, choices, speaker, mood, portrait, side, map,
  image }` — prose paragraphs + choices to render, with the scene tags
  carried as `Option<String>`. `mode` is the `# mode: <id>` scene tag,
  `prose` by default.
- `Event::Combat { text, dice, enemy, player, round, actions }` — a running
  fight (see the `combat` layout in the tag contract). `actions` is empty on
  the last screen of a finished fight. The state machine lives in
  `oink-core/src/combat.rs`; the fight state joins save version 4.
- `Event::TheEnd { text }` — story over. House flavor: the death/ending screen
  references the classic librogame line *"La tua vita e la tua missione
  terminano qui"* (Lupo Solitario). Fighting Fantasy trivia: those books had
  400 paragraphs, paragraph 400 = victory.
- `EngineError::{Compile, Story}` — runtime-agnostic error type (no `bladeink`
  types leak into the public API).
- Bound external functions: `roll_check`, `passive_check`, `passive_value`,
  `check_breakdown`, `difficulty`, `enter_environment`, `clear_environment`,
  `has_item`, `add_item`, `remove_item`, `use_item`, `has_perk`, `add_perk`,
  `remove_perk`, `has_condition`, `add_condition`, `remove_condition`,
  `has_tag`, `ability_level`, `characteristic`, `characteristic_bonus`,
  `resource`, `spend_resource`, `restore_resource`, `end_scene`, `cast_spell`,
  `start_combat`, `add_combat_trigger`, `combat_outcome`, `combat_trigger`,
  `enemy_hp`.

## Presentation modes: the tag contract

Ink is UI-agnostic; it emits text + tags and the engine interprets them.
oink defines its own tag vocabulary (this is OUR scene format — keep this
section updated as the single source of truth):

| Tag | Where | Meaning |
|---|---|---|
| `# mode: prose` | knot | default full-text layout, no picture |
| `# mode: dialog` | knot | speaker name, portrait column, and prose |
| `# mode: image` | knot | scene picture above the prose description |
| `# mode: combat` | knot | fight layout: both fighters, the round log, and the engine action menu |
| `# speaker: <id>` | knot | character speaking (id defined in `ui.characters`) |
| `# mood: <id>` | knot | portrait and prose style variant of the speaker |
| `# portrait: <id>` | knot | explicit portrait override in a dialog scene |
| `# side: left\|right` | knot | side of the dialog portrait column, default left |
| `# map: <id>` | knot | active map of the fixed map page (id defined in `ui.maps`) |
| `# image: <path>` | knot | picture of an `image`-layout scene, relative to the bundle directory |
| `# alt: <text>` | knot | alt text of the scene picture, drawn when no picture shows (no graphics protocol, `--images text`, or an unreadable file) |
| `# dice: <id>` | knot | how the player shows the scene's active checks: `overlay` opens the dice overlay. Without the tag, an active check draws no line by default; `oink run --debug` reveals the calculations (on hover in the player, inline in the transcript). Passive checks always keep one compact result line |

The tags configure the whole scene: read them at the top of a knot, and the
value of the last knot wins when a scene crosses several knots. `oink-core/src/tags.rs`
parses every key and `Event::Scene` returns `mode`, `speaker`, `mood`,
`portrait`, `side`, `map`, `image`, `alt`, and `dice`; `mode` defaults to `prose`. The four
layouts are `prose`, `dialog`, `image`, and `combat`. The terminal player draws the
scene picture above the prose in `image`, the speaker name and portrait column
in `dialog` (on the `side`), and the map label with location markers on the
fixed map page. The map is not a layout: it is a fixed page that the bar
buttons open, and `# map:` only sets its active map.

The `combat` layout runs a fight. The knot calls `~ start_combat("<enemy id>")`
(enemy defined in the `enemies:` section of `rulebook.yaml`), then ends with one
placeholder choice that is also the first choice of the knot (e.g.
`* [Fight]`): the engine takes choice index 0 when the fight ends, so the
outcome branches in the choice body read `combat_outcome()`. The
engine pauses the story pump, resolves the rounds through `Engine::choose`
(which routes to the combat menu), shows `Event::Combat`, and the last round of
the fight shows once with an empty menu before the story resumes. A fight also
ends with `interrupted`: the story registers a trigger with
`~ add_combat_trigger("<name>", "<kind>", <threshold>, <continue_only>)` before
`start_combat`, the round pump checks it after every round, and
`combat_trigger()` names the trigger that fired. Enemies,
combat defaults, and item/spell `effects:` live in the rulebook; tags only
reference, they never carry values.
Per-line tags stay open: `bladeink` exposes tags per line
(`Story::get_current_tags`, `Choice::tags`) and per choice, so no runtime
change is needed, but the engine reads them per scene for now.

Inline emphasis is part of the scene format too: `**bold**`, `*italic*`, and
`_italic_` in prose and choice text, with the opening and closing rules in
[docs/reference/ink-api.md](docs/reference/ink-api.md#emphasis-in-prose).
The parser lives in `oink-core/src/markup.rs` and every player shares it. The
engine passes text through unchanged.

External functions are bound by `oink-core` (inventory, perks, conditions,
tags, checks, environments, resources; see the Engine API list). The writer calls
`end_scene()` once per scene boundary to advance timed conditions. Choices,
knots, and story endings do not advance durations automatically.

Character definitions (name, base portrait, mood variants), map labels, and
the two bars go in the `ui` block of YAML, referenced by ID from tags. The page
layout is chosen in Ink with the `mode` tag, not in YAML.

## Commands

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, the full `make` list, and the
player controls.

The Kobo player is its own workspace, so the workspace commands do not reach
it: `make kobo-test`, `make kobo-lint`, and `make kobo-sim` do. A reader
installs the player inside Cobalt, never on its own, because the runtime only
admits signed Store packages or its own built-in applications:
`make kobo-install VOLUME=<mount>` builds `target/kobo/KoboRoot.tgz` and
copies it across. That overwrites the runtime on the reader.

The 3DS player is also its own workspace. It needs a local devkitPro install
with devkitARM, the Rust nightly toolchain, and cargo-3ds. Set `DEVKITPRO` and
`DEVKITARM` before you build. The workspace commands do not reach it:
`make 3ds`, `make 3ds-release`, `make 3ds-lint`, and `make 3ds-test` do.
`make 3ds-demo` packs the demo into the romfs, `make 3ds-game GAME=<dir>`
packs any other game into it, `make 3ds-art` and `make 3ds-logo` convert
the demo art and the mascot with tex3ds, `make 3ds-dice` converts the dice
photos, and `make 3ds-copy SD=<mount>` writes the `.3dsx` and the `.smdh`
to a card. See [players/3ds/README.md](players/3ds/README.md) for the
toolchain steps.

Always run `make test` (and `make lint` before committing) after engine
changes. The terminal player is the manual test bed: `make run`, or
`cargo run -p oink-cli -- run examples/high-pass`. For a repeatable walk, add
`--seed N --choices 1,1,...`; CI plays the demo that way.

`make docs` starts the documentation site with hot reload on both `docs/` and
`website/`. See [docs/publishing.md](docs/publishing.md) for the site layout,
theme, and deployment.

## Conventions

- Rust 2021 edition, workspace-level shared dependencies.
- Keep `oink-core` free of any display/IO concerns — it must stay
  `cargo test`-able on the host and eventually embedded-friendly.
- Presentation settings live in `oink-ui::config` and the optional `ui:`
  block of `config.yaml`. Players read them; `oink-core` never does.
- Device rendering for the M5Paper goes through
  `embedded_graphics::DrawTarget`; never code against the IT8951 directly in
  shared code. The terminal player draws with `ratatui` and does not use
  `embedded-graphics`. The Kobo player draws through the Cobalt SDK and uses
  neither.
- A device player reads bundles through `oink-bundle`, never by parsing the
  bundle files itself. A runtime that hands over one blob instead of a
  directory uses `Archive`, and the story is precompiled on the host by
  `oink pack`.
- Players are binaries, not libraries. Shared host code (bundle loading, a
  layout for e-ink) gets extracted only when a second player needs it.
- The demo game lives in `examples/high-pass/`; `assets/` holds branding
  only. Tests never read the demo: `oink-core/tests/fixtures/` holds a
  synthetic rulebook and story built for tests, and `oink-rulebook` uses
  inline YAML.
- Prose (docs, READMEs, error messages, chat replies): load the
  `simple-english` skill first and follow its plain-English rules.
- User documentation starts at [documentation.md](documentation.md).
  Keep reference pages in `docs/reference/` and current architecture in
  `docs/architecture.md`. Use plain Markdown and relative links, with
  Docusaurus-compatible front matter. Document exposed API changes, defaults,
  errors, and effects in the matching page. Future designs belong in issues.
  The Docusaurus site in `website/` renders the same pages; `make docs` serves
  them locally.

## Commits

- **"Commit" means Conventional Commits.** e.g. `fix: clamp inventory size`,
  `feat: parse mode tags`, `docs: update tag contract`.
- One sentence, no body, no bullet lists: the subject line is the whole
  message (commitlint enforces `body-empty` and a 100-char header). A
  `Signed-off-by:` trailer is allowed.
- commitlint enforces the format (`commitlint.config.mjs`, CI job).
- **No agent attribution.** Never add `Co-Authored-By:`, "Generated with",
  or any assistant/tool byline to a commit. The user is the sole author.

## Roadmap / open items

- [x] Terminal player: `oink run` with keys, mouse, the cover picture, and
      the `--seed` and `--choices` flags for CI.
- [x] Full-screen ratatui page: styled checks and notices, a status bar
      with resources, conditions, and level, emphasis markup in prose,
      `--plain` for the transcript.
- [x] Optional `ui:` block in `config.yaml`: typed stat values on the two
      bars, the fixed-page buttons, characters with portraits and moods, and
      map labels. Parsed by `oink-ui::config`, never by `oink-core`.
- [x] Zone dirty flags for partial e-ink refreshes.
- [x] Center page: wrapped prose through the markup parser, check records,
      numbered choices, and the pager.
- [x] Fixed bars: typed stat values on top and bottom, and the sheet, map,
      inventory, log, and menu buttons.
- [x] Paged character sheet in a fixed group order, with spell ability and
      cost.
- [x] Paged inventory: name and weight, grouped by the fixed item count.
- [x] Session log: a host-side ring buffer with a newest-first paged view.
- [x] Touch targets: choice rows, page arrows, bar buttons, and the back
      label.
- [x] Inventory stacks: repeated items keep a count, and the inventory panel
      shows it.
- [x] Inventory detail pages: the arrow keys select an item, Enter or a click
      opens its description, weight, tags, consumable flag, modifiers, and
      picture, and Backspace returns to the list.
- [x] Scene and item pictures: `# image: <path>` on a knot and `image:` on an
      item in `rulebook.yaml`, both relative to the bundle directory.
- [x] Dice overlay: after each active check in a scene tagged
      `# dice: overlay` the terminal player draws one picture per
      rolled die (d% as a tens and units pair) with the rolled face
      showing, the total, and the outcome word; any key
      or click closes it. The overlay replaces the check text line for
      those rolls: the page draws no line for them, while passive checks
      keep their compact line. Without the tag an active check draws no
      line by default; `oink run --debug` shows the calculations (on
      hover in the player, inline in the transcript) and the environment
      and tag changes. The real face photos ship embedded
      in the `oink-cli` binary from `players/assets/dice/`, the folder the
      Kobo player embeds too, and draw through
      the terminal's graphics protocol; the d4, d6, d8, d10, d20, and the
      percentile pair have photos today (the d2 borrows the d4 art, the d8 borrows the d10 art, the d12 borrows the d20 art),
      and adding a kind means adding
      files plus the manifest arms in `oink-cli/src/tui/faces.rs` and
      `players/kobo/src/dice_faces.rs`. Dice
      without photos, a terminal without a graphics protocol, and
      `--images text` draw the generated terminal pixel art instead: the
      art is exactly the size of its cells, one pixel per half cell, so
      every terminal, Alacritty included, draws the same crisp half
      blocks. `DiceRoll.die` names the die so players pick the right
      face; transcript runs stay text-only.
- [x] Terminal player pictures: Kitty, iTerm2, or Sixel through the probe, and
      alt text on a terminal without a protocol: the `# alt:` tag for the
      scene picture, the title, the speaker name, and the item name for the
      rest. `--images auto|text|halfblocks` picks the behavior.
- [ ] Terminal player extras: a help overlay and a journal of past scenes.
- [x] Combat loop: `enemies:` and `combat:` in `rulebook.yaml` (hp resource,
      attack ability, player defense, flee rule), item and spell `effects:`,
      `start_combat` in a `# mode: combat` knot that ends with one placeholder
      choice the engine takes when the fight ends, `Event::Combat` with both
      columns and the action menu, the terminal combat screen with the item
      and spell picks, the last round shown once before the story resumes,
      and save version 4. The Kobo player waits for its own screen; until
      then the shared content scene maps the combat menu to plain choices,
      so a Kobo reader plays the fight with `Engine::choose(index)` (the
      pick actions have no target list there and do nothing until
      re-picked).
- [x] Nintendo 3DS/2DS player (`players/3ds`): homebrew `.3dsx` built with a
      local devkitPro install (devkitARM through cargo-3ds), book mode with
      hinge on the right and no view rotation (the framebuffer is natively
      portrait), the engine with prose and choices on the two screens, the
      panels behind the shoulder cycling with descriptions on the reading
      page, inventory detail pages, saves on the SD (three slots plus
      autosave), the library with the SD archives, and the dice overlay
      through tex3ds textures. A fight shows both fighters and the round log
      on the reading page, with the action menu on the touch page: use item
      and special open their pick list, a rejected action writes its reason
      under the prose, and a trigger interrupt ends the fight as
      `interrupted` like every other player. The player boots into the
      library, lists the built-in game first, and SELECT returns to it from
      the story. The 804 MHz speedup runs on New models. The startup splash
      shows the mascot with "powered by oink" for three seconds, and every
      game opens behind the same splash. The .3dsx packs an oink icon and
      title through smdhtool and 3dsxtool. `make 3ds-game GAME=<dir>`
      embeds one game as the built-in title, with its art converted by
      `make 3ds-art`, and a game from the SD card can ship its own `art/`
      folder beside the archive: both import whole, with no PNG decode. A
      game packed the plain way decodes its pictures at runtime (lodepng,
      RGBA5551 in the PICA channel order). A `.cia` build stays out of
      scope: the player ships as a `.3dsx`, and makerom is not in the
      devkitPro repositories.
- [x] Gamebook conversion skill: `.agents/skills/convert-gamebook` turns a
      PDF/EPUB gamebook into a bundle under a user ruleset and playtests it
      with the CLI.
- [x] Terminal player panels: the sheet, the map, the inventory, and the
      session log open with the `s`, `a`, `i`, and `l` keys, page with
      PgUp/PgDn and the wheel, and close with Backspace. The log feeds from
      the state-change notices.
- [x] Save and load slots: `Engine::snapshot()` and `Engine::restore()` write
      and read a versioned JSON envelope of story, character, and dice state.
      The `m` key opens the menu, which saves and loads numbered slots in
      `saves/` beside the bundle.
- [ ] `players/m5paper` firmware crate (esp-idf, it8951, GT911 touch, SD/flash
      bundle loading; espup toolchain).
- [ ] A cover picture for `examples/high-pass` (`cover.png`).
- [ ] More e-ink hardware targets beyond the M5Paper.
- [ ] Mobile builds (iOS, Android).
- [x] Scene tag parsing in `oink-core`: `Event::Scene` returns the mode id,
      the speaker, the mood, the portrait, the side, the map, and the image.
      Per-line speaker tags (`speaker`, `mood`, `portrait`) still open.
- [x] External functions (inventory/perks/conditions/tags/checks/environments/
      resources) bound into Ink via `bladeink`'s `bind_external_function`.
- [x] Three scene layouts in the terminal player: `prose`, `dialog` (speaker
      name, portrait column on the tagged side, mood style), and `image`
      (picture above the prose). The map is a fixed page with a label and
      location markers. Device renderers wait for the M5Paper crate.
- [x] Character names, base portraits, and mood variants, and map labels in
      the `ui` block of `config.yaml`.
- [ ] Map geometry in the `ui` block (portrait variants are done).
- [x] Spells module with cost and cast resolution.
- [ ] Story and world state (flags, counters).
- [x] Pig mascot + logo (`assets/logo.png`, hi-res in `assets/logo-hires.png`).
- [x] `oink-bundle` crate: bundle reading, engine setup, and the `.oink`
      JSON envelope, with `oink pack` in the CLI and the demo packed as an
      asset.
- [x] Kobo player (`players/kobo`): a Cobalt app with a library over the
      shelf, the demo built in, paginated scenes with choices and checks,
      the sheet, map, inventory and log panels, autosave and three slots.
      It plays in the simulator and on a Libra 2 running firmware 4.38.23852,
      installed inside the Cobalt package by `make kobo-install`.
- [ ] Kobo Store publication: a pull request to BandarLabs/Cobalt, so the
      player installs from the reader's Store instead of inside a locally
      built runtime package.
- [x] Kobo scene pictures: the `# image:` picture is decoded with
      `kobo-image`, fitted above the prose, and replaced by the `# alt:` text
      when it cannot be shown.
- [x] Kobo portraits, item pictures, and the dice overlay: a dialog draws
      the speaker name and portrait, the inventory opens an item page with
      its picture, and `# dice: overlay` shows the real face photos from
      `players/assets/dice` with the total and the outcome. The photos are
      decoded by `kobo-image` and embedded by `players/kobo/src/dice_faces.rs`;
      a face without a photo keeps the generated art of
      `players/kobo/src/dice_art.rs`.
