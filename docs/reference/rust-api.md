---
title: Rust API
sidebar_position: 5
---

# Rust API

`oink-core` runs stories. `oink-rulebook` holds the rules and the character
operations, without a story runtime. Both crates run on the host without a
display.

## Loading

```rust
use oink_core::{data::GameData, Engine, Event};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = "title: Example";
    let rulebook = "{}";
    let source = "The road is quiet.\n-> END";
    let data = GameData::from_yaml(config, rulebook)?;
    let mut engine = Engine::new(source, data)?;

    if let Event::TheEnd { text, .. } = engine.start()? {
        assert_eq!(text, vec!["The road is quiet."]);
    }
    Ok(())
}
```

`GameData::from_yaml(config, rulebook)` parses both documents.
It returns `DataError::Config` for an error in the configuration YAML.
It returns `DataError::Rulebook` for a parse or validation error in the
rulebook. Read `warnings` before you move the `GameData` value into the
engine.

```rust
pub struct Config {
    pub title: String,
    pub extensions: Vec<ExtensionConfig>,
}

pub struct GameData {
    pub config: Config,
    pub rulebook: Rc<Rulebook>,
    pub warnings: Vec<String>,
    pub scripts: BTreeMap<String, String>,
}
```

These are the public names. `Config::from_yaml(text)` parses the configuration
alone. `GameData` holds the fixed definitions, not the
live character. The `Rc` shares one `Rulebook` allocation within a thread.
`GameData::with_scripts(scripts)` adds the source of each
[extension](extensions.md), keyed by its path in the config. `Bundle` and
`Archive` do this on their own.

The `extensions` feature of `oink-core` and `oink-bundle` adds the script
runtime. Without it, a game that declares an extension fails to load with
`EngineError::Story`. A player with the feature sets
`oink_core::memory::Counted` as its `#[global_allocator]`, so the runtime can limit
the memory of a script.

## Engine

| Method | Result | Behavior |
| --- | --- | --- |
| `Engine::new(source, data)` | `Result<Engine, EngineError>` | Compiles the source, loads the story, builds the character, and binds functions |
| `Engine::from_json(json, data)` | `Result<Engine, EngineError>` | Loads precompiled story JSON with the same character and bindings |
| `start(&mut self)` | `Result<Event, EngineError>` | Advances to the first choice or ending. It does not reset a used engine |
| `choose(&mut self, index)` | `Result<Event, EngineError>` | Selects a zero-based choice and advances the story. In a game with extensions, an error leaves the engine where it was |
| `character(&self)` | `Ref<'_, Character>` | Borrows the live character for reading |
| `map_marks(&self)` | `Ref<'_, MapMarks>` | Borrows the map marks for reading |
| `story_variables(&self)` | `BTreeMap<String, StoryValue>` | Returns the exposed Ink global variables, sorted by name |
| `story_variable(&self, name)` | `Option<StoryValue>` | Reads one Ink global variable, or `None` when it is absent or not an exposed type |
| `flag(&self, name)` | `Option<bool>` | Reads a boolean Ink variable |
| `counter(&self, name)` | `Option<i32>` | Reads an integer Ink variable |
| `set_story_variable(&mut self, name, value)` | `Result<(), EngineError>` | Writes a declared Ink variable with an `impl Into<StoryValue>` of its declared type and queues a change |
| `set_flag(&mut self, name, value)` | `Result<(), EngineError>` | Writes a boolean Ink variable and queues a change |
| `set_counter(&mut self, name, value)` | `Result<(), EngineError>` | Writes an integer Ink variable and queues a change |
| `set_seed(&mut self, seed: u64)` | `()` | Replaces the rulebook dice source with deterministic dice |
| `take_changes(&mut self)` | `Vec<StateChange>` | Returns and empties the queue of change notices |
| `take_checks(&mut self)` | `Vec<CheckRecord>` | Returns and empties the queue of check records |
| `snapshot(&self)` | `Result<String, EngineError>` | Writes the story, the character, the dice, the fight state, the map marks, and the last event as one JSON save |
| `restore(&mut self, snapshot)` | `Result<Event, EngineError>` | Loads a save into this engine and returns the scene it left |
| `extension_page(&self, id, map)` | `Result<Component, EngineError>` | Returns the page of an extension. `map` is an `Option<&PageMap>`, which `oink_ui::page_map` builds |
| `extension_input(&mut self, id, map, action)` | `Result<(), EngineError>` | Sends one action of that page to the extension. Read the page and `take_changes()` again after it |
| `play_extension(&mut self, action)` | `Result<Event, EngineError>` | Sends one action of an `Event::Extension` page. After an error the extension waits where it was |
| `last_event(&self)` | `Option<&Event>` | Returns the last event the story produced |

Drop the `character()` and `map_marks()` borrows before you advance or mutate
the engine.
`start()`, `choose()`, and the fight calls fail with `EngineError::Story` when the
story runs for 10 seconds without a choice or an ending. Load a save into a new
engine to go on after that error.

`set_seed()` affects the rulebook rolls, not the `RANDOM()` calls of Ink.
The change and check queues grow until `take_changes()` and `take_checks()`
drain them. `snapshot()` does not drain the queues. `restore()` clears them.

The save has the format version `SAVE_VERSION`, which is 4. The save holds
the story state, including the Ink story variables, the `Character`, the dice
state, the last `Event`, the fight state, the map marks, and a checksum of that
payload.
A save without map marks has no `map_marks` field, so a save written before
the marks existed still loads with its checksum. The same holds for the
`extensions` field, which holds the state of each script, and for the fields of
a running extension. The fight state
covers the running `combat`, the `last_fight` with its outcome, the
`fight_over` flag, and the triggers waiting for the next fight. A save made
mid-fight restores the same round. A save made between a trigger
registration and `start_combat` keeps the registration. A restore replaces
the trigger list of the engine. A save with another version, a missing
checksum, or a checksum that does not match the payload fails with
`EngineError::Save` before the story runtime parses it. A restore needs the
same story source and rulebook. The engine keeps its compiled story and
bindings, and replaces only the state. The dice state continues a seeded run.

```rust
pub struct MapMarks {
    pub at: Option<String>,
    pub marked: BTreeSet<String>,
}
```

`MapMarks.at` is the spot of the last `# at: <spot>` tag, or `None` before
the first one. `MapMarks.marked` holds the spots that `mark_spot` marked and
`unmark_spot` did not clear. The IDs are raw. The player resolves them against
the `spots` of the map in the `ui` block. See the
[map marks](ink-api.md#map-marks).

The active check is not part of the save. After `restore()`, `check_roll()`,
`check_score()`, and the other check queries report no active check until the
story rolls again.

```rust
pub struct Choice {
    pub index: usize,
    pub text: String,
}

pub enum Event {
    Scene {
        mode: String,
        speaker: Option<String>,
        mood: Option<String>,
        portrait: Option<String>,
        side: Option<String>,
        map: Option<String>,
        image: Option<String>,
        alt: Option<String>,
        dice: Option<String>,
        text: Vec<String>,
        choices: Vec<Choice>,
    },
    TheEnd { dice: Option<String>, text: Vec<String> },
    /// A fight is running. `text` and `dice` carry the paused scene.
    Combat {
        text: Vec<String>,
        dice: Option<String>,
        enemy: Combatant,
        player: Combatant,
        round: Vec<String>,
        actions: Vec<CombatAction>,
    },
    /// An extension is running. `text` carries the paused scene.
    Extension { text: Vec<String>, page: Component },
}

pub enum EngineError {
    Compile(String),
    Story(String),
    Save(String),
}
```

`text` holds the trimmed, nonempty output chunks. `Scene.mode` is the scene
layout from the `# mode: <id>` knot tag. The layouts are `prose`, `dialog`,
`image`, and `combat`. A scene without the tag has the `prose` layout.
`Scene.speaker`, `mood`, `portrait`, `side`, and `map` carry the values of
the other scene tags. Each field is `None` without its tag.
`Scene.image` carries the `# image: <path>` value, or `None` without the tag.
The path is a file path relative to the bundle directory. `Scene.alt` carries
the `# alt: <text>` value. The alt text names the picture for a player that
cannot draw the picture. `Scene.dice` and `TheEnd.dice` carry the
`# dice: <id>` value read while the scene ran. The engine passes the id
through, and the host picks the presentation. The terminal player draws the
dice overlay for `overlay` and shows a text line for any other id.
`TheEnd.dice` holds the tag of the final scene, so a check that ends the story
can still show its dice. The host chooses its own display and input handling
for each layout. See the [scene tags](ink-api.md#scene-tags).

## Story state

Ink global variables are the store for story and world state. The story
declares them, and the engine reads and writes the same values from Rust. The
engine exposes flags, counters, numbers, and text; Ink lists and divert targets
stay internal to Ink.

```rust
pub enum StoryValue {
    Flag(bool),
    Counter(i32),
    Number(f32),
    Text(String),
}
```

`StoryValue` is re-exported by `oink-core` from `oink-rulebook`.
`story_variables()` omits Ink values of an unexposed type. `story_variable(name)`
returns `None` for an absent name or an unexposed type. `flag()` and `counter()`
return `None` when the variable has another type. `as_flag()`, `as_counter()`,
`as_number()`, and `as_text()` read a `StoryValue`, returning `None` for another
variant. `StoryValue` implements `From<bool>`, `From<i32>`, `From<f32>`,
`From<&str>`, and `From<String>`.

`set_story_variable()` requires a global variable declared in Ink and a value of
its declared type. The declared type is the type of the variable's initial
value in Ink; Ink can change a variable's type at runtime, but writes from Rust
check the declared type. `set_flag()` and `set_counter()` write booleans and
integers. An unknown name, an unexposed variable, a type mismatch, or a
non-finite number such as `NaN` or infinity fails with `EngineError::Story` and
changes nothing. A successful write is visible to the story on its next step.

Each changed variable queues a `StateChange::VariableChanged { id, from, to }`
record with the old and new values. The values can have different types because
Ink allows a variable to change type. The engine compares all global variables
after each story step and after each Rust write. A variable that changes and
returns to its old value within one story step emits no record. Ink lists and
divert targets stay internal, so a change from or to one emits no record.
Rulebook checks do not read story variables; the story branches on them and
passes any needed value to a check.

Story variables are part of the Bladeink story state in `SavePayload.story`.
`snapshot()` and `restore()` keep them with no extra save field, so the save
format stays version 4. A restore clears pending change records.

## Rulebook loader

`Rulebook::load(yaml)` returns `Result<Loaded, LoadError>`.
`Loaded` contains `rulebook: Rulebook` and `warnings: Vec<String>`.
`LoadError::Yaml` carries a parse error. `LoadError::Validation` carries a list
of validation messages. See the [YAML reference](yaml.md) for validation limits.

The definitions are public model structs in `oink_rulebook::model`. The crate
root re-exports them. `Names::label(Section)` reads a configurable display label.
`Characteristic::bonus_for(value)` and `BonusTable::bonus_for(value)` read the
threshold table. Load through `Rulebook::load()` so that the thresholds are
sorted.
`DifficultyRef::resolve(&rulebook)` resolves a numeric or named difficulty.

`CheckHooks` lets a host add rules to the checks of the hero. `inactive_items`
names the carried items that do not count, and `modifiers` returns extra
breakdown entries. Pass it to `Checks::with_hooks` or `spell::cast_with_hooks`.
The engine uses it for the extensions.

## Checks and dice

```rust
pub struct CheckRequest<'a> {
    pub ability: &'a str,
    pub difficulty: i32,
    pub tags: &'a [&'a str],
    pub modifier: i32,
    pub pool: Option<&'a str>,
}

pub struct CheckResult {
    pub outcome: Outcome,
    pub pool: String,
    pub score: i32,
    pub target: i32,
    pub margin: i32,
    pub degrees: i32,
    pub roll: DiceRoll,
    pub breakdown: Breakdown,
}

pub struct DiceRoll {
    pub kind: RollKind,
    pub die: Die,
    pub dice: Vec<u16>,
    pub kept: Vec<bool>,
    pub total: i32,
}

pub enum RollKind {
    Sum,
    Percentile,
}

pub struct PassiveResult {
    pub passed: bool,
    pub value: i32,
    pub difficulty: i32,
    pub breakdown: Breakdown,
}
```

`DiceRoll.die` names the die that the faces came from, so a UI can draw the
right shape for the roll. The die is one of d2 to d20, or the percentile pair.
`kind` says how to read the faces. `kept` marks the dice that a keep pool
dropped.

`CheckRequest::new(ability, difficulty)` builds a request.
`with_tags(tags)`, `with_modifier(value)`, and `with_pool(Some(name))` set the
optional fields. A request without a pool uses the default profile of the
rulebook. `CheckResult.pool` names the profile that ran. Advantage or
disadvantage can make that profile differ from the requested one. See
[checks](checks.md#which-profile-runs) for the order.
`Checks::new(&rulebook, &character)` creates a resolver that borrows both
values.

| Method | Result |
| --- | --- |
| `active(&self, &mut dice, &request)` | `Result<CheckResult, CheckError>` |
| `passive(&self, &request)` | `Result<PassiveResult, CheckError>` |
| `breakdown(&self, ability, tags, modifier)` | `Result<Breakdown, CheckError>` |

An unknown ability returns `CheckError::UnknownAbility`.
An unknown profile returns `CheckError::UnknownPool`.
`Outcome` has `CriticalFailure`, `Failure`, `Success`, and `CriticalSuccess`.
`as_str()` returns the result string that Ink uses. `is_success()` returns a
boolean.

```rust
pub trait Dice {
    fn roll(&mut self, sides: u16) -> u16;
}

pub struct DiceConfig {
    pub default: String,
    pub profiles: BTreeMap<String, DiceProfile>,
}

pub struct BreakdownEntry {
    pub source: String,
    pub value: i32,
}

pub struct Breakdown {
    pub entries: Vec<BreakdownEntry>,
}
```

A custom `Dice` implementation must return a value from 1 through `sides`.
`SeededDice::new(seed)` repeats the same rolls for the same seed. It uses
SplitMix64 with rejection sampling. `SystemDice::new()` seeds that generator from the host clock and the
process ID. `DiceConfig::default()` returns the standard 2d6 profile.
`parse_notation()` parses pool strings such as `2d6`, `2d20kh1`, and `d%`.
`Breakdown::push()` drops a contribution of zero. `Breakdown::total()` sums the
entries. The `Display` implementation of `Breakdown` formats the entries and
their total.

## Character operations

`Character::from_starting(&rulebook)` builds a sheet from the definitions and
applies the grants. `oink-rulebook` has no persistence or display code. The
`Character` methods mutate only the in-memory character and return notices.

| Methods | Behavior |
| --- | --- |
| `has_item`, `has_perk`, `has_condition`, `has_ability`, `has_environment` | Test for an ID |
| `item_count(id)` | Returns the stack size, or 0 when the item is absent |
| `has_tag(&rulebook, tag)` / `effective_tags(&rulebook)` | Read the combined character tags |
| `characteristic(id)` / `resource(id)` | Return `Option<i32>` |
| `ability_level(id)` | Returns the level, or 0 when the ability is absent |
| `resource_max(&rulebook, id)` | Returns the effective maximum, derived when `max_from` is set |
| `perk_ids`, `item_ids`, `condition_ids`, `environment_ids`, `ability_ids`, `tag_ids` | Iterate stored IDs |
| `item_stacks()` | Iterates `(&String, u32)` pairs, one per carried item |
| `add_item`, `add_perk`, `add_condition`, `enter_environment`, `add_tag` | Take `&rulebook` and an ID, and return `Vec<StateChange>` |
| `remove_item`, `remove_perk`, `remove_condition`, `clear_environment`, `remove_tag` | Take an ID and return `Vec<StateChange>` |
| `consume_item(id, amount)` | Removes up to `amount` units, clears the stack at zero, and returns a notice |
| `use_item(&rulebook, id)` | Uses one consumable: applies its effects and removes it. Returns `None` when the item is not consumable or not carried |
| `add_timed_condition(&rulebook, id, Option<u32>)` | Overrides the configured duration. A changed duration returns a refresh notice |
| `apply_grants(&rulebook)` | Adds the missing grants until no grant is missing |
| `can_spend_resource(&rulebook, id, amount)` | Tests whether a full nonnegative payment fits |
| `spend_resource` / `restore_resource` | Take `&rulebook`, an ID, and an amount, and return notices |
| `on_scene_end()` | Decrements durations and returns expiry notices |
| `begin_creation(&rulebook)` | Builds a fresh sheet from the creation base |
| `reset_character(&rulebook)` | Rebuilds the sheet from the creation base |
| `points_available(&rulebook, kind)` | Returns unspent pool and level-bonus points as `u32` |
| `spend_point(&rulebook, kind, id)` | Spends the flat cost and applies one pick. The cost is 1 without a creation section. Returns false and changes nothing when the pick fails |
| `apply_preset(&rulebook, id)` | Applies a preset, refreshes the derived maxima, and marks the pools spent |
| `set_characteristic` / `set_ability` | Write values without spending points. Return false for an unknown ID |
| `validate_creation(&rulebook)` | Returns one message per unspent pool, level rewards included. An empty list means the sheet is complete |
| `meets_prerequisite(&rulebook, id)` | Returns true when every requirement holds. An ID without an entry passes |
| `xp()` / `level()` | Return the banked experience and the current level |
| `add_xp(amount)` | Banks experience without levelling |
| `level_up_ready(&rulebook)` | Returns true when the banked XP reaches the next curve level below the cap |
| `level_up(&mut self, rulebook)` | Rises one level and grants its rewards. Returns false when the character is not ready |

The Rust mutators accept unknown item, perk, condition, tag, and environment
IDs. The caller must validate the IDs. The Ink bindings validate the IDs of
added items, perks, conditions, and environments before they call those
mutators.

## Spell API

Rust code calls `oink_rulebook::spell::cast()`. Stories call the `cast_spell()`
binding of `oink-core`.

```rust
pub fn cast<D: Dice + ?Sized>(
    rulebook: &Rulebook,
    character: &mut Character,
    spell_id: &str,
    dice: &mut D,
) -> Result<CastResult, SpellError>;

pub struct CastResult {
    pub outcome: Outcome,
    pub check: CheckResult,
    pub spent: i32,
    pub changes: Vec<StateChange>,
}
```

The `SpellError` variants are `UnknownSpell`, `UnknownDifficulty`,
`UnknownResource`, `MissingPrerequisites`, `InvalidCost`, `NotEnough`, and
`Check`. A rejected cast leaves the resource balance and the dice sequence
unchanged. A resolved cast pays its cost even when the check fails. A direct
Rust caller receives the notices in `changes`. The engine binding queues the
notices instead.

## Combat

The combat state machine is in `oink-core/src/combat.rs`. The engine reports
a running fight as `Event::Combat` and routes the picks to the fight:

```rust
impl Engine {
    /// While a fight runs, the index picks one action of the menu.
    pub fn choose(&mut self, index: usize) -> Result<Event, EngineError>;

    /// The pick actions resolve one round each.
    pub fn combat_use_item(&mut self, id: &str) -> Result<Event, EngineError>;
    pub fn combat_cast_spell(&mut self, id: &str) -> Result<Event, EngineError>;

    /// The pick targets the fight offers: the consumables of the
    /// inventory, and the spells.
    pub fn combat_item_ids(&self) -> Vec<String>;
    pub fn combat_spell_ids(&self) -> Vec<String>;
}

pub enum CombatAction {
    Attack,
    UseItem,
    Special,
    Flee,
    Bribe,
}

impl CombatAction {
    /// The label a player draws on the action menu.
    pub fn label(self) -> &'static str;
}

/// The view of one fighter, for the two-column combat screen.
pub struct Combatant {
    pub name: String,
    pub hp: i32,
    pub hp_max: i32,
    pub attack: String,
}

/// The engine state of one fight: the enemy id, the hit points, the round,
/// the round log, the action menu, the triggers, and the scene the story
/// had read when the fight paused it. It joins save version 4.
pub struct Fight {
    /* fields omitted */
}

/// One story event registered before a fight. The round pump checks it
/// after every resolved round and ends the fight with `interrupted` when
/// it holds.
pub struct CombatTrigger {
    pub name: String,
    pub kind: String,
    pub threshold: i32,
    pub continue_only: bool,
}
```

While a fight runs, `Event::Combat` replaces `Event::Scene`. The `actions`
list of `Event::Combat` is the menu, in order. An `Event::Combat` with an
empty `actions` list is the last screen of a finished fight. The next pick on
that screen resumes the story. The fight outcomes are `won`, `lost`, `fled`,
`bribed`, and `interrupted`. The story reads the outcome through the
`combat_outcome()` binding. After an `interrupted` outcome, the
`combat_trigger()` binding names the trigger that ended the fight.

## UI config

`oink-ui` reads the `ui` block of `config.yaml` and owns the shared reader
layout. The `config` module has no renderer dependency and is always
compiled. The drawing modules need the default `render` feature.

```rust
use oink_ui::UiConfig;

let ui = UiConfig::from_config(config_yaml)?;
ui.validate(&engine.data.rulebook)?;
```

`UiConfig::from_config` parses the `ui` block of `config.yaml` and checks its
structure. `from_config` rejects an unknown mood style and a map spot `x` or
`y` over 100 while it parses the block. `validate` then checks the resource
and characteristic IDs against the rulebook. `UiConfig::default()` is the same
as a missing or empty block.
Every player reads the two bars, the characters, and the maps from this block.
The bars hold typed stat values and fixed-page buttons. The sheet order and
the palettes are fixed. The constant `ITEMS_PER_PAGE` is the number of
inventory items on one page. The constant `LOG_ENTRIES` is the number of
entries that the session log keeps. See the
[UI configuration reference](ui.md) for the format.

The `content` module is always compiled too. A player builds the header, the
panels, and the pager from it:

```rust
use oink_ui::{Header, Log, Pager, Panel};

// The top bar values, built from the configured stats.
let header = Header::new(&rulebook, &character, &ui.top_bar.stats);

// The sheet at 40 columns. The pager holds 10 rows per page.
let panel = Panel::sheet(&rulebook, &character, 40);
let mut pager = Pager::new(panel.lines, 10);
pager.next_page();

// The session log, filled by the host from the state-change notices.
let mut log = Log::default();
log.push("item added: Brass Key");
let panel = log.panel(40);
```

`Scene::from_event` builds the shared page from an engine event. For a running
fight, the `Scene` keeps the `# dice:` tag. `Scene::combat` carries the
fighters and the lines of the last round, so a player without a combat screen
still shows each hit and the hit points.

`Header::new` builds the flat bar values. `Panel::sheet`, `Panel::inventory`,
and `Panel::log` wrap to a column count. `Pager` splits the lines into pages by
row count and keeps the page breaks of the panel. `View` names the fixed pages
a reader shows: `Sheet`, `Map`, `Inventory`, `Log`, and `Menu`. `View::New` is a
page that an extension adds. `UiConfig::pages` names the extension, the title, and
the button of each page.

The `map` module is always compiled too. It builds the map page and marks
the map picture:

```rust
use oink_ui::map::{draw_marks, MapView};

let map = MapView::new(&ui.maps, "ravine", &engine.map_marks());
for line in map.legend() {
    println!("{}{}", line.mark.lead("◉ "), line.text);
}
// Mark a grey picture of `width` by `height` pixels in place, with
// markers of at least 10 pixels radius.
draw_marks(width, height, 10.0, &map, |x, y, value| {
    grey[(y * width + x) as usize] = value;
});
```

`MapView::new` resolves the map ID and the `MapMarks` IDs against the
`ui` maps. An unknown ID keeps the raw ID and has no place on the picture.
`legend` lists the place of the character first, then each marked spot.
`LegendMark` is the lead of a line: `Here`, `Number(n)` for a spot the map
names, or `Unnamed` for an unknown spot. `lead` takes the text of the
`Here` mark, because each player draws it in its own font. `draw_marks`
draws a bullseye at the place of the character and a numbered disc on each
numbered spot. A marker grows with the picture and never shrinks below the
minimum radius, in pixels, that the player still shows legibly. The callback
sets one grey value inside the picture, so each player draws on its own pixel
format.

A player that draws shapes instead of pixels, such as the 3DS player, uses
the same geometry. `markers` returns each `Marker` with its `MarkerKind`
(`Here` or `Number(n)`), its centre, its radius, and the width of its ring,
in the order to draw them. Each marker has a white halo of `HALO` pixels
around it. `number_squares` returns the squares of the pixel digits inside a
numbered disc.

A device player draws both bars with `draw_reader`. Each bar is a `ReaderBar`,
with the `Header` values on the left and the `BarButton` list on the right. A
bar that sets both `stats` and `buttons` draws both lists.
`UiState::set_buttons` limits the focus and the hit targets to the configured
buttons, in reading order.

## Bundles and the archive

`oink-bundle` holds the bundle code shared by every player. `Bundle::open`
reads a bundle directory, and `game::load` builds the engine from the bundle.
Both need the default `fs` feature.

`Archive` is the bytes-only path, for a player that receives a file instead
of a directory. A `.oink` file holds one bundle as a versioned JSON
envelope:

```json
{
  "format": "oink-bundle",
  "version": 1,
  "title": "The High Pass",
  "config": "<config.yaml>",
  "rulebook": "<rulebook.yaml>",
  "story_json": "<compiled ink json>",
  "images": { "cover.png": "<base64>", "art/door.png": "<base64>" }
}
```

```rust
use oink_bundle::Archive;

// On the host: compile the story and collect the pictures.
let archive = Archive::pack(std::path::Path::new("examples/high-pass"))?;
let text = archive.encode()?;

// Anywhere: decode and play, with no filesystem and no compiler.
let archive = Archive::decode(&text)?;
let mut engine = archive.load(Some(7))?;
```

`Archive::pack` needs the `fs` feature and compiles `story.ink` on the host.
It collects `cover.png`, every `image:` and `portrait:` path in the two YAML
documents, and every `# image:` tag in the story. The scan reads the story
tags with the tag rules of the engine. It also collects the script and the
`pictures` of each extension. An archive with scripts has version 2 and a
`scripts` map from a path to its source. An archive without scripts keeps
version 1, so an older player still opens it. The tag key may be in any case, the
spacing is free, and the path may contain spaces. A compiled story stores its
tags as output tokens. The scan reads those tokens too, so a bundle with only
`story.ink.json` keeps its pictures. A referenced picture that is missing is
an error. Picture paths must stay inside the bundle.
`Archive::fingerprint` returns a stable 64-bit hash of the story, the
rulebook, the scripts, and the `id` and `script` of each extension. A player uses
the hash to refuse a save written against other definitions. The hash leaves out the
rest of the config, because the presentation does not change the saved state.
`Archive::decode` checks the format, the version, the picture paths, and the
content limit, and reports a failure as `ArchiveError`. Two limits apply. The
raw content must stay at or under 24 MiB before base64. The serialized
envelope must stay at or under 32 MiB, the Cobalt shelf download limit.
Base64 and JSON escaping can push a bundle that is inside the first limit past
the second limit, so the code checks both limits.

`oink pack BUNDLE_DIR [-o FILE] [--no-images]` writes the envelope and prints
its size, its picture count, and its path. The printed size is the raw
content size. The output path defaults to `<bundle name>.oink` beside the
bundle directory. `--no-images` keeps the picture references and drops the
picture bytes. The pack still reads every referenced picture, so a missing
picture is still an error. The flag is for a player that ships the art beside
the story, as the 3DS player does with its romfs textures. An envelope
without the pictures is a valid envelope of the same version. See the
[Kobo guide](../kobo.md) for the transfer to a reader.

A device player builds without the `fs` feature. `cargo check -p oink-bundle
--no-default-features` compiles the bytes-only path.

## Generated API reference

Run `cargo doc --workspace --all-features --no-deps` to generate the rustdoc
for all public types. The manual pages describe story-author behavior and
stable concepts. The rustdoc has the exact signatures for application
developers.
