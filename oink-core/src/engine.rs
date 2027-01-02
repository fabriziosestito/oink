//! Engine: wraps the Ink runtime, the rulebook, and player state.

use crate::combat::{self, CombatAction, CombatTrigger, Combatant, Fight};
use crate::data::GameData;
use crate::extension::{Component, Effects, Extensions, PageMap, Running, SavedStates};
use crate::external::bind_external_functions;
use crate::tags::{
    alt_from_tags, at_from_tags, dice_from_tags, image_from_tags, map_from_tags, mode_from_tags,
    mood_from_tags, portrait_from_tags, side_from_tags, speaker_from_tags, DEFAULT_MODE,
};
use bladeink::story::Story;
use bladeink::story_error::StoryError;
use bladeink::value_type::ValueType;
use bladeink_compiler::Compiler;
use oink_rulebook::{
    Breakdown, Character, CheckResult, Dice, DiceRoll, RollKind, Rulebook, SeededDice, StateChange,
    StoryValue, SystemDice,
};
use serde::{Deserialize, Serialize};
use std::cell::{Ref, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The save file format version. A file with another version is rejected.
pub const SAVE_VERSION: u32 = 4;

#[cfg(not(test))]
const LONGEST_TURN: Duration = Duration::from_secs(10);
#[cfg(test)]
const LONGEST_TURN: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Choice {
    pub index: usize,
    pub text: String,
}

/// What the UI should present next.
// The scene variant carries the tag strings of the scene contract; its
// Vec fields already heap their data, so boxing them saves little.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Event {
    /// Prose paragraphs followed by choices to pick from. `mode` is the
    /// page layout from the `# mode: <id>` tag, and defaults to `prose`.
    /// `speaker`, `mood`, `portrait`, `side`, `map`, `image`, and `alt`
    /// carry the values of the other scene tags, or `None` without the
    /// tag. `dice` carries the `# dice: <id>` tag and names how a player
    /// shows the checks of the scene, or `None` without the tag.
    Scene {
        mode: String,
        speaker: Option<String>,
        mood: Option<String>,
        portrait: Option<String>,
        side: Option<String>,
        map: Option<String>,
        image: Option<String>,
        /// The alt text of the scene picture, from the `# alt: <text>`
        /// tag. A player that cannot draw the picture shows the alt text
        /// in its place.
        #[serde(default)]
        alt: Option<String>,
        /// How a player shows the checks of the scene, from the
        /// `# dice: <id>` tag. The engine passes the id through; a player
        /// that does not know it shows the checks as text lines.
        #[serde(default)]
        dice: Option<String>,
        text: Vec<String>,
        choices: Vec<Choice>,
    },
    /// The story reached an end. "La tua vita e la tua missione terminano qui."
    /// `dice` carries the `# dice: <id>` tag read in the final scene, so a
    /// player can show the dice of a check that ended the story.
    TheEnd {
        #[serde(default)]
        dice: Option<String>,
        text: Vec<String>,
    },
    /// A fight is running. The story is paused inside the knot that called
    /// `start_combat`, and every action of the menu resolves one round.
    /// `text` and `dice` carry the scene and its tags as read before the
    /// pause, so a player draws the same page behind the combat columns.
    Combat {
        text: Vec<String>,
        /// How a player shows the rolls of the fight, from the
        /// `# dice: <id>` tag of the scene.
        #[serde(default)]
        dice: Option<String>,
        enemy: Combatant,
        player: Combatant,
        /// The lines of the last resolved round.
        round: Vec<String>,
        /// The action menu, in order. An index picks one action.
        actions: Vec<CombatAction>,
    },
    /// An extension is running. The story is paused inside the knot that
    /// called `start_extension`. An action of `page` goes to
    /// [`Engine::play_extension`], and `text` is the scene read before the
    /// pause.
    Extension { text: Vec<String>, page: Component },
}

/// Errors from compiling the ink source or running the story.
#[derive(Debug)]
pub enum EngineError {
    Compile(String),
    Story(String),
    /// A save file could not be written or read.
    Save(String),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EngineError::Compile(msg) => write!(f, "failed to compile story: {msg}"),
            EngineError::Story(msg) => write!(f, "story error: {msg}"),
            EngineError::Save(msg) => write!(f, "save error: {msg}"),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<StoryError> for EngineError {
    fn from(err: StoryError) -> Self {
        EngineError::Story(err.to_string())
    }
}

/// A check the story made, so the UI can show the roll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRecord {
    pub ability: String,
    pub difficulty: i32,
    pub outcome: String,
    pub pool: String,
    pub score: i32,
    pub target: i32,
    pub margin: i32,
    pub degrees: i32,
    pub dice: Option<DiceRoll>,
    pub breakdown: Breakdown,
}

impl CheckRecord {
    /// A one-line summary for the UI: every die with dropped dice marked,
    /// every modifier source, and the score against the target with degrees.
    pub fn describe(&self) -> String {
        let modifiers = self
            .breakdown
            .entries
            .iter()
            .map(|entry| format!("{} {:+}", entry.source, entry.value))
            .collect::<Vec<String>>()
            .join(", ");
        let modifiers = if modifiers.is_empty() {
            "no modifiers".to_string()
        } else {
            modifiers
        };
        match &self.dice {
            Some(roll) => {
                let dice_desc = match roll.kind {
                    RollKind::Percentile => format!("d% {}", roll.total),
                    RollKind::Sum => {
                        let parts: Vec<String> = roll
                            .dice
                            .iter()
                            .zip(roll.kept.iter())
                            .map(|(face, kept)| {
                                if *kept {
                                    format!("die {face}")
                                } else {
                                    format!("die {face} (dropped)")
                                }
                            })
                            .collect();
                        format!("{} = {}", parts.join(" + "), roll.total)
                    }
                };
                format!(
                    "* {} check: {}; {}; score {}, target {}, margin {:+}, {}, {} degrees",
                    self.ability,
                    dice_desc,
                    modifiers,
                    self.score,
                    self.target,
                    self.margin,
                    self.outcome,
                    self.degrees
                )
            }
            None => format!(
                "* {} sense: {}; score {}, {} vs {}",
                self.ability, modifiers, self.score, self.outcome, self.difficulty
            ),
        }
    }

    pub(crate) fn from_active(ability: String, difficulty: i32, result: &CheckResult) -> Self {
        Self {
            ability,
            difficulty,
            outcome: result.outcome.as_str().to_string(),
            pool: result.pool.clone(),
            score: result.score,
            target: result.target,
            margin: result.margin,
            degrees: result.degrees,
            dice: Some(result.roll.clone()),
            breakdown: result.breakdown.clone(),
        }
    }
}

/// The story's marks on the maps: the spot the character stands at, from
/// the `# at: <spot>` tag, and the spots `mark_spot` marked. The engine does
/// not read the `ui` block, so the ids are raw.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MapMarks {
    pub at: Option<String>,
    pub marked: BTreeSet<String>,
}

impl MapMarks {
    fn is_empty(&self) -> bool {
        self.at.is_none() && self.marked.is_empty()
    }
}

/// The type name of a story variable value, for error messages.
fn story_value_kind(value: &StoryValue) -> &'static str {
    match value {
        StoryValue::Flag(_) => "boolean",
        StoryValue::Counter(_) => "integer",
        StoryValue::Number(_) => "number",
        StoryValue::Text(_) => "string",
    }
}

fn story_value_from_ink(value: ValueType) -> Option<StoryValue> {
    match value {
        ValueType::Bool(value) => Some(StoryValue::Flag(value)),
        ValueType::Int(value) => Some(StoryValue::Counter(value)),
        ValueType::Float(value) => Some(StoryValue::Number(value)),
        ValueType::String(value) => Some(StoryValue::Text(value.string)),
        _ => None,
    }
}

fn story_value_to_ink(value: &StoryValue) -> ValueType {
    match value {
        StoryValue::Flag(value) => ValueType::Bool(*value),
        StoryValue::Counter(value) => ValueType::Int(*value),
        StoryValue::Number(value) => ValueType::Float(*value),
        StoryValue::Text(value) => ValueType::from(value.as_str()),
    }
}

fn collect_story_variable_names(story_json: &str) -> Result<BTreeSet<String>, EngineError> {
    fn walk(value: &serde_json::Value, names: &mut BTreeSet<String>) {
        match value {
            serde_json::Value::Object(map) => {
                if let Some(name) = map.get("VAR=").and_then(serde_json::Value::as_str) {
                    names.insert(name.to_string());
                }
                for child in map.values() {
                    walk(child, names);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    walk(item, names);
                }
            }
            _ => {}
        }
    }

    let json: serde_json::Value = serde_json::from_str(story_json)
        .map_err(|error| EngineError::Story(format!("invalid story JSON: {error}")))?;
    let mut names = BTreeSet::new();
    walk(&json, &mut names);
    Ok(names)
}

fn read_story_variables(story: &Story, names: &BTreeSet<String>) -> BTreeMap<String, StoryValue> {
    names
        .iter()
        .filter_map(|name| {
            let value = story.get_variable(name).and_then(story_value_from_ink)?;
            Some((name.clone(), value))
        })
        .collect()
}

fn read_story_variable_kinds(
    story: &Story,
    names: &BTreeSet<String>,
) -> BTreeMap<String, Option<&'static str>> {
    names
        .iter()
        .map(|name| {
            let kind = story
                .get_variable(name)
                .and_then(story_value_from_ink)
                .map(|value| story_value_kind(&value));
            (name.clone(), kind)
        })
        .collect()
}

/// State shared with the bound external functions.
pub(crate) struct RuleState {
    pub(crate) rulebook: Rc<Rulebook>,
    pub(crate) character: Character,
    pub(crate) dice: Box<dyn Dice>,
    pub(crate) changes: Vec<StateChange>,
    pub(crate) checks: Vec<CheckRecord>,
    pub(crate) last_check: Option<CheckResult>,
    /// The running fight, while the story is paused inside its knot.
    pub(crate) combat: Option<Fight>,
    /// The fight that ended last, for the outcome queries.
    pub(crate) last_fight: Option<Fight>,
    /// Set when a fight just ended and its last round still waits for one
    /// screen before the story resumes.
    pub(crate) fight_over: bool,
    /// The triggers registered since the last fight: `start_combat` moves
    /// them into the new fight.
    pub(crate) pending_triggers: Vec<CombatTrigger>,
    pub(crate) map_marks: MapMarks,
    pub(crate) extensions: Rc<Extensions>,
    /// The extension that the story opened and waits for.
    pub(crate) running: Option<Running>,
    /// How the last one ended, for `extension_outcome`.
    pub(crate) extension_outcome: String,
}

impl RuleState {
    pub(crate) fn apply(&mut self, effects: Effects) {
        self.character = effects.character;
        self.changes.extend(effects.changes);
    }
}

pub(crate) type Shared = Rc<RefCell<RuleState>>;

/// The JSON envelope of one save file.
///
/// The story state covers Ink variables, visits, and the execution position.
/// The character sheet covers resources, inventory, perks, conditions,
/// environments, and level. The dice state keeps later rolls repeatable, and
/// the last event lets a loaded player draw the scene that the save left.
#[derive(Debug, Serialize, Deserialize)]
struct SaveFile {
    version: u32,
    /// A hash of the payload, so a truncated or hand-edited file fails
    /// before the story runtime parses its JSON.
    checksum: u64,
    #[serde(flatten)]
    payload: SavePayload,
}

/// The hashed part of a save file: everything the checksum covers.
#[derive(Debug, Serialize, Deserialize)]
struct SavePayload {
    story: String,
    character: Character,
    dice: Option<u64>,
    event: Option<Event>,
    /// The running fight, when the save sits inside one.
    #[serde(default)]
    combat: Option<Fight>,
    /// The fight that ended last, so the outcome queries survive a save.
    #[serde(default)]
    last_fight: Option<Fight>,
    /// Set when the save sits on the last screen of a finished fight.
    #[serde(default)]
    fight_over: bool,
    /// The triggers registered but not yet moved into a fight.
    #[serde(default)]
    pending_triggers: Vec<CombatTrigger>,
    #[serde(default, skip_serializing_if = "MapMarks::is_empty")]
    map_marks: MapMarks,
    #[serde(default, skip_serializing_if = "SavedStates::is_empty")]
    extensions: SavedStates,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    running: Option<Running>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    extension_outcome: String,
}

/// A 64-bit FNV-1a hash of the save payload.
fn save_checksum(payload: &SavePayload) -> Result<u64, EngineError> {
    let bytes =
        serde_json::to_vec(payload).map_err(|error| EngineError::Save(error.to_string()))?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Ok(hash)
}

pub struct Engine {
    story: Story,
    pub data: GameData,
    state: Shared,
    last_event: Option<Event>,
    story_variable_names: BTreeSet<String>,
    story_variable_kinds: BTreeMap<String, Option<&'static str>>,
    story_snapshot: BTreeMap<String, StoryValue>,
}

impl Engine {
    /// Compile ink source and load it into a new engine.
    pub fn new(ink_source: &str, data: GameData) -> Result<Self, EngineError> {
        let json = Compiler::new()
            .compile(ink_source)
            .map_err(|err| EngineError::Compile(err.to_string()))?;
        Self::from_json(&json, data)
    }

    /// Load a story from ink JSON, e.g. a precompiled `main.ink.json`.
    ///
    /// On device this is the entry point: compile at build time, flash the
    /// JSON, skip the compiler.
    pub fn from_json(story_json: &str, data: GameData) -> Result<Self, EngineError> {
        let mut story = Story::new(story_json)?;
        let rulebook = Rc::clone(&data.rulebook);
        let character = Character::from_starting(&rulebook);
        let extensions = Extensions::load(&data, &character)?;
        let state: Shared = Rc::new(RefCell::new(RuleState {
            rulebook,
            character,
            dice: Box::new(SystemDice::new()),
            changes: Vec::new(),
            checks: Vec::new(),
            last_check: None,
            combat: None,
            last_fight: None,
            fight_over: false,
            pending_triggers: Vec::new(),
            map_marks: MapMarks::default(),
            extensions,
            running: None,
            extension_outcome: String::new(),
        }));
        bind_external_functions(&mut story, &state)?;
        let story_variable_names = collect_story_variable_names(story_json)?;
        let story_variable_kinds = read_story_variable_kinds(&story, &story_variable_names);
        let story_snapshot = read_story_variables(&story, &story_variable_names);
        Ok(Self {
            story,
            data,
            state,
            last_event: None,
            story_variable_names,
            story_variable_kinds,
            story_snapshot,
        })
    }

    /// The last event the story produced, when it has one.
    pub fn last_event(&self) -> Option<&Event> {
        self.last_event.as_ref()
    }

    /// Replace the dice with a seeded source. Use it in tests and replays.
    pub fn set_seed(&mut self, seed: u64) {
        self.state.borrow_mut().dice = Box::new(SeededDice::new(seed));
    }

    /// Read the character sheet.
    pub fn character(&self) -> Ref<'_, Character> {
        Ref::map(self.state.borrow(), |state| &state.character)
    }

    /// Read the map marks: where the character is and which spots are marked.
    pub fn map_marks(&self) -> Ref<'_, MapMarks> {
        Ref::map(self.state.borrow(), |state| &state.map_marks)
    }

    /// Read one story variable. Returns `None` for an absent variable or an
    /// Ink value that oink does not expose, such as a list.
    pub fn story_variable(&self, name: &str) -> Option<StoryValue> {
        self.story.get_variable(name).and_then(story_value_from_ink)
    }

    /// List every exposed story variable with its current value, sorted by
    /// name.
    pub fn story_variables(&self) -> BTreeMap<String, StoryValue> {
        read_story_variables(&self.story, &self.story_variable_names)
    }

    /// Read a boolean story flag.
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.story_variable(name)?.as_flag()
    }

    /// Read an integer story counter.
    pub fn counter(&self, name: &str) -> Option<i32> {
        self.story_variable(name)?.as_counter()
    }

    /// Write a story variable. The variable must be declared in the Ink
    /// story, and the value must have the declared type. A changed value
    /// queues a `StateChange`.
    pub fn set_story_variable(
        &mut self,
        name: &str,
        value: impl Into<StoryValue>,
    ) -> Result<(), EngineError> {
        let value = value.into();
        let Some(declared_kind) = self.story_variable_kinds.get(name) else {
            return Err(EngineError::Story(format!(
                "unknown story variable `{name}`"
            )));
        };
        let Some(declared_kind) = *declared_kind else {
            return Err(EngineError::Story(format!(
                "story variable `{name}` has a type that oink does not expose"
            )));
        };
        let value_kind = story_value_kind(&value);
        if declared_kind != value_kind {
            return Err(EngineError::Story(format!(
                "story variable `{name}` is {declared_kind}, not {value_kind}"
            )));
        }
        if let StoryValue::Number(number) = &value {
            if !number.is_finite() {
                return Err(EngineError::Story(format!(
                    "story variable `{name}` must be a finite number"
                )));
            }
        }
        self.story.set_variable(name, &story_value_to_ink(&value))?;
        self.record_story_changes();
        Ok(())
    }

    /// Write a boolean story flag.
    pub fn set_flag(&mut self, name: &str, value: bool) -> Result<(), EngineError> {
        self.set_story_variable(name, value)
    }

    /// Write an integer story counter.
    pub fn set_counter(&mut self, name: &str, value: i32) -> Result<(), EngineError> {
        self.set_story_variable(name, value)
    }

    /// Queue a change record for every story variable that changed since
    /// the last call.
    fn record_story_changes(&mut self) {
        let current = read_story_variables(&self.story, &self.story_variable_names);
        let previous = std::mem::replace(&mut self.story_snapshot, current.clone());
        let mut changes = Vec::new();
        for (name, to) in &current {
            let Some(from) = previous.get(name) else {
                continue;
            };
            if from == to {
                continue;
            }
            changes.push(StateChange::VariableChanged {
                id: name.clone(),
                from: from.clone(),
                to: to.clone(),
            });
        }
        if !changes.is_empty() {
            self.state.borrow_mut().changes.extend(changes);
        }
    }

    /// Take the changes made since the last call.
    pub fn take_changes(&mut self) -> Vec<StateChange> {
        std::mem::take(&mut self.state.borrow_mut().changes)
    }

    /// Take the checks made since the last call.
    pub fn take_checks(&mut self) -> Vec<CheckRecord> {
        std::mem::take(&mut self.state.borrow_mut().checks)
    }

    /// Write the story, the character, and the dice to a JSON save file.
    pub fn snapshot(&self) -> Result<String, EngineError> {
        let payload = self.payload()?;
        let checksum = save_checksum(&payload)?;
        let file = SaveFile {
            version: SAVE_VERSION,
            checksum,
            payload,
        };
        serde_json::to_string(&file).map_err(|error| EngineError::Save(error.to_string()))
    }

    fn payload(&self) -> Result<SavePayload, EngineError> {
        let state = self.state.borrow();
        let story = self.story.save_state()?;
        let dice = state.dice.state();
        Ok(SavePayload {
            story,
            character: state.character.clone(),
            dice,
            event: self.last_event.clone(),
            combat: state.combat.clone(),
            last_fight: state.last_fight.clone(),
            fight_over: state.fight_over,
            pending_triggers: state.pending_triggers.clone(),
            map_marks: state.map_marks.clone(),
            extensions: state.extensions.save(),
            running: state.running.clone(),
            extension_outcome: state.extension_outcome.clone(),
        })
    }

    /// Load a save file into this engine and return the scene it left.
    ///
    /// The story must load from the same source as the save. The host keeps
    /// the same rulebook and bundle. A file with another version or a
    /// mismatched checksum is rejected before the story parses it. The
    /// pending change and check queues are cleared.
    pub fn restore(&mut self, snapshot: &str) -> Result<Event, EngineError> {
        let SaveFile {
            version,
            checksum,
            payload,
        } = serde_json::from_str(snapshot).map_err(|error| EngineError::Save(error.to_string()))?;
        if version != SAVE_VERSION {
            return Err(EngineError::Save(format!(
                "unsupported save version {version}, expected {SAVE_VERSION}"
            )));
        }
        let expected = save_checksum(&payload)?;
        if checksum != expected {
            return Err(EngineError::Save(
                "save file is corrupted (checksum mismatch)".to_string(),
            ));
        }
        self.or_step_back(|engine| {
            engine.load(payload)?;
            engine.event_after_load()
        })
    }

    fn load(&mut self, payload: SavePayload) -> Result<(), EngineError> {
        let SavePayload {
            story,
            character,
            dice,
            event,
            combat,
            last_fight,
            fight_over,
            pending_triggers,
            map_marks,
            extensions,
            running,
            extension_outcome,
        } = payload;
        let states = {
            let state = self.state.borrow();
            if let Some(running) = &running {
                state.extensions.check_running(&running.id)?;
            }
            state.extensions.read(&extensions, &character)?
        };
        self.story.load_state(&story)?;
        self.state.borrow().extensions.put(states);
        self.story_snapshot = read_story_variables(&self.story, &self.story_variable_names);
        {
            let mut state = self.state.borrow_mut();
            state.character = character;
            state.changes.clear();
            state.checks.clear();
            state.last_check = None;
            state.combat = combat;
            state.last_fight = last_fight;
            state.fight_over = fight_over;
            state.pending_triggers = pending_triggers;
            state.map_marks = map_marks;
            state.running = running;
            state.extension_outcome = extension_outcome;
            state.dice = match dice {
                Some(seed) => Box::new(SeededDice::new(seed)),
                None => Box::new(SystemDice::new()),
            };
        }
        self.last_event = event;
        Ok(())
    }

    fn event_after_load(&mut self) -> Result<Event, EngineError> {
        if self.state.borrow().running.is_some() {
            return self.extension_event();
        }
        let event = match self.last_event.take() {
            Some(Event::Extension { .. }) | None => self.current_event()?,
            Some(event) => event,
        };
        self.last_event = Some(event.clone());
        Ok(event)
    }

    /// Start the story and return the first event. While a fight runs, the
    /// call returns the combat screen again instead of pumping the paused
    /// knot. A fight that just ended shows its last round once more.
    pub fn start(&mut self) -> Result<Event, EngineError> {
        self.or_step_back(|engine| {
            let event = engine.start_story()?;
            engine.settle(event)
        })
    }

    fn start_story(&mut self) -> Result<Event, EngineError> {
        if self.state.borrow().combat.is_some() {
            return self.combat_event();
        }
        if self.state.borrow().fight_over {
            return self.combat_event_over();
        }
        if self.state.borrow().running.is_some() {
            return self.extension_event();
        }
        self.resume()
    }

    /// Pick a choice by index and continue. While a fight runs, the index
    /// picks one action of the combat menu instead. On the last screen of
    /// a finished fight, any pick hands the story back.
    pub fn choose(&mut self, index: usize) -> Result<Event, EngineError> {
        self.or_step_back(|engine| {
            let event = engine.take_choice(index)?;
            engine.settle(event)
        })
    }

    /// Run a step of a game with extensions. When the step fails, return to the
    /// state before it, so a broken script does not stop the story half way.
    fn or_step_back<T>(
        &mut self,
        step: impl FnOnce(&mut Self) -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        let extensions = Rc::clone(&self.state.borrow().extensions);
        if extensions.is_empty() {
            return step(self);
        }
        let before = self.payload()?;
        let (changes, checks, last_check) = {
            let state = self.state.borrow();
            (
                state.changes.clone(),
                state.checks.clone(),
                state.last_check.clone(),
            )
        };
        extensions.together(|| step(self)).map_err(|error| {
            if let Err(lost) = self.load(before) {
                return EngineError::Story(format!("{error}. The step cannot be undone: {lost}"));
            }
            let mut state = self.state.borrow_mut();
            state.changes = changes;
            state.checks = checks;
            state.last_check = last_check;
            error
        })
    }

    /// Send one action of an [`Event::Extension`] page to its script. The
    /// story goes on when the script sets an outcome. After an error the
    /// extension waits where it was.
    pub fn play_extension(&mut self, action: &str) -> Result<Event, EngineError> {
        self.or_step_back(|engine| {
            let event = engine.send_to_extension(action)?;
            engine.settle(event)
        })
    }

    fn send_to_extension(&mut self, action: &str) -> Result<Event, EngineError> {
        let outcome = {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            let running = state
                .running
                .as_ref()
                .ok_or_else(|| EngineError::Story("no extension is running".to_string()))?;
            let (outcome, effects) =
                state
                    .extensions
                    .play(&running.id, &state.character, action, &mut state.dice)?;
            state.apply(effects);
            if let Some(outcome) = &outcome {
                state.extension_outcome.clone_from(outcome);
                state.running = None;
            }
            outcome
        };
        match outcome {
            Some(_) => self.take_placeholder_and_resume(),
            None => self.extension_event(),
        }
    }

    /// The page of the running extension. The event joins `last_event`, so a
    /// save made now restores it.
    fn extension_event(&mut self) -> Result<Event, EngineError> {
        let event = {
            let state = self.state.borrow();
            let running = state
                .running
                .as_ref()
                .ok_or_else(|| EngineError::Story("no extension is running".to_string()))?;
            Event::Extension {
                text: running.text.clone(),
                page: state.extensions.playing(&running.id, &state.character)?,
            }
        };
        self.last_event = Some(event.clone());
        Ok(event)
    }

    /// Let the extensions follow the step, and draw a running one again,
    /// because its script may have changed its state.
    fn settle(&mut self, event: Event) -> Result<Event, EngineError> {
        self.update_extensions()?;
        if self.state.borrow().running.is_some() {
            return self.extension_event();
        }
        Ok(event)
    }

    fn take_choice(&mut self, index: usize) -> Result<Event, EngineError> {
        if self.state.borrow().combat.is_some() {
            return self.combat_choose(index);
        }
        if self.state.borrow().fight_over {
            self.state.borrow_mut().fight_over = false;
            return self.take_placeholder_and_resume();
        }
        if self.state.borrow().running.is_some() {
            let Event::Extension { page, .. } = self.extension_event()? else {
                unreachable!("a running extension has a page")
            };
            let choices = page.choices();
            let (_, action) = choices.get(index).ok_or_else(|| {
                EngineError::Story(format!("extension action {index} is out of range"))
            })?;
            return self.send_to_extension(action);
        }
        self.story.choose_choice_index(index)?;
        self.resume()
    }

    /// Use one item of the inventory as the combat action. The call
    /// resolves the round, and a standing enemy answers.
    pub fn combat_use_item(&mut self, id: &str) -> Result<Event, EngineError> {
        self.or_step_back(|engine| {
            let event = engine.combat_with_arg(CombatAction::UseItem, Some(id))?;
            engine.update_extensions()?;
            Ok(event)
        })
    }

    fn update_extensions(&self) -> Result<(), EngineError> {
        let state = self.state.borrow();
        state.extensions.update(&state.character)
    }

    /// The page of the extension `id`, for a player that opens it from a bar.
    /// `map` is the map of the scene, which the script can show.
    pub fn extension_page(
        &self,
        id: &str,
        map: Option<&PageMap>,
    ) -> Result<Component, EngineError> {
        let state = self.state.borrow();
        state
            .extensions
            .page(id, &state.character, self.is_busy(&state), map)
    }

    /// Whether the rules wait for a fight or an extension, or the story is
    /// over. A page cannot change the character then.
    fn is_busy(&self, state: &RuleState) -> bool {
        state.combat.is_some()
            || state.fight_over
            || state.running.is_some()
            || matches!(self.last_event, Some(Event::TheEnd { .. }))
    }

    /// Send one action of an extension page to its script. The page must
    /// offer the action. Read the page and the changes again afterwards.
    /// It fails while the story has the same extension open. After an error
    /// nothing has changed.
    pub fn extension_input(
        &mut self,
        id: &str,
        map: Option<&PageMap>,
        action: &str,
    ) -> Result<(), EngineError> {
        self.or_step_back(|engine| engine.send_to_page(id, map, action))
    }

    fn send_to_page(
        &mut self,
        id: &str,
        map: Option<&PageMap>,
        action: &str,
    ) -> Result<(), EngineError> {
        let changed = {
            let busy = self.is_busy(&self.state.borrow());
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            if state
                .running
                .as_ref()
                .is_some_and(|running| running.id == id)
            {
                return Err(EngineError::Story(format!(
                    "the story has the extension `{id}` open"
                )));
            }
            let effects =
                state
                    .extensions
                    .input(id, &state.character, busy, map, action, &mut state.dice)?;
            let changed = effects.changed;
            state.apply(effects);
            changed
        };
        if changed {
            self.update_extensions()?;
        }
        Ok(())
    }

    /// Cast one spell as the combat action. The call pays the cost,
    /// resolves the spell check, and a standing enemy answers.
    pub fn combat_cast_spell(&mut self, id: &str) -> Result<Event, EngineError> {
        self.or_step_back(|engine| {
            let event = engine.combat_with_arg(CombatAction::Special, Some(id))?;
            engine.update_extensions()?;
            Ok(event)
        })
    }

    /// The consumables of the inventory, usable as combat actions. A
    /// non-consumable would apply its effects every round, so the list
    /// gates on `consumable`, like the story-level `use_item()`.
    pub fn combat_item_ids(&self) -> Vec<String> {
        let state = self.state.borrow();
        if state.combat.is_none() {
            return Vec::new();
        }
        state
            .character
            .item_ids()
            .filter(|id| {
                state
                    .rulebook
                    .items
                    .get(*id)
                    .is_some_and(|item| item.consumable)
            })
            .cloned()
            .collect()
    }

    /// The spells the story can cast as combat actions.
    pub fn combat_spell_ids(&self) -> Vec<String> {
        let state = self.state.borrow();
        if state.combat.is_none() {
            return Vec::new();
        }
        state.rulebook.spells.keys().cloned().collect()
    }

    fn combat_with_arg(
        &mut self,
        action: CombatAction,
        arg: Option<&str>,
    ) -> Result<Event, EngineError> {
        {
            let mut state = self.state.borrow_mut();
            let rulebook = state.rulebook.clone();
            combat::resolve_action(&rulebook, &mut state, action, arg)?;
        }
        self.after_combat()
    }

    fn combat_choose(&mut self, index: usize) -> Result<Event, EngineError> {
        let action = {
            let state = self.state.borrow();
            let fight = state
                .combat
                .as_ref()
                .ok_or_else(|| EngineError::Story("no combat is running".to_string()))?;
            fight.actions.get(index).copied().ok_or_else(|| {
                EngineError::Story(format!("combat action {index} is out of range"))
            })?
        };
        match action {
            // The player picks the target first, so no round resolves yet.
            CombatAction::UseItem | CombatAction::Special => self.combat_event(),
            _ => self.combat_with_arg(action, None),
        }
    }

    /// The event that follows a resolved round: the fight goes on, the
    /// finished fight shows its last round once, or the story resumes from
    /// the placeholder choice of its knot.
    fn after_combat(&mut self) -> Result<Event, EngineError> {
        if self.state.borrow().combat.is_some() {
            return self.combat_event();
        }
        if self.state.borrow().fight_over {
            return self.combat_event_over();
        }
        self.take_placeholder_and_resume()
    }

    /// Take the placeholder choice the paused knot ends with, so the story
    /// resumes with the outcome at hand.
    fn take_placeholder_and_resume(&mut self) -> Result<Event, EngineError> {
        self.story.choose_choice_index(0).map_err(|error| {
            EngineError::Story(format!(
                "the paused knot needs a choice after start_combat or start_extension: {error}"
            ))
        })?;
        self.resume()
    }

    /// The last screen of a finished fight: the final round and both
    /// fighters, with an empty menu. The next pick resumes the story.
    /// The event joins `last_event`, so a save made now restores this
    /// screen and not the one before the fight.
    fn combat_event_over(&mut self) -> Result<Event, EngineError> {
        let state = self.state.borrow();
        let fight = state
            .last_fight
            .as_ref()
            .ok_or_else(|| EngineError::Story("no fight has ended".to_string()))?;
        let enemy = state
            .rulebook
            .enemies
            .get(&fight.enemy_id)
            .ok_or_else(|| EngineError::Story(format!("unknown enemy `{}`", fight.enemy_id)))?;
        let hp_resource = state
            .rulebook
            .combat
            .hp_resource
            .clone()
            .ok_or_else(|| EngineError::Story("combat has no hp_resource".to_string()))?;
        let player_hp = state.character.resource(&hp_resource).unwrap_or(0);
        let player_hp_max = state
            .character
            .resource_max(&state.rulebook, &hp_resource)
            .unwrap_or(0);
        let player_attack = state
            .rulebook
            .combat
            .attack_ability
            .as_deref()
            .and_then(|id| {
                state
                    .rulebook
                    .abilities
                    .get(id)
                    .map(|ability| (ability.name.clone(), state.character.ability_level(id)))
            })
            .unwrap_or_else(|| ("attack".to_string(), 0));
        let enemy_attack_line = state
            .rulebook
            .abilities
            .get(&enemy.attack.ability)
            .map(|ability| (ability.name.clone(), enemy.attack.level))
            .unwrap_or_else(|| ("attack".to_string(), enemy.attack.level));
        let event = Event::Combat {
            text: fight.text.clone(),
            dice: dice_from_tags(&fight.tags),
            enemy: Combatant {
                name: enemy.name.clone(),
                hp: fight.hp,
                hp_max: fight.hp_max,
                attack: format!("{} +{}", enemy_attack_line.0, enemy_attack_line.1),
            },
            player: Combatant {
                name: "You".to_string(),
                hp: player_hp,
                hp_max: player_hp_max,
                attack: format!("{} +{}", player_attack.0, player_attack.1),
            },
            round: fight.log.clone(),
            actions: Vec::new(),
        };
        self.last_event = Some(event.clone());
        Ok(event)
    }

    /// The combat screen: the paused scene, both fighters, the last round,
    /// and the action menu. The event joins `last_event`, so a save made
    /// now restores this round and not the opening screen.
    fn combat_event(&mut self) -> Result<Event, EngineError> {
        let state = self.state.borrow();
        let fight = state
            .combat
            .as_ref()
            .ok_or_else(|| EngineError::Story("no combat is running".to_string()))?;
        let enemy = state
            .rulebook
            .enemies
            .get(&fight.enemy_id)
            .ok_or_else(|| EngineError::Story(format!("unknown enemy `{}`", fight.enemy_id)))?;
        let hp_resource = state
            .rulebook
            .combat
            .hp_resource
            .clone()
            .ok_or_else(|| EngineError::Story("combat has no hp_resource".to_string()))?;
        let player_hp = state.character.resource(&hp_resource).unwrap_or(0);
        let player_hp_max = state
            .character
            .resource_max(&state.rulebook, &hp_resource)
            .unwrap_or(0);
        let player_attack = state
            .rulebook
            .combat
            .attack_ability
            .as_deref()
            .and_then(|id| {
                state
                    .rulebook
                    .abilities
                    .get(id)
                    .map(|ability| (ability.name.clone(), state.character.ability_level(id)))
            })
            .unwrap_or_else(|| ("attack".to_string(), 0));
        let enemy_attack_line = state
            .rulebook
            .abilities
            .get(&enemy.attack.ability)
            .map(|ability| (ability.name.clone(), enemy.attack.level))
            .unwrap_or_else(|| ("attack".to_string(), enemy.attack.level));
        let event = Event::Combat {
            text: fight.text.clone(),
            dice: dice_from_tags(&fight.tags),
            enemy: Combatant {
                name: enemy.name.clone(),
                hp: fight.hp,
                hp_max: fight.hp_max,
                attack: format!("{} +{}", enemy_attack_line.0, enemy_attack_line.1),
            },
            player: Combatant {
                name: "You".to_string(),
                hp: player_hp,
                hp_max: player_hp_max,
                attack: format!("{} +{}", player_attack.0, player_attack.1),
            },
            round: fight.log.clone(),
            actions: fight.actions.clone(),
        };
        self.last_event = Some(event.clone());
        Ok(event)
    }

    fn resume(&mut self) -> Result<Event, EngineError> {
        let mut text = Vec::new();
        let mut tags = Vec::new();
        let started = Instant::now();
        while self.story.can_continue() {
            let left = LONGEST_TURN.saturating_sub(started.elapsed());
            self.story
                .continue_async((left.as_secs_f32() * 1000.0).max(1.0))?;
            if left.is_zero() || self.story.is_async_continue_active() {
                return Err(EngineError::Story(format!(
                    "the story ran for {} seconds without a choice or an ending",
                    LONGEST_TURN.as_secs()
                )));
            }
            let line = self.story.get_current_text()?;
            // The runtime keeps the tags of the line just read, so read them
            // before the next line clears them. Tags of a later knot come
            // last and win.
            tags.extend(self.story.get_current_tags()?);
            let line = line.trim();
            if !line.is_empty() {
                text.push(line.to_string());
            }
        }
        self.record_story_changes();
        if let Some(at) = at_from_tags(&tags) {
            self.state.borrow_mut().map_marks.at = Some(at);
        }
        // A fight paused the pump at the placeholder choice its knot ends
        // with. The story waits there, and the fight hands it back when it
        // is over.
        if self.state.borrow().combat.is_some() {
            let choices = self.story.get_current_choices();
            if choices.is_empty() {
                return Err(EngineError::Story(
                    "the fight knot must end with a choice after start_combat, \
                     so the engine can hand the fight back"
                        .to_string(),
                ));
            }
            {
                let mut state = self.state.borrow_mut();
                if let Some(fight) = state.combat.as_mut() {
                    fight.text = text.clone();
                    fight.tags = tags.clone();
                }
            }
            // combat_event stores the fight screen in last_event, so a
            // save made here restores it.
            return self.combat_event();
        }
        if self.state.borrow().running.is_some() {
            if self.story.get_current_choices().is_empty() {
                return Err(EngineError::Story(
                    "the knot must end with a choice after start_extension, \
                     so the engine can hand the story back"
                        .to_string(),
                ));
            }
            if let Some(running) = self.state.borrow_mut().running.as_mut() {
                running.text = text;
            }
            return self.extension_event();
        }
        let choices: Vec<Choice> = self
            .story
            .get_current_choices()
            .iter()
            .map(|choice| Choice {
                index: *choice.index.borrow(),
                text: choice.text.clone(),
            })
            .collect();
        let event = if choices.is_empty() {
            Event::TheEnd {
                dice: dice_from_tags(&tags),
                text,
            }
        } else {
            Event::Scene {
                mode: mode_from_tags(&tags).unwrap_or_else(|| DEFAULT_MODE.to_string()),
                speaker: speaker_from_tags(&tags),
                mood: mood_from_tags(&tags),
                portrait: portrait_from_tags(&tags),
                side: side_from_tags(&tags),
                map: map_from_tags(&tags),
                image: image_from_tags(&tags),
                alt: alt_from_tags(&tags),
                dice: dice_from_tags(&tags),
                text,
                choices,
            }
        };
        self.last_event = Some(event.clone());
        Ok(event)
    }

    /// The current scene without its prose, for a save that carries no event.
    fn current_event(&mut self) -> Result<Event, EngineError> {
        let choices: Vec<Choice> = self
            .story
            .get_current_choices()
            .iter()
            .map(|choice| Choice {
                index: *choice.index.borrow(),
                text: choice.text.clone(),
            })
            .collect();
        if choices.is_empty() {
            return Ok(Event::TheEnd {
                dice: None,
                text: Vec::new(),
            });
        }
        let tags = self.story.get_current_tags()?;
        Ok(Event::Scene {
            mode: mode_from_tags(&tags).unwrap_or_else(|| DEFAULT_MODE.to_string()),
            speaker: speaker_from_tags(&tags),
            mood: mood_from_tags(&tags),
            portrait: portrait_from_tags(&tags),
            side: side_from_tags(&tags),
            map: map_from_tags(&tags),
            image: image_from_tags(&tags),
            alt: alt_from_tags(&tags),
            dice: dice_from_tags(&tags),
            text: Vec::new(),
            choices,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = include_str!("../tests/fixtures/config.yaml");
    const RULEBOOK: &str = include_str!("../tests/fixtures/rulebook.yaml");
    const STORY: &str = include_str!("../tests/fixtures/story.ink");

    fn fixture_data() -> GameData {
        let data = GameData::from_yaml(CONFIG, RULEBOOK).unwrap();
        assert!(data.warnings.is_empty(), "warnings: {:?}", data.warnings);
        data
    }

    /// The fixture story on the fixture rulebook.
    fn fixture_engine() -> Engine {
        Engine::new(STORY, fixture_data()).unwrap()
    }

    /// An inline story on the fixture rulebook.
    fn example_engine(ink: &str) -> Engine {
        Engine::new(ink, fixture_data()).unwrap()
    }

    #[test]
    fn story_runs_and_ends() {
        let mut engine = fixture_engine();
        assert!(engine.character().has_item("stick"));

        let event = engine.start().unwrap();
        let Event::Scene { text, choices, .. } = event else {
            panic!("expected choices")
        };
        assert_eq!(choices.len(), 2);
        assert!(text.join(" ").contains("Start."));

        // Spend path reaches the first pool with its points shown.
        let event = engine.choose(1).unwrap();
        let Event::Scene { text, .. } = event else {
            panic!("expected the spend scene")
        };
        assert!(text.join(" ").contains("Spend body: 1."));
    }

    #[test]
    fn precompiled_json_matches_source() {
        let json = Compiler::new().compile(STORY).unwrap();
        let mut engine = Engine::from_json(&json, fixture_data()).unwrap();
        assert!(matches!(engine.start().unwrap(), Event::Scene { .. }));
    }

    #[test]
    fn trial_checks_reach_the_end() {
        for trial_pick in [0, 1] {
            let mut engine = fixture_engine();
            engine.set_seed(7);
            engine.start().unwrap();

            // Preset, then either dark branch. Every outcome of either
            // check reaches the end.
            engine.choose(0).unwrap();
            let mut event = engine.choose(trial_pick).unwrap();
            let mut steps = 0;
            loop {
                match event {
                    Event::TheEnd { .. } => break,
                    Event::Combat { .. } | Event::Extension { .. } => {
                        panic!("the fixture story never pauses")
                    }
                    Event::Scene { choices, .. } => {
                        steps += 1;
                        assert!(steps < 20, "trial did not end");
                        event = engine.choose(0).unwrap();
                        let _ = choices;
                    }
                }
            }
        }
    }

    #[test]
    fn potion_applies_condition_and_the_walk_clears_dark() {
        let mut engine = fixture_engine();
        engine.start().unwrap();

        // Spend path: exhaust every pool with the first option, take the
        // key branch, rest, then ask for judgment.
        let mut event = None;
        for pick in [1, 0, 0, 0, 1, 1, 0] {
            event = Some(engine.choose(pick).unwrap());
        }
        assert!(matches!(event, Some(Event::TheEnd { .. })));

        {
            let character = engine.character();
            assert!(character.has_condition("buzzed"));
            assert!(!character.has_environment("dark"));
            assert!(character.has_perk("brave"));
            assert_eq!(character.characteristic("body"), Some(3));
            assert_eq!(character.ability_level("might"), 2);
        }

        let changes = engine.take_changes();
        let described: Vec<String> = changes.iter().map(StateChange::to_string).collect();
        assert!(described.iter().any(|line| line.contains("buzzed")));
        assert!(described.iter().any(|line| line.contains("dark")));
    }

    #[test]
    fn consumables_and_resources_work_end_to_end() {
        let mut engine = example_engine(
            r#"
EXTERNAL use_item(item)
EXTERNAL has_item(item)
EXTERNAL has_condition(condition)
EXTERNAL resource(id)
EXTERNAL spend_resource(id, amount)
EXTERNAL restore_resource(id, amount)

VAR spent = false

~ use_item("potion")
{ has_item("potion"):
    The potion is still there.
- else:
    The potion is gone.
}
~ spent = spend_resource("stamina", 2)
Stamina is {resource("stamina")}.
~ spent = restore_resource("stamina", 1)
Stamina is {resource("stamina")}.
{ has_condition("buzzed"):
    Buzzed.
}
-> END
"#,
        );

        let event = engine.start().unwrap();
        let Event::TheEnd { text, .. } = event else {
            panic!("expected the end")
        };
        let joined = text.join(" ");
        assert!(joined.contains("The potion is gone."), "{joined}");
        assert!(joined.contains("Stamina is 1."), "{joined}");
        assert!(joined.contains("Stamina is 2."), "{joined}");
        assert!(joined.contains("Buzzed."), "{joined}");
    }

    #[test]
    fn checks_are_recorded_for_the_ui() {
        let mut engine = fixture_engine();
        engine.start().unwrap();
        assert!(engine.take_checks().is_empty());

        // Preset: the dark passive records once.
        engine.set_seed(7);
        engine.choose(0).unwrap();
        let checks = engine.take_checks();
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].ability, "wits");
        assert_eq!(checks[0].outcome, "pass");
        assert!(checks[0].dice.is_none());

        // Roll, then the key scene rolls too: two active records on two
        // profiles.
        engine.choose(0).unwrap();
        let checks = engine.take_checks();
        assert_eq!(checks.len(), 2);
        assert_eq!(checks[0].ability, "might");
        assert_eq!(checks[0].pool, "pair");
        assert_eq!(checks[1].ability, "wits");
        assert_eq!(checks[1].pool, "single");
        assert!(checks.iter().all(|c| c.dice.is_some()));
        assert!(!checks[0].breakdown.entries.is_empty());
    }

    #[test]
    fn check_records_show_each_die_and_the_modifiers() {
        let mut engine = fixture_engine();
        engine.set_seed(7);
        engine.start().unwrap();
        engine.choose(0).unwrap();
        engine.take_checks();
        engine.choose(0).unwrap();
        let checks = engine.take_checks();
        assert_eq!(checks.len(), 2);
        let roll = checks[0].dice.clone().expect("active check rolls dice");
        let description = checks[0].describe();
        assert!(
            description.contains(&format!("die {}", roll.dice[0])),
            "{description}"
        );
        assert!(
            description.contains(&format!("die {}", roll.dice[1])),
            "{description}"
        );
        assert!(
            description.contains("perk brave (tag dark) +2"),
            "{description}"
        );
        assert!(description.contains("score"), "{description}");
        assert!(description.contains("target 7"), "{description}");
    }

    #[test]
    fn use_item_reports_whether_it_used_anything() {
        let mut engine = example_engine(
            r#"
EXTERNAL use_item(item)

{ use_item("key"):
    key used.
- else:
    key untouched.
}
{ use_item("potion"):
    potion used.
- else:
    potion untouched.
}
{ use_item("stick"):
    stick used.
- else:
    stick untouched.
}
-> END
"#,
        );

        let event = engine.start().unwrap();
        let Event::TheEnd { text, .. } = event else {
            panic!("expected the end")
        };
        let joined = text.join(" ");
        assert!(joined.contains("key untouched."), "{joined}");
        assert!(joined.contains("potion used."), "{joined}");
        assert!(joined.contains("stick untouched."), "{joined}");
        assert!(!engine.character().has_item("potion"));
        assert!(engine.character().has_item("stick"));
    }

    #[test]
    fn an_item_with_effect_conditions_applies_them_when_used() {
        // The salve carries its condition in the effects block only, so
        // the use must read it from there, not from the legacy
        // `applies_conditions` list.
        let mut engine = example_engine(
            r#"
EXTERNAL use_item(item)
EXTERNAL has_condition(condition)

~ use_item("salve")
{ has_condition("refreshed"):
    Refreshed.
- else:
    Not refreshed.
}
-> END
"#,
        );

        let event = engine.start().unwrap();
        let Event::TheEnd { text, .. } = event else {
            panic!("expected the end")
        };
        let joined = text.join(" ");
        assert!(joined.contains("Refreshed."), "{joined}");
        assert!(engine.character().has_condition("refreshed"));
        assert!(
            !engine.character().has_item("salve"),
            "the unit is consumed"
        );
    }

    #[test]
    fn key_branch_grants_the_item() {
        let mut engine = fixture_engine();
        engine.start().unwrap();

        // Preset, take the key: the dark branch grants the item and shows it.
        engine.choose(0).unwrap();
        let event = engine.choose(1).unwrap();
        let Event::Scene { text, .. } = event else {
            panic!("expected the key scene")
        };
        assert!(text.join(" ").contains("Key taken."));
        assert!(engine.character().has_item("key"));
    }

    #[test]
    fn three_argument_queries_preserve_tags_and_penalties() {
        let mut engine = example_engine(
            r#"
EXTERNAL passive_value(ability, tags, modifier)
EXTERNAL check_breakdown(ability, tags, modifier)
Value: {passive_value("wits", "tested", -3)}.
Breakdown: {check_breakdown("wits", "tested", -3)}.
-> END
"#,
        );
        let Event::TheEnd { text, .. } = engine.start().unwrap() else {
            panic!("expected end")
        };
        let text = text.join(" ");
        assert!(text.contains("Value: 9."), "{text}");
        assert!(text.contains("perk keen (tag tested) +2"), "{text}");
        assert!(text.contains("one-off -3"), "{text}");
        assert!(engine.take_checks().is_empty());
    }

    #[test]
    fn roll_check_with_profile_and_queries() {
        let mut engine = example_engine(
            r#"
EXTERNAL roll_check(ability, difficulty, tags, modifier, dice)
EXTERNAL check_roll()
EXTERNAL check_score()
EXTERNAL check_target()
EXTERNAL check_margin()
EXTERNAL check_degrees()
EXTERNAL check_die(index)
VAR outcome = ""
~ outcome = roll_check("might", 10, "", 0, "pair")
Outcome {outcome} roll {check_roll()} score {check_score()} target {check_target()} margin {check_margin()} degrees {check_degrees()} die0 {check_die(0)} die1 {check_die(1)}.
-> END
"#,
        );
        engine.set_seed(7);
        let Event::TheEnd { text, .. } = engine.start().unwrap() else {
            panic!("expected end")
        };
        let joined = text.join(" ");
        assert!(joined.contains("Outcome "), "{joined}");
        assert!(joined.contains("roll "), "{joined}");
        let checks = engine.take_checks();
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].pool, "pair");
    }

    #[test]
    fn last_check_survives_take_checks() {
        let mut engine = example_engine(
            r#"
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL check_score()
~ roll_check("might", 10, "", 0)
First.
+ [Continue]
    Score {check_score()}.
    -> END
"#,
        );
        engine.set_seed(7);
        engine.start().unwrap();
        // Drain the UI queue between scenes.
        assert_eq!(engine.take_checks().len(), 1);
        let Event::TheEnd { text, .. } = engine.choose(0).unwrap() else {
            panic!("expected end")
        };
        assert!(text.join(" ").contains("Score "), "{text:?}");
    }

    #[test]
    fn fixture_story_runs_both_openings_to_both_endings() {
        let data = fixture_data();
        let mut open = false;
        let mut closed = false;
        for seed in 0..40 {
            for first in [0, 1] {
                let mut engine = Engine::new(STORY, data.clone()).unwrap();
                engine.set_seed(seed);
                let mut event = engine.start().unwrap();
                let mut transcript = String::new();
                let mut steps = 0;
                let end = loop {
                    match event {
                        Event::TheEnd { text, .. } => break text.join(" "),
                        Event::Combat { .. } | Event::Extension { .. } => {
                            panic!("the fixture story never pauses")
                        }
                        Event::Scene { text, choices, .. } => {
                            transcript.push_str(&text.join(" "));
                            transcript.push(' ');
                            steps += 1;
                            assert!(steps < 60, "fixture story did not end");
                            assert!(!choices.is_empty());
                            let at = if steps == 1 {
                                first.min(choices.len() - 1)
                            } else {
                                0
                            };
                            event = engine.choose(at).unwrap();
                        }
                    }
                };
                assert!(!transcript.contains("outcome =="), "leak: {transcript}");
                assert!(transcript.contains("Sheet: body "), "{transcript}");
                assert!(transcript.contains("Passive passed."), "{transcript}");
                assert!(transcript.contains("Level 2."), "{transcript}");
                if end.contains("Open.") {
                    open = true;
                }
                if end.contains("Closed.") {
                    closed = true;
                }
            }
        }
        assert!(open && closed);
    }

    #[test]
    fn the_mode_tag_selects_the_scene_page() {
        // A knot without a tag keeps the default mode, and a knot with the
        // tag reports its id. The tag of the knot the reader stands in
        // last wins.
        let mut engine = example_engine(
            r#"
-> untagged

=== untagged ===
Plain scene.
+ [Enter]
    -> tagged
=== tagged ===
# mode: dialog
A quiet word.
+ [Leave]
    -> untagged
"#,
        );
        let event = engine.start().unwrap();
        let Event::Scene { mode, .. } = event else {
            panic!("expected a scene")
        };
        assert_eq!(mode, "prose");

        let event = engine.choose(0).unwrap();
        let Event::Scene { mode, .. } = event else {
            panic!("expected a scene")
        };
        assert_eq!(mode, "dialog");

        let event = engine.choose(0).unwrap();
        let Event::Scene { mode, .. } = event else {
            panic!("expected a scene")
        };
        assert_eq!(mode, "prose");
    }

    #[test]
    fn the_dialog_and_map_tags_name_the_scene() {
        let mut engine = example_engine(
            r#"
-> keeper

=== keeper ===
# mode: dialog
# speaker: keeper
# mood: calm
# image: art/shrine.png
# alt: the shrine at dusk
A quiet word.
+ [Ask]
    -> crossroads
=== crossroads ===
# mode: map
# map: valley
Two ways down.
+ [The bridge]
    -> keeper
+ [The scree]
    -> keeper
"#,
        );
        let event = engine.start().unwrap();
        let Event::Scene {
            mode,
            speaker,
            mood,
            portrait,
            map,
            image,
            alt,
            ..
        } = event
        else {
            panic!("expected a scene")
        };
        assert_eq!(mode, "dialog");
        assert_eq!(speaker.as_deref(), Some("keeper"));
        assert_eq!(mood.as_deref(), Some("calm"));
        assert_eq!(portrait, None);
        assert_eq!(map, None);
        assert_eq!(image.as_deref(), Some("art/shrine.png"));
        assert_eq!(alt.as_deref(), Some("the shrine at dusk"));

        let event = engine.choose(0).unwrap();
        let Event::Scene {
            mode,
            speaker,
            portrait,
            map,
            alt,
            ..
        } = event
        else {
            panic!("expected a scene")
        };
        assert_eq!(mode, "map");
        assert_eq!(speaker, None);
        assert_eq!(portrait, None);
        assert_eq!(map.as_deref(), Some("valley"));
        assert_eq!(alt, None, "a scene without the tag carries no alt");
    }

    #[test]
    fn the_side_tag_places_the_dialog_portrait() {
        let mut engine = example_engine(
            r#"
-> keeper

=== keeper ===
# mode: dialog
# speaker: keeper
# side: right
A quiet word.
+ [Ask]
    -> plain
=== plain ===
# mode: dialog
# speaker: keeper
A quiet word.
+ [Leave]
    -> END
"#,
        );
        let event = engine.start().unwrap();
        let Event::Scene { side, .. } = event else {
            panic!("expected a scene")
        };
        assert_eq!(side.as_deref(), Some("right"));

        let event = engine.choose(0).unwrap();
        let Event::Scene { side, .. } = event else {
            panic!("expected a scene")
        };
        assert_eq!(side, None, "a scene without the tag carries no side");
    }

    #[test]
    fn a_tag_holds_for_every_paragraph_of_a_scene() {
        let mut engine = example_engine(
            r#"
-> start

=== start ===
A word.
+ [Go on]
    -> long

=== long ===
# mode: dialog
# speaker: keeper
# image: art/shrine.png
The first paragraph.
And a second paragraph.
And a third one, still in the same scene.
+ [Leave]
    -> start
"#,
        );
        engine.start().unwrap();
        let event = engine.choose(0).unwrap();
        let Event::Scene {
            mode,
            speaker,
            image,
            text,
            ..
        } = event
        else {
            panic!("expected a scene")
        };
        assert_eq!(text.len(), 3, "the scene keeps every paragraph");
        assert_eq!(mode, "dialog");
        assert_eq!(speaker.as_deref(), Some("keeper"));
        assert_eq!(image.as_deref(), Some("art/shrine.png"));
    }

    #[test]
    fn the_dice_tag_names_the_check_presentation() {
        let mut engine = example_engine(
            r#"
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL check_roll()
VAR outcome = ""
-> eyrie

=== eyrie ===
# dice: overlay
The storm breaks.
~ outcome = roll_check("might", 7, "", 0)
Roll {check_roll()}: {outcome}.
+ [Go on]
    -> END
"#,
        );
        let event = engine.start().unwrap();
        let Event::Scene { dice, .. } = event else {
            panic!("expected a scene")
        };
        assert_eq!(dice.as_deref(), Some("overlay"));
        assert!(
            !engine.take_checks().is_empty(),
            "the roll is part of the scene"
        );
    }

    #[test]
    fn a_roll_that_ends_the_story_keeps_the_dice_tag() {
        let mut engine = example_engine(
            r#"
EXTERNAL roll_check(ability, difficulty, tags, modifier)
VAR outcome = ""
-> verdict

=== verdict ===
The seal waits.
* [Ask]
    # dice: overlay
    ~ outcome = roll_check("might", 16, "", 0)
    { outcome == "success":
        Open. -> END
    - else:
        Closed. -> END
    }
"#,
        );
        engine.start().unwrap();
        let event = engine.choose(0).unwrap();
        let Event::TheEnd { dice, text, .. } = event else {
            panic!("expected an ending")
        };
        assert_eq!(
            dice.as_deref(),
            Some("overlay"),
            "the tag of the final scene reaches the ending"
        );
        assert!(
            text.iter()
                .any(|line| line.contains("Open.") || line.contains("Closed.")),
            "the ending keeps its text"
        );
    }

    #[test]
    fn story_flags_and_counters_are_exposed_across_scenes() {
        let mut engine = example_engine(
            r#"
VAR spoke_with_guard = false
VAR visits = 0
-> gate

=== gate ===
~ spoke_with_guard = true
~ visits = visits + 1
The guard nods.
+ [Go to camp]
    -> camp

=== camp ===
~ visits = visits + 1
Camp.
+ [Return]
    -> gate_again

=== gate_again ===
{ spoke_with_guard:
    The guard remembers you.
- else:
    The guard does not know you.
}
Visits {visits}.
-> END
"#,
        );
        assert_eq!(engine.flag("spoke_with_guard"), Some(false));
        assert_eq!(engine.counter("visits"), Some(0));
        let variables = engine.story_variables();
        assert_eq!(
            variables.get("spoke_with_guard"),
            Some(&StoryValue::Flag(false))
        );
        assert_eq!(variables.get("visits"), Some(&StoryValue::Counter(0)));

        assert!(matches!(engine.start().unwrap(), Event::Scene { .. }));
        assert_eq!(engine.flag("spoke_with_guard"), Some(true));
        assert_eq!(engine.counter("visits"), Some(1));
        let changes = engine.take_changes();
        assert_eq!(changes.len(), 2);
        assert!(changes.contains(&StateChange::VariableChanged {
            id: "spoke_with_guard".to_string(),
            from: StoryValue::Flag(false),
            to: StoryValue::Flag(true),
        }));
        assert!(changes.contains(&StateChange::VariableChanged {
            id: "visits".to_string(),
            from: StoryValue::Counter(0),
            to: StoryValue::Counter(1),
        }));

        assert!(matches!(engine.choose(0).unwrap(), Event::Scene { .. }));
        assert_eq!(engine.counter("visits"), Some(2));
        assert_eq!(
            engine.take_changes(),
            vec![StateChange::VariableChanged {
                id: "visits".to_string(),
                from: StoryValue::Counter(1),
                to: StoryValue::Counter(2),
            }]
        );

        let Event::TheEnd { text, .. } = engine.choose(0).unwrap() else {
            panic!("expected an ending")
        };
        let joined = text.join(" ");
        assert!(joined.contains("The guard remembers you."), "{joined}");
        assert!(joined.contains("Visits 2."), "{joined}");
        assert!(engine.take_changes().is_empty());
    }

    #[test]
    fn story_variables_can_be_written_from_rust() {
        let mut engine = example_engine(
            r#"
VAR spoke = false
VAR visits = 0
VAR ratio = 0.0
VAR note = ""
A sealed door.
+ [Knock]
    { spoke:
        The ward glows.
    - else:
        The ward is dark.
    }
    You knocked {visits} times.
    Ratio {ratio}, note {note}.
    -> END
"#,
        );
        engine.start().unwrap();
        engine.set_flag("spoke", true).unwrap();
        engine.set_counter("visits", 3).unwrap();
        engine.set_story_variable("ratio", 1.5_f32).unwrap();
        engine.set_story_variable("note", "open").unwrap();
        assert_eq!(
            engine.take_changes(),
            vec![
                StateChange::VariableChanged {
                    id: "spoke".to_string(),
                    from: StoryValue::Flag(false),
                    to: StoryValue::Flag(true),
                },
                StateChange::VariableChanged {
                    id: "visits".to_string(),
                    from: StoryValue::Counter(0),
                    to: StoryValue::Counter(3),
                },
                StateChange::VariableChanged {
                    id: "ratio".to_string(),
                    from: StoryValue::Number(0.0),
                    to: StoryValue::Number(1.5),
                },
                StateChange::VariableChanged {
                    id: "note".to_string(),
                    from: StoryValue::Text(String::new()),
                    to: StoryValue::Text("open".to_string()),
                },
            ]
        );
        let ratio = engine.story_variable("ratio").expect("exposed ratio");
        assert_eq!(ratio.as_number(), Some(1.5));
        let note = engine.story_variable("note").expect("exposed note");
        assert_eq!(note.as_text(), Some("open"));

        let Event::TheEnd { text, .. } = engine.choose(0).unwrap() else {
            panic!("expected an ending")
        };
        let joined = text.join(" ");
        assert!(joined.contains("The ward glows."), "{joined}");
        assert!(joined.contains("You knocked 3 times."), "{joined}");
        assert!(joined.contains("Ratio 1.5, note open."), "{joined}");

        let error = engine.set_flag("visits", true).unwrap_err();
        assert!(
            error.to_string().contains("is integer, not boolean"),
            "{error}"
        );
        let error = engine.set_counter("missing", 1).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unknown story variable `missing`"),
            "{error}"
        );
        assert!(
            engine.take_changes().is_empty(),
            "a rejected write queues no change"
        );
    }

    #[test]
    fn story_variable_type_changes_queue_records_and_writes_follow_declared_type() {
        let mut engine = example_engine(
            r#"
VAR ratio = 1
VAR flag = false
The lab.
~ ratio = ratio + 0.5
~ flag = 1
Current {ratio}.
-> END
"#,
        );
        engine.start().unwrap();
        assert_eq!(
            engine.story_variable("ratio"),
            Some(StoryValue::Number(1.5))
        );
        assert_eq!(engine.story_variable("flag"), Some(StoryValue::Counter(1)));
        assert_eq!(
            engine.take_changes(),
            vec![
                StateChange::VariableChanged {
                    id: "flag".to_string(),
                    from: StoryValue::Flag(false),
                    to: StoryValue::Counter(1),
                },
                StateChange::VariableChanged {
                    id: "ratio".to_string(),
                    from: StoryValue::Counter(1),
                    to: StoryValue::Number(1.5),
                },
            ]
        );

        let error = engine.set_story_variable("ratio", 2.5_f32).unwrap_err();
        assert!(
            error.to_string().contains("is integer, not number"),
            "{error}"
        );
        engine.set_counter("ratio", 4).unwrap();
        assert_eq!(
            engine.take_changes(),
            vec![StateChange::VariableChanged {
                id: "ratio".to_string(),
                from: StoryValue::Number(1.5),
                to: StoryValue::Counter(4),
            }]
        );

        let error = engine.set_counter("flag", 2).unwrap_err();
        assert!(
            error.to_string().contains("is boolean, not integer"),
            "{error}"
        );
        engine.set_flag("flag", true).unwrap();
        assert_eq!(
            engine.take_changes(),
            vec![StateChange::VariableChanged {
                id: "flag".to_string(),
                from: StoryValue::Counter(1),
                to: StoryValue::Flag(true),
            }]
        );
    }

    #[test]
    fn unexposed_ink_variables_emit_no_change_record() {
        let mut engine = example_engine(
            r#"
VAR target = -> vault
VAR flag = false
A room.
~ target = 1
~ flag = true
-> END

=== vault ===
-> END
"#,
        );
        assert_eq!(engine.story_variable("target"), None);
        engine.start().unwrap();
        assert_eq!(
            engine.story_variable("target"),
            Some(StoryValue::Counter(1))
        );
        assert_eq!(engine.story_variable("flag"), Some(StoryValue::Flag(true)));
        assert_eq!(
            engine.take_changes(),
            vec![StateChange::VariableChanged {
                id: "flag".to_string(),
                from: StoryValue::Flag(false),
                to: StoryValue::Flag(true),
            }]
        );
        let error = engine.set_counter("target", 2).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("has a type that oink does not expose"),
            "{error}"
        );
    }

    #[test]
    fn non_finite_story_numbers_are_rejected() {
        let mut engine = example_engine(
            r#"
VAR ratio = 0.0
A quiet room.
-> END
"#,
        );
        engine.start().unwrap();
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let error = engine.set_story_variable("ratio", value).unwrap_err();
            assert!(
                error.to_string().contains("finite number"),
                "{value}: {error}"
            );
        }
        assert_eq!(
            engine.story_variable("ratio"),
            Some(StoryValue::Number(0.0))
        );
        assert!(
            engine.take_changes().is_empty(),
            "a rejected write queues no change"
        );
        let snapshot = engine.snapshot().unwrap();
        engine.restore(&snapshot).unwrap();
    }

    #[test]
    fn a_snapshot_restores_story_flags_and_counters() {
        let mut engine = example_engine(
            r#"
VAR spoke = false
VAR visits = 0
A fork.
+ [Take]
    ~ spoke = true
    ~ visits = 3
    -> vault
+ [Leave]
    -> END

=== vault ===
{ spoke:
    The vault opens.
- else:
    The vault stays shut.
}
Visits {visits}.
+ [Go]
    -> END
"#,
        );
        assert!(matches!(engine.start().unwrap(), Event::Scene { .. }));
        let Event::Scene { text, .. } = engine.choose(0).unwrap() else {
            panic!("expected the vault scene")
        };
        let vault = text.join(" ");
        assert!(vault.contains("The vault opens."), "{vault}");
        assert!(vault.contains("Visits 3."), "{vault}");
        assert_eq!(engine.flag("spoke"), Some(true));
        assert_eq!(engine.counter("visits"), Some(3));
        let snapshot = engine.snapshot().unwrap();

        let original_end = engine.choose(0).unwrap();
        engine.set_flag("spoke", false).unwrap();
        engine.set_counter("visits", 9).unwrap();

        let event = engine.restore(&snapshot).unwrap();
        let Event::Scene { text, .. } = event else {
            panic!("expected the restored vault scene")
        };
        assert_eq!(text.join(" "), vault);
        assert_eq!(engine.flag("spoke"), Some(true));
        assert_eq!(engine.counter("visits"), Some(3));
        assert!(
            engine.take_changes().is_empty(),
            "a restore clears the pending changes"
        );

        let restored_end = engine.choose(0).unwrap();
        let (Event::TheEnd { text: original, .. }, Event::TheEnd { text: restored, .. }) =
            (original_end, restored_end)
        else {
            panic!("expected both paths to end")
        };
        assert_eq!(original, restored);
    }

    #[test]
    fn a_snapshot_restores_the_story_and_the_sheet() {
        let mut engine = example_engine(
            r#"
EXTERNAL add_item(id)
EXTERNAL spend_resource(id, amount)
A fork.
+ [Take the key]
    ~ add_item("key")
    ~ spend_resource("stamina", 3)
    -> vault
+ [Leave]
    -> END
=== vault ===
# mode: dialog
The vault.
+ [Open]
    -> END
+ [Back]
    -> END
"#,
        );
        assert!(matches!(engine.start().unwrap(), Event::Scene { .. }));
        let event = engine.choose(0).unwrap();
        let Event::Scene { text, choices, .. } = &event else {
            panic!("expected the vault scene")
        };
        assert!(text.join(" ").contains("The vault."));
        assert_eq!(choices.len(), 2);
        assert!(engine.character().has_item("key"));
        assert_eq!(engine.character().resource("stamina"), Some(0));

        let snapshot = engine.snapshot().unwrap();
        let original = engine.choose(0).unwrap();

        let event = engine.restore(&snapshot).unwrap();
        let Event::Scene {
            mode,
            text,
            choices,
            ..
        } = event
        else {
            panic!("expected the restored vault scene")
        };
        assert_eq!(mode, "dialog");
        assert!(text.join(" ").contains("The vault."));
        assert_eq!(choices.len(), 2);
        assert!(engine.character().has_item("key"));
        assert_eq!(engine.character().resource("stamina"), Some(0));

        let restored = engine.choose(0).unwrap();
        let (Event::TheEnd { text: original, .. }, Event::TheEnd { text: restored, .. }) =
            (original, restored)
        else {
            panic!("expected both paths to end")
        };
        assert_eq!(original, restored);
    }

    #[test]
    fn a_snapshot_keeps_the_dice_sequence() {
        let data = fixture_data();
        let mut engine = Engine::new(
            r#"
EXTERNAL roll_check(ability, difficulty, tags, modifier)
A roll waits.
+ [Roll]
    ~ roll_check("might", 7, "", 0)
    -> END
"#,
            data.clone(),
        )
        .unwrap();
        engine.set_seed(9);
        assert!(matches!(engine.start().unwrap(), Event::Scene { .. }));
        let snapshot = engine.snapshot().unwrap();

        let _ = engine.choose(0).unwrap();
        let original = engine.take_checks();
        engine.restore(&snapshot).unwrap();
        let _ = engine.choose(0).unwrap();
        assert_eq!(original, engine.take_checks());
    }

    #[test]
    fn a_tampered_snapshot_is_rejected_before_the_story_parses_it() {
        let mut engine = example_engine("A scene.\n+ [Go]\n    -> END\n");
        engine.start().unwrap();
        let snapshot = engine.snapshot().unwrap();

        // Drop the text of a saved choice. The story runtime unwraps that
        // field, so without the checksum this would panic.
        let mut envelope: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
        let story_text = envelope["story"].as_str().unwrap().to_string();
        let mut story: serde_json::Value = serde_json::from_str(&story_text).unwrap();
        assert!(
            strip_choice_text(&mut story),
            "the story state holds a saved choice"
        );
        envelope["story"] = serde_json::Value::String(story.to_string());
        let tampered = serde_json::to_string(&envelope).unwrap();

        let error = engine.restore(&tampered).unwrap_err();
        assert!(error.to_string().contains("checksum"), "{error}");

        // The engine keeps its old state and still advances.
        assert!(engine.choose(0).is_ok());
    }

    fn strip_choice_text(value: &mut serde_json::Value) -> bool {
        match value {
            serde_json::Value::Object(map) => {
                if map.contains_key("text") && map.contains_key("index") {
                    map.remove("text");
                    return true;
                }
                map.values_mut().any(strip_choice_text)
            }
            serde_json::Value::Array(items) => items.iter_mut().any(strip_choice_text),
            _ => false,
        }
    }

    #[test]
    fn a_snapshot_from_another_version_is_rejected() {
        let mut engine = example_engine("A scene.\n+ [Go]\n    -> END\n");
        assert!(engine.start().is_ok());
        let snapshot = engine.snapshot().unwrap();
        let future = snapshot.replace(&format!("\"version\":{SAVE_VERSION}"), "\"version\":99");
        let error = engine.restore(&future).unwrap_err();
        assert!(error.to_string().contains("99"), "{error}");
        assert!(error.to_string().contains("version"), "{error}");
    }

    #[test]
    fn unknown_profile_is_a_story_error() {
        let mut engine = example_engine(
            r#"
EXTERNAL roll_check(ability, difficulty, tags, modifier, dice)
~ roll_check("might", 10, "", 0, "nope")
-> END
"#,
        );
        let error = engine.start().unwrap_err();
        assert!(error.to_string().contains("nope"), "{error}");
    }

    #[test]
    fn check_die_out_of_range_is_a_story_error() {
        let mut engine = example_engine(
            r#"
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL check_die(index)
~ roll_check("might", 10, "", 0)
Die {check_die(5)}.
-> END
"#,
        );
        let error = engine.start().unwrap_err();
        assert!(error.to_string().contains("out of range"), "{error}");
    }

    #[test]
    fn check_queries_without_a_roll_are_story_errors() {
        let mut engine = example_engine(
            r#"
EXTERNAL check_score()
Score {check_score()}.
-> END
"#,
        );
        let error = engine.start().unwrap_err();
        assert!(error.to_string().contains("no active check"), "{error}");
    }

    #[test]
    fn explicit_scene_boundaries_expire_conditions_once() {
        let mut engine = example_engine(
            r#"
EXTERNAL add_condition(id)
EXTERNAL end_scene()
~ add_condition("buzzed")
First scene.
+ [Stay here]
    -> same_scene
=== same_scene ===
Still the first scene.
+ [Leave]
    ~ end_scene()
    -> second_scene
=== second_scene ===
Second scene.
+ [Leave again]
    ~ end_scene()
    -> END
"#,
        );
        engine.start().unwrap();
        engine.choose(0).unwrap();
        assert!(engine.character().has_condition("buzzed"));
        engine.choose(0).unwrap();
        assert!(engine.character().has_condition("buzzed"));
        engine.choose(0).unwrap();
        assert!(!engine.character().has_condition("buzzed"));
        let expired = engine
            .take_changes()
            .into_iter()
            .filter(|change| matches!(change, StateChange::ConditionRemoved(id) if id == "buzzed"))
            .count();
        assert_eq!(expired, 1);
    }

    #[test]
    fn passive_records_are_not_duplicated_by_lookahead() {
        let mut engine = example_engine(
            r#"
EXTERNAL passive_check(ability, dc, tags, modifier)
First line.
{passive_check("wits", 8, "", 0): You notice the clue.}
+ [Continue]
    -> END
"#,
        );
        engine.start().unwrap();
        assert_eq!(engine.take_checks().len(), 1);
        engine.choose(0).unwrap();
        assert!(engine.take_checks().is_empty());
    }

    #[test]
    fn resource_payments_are_all_or_nothing() {
        let mut engine = example_engine(
            r#"
EXTERNAL spend_resource(id, amount)
EXTERNAL resource(id)
{spend_resource("stamina", 4): Paid.|Not paid.}
Stamina: {resource("stamina")}.
-> END
"#,
        );
        let Event::TheEnd { text, .. } = engine.start().unwrap() else {
            panic!("expected end")
        };
        assert!(text.join(" ").contains("Not paid."));
        assert_eq!(engine.character().resource("stamina"), Some(3));
        assert!(engine.take_changes().is_empty());
    }

    #[test]
    fn resource_max_binding_reports_the_maximum() {
        let data = GameData::from_yaml(
            "title: Test",
            "resources:\n  focus: { name: Focus, min: 0, max: 5 }\n",
        )
        .unwrap();
        let mut engine = Engine::new(
            "EXTERNAL resource_max(id)\nMax {resource_max(\"focus\")}.\n-> END\n",
            data,
        )
        .unwrap();
        let Event::TheEnd { text, .. } = engine.start().unwrap() else {
            panic!("expected end")
        };
        assert!(text.join(" ").contains("Max 5."), "{text:?}");

        let data = GameData::from_yaml(
            "title: Test",
            "resources:\n  focus: { name: Focus, min: 0, max: 5 }\n",
        )
        .unwrap();
        let mut engine = Engine::new(
            "EXTERNAL resource_max(id)\nMax {resource_max(\"nope\")}.\n-> END\n",
            data,
        )
        .unwrap();
        let error = engine.start().unwrap_err();
        assert!(
            error.to_string().contains("unknown resource `nope`"),
            "{error}"
        );
    }

    #[test]
    fn creation_bindings_spend_and_apply_presets() {
        let yaml = "characteristics:\n  physique: { name: Physique, min: 1, max: 14 }\ncharacter_creation:\n  pools: { characteristic_points: 10 }\n  presets:\n    bruiser: { name: Bruiser, characteristics: { physique: 8 } }\n";
        let data = GameData::from_yaml("title: Test", yaml).unwrap();
        let mut engine = Engine::new(
            "EXTERNAL points_available(kind)\nEXTERNAL spend_point(kind, id)\nEXTERNAL apply_preset(id)\nPoints {points_available(\"characteristic\")}.\n~ spend_point(\"characteristic\", \"physique\")\nLeft {points_available(\"characteristic\")}.\n~ apply_preset(\"bruiser\")\n-> END\n",
            data,
        )
        .unwrap();
        let Event::TheEnd { text, .. } = engine.start().unwrap() else {
            panic!("expected end")
        };
        let joined = text.join(" ");
        assert!(joined.contains("Points 10."), "{joined}");
        assert!(joined.contains("Left 9."), "{joined}");
        assert_eq!(engine.character().characteristic("physique"), Some(8));

        let data = GameData::from_yaml(
            "title: Test",
            "characteristics:\n  physique: { name: Physique, min: 1, max: 14 }\ncharacter_creation:\n  pools: { characteristic_points: 10 }\n",
        )
        .unwrap();
        let mut engine = Engine::new(
            "EXTERNAL points_available(kind)\nPoints {points_available(\"nope\")}.\n-> END\n",
            data,
        )
        .unwrap();
        let error = engine.start().unwrap_err();
        assert!(
            error.to_string().contains("unknown point kind `nope`"),
            "{error}"
        );
    }

    #[test]
    fn levelling_bindings_bank_xp_and_level_up() {
        let yaml = "characteristics:\n  c: { name: C, min: 1, max: 14 }\ncharacter_creation:\n  pools: { characteristic_points: 0 }\nlevelling:\n  max_level: 3\n  xp_curve:\n    - { level: 2, xp: 100 }\n  rewards:\n    per_level: { characteristic_points: 1 }\n";
        let data = GameData::from_yaml("title: Test", yaml).unwrap();
        let mut engine = Engine::new(
            "EXTERNAL xp()\nEXTERNAL add_xp(amount)\nEXTERNAL level()\nEXTERNAL level_up_ready()\nEXTERNAL level_up()\nEXTERNAL points_available(kind)\nVAR up = false\nLevel {level()}, XP {xp()}.\n~ add_xp(120)\nReady {level_up_ready()}.\n~ up = level_up()\nLevel {level()}, bonus {points_available(\"characteristic\")}.\n-> END\n",
            data,
        )
        .unwrap();
        let Event::TheEnd { text, .. } = engine.start().unwrap() else {
            panic!("expected end")
        };
        let joined = text.join(" ");
        assert!(joined.contains("Level 1, XP 0."), "{joined}");
        assert!(joined.contains("Ready true."), "{joined}");
        assert!(joined.contains("Level 2, bonus 1."), "{joined}");

        let data = GameData::from_yaml(
            "title: Test",
            "characteristics:\n  c: { name: C, min: 1, max: 14 }\n",
        )
        .unwrap();
        let mut engine =
            Engine::new("EXTERNAL add_xp(amount)\n~ add_xp(-5)\n-> END\n", data).unwrap();
        let error = engine.start().unwrap_err();
        assert!(
            error.to_string().contains("xp amount must be nonnegative"),
            "{error}"
        );
    }

    #[test]
    fn add_perk_and_add_item_enforce_prerequisites() {
        let yaml = "characteristics:\n  physique: { name: Physique, min: 1, max: 14 }\nperks:\n  juggernaut: { name: Juggernaut }\nitems:\n  rope: { name: Rope }\nprerequisites:\n  juggernaut:\n    requires: { characteristics: { physique: 6 } }\n  rope:\n    requires: { characteristics: { physique: 6 } }\n";
        let data = GameData::from_yaml("title: Test", yaml).unwrap();
        let mut engine = Engine::new(
            "EXTERNAL set_characteristic(id, value)\nEXTERNAL add_perk(id)\nEXTERNAL add_item(id)\nEXTERNAL has_perk(id)\nEXTERNAL has_item(id)\n~ set_characteristic(\"physique\", 8)\n~ add_perk(\"juggernaut\")\n~ add_item(\"rope\")\n{ has_perk(\"juggernaut\"): Strong.|Weak.}\n{ has_item(\"rope\"): Rope.|No rope.}\n-> END\n",
            data,
        )
        .unwrap();
        let Event::TheEnd { text, .. } = engine.start().unwrap() else {
            panic!("expected end")
        };
        let joined = text.join(" ");
        assert!(joined.contains("Strong."), "{joined}");
        assert!(joined.contains("Rope."), "{joined}");

        let data = GameData::from_yaml(
            "title: Test",
            "characteristics:\n  physique: { name: Physique, min: 1, max: 14 }\nperks:\n  juggernaut: { name: Juggernaut }\nprerequisites:\n  juggernaut:\n    requires: { characteristics: { physique: 6 } }\n",
        )
        .unwrap();
        let mut engine = Engine::new(
            "EXTERNAL add_perk(id)\n~ add_perk(\"juggernaut\")\n-> END\n",
            data,
        )
        .unwrap();
        let error = engine.start().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("missing prerequisites for `juggernaut`"),
            "{error}"
        );
    }

    #[test]
    fn wrong_argument_types_fail_instead_of_using_defaults() {
        let mut engine = example_engine(
            r#"
EXTERNAL passive_value(ability, tags, modifier)
{passive_value("wits", "", "wrong")}
-> END
"#,
        );
        assert!(engine
            .start()
            .unwrap_err()
            .to_string()
            .contains("argument 3 must be integer"));
    }

    #[test]
    fn perk_condition_and_value_bindings_work_end_to_end() {
        let mut engine = example_engine(
            r#"
EXTERNAL ability_level(id)
EXTERNAL characteristic(id)
EXTERNAL characteristic_bonus(id)
EXTERNAL add_perk(id)
EXTERNAL remove_perk(id)
EXTERNAL has_perk(id)
EXTERNAL add_condition(id)
EXTERNAL remove_condition(id)

Might {ability_level("might")}, absent {ability_level("sneak")}.
Body {characteristic("body")}, bonus {characteristic_bonus("body")}.
~ add_perk("brave")
{ has_perk("brave"): Brave.|Not brave.}
~ remove_perk("brave")
{ has_perk("brave"): Still brave.|Brave gone.}
~ add_condition("tired")
~ remove_condition("tired")
-> END
"#,
        );
        let Event::TheEnd { text, .. } = engine.start().unwrap() else {
            panic!("expected end")
        };
        let joined = text.join(" ");
        assert!(joined.contains("Might 1, absent 0."), "{joined}");
        assert!(joined.contains("Body 2, bonus -1."), "{joined}");
        assert!(joined.contains("Brave."), "{joined}");
        assert!(joined.contains("Brave gone."), "{joined}");
        assert_eq!(
            engine.take_changes(),
            vec![
                StateChange::PerkAdded("brave".to_string()),
                StateChange::PerkRemoved("brave".to_string()),
                StateChange::ConditionAdded("tired".to_string()),
                StateChange::ConditionRemoved("tired".to_string()),
            ]
        );
    }

    #[test]
    fn unknown_perk_and_characteristic_produce_story_errors() {
        let mut engine = example_engine(
            r#"
EXTERNAL add_perk(id)
~ add_perk("nope")
-> END
"#,
        );
        let error = engine.start().unwrap_err();
        assert!(error.to_string().contains("unknown perk `nope`"), "{error}");

        let mut engine = example_engine(
            r#"
EXTERNAL characteristic(id)
{characteristic("nope")}
-> END
"#,
        );
        let error = engine.start().unwrap_err();
        assert!(
            error.to_string().contains("unknown characteristic `nope`"),
            "{error}"
        );
    }

    #[test]
    fn spells_are_bound_and_spend_resources() {
        let mut engine = example_engine(
            r#"
EXTERNAL cast_spell(id)
EXTERNAL resource(id)

VAR outcome = ""

~ outcome = cast_spell("zap")
The spell: {outcome}.
Stamina is {resource("stamina")}.
-> END
"#,
        );
        engine.set_seed(3);

        let event = engine.start().unwrap();
        let Event::TheEnd { text, .. } = event else {
            panic!("expected the end")
        };
        assert!(text.join(" ").contains("Stamina is 1."), "{text:?}");
        let checks = engine.take_checks();
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].ability, "spark");
        assert_eq!(checks[0].difficulty, 7);
        assert!(checks[0].dice.is_some());
        assert_eq!(
            engine.take_changes(),
            vec![
                StateChange::ResourceChanged {
                    id: "stamina".to_string(),
                    from: 3,
                    to: 1,
                },
                StateChange::VariableChanged {
                    id: "outcome".to_string(),
                    from: StoryValue::Text(String::new()),
                    to: StoryValue::Text("success".to_string()),
                },
            ]
        );
    }

    // === Combat ===

    const FIGHT_STORY: &str = r#"
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
EXTERNAL enemy_hp()
EXTERNAL set_characteristic(id, value)
EXTERNAL set_ability(id, level)
VAR boost = false
~ set_characteristic("body", 9)
~ set_ability("might", 5)
-> fight

=== fight ===
# mode: combat
# dice: overlay
An orc blocks the path.
~ start_combat("orc")
* [Fight]
    { combat_outcome() == "won":
        WON. -> report
    - else:
        { combat_outcome() == "lost":
            LOST. -> report
        - else:
            { combat_outcome() == "fled":
                FLED. -> report
            - else:
                { combat_outcome() == "bribed":
                    BRIBED. -> report
                - else:
                    UNSETTLED. -> report
                }
            }
        }
    }

=== report ===
Outcome {combat_outcome()}, hp {enemy_hp()}.
+ [Continue]
    -> END
"#;

    const TROLL_STORY: &str = r#"
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
EXTERNAL enemy_hp()
-> fight

=== fight ===
# mode: combat
A troll blocks the path.
~ start_combat("troll")
* [Fight]
    { combat_outcome() == "won":
        WON. -> report
    - else:
        { combat_outcome() == "lost":
            LOST. -> report
        - else:
            UNSETTLED. -> report
        }
    }

=== report ===
Outcome {combat_outcome()}, hp {enemy_hp()}.
+ [Continue]
    -> END
"#;

    /// Fight by picking the action menu index until the story resumes,
    /// with a step bound. `event` is the combat event already at hand.
    fn fight_until_story(engine: &mut Engine, event: Event, pick: usize) -> (Event, usize) {
        assert!(matches!(event, Event::Combat { .. }), "the fight opens");
        let mut steps = 0;
        loop {
            steps += 1;
            assert!(steps < 40, "the fight did not end");
            let event = engine.choose(pick).unwrap();
            if !matches!(event, Event::Combat { .. }) {
                return (event, steps);
            }
            // The last screen of the fight waits for one more pick.
            let over = match &event {
                Event::Combat { actions, .. } => actions.is_empty(),
                _ => false,
            };
            if over {
                let event = engine.choose(0).unwrap();
                if !matches!(event, Event::Combat { .. }) {
                    return (event, steps);
                }
            }
        }
    }

    #[test]
    fn a_fight_pauses_inside_the_knot_and_resumes() {
        let mut engine = example_engine(FIGHT_STORY);
        engine.set_seed(11);
        let event = engine.start().unwrap();
        let Event::Combat {
            text,
            dice,
            enemy,
            player,
            round,
            actions,
        } = event
        else {
            panic!("expected the combat event")
        };
        assert!(
            text.iter()
                .any(|line| line.contains("An orc blocks the path.")),
            "{text:?}"
        );
        assert_eq!(dice.as_deref(), Some("overlay"));
        assert_eq!(enemy.name, "Orc");
        assert_eq!(enemy.hp, 6);
        assert_eq!(enemy.hp_max, 6);
        assert_eq!(player.name, "You");
        assert_eq!(player.hp, 12);
        assert_eq!(player.hp_max, 12);
        assert_eq!(player.attack, "Might +5");
        assert!(round.is_empty(), "no round has resolved yet");
        assert_eq!(
            actions,
            vec![
                CombatAction::Attack,
                CombatAction::UseItem,
                CombatAction::Special,
                CombatAction::Flee,
                CombatAction::Bribe,
            ]
        );

        let opened = engine.start().unwrap();
        let (event, _) = fight_until_story(&mut engine, opened, 0);
        let Event::Scene { text, choices, .. } = event else {
            panic!("the story resumes after the fight")
        };
        let joined = text.join(" ");
        assert!(joined.contains("WON."), "{joined}");
        assert!(joined.contains("Outcome won, hp 0."), "{joined}");
        assert_eq!(choices.len(), 1);
    }

    #[test]
    fn story_flags_and_counters_survive_a_fight() {
        let mut engine = example_engine(
            r#"
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
EXTERNAL set_characteristic(id, value)
EXTERNAL set_ability(id, level)
VAR fought = false
VAR rounds = 0
~ set_characteristic("body", 9)
~ set_ability("might", 5)
~ rounds = rounds + 1
-> fight

=== fight ===
# mode: combat
An orc blocks the path.
~ start_combat("orc")
* [Fight]
    { combat_outcome() == "won":
        WON. -> report
    - else:
        LOST. -> report
    }

=== report ===
{ combat_outcome() == "won":
    ~ fought = true
}
~ rounds = rounds + 1
Outcome {combat_outcome()}.
Rounds {rounds}.
+ [Continue]
    -> END
"#,
        );
        engine.set_seed(11);
        let opened = engine.start().unwrap();
        assert_eq!(engine.counter("rounds"), Some(1));
        assert_eq!(engine.flag("fought"), Some(false));
        assert_eq!(
            engine.take_changes(),
            vec![StateChange::VariableChanged {
                id: "rounds".to_string(),
                from: StoryValue::Counter(0),
                to: StoryValue::Counter(1),
            }]
        );
        let snapshot = engine.snapshot().unwrap();

        let (event, _) = fight_until_story(&mut engine, opened, 0);
        let Event::Scene { text, .. } = event else {
            panic!("the story resumes after the fight")
        };
        let joined = text.join(" ");
        assert!(joined.contains("Outcome won."), "{joined}");
        assert!(joined.contains("Rounds 2."), "{joined}");
        assert_eq!(engine.flag("fought"), Some(true));
        assert_eq!(engine.counter("rounds"), Some(2));
        let changes = engine.take_changes();
        assert!(changes.contains(&StateChange::VariableChanged {
            id: "fought".to_string(),
            from: StoryValue::Flag(false),
            to: StoryValue::Flag(true),
        }));
        assert!(changes.contains(&StateChange::VariableChanged {
            id: "rounds".to_string(),
            from: StoryValue::Counter(1),
            to: StoryValue::Counter(2),
        }));

        let restored = engine.restore(&snapshot).unwrap();
        assert!(matches!(restored, Event::Combat { .. }));
        assert_eq!(engine.flag("fought"), Some(false));
        assert_eq!(engine.counter("rounds"), Some(1));
        assert!(
            engine.take_changes().is_empty(),
            "a restore clears the pending changes"
        );
        let (event, _) = fight_until_story(&mut engine, restored, 0);
        let Event::Scene { text, .. } = event else {
            panic!("the restored fight resumes the story")
        };
        let rejoined = text.join(" ");
        assert!(rejoined.contains("Outcome won."), "{rejoined}");
        assert!(rejoined.contains("Rounds 2."), "{rejoined}");
    }

    #[test]
    fn combat_rounds_carry_the_log_and_the_checks() {
        let mut engine = example_engine(TROLL_STORY);
        engine.set_seed(3);
        engine.start().unwrap();
        let event = engine.choose(0).unwrap();
        let Event::Combat { round, .. } = event else {
            panic!("the fight continues")
        };
        assert!(
            round
                .iter()
                .any(|line| line.starts_with("You hit") || line.starts_with("You miss")),
            "{round:?}"
        );
        assert!(
            round
                .iter()
                .any(|line| line.starts_with("The Troll hits")
                    || line.starts_with("The Troll misses")),
            "{round:?}"
        );
        // The rolls of the round reach the check queue.
        let checks = engine.take_checks();
        assert_eq!(checks.len(), 2);
        assert_eq!(checks[0].ability, "might");
        assert_eq!(checks[1].ability, "might");
        assert!(checks.iter().all(|record| record.dice.is_some()));
    }

    #[test]
    fn a_lost_fight_returns_the_story_to_the_writer() {
        let mut engine = example_engine(TROLL_STORY);
        engine.set_seed(3);
        let opened = engine.start().unwrap();
        let (event, steps) = fight_until_story(&mut engine, opened, 0);
        assert!(steps < 40);
        let Event::Scene { text, .. } = event else {
            panic!("the story resumes after the defeat")
        };
        let joined = text.join(" ");
        assert!(joined.contains("LOST."), "{joined}");
        assert!(joined.contains("Outcome lost, hp 20."), "{joined}");
    }

    #[test]
    fn flee_ends_the_fight_when_the_check_passes() {
        let mut engine = example_engine(FIGHT_STORY);
        engine.set_seed(11);
        engine.start().unwrap();
        // sneak 7 plus the body bonus 1 is 8, and the flee difficulty
        // is 6, so even the lowest pair passes.
        let event = engine.choose(3).unwrap();
        let Event::Combat { actions, round, .. } = &event else {
            panic!("the last round of the flight shows")
        };
        assert!(actions.is_empty(), "the menu closes when the fight ends");
        assert!(
            round.iter().any(|line| line.contains("You slip away.")),
            "{round:?}"
        );
        let event = engine.choose(0).unwrap();
        let Event::Scene { text, .. } = event else {
            panic!("the story resumes after the flight")
        };
        let joined = text.join(" ");
        assert!(joined.contains("FLED."), "{joined}");
        assert!(joined.contains("Outcome fled, hp 6."), "{joined}");
    }

    #[test]
    fn bribe_ends_the_fight_when_the_check_passes() {
        let mut engine = example_engine(FIGHT_STORY);
        engine.set_seed(11);
        engine.start().unwrap();
        // wits 8 plus the mind bonus 0 is 7, and the bribe difficulty
        // is 9, so even the lowest pair passes.
        let event = engine.choose(4).unwrap();
        let Event::Combat { .. } = &event else {
            panic!("the last round of the bribe shows")
        };
        let event = engine.choose(0).unwrap();
        let Event::Scene { text, .. } = event else {
            panic!("the story resumes after the bribe")
        };
        let joined = text.join(" ");
        assert!(joined.contains("BRIBED."), "{joined}");
        assert!(joined.contains("Outcome bribed, hp 6."), "{joined}");
    }

    #[test]
    fn a_spell_cast_in_combat_costs_and_hurts() {
        let mut engine = example_engine(FIGHT_STORY);
        engine.set_seed(11);
        engine.start().unwrap();
        // spark 5 plus the mind bonus 0 is 5, and the spell difficulty
        // is 7, so the roll passes.
        let event = engine.combat_cast_spell("zap").unwrap();
        let Event::Combat { round, .. } = event else {
            panic!("the fight continues after the spell")
        };
        let joined = round.join(" ");
        assert!(joined.contains("The Zap hits the Orc for"), "{joined}");
        assert_eq!(engine.character().resource("stamina"), Some(1));
        // The spell roll and the enemy answer both reach the queue.
        assert!(engine.take_checks().len() >= 2);
    }

    #[test]
    fn an_item_used_in_combat_applies_and_leaves() {
        let mut engine = example_engine(FIGHT_STORY);
        engine.set_seed(11);
        engine.start().unwrap();
        assert!(engine.character().has_item("salve"));
        let event = engine.combat_use_item("salve").unwrap();
        let Event::Combat { round, .. } = event else {
            panic!("the fight continues after the item")
        };
        let joined = round.join(" ");
        assert!(joined.contains("You use the Salve."), "{joined}");
    }

    #[test]
    fn an_item_used_in_combat_applies_its_effect_conditions() {
        // The salve carries its condition in the effects block only, so
        // the combat use must read it from there, not from the legacy
        // `applies_conditions` list.
        let mut engine = example_engine(FIGHT_STORY);
        engine.set_seed(11);
        engine.start().unwrap();
        let _ = engine.combat_use_item("salve").unwrap();
        assert!(
            engine.character().has_condition("refreshed"),
            "the condition of the effects block lands on the player"
        );
        let changes = engine.take_changes();
        assert!(
            changes
                .iter()
                .any(|change| change.to_string().contains("refreshed")),
            "the condition reaches the change queue: {changes:?}"
        );
    }

    #[test]
    fn combat_spell_effects_land_only_with_the_spell() {
        // The flat profile has no face-based critical rule, so no roll
        // can rescue a missed difficulty: with the built-in default
        // profile a double six would land the Sputter as a critical
        // success and make the test flaky.
        let yaml = r#"
dice:
  default: flat
  profiles:
    flat:
      notation: "1d2"
      direction: over
      degrees: margin
      passive: 2
      outcomes:
        - { margin_at_least: 0, outcome: success }
        - { outcome: failure }
characteristics:
  body: { name: Body, min: 1, max: 9, default: 5, bonus: { thresholds: [ { at: 1, bonus: 0 } ] } }
abilities:
  might: { name: Might, characteristic: body }
resources:
  health: { name: Health, min: 0, max: 20 }
spells:
  sputter:
    name: Sputter
    ability: might
    cost: { resource: health, amount: 0 }
    check: { difficulty: 100 }
    effects:
      resources: { health: 2 }
      damage: 1
  flare:
    name: Flare
    ability: might
    cost: { resource: health, amount: 0 }
    check: { difficulty: 1 }
    effects:
      resources: { health: 2 }
      damage: 1
combat:
  hp_resource: health
  attack_ability: might
  player_defense: 30
  damage_per_degree: 1
enemies:
  rat:
    name: Rat
    hp: 40
    attack: { ability: might, level: 0 }
    defense: 1
    damage: 0
starting_character:
  characteristics: { body: 5 }
  abilities: { might: 9 }
  resources: { health: 10 }
"#;
        let story = r#"
EXTERNAL start_combat(enemy)
-> fight

=== fight ===
# mode: combat
A rat blocks the path.
~ start_combat("rat")
* [Fight]
    -> END
"#;
        let data = GameData::from_yaml("title: Test", yaml).unwrap();
        let mut engine = Engine::new(story, data).unwrap();
        engine.start().unwrap();
        // Might 9 with 1d2 never reaches 100, so the Sputter always
        // fizzles, and its effects must not touch the caster.
        let event = engine.combat_cast_spell("sputter").unwrap();
        let Event::Combat { round, .. } = &event else {
            panic!("the fight continues after the fizzle")
        };
        assert!(
            round
                .iter()
                .any(|line| line.contains("The Sputter fizzles.")),
            "{round:?}"
        );
        assert_eq!(
            engine.character().resource("health"),
            Some(10),
            "a fizzled cast delivers no effects"
        );
        // Might 9 with 1d2 always beats 1, so the Flare always lands,
        // and the rat answers and never beats the defense 30.
        let event = engine.combat_cast_spell("flare").unwrap();
        let Event::Combat { round, .. } = &event else {
            panic!("the fight continues after the landing spell")
        };
        let joined = round.join(" ");
        assert!(joined.contains("The Flare hits the Rat for"), "{joined}");
        assert_eq!(
            engine.character().resource("health"),
            Some(12),
            "the landed spell restores its resource amount"
        );
    }

    #[test]
    fn combat_picks_out_of_range_are_story_errors() {
        let mut engine = example_engine(FIGHT_STORY);
        engine.set_seed(11);
        engine.start().unwrap();
        let error = engine.choose(9).unwrap_err();
        assert!(error.to_string().contains("out of range"), "{error}");
        let error = engine.combat_use_item("missing").unwrap_err();
        assert!(
            error.to_string().contains("unknown item `missing`"),
            "{error}"
        );
        let error = engine.combat_cast_spell("missing").unwrap_err();
        assert!(
            error.to_string().contains("unknown spell `missing`"),
            "{error}"
        );
    }

    #[test]
    fn a_rejected_item_pick_spends_no_round() {
        let mut engine = example_engine(TROLL_STORY);
        engine.set_seed(3);
        engine.start().unwrap();
        // One real round first, so the log holds its lines and the
        // fight keeps running: the troll survives an attack at seed 3.
        let _ = engine.choose(0).unwrap();
        let before = engine.snapshot().unwrap();
        let error = engine.combat_use_item("cleaver").unwrap_err();
        assert!(error.to_string().contains("not consumable"), "{error}");
        let after = engine.snapshot().unwrap();
        assert_eq!(before, after, "the rejected pick leaves no trace");
    }

    #[test]
    fn a_rejected_spell_pick_spends_no_round() {
        let mut engine = example_engine(TROLL_STORY);
        engine.set_seed(3);
        engine.start().unwrap();
        // Zap costs 2 of the 3 stamina, so one cast drains the balance
        // and the second is rejected. The cast resolves a round, and
        // the fight keeps running afterwards.
        let event = engine.combat_cast_spell("zap").unwrap();
        let Event::Combat { .. } = &event else {
            panic!("the fight continues after the cast")
        };
        let before = engine.snapshot().unwrap();
        let error = engine.combat_cast_spell("zap").unwrap_err();
        assert!(error.to_string().contains("not enough stamina"), "{error}");
        let after = engine.snapshot().unwrap();
        assert_eq!(before, after, "the rejected pick leaves no trace");
    }

    #[test]
    fn combat_items_list_only_consumables() {
        let mut engine = example_engine(FIGHT_STORY);
        engine.set_seed(11);
        engine.start().unwrap();
        let items = engine.combat_item_ids();
        assert!(items.contains(&"salve".to_string()));
        assert!(
            !items.contains(&"cleaver".to_string()),
            "a non-consumable is not usable in combat"
        );
        let error = engine.combat_use_item("cleaver").unwrap_err();
        assert!(error.to_string().contains("not consumable"), "{error}");
    }

    #[test]
    fn combat_damage_saturates_instead_of_overflowing() {
        let yaml = r#"
characteristics:
  body: { name: Body, min: 1, max: 9, default: 5, bonus: { thresholds: [ { at: 1, bonus: 0 } ] } }
abilities:
  might: { name: Might, characteristic: body }
resources:
  health: { name: Health, min: 0, max: 12 }
combat:
  hp_resource: health
  attack_ability: might
  player_defense: 20
  damage_per_degree: 2
enemies:
  orc:
    name: Orc
    hp: 6
    attack: { ability: might, level: 2 }
    defense: 7
    damage: 2
starting_character:
  abilities: { might: 1 }
  resources: { health: 12 }
"#;
        let story = r#"
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
EXTERNAL set_ability(id, level)
~ set_ability("might", 2147483647)
-> fight

=== fight ===
# mode: combat
An orc blocks the path.
~ start_combat("orc")
* [Fight]
    { combat_outcome() == "won":
        WON. -> END
    - else:
        LOST. -> END
    }
"#;
        let data = GameData::from_yaml("title: Test", yaml).unwrap();
        let mut engine = Engine::new(story, data).unwrap();
        engine.set_seed(7);
        engine.start().unwrap();
        // might at i32::MAX saturates the degrees; damage_per_degree 2
        // would overflow a plain multiply in a debug build.
        let event = engine.choose(0).unwrap();
        let Event::Combat { actions, enemy, .. } = &event else {
            panic!("the fight ends in one saturated round")
        };
        assert!(actions.is_empty(), "the fight is over");
        assert_eq!(enemy.hp, 0);
    }

    #[test]
    fn the_outcome_query_is_empty_before_any_fight() {
        let mut engine = example_engine(
            r#"
EXTERNAL combat_outcome()
{ combat_outcome() == "won":
    Won already.
- else:
    Nothing yet.
}
-> END
"#,
        );
        let Event::TheEnd { text, .. } = engine.start().unwrap() else {
            panic!("expected end")
        };
        assert!(text.join(" ").contains("Nothing yet."), "{text:?}");
    }

    #[test]
    fn a_choice_condition_on_the_outcome_passes_lookahead() {
        let mut engine = example_engine(
            r#"
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
-> fight

=== fight ===
# mode: combat
A troll blocks the path.
~ start_combat("troll")
* [Fight]
    { combat_outcome() == "won":
        WON. -> report
    - else:
        { combat_outcome() == "lost":
            LOST. -> report
        - else:
            UNSETTLED. -> report
        }
    }

=== report ===
+ { combat_outcome() == "won" } [Only after a win]
    -> END
+ [Always]
    -> END
"#,
        );
        engine.set_seed(3);
        let opened = engine.start().unwrap();
        let (event, _) = fight_until_story(&mut engine, opened, 0);
        let Event::Scene { choices, .. } = event else {
            panic!("expected the report scene")
        };
        // The defeat hides the gated choice, and the lookahead that
        // evaluates the conditions reads the last fight without failing.
        assert_eq!(choices.len(), 1, "only the open choice shows");
    }

    #[test]
    fn a_save_made_mid_fight_restores_the_same_round() {
        let mut engine = example_engine(TROLL_STORY);
        engine.set_seed(3);
        engine.start().unwrap();
        // The event choose returned: the round just resolved, with its
        // log, not the opening screen with the empty one.
        let saved = engine.choose(0).unwrap();
        let Event::Combat {
            enemy: saved_enemy,
            player: saved_player,
            round: saved_round,
            actions: saved_actions,
            ..
        } = &saved
        else {
            panic!("the fight is running")
        };
        assert!(!saved_round.is_empty(), "one round has resolved");
        let snapshot = engine.snapshot().unwrap();

        // Move the fight on, then step back into the snapshot.
        let _ = engine.choose(0).unwrap();
        let event = engine.restore(&snapshot).unwrap();
        match &event {
            Event::Combat {
                enemy,
                player,
                round,
                actions,
                ..
            } => {
                assert_eq!(enemy, saved_enemy);
                assert_eq!(player, saved_player);
                assert_eq!(round, saved_round);
                assert_eq!(actions, saved_actions);
            }
            _ => panic!("the restore returns the fight"),
        }

        // The fight still resolves after the restore.
        let (event, _) = fight_until_story(&mut engine, event, 0);
        let Event::Scene { text, .. } = event else {
            panic!("the story resumes after the restore")
        };
        assert!(text.join(" ").contains("LOST."), "{text:?}");
    }

    #[test]
    fn a_story_without_combat_runs_unchanged() {
        let mut engine = example_engine("A quiet scene.\n+ [Go]\n    -> END\n");
        let event = engine.start().unwrap();
        assert!(matches!(event, Event::Scene { .. }));
        assert!(matches!(engine.choose(0).unwrap(), Event::TheEnd { .. }));
    }

    // === Combat triggers ===

    /// A fight story that registers one trigger before it starts, then
    /// reports the outcome with the trigger name. `__KIND__`,
    /// `__THRESHOLD__`, and `__CONTINUE__` fill the registration, and
    /// `__ENEMY__` names the enemy.
    const TRIGGER_STORY: &str = r#"
EXTERNAL add_combat_trigger(name, kind, threshold, continue_only)
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
EXTERNAL combat_trigger()
EXTERNAL enemy_hp()
EXTERNAL set_characteristic(id, value)
EXTERNAL set_ability(id, level)
~ set_characteristic("body", 9)
~ set_ability("might", 5)
~ add_combat_trigger("gate", "__KIND__", __THRESHOLD__, __CONTINUE__)
-> fight

=== fight ===
# mode: combat
The __ENEMY__ blocks the path.
~ start_combat("__ENEMY__")
* [Fight]
    { combat_outcome() == "interrupted":
        INTERRUPTED {combat_trigger()}. -> report
    - else:
        { combat_outcome() == "won":
            WON. -> report
        - else:
            { combat_outcome() == "lost":
                LOST. -> report
            - else:
                { combat_outcome() == "fled":
                    FLED. -> report
                - else:
                    { combat_outcome() == "bribed":
                        BRIBED. -> report
                    - else:
                        UNSETTLED. -> report
                    }
                }
            }
        }
    }

=== report ===
Outcome {combat_outcome()}, hp {enemy_hp()}, trigger "{combat_trigger()}".
+ [Continue]
    -> END
"#;

    /// The trigger story with its registration filled in.
    fn trigger_story(kind: &str, threshold: i32, continue_only: bool, enemy: &str) -> String {
        TRIGGER_STORY
            .replace("__KIND__", kind)
            .replace("__THRESHOLD__", &threshold.to_string())
            .replace("__CONTINUE__", if continue_only { "1" } else { "0" })
            .replace("__ENEMY__", enemy)
    }

    /// The trigger story with a second registration inserted before the
    /// first one when `first` is clear, or after it when `first` is not.
    fn two_trigger_story(first: bool, second: &str) -> String {
        let registration = "~ add_combat_trigger(\"gate\", \"rounds\", 1, 0)";
        let replacement = if first {
            format!("{second}\n{registration}")
        } else {
            format!("{registration}\n{second}")
        };
        trigger_story("rounds", 1, false, "troll").replace(registration, &replacement)
    }

    /// The story text after a fight, joined for the assertions.
    fn resumed_text(event: Event) -> String {
        let text = match event {
            Event::Scene { text, .. } => text,
            Event::TheEnd { text, .. } => text,
            other => panic!("the story resumes after the fight, got {other:?}"),
        };
        text.join(" ")
    }

    /// Attack until the fight ends, and report the player and enemy hp of
    /// every resolved round plus the event that follows the fight.
    fn attack_rounds(engine: &mut Engine, opened: Event) -> (Vec<(i32, i32)>, Event) {
        assert!(matches!(opened, Event::Combat { .. }), "the fight opens");
        let mut rounds = Vec::new();
        loop {
            let event = engine.choose(0).unwrap();
            let Event::Combat {
                player,
                enemy,
                actions,
                ..
            } = &event
            else {
                return (rounds, event);
            };
            rounds.push((player.hp, enemy.hp));
            if actions.is_empty() {
                // The last round of the fight waits for one more pick.
                return (rounds, engine.choose(0).unwrap());
            }
        }
    }

    #[test]
    fn the_first_registered_trigger_wins() {
        // Two override triggers both hold on the first round, so the fight
        // reports the one registered first.
        let story = two_trigger_story(
            false,
            "~ add_combat_trigger(\"weak\", \"player_hp\", 12, 0)",
        );
        let mut engine = example_engine(&story);
        engine.set_seed(0);
        let opened = engine.start().unwrap();
        let (event, _) = fight_until_story(&mut engine, opened, 0);
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED gate."), "{joined}");

        // The other registration order reports the other trigger.
        let story = two_trigger_story(true, "~ add_combat_trigger(\"weak\", \"player_hp\", 12, 0)");
        let mut engine = example_engine(&story);
        engine.set_seed(0);
        let opened = engine.start().unwrap();
        let (event, _) = fight_until_story(&mut engine, opened, 0);
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED weak."), "{joined}");
    }

    #[test]
    fn an_override_trigger_fires_before_a_continue_only_one() {
        // Both hold on the first running round. The override class checks
        // before the win test, and the continue-only class after it, so
        // the override is the one that names the interrupt.
        let story = two_trigger_story(false, "~ add_combat_trigger(\"web\", \"rounds\", 1, 1)");
        let mut engine = example_engine(&story);
        engine.set_seed(0);
        let opened = engine.start().unwrap();
        let (event, _) = fight_until_story(&mut engine, opened, 0);
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED gate."), "{joined}");
    }

    #[test]
    fn a_round_trigger_interrupts_the_fight() {
        let mut engine = example_engine(&trigger_story("rounds", 2, false, "troll"));
        engine.set_seed(4);
        let opened = engine.start().unwrap();
        let (event, steps) = fight_until_story(&mut engine, opened, 0);
        assert_eq!(steps, 2, "the trigger ends the fight on its round");
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED gate."), "{joined}");
        assert!(joined.contains("Outcome interrupted,"), "{joined}");
        assert!(joined.contains("trigger \"gate\""), "{joined}");
    }

    #[test]
    fn an_override_trigger_beats_a_winning_round() {
        // The enemy_hp kind holds on the round that kills the enemy, and
        // an override trigger checks before the win test.
        let mut engine = example_engine(&trigger_story("enemy_hp", 0, false, "orc"));
        engine.set_seed(11);
        let opened = engine.start().unwrap();
        let (event, _) = fight_until_story(&mut engine, opened, 0);
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED gate."), "{joined}");
        assert!(joined.contains("Outcome interrupted, hp 0,"), "{joined}");
        assert!(joined.contains("trigger \"gate\""), "{joined}");
    }

    #[test]
    fn a_continue_only_trigger_waits_for_a_running_fight() {
        // On the killing round the win test comes first, so the trigger
        // stays silent and the fight ends won.
        let mut engine = example_engine(&trigger_story("enemy_hp", 0, true, "orc"));
        engine.set_seed(11);
        let opened = engine.start().unwrap();
        let (event, _) = fight_until_story(&mut engine, opened, 0);
        let joined = resumed_text(event);
        assert!(joined.contains("WON."), "{joined}");
        assert!(joined.contains("trigger \"\""), "{joined}");

        // While the fight still runs, the same class of trigger fires.
        let mut engine = example_engine(&trigger_story("rounds", 1, true, "troll"));
        engine.set_seed(11);
        let opened = engine.start().unwrap();
        let (event, steps) = fight_until_story(&mut engine, opened, 0);
        assert_eq!(steps, 1, "the gate fires after a running round");
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED gate."), "{joined}");
    }

    #[test]
    fn a_damage_trigger_interrupts_at_its_threshold() {
        let mut engine = example_engine(&trigger_story("player_damage", 4, false, "troll"));
        engine.set_seed(0);
        // The baseline comes from the same resource the fight captures, so
        // the expectation follows the fixture rather than a literal.
        let hp_resource = engine.data.rulebook.combat.hp_resource.clone().unwrap();
        let start = engine.character().resource(&hp_resource).unwrap();
        let opened = engine.start().unwrap();
        let (rounds, event) = attack_rounds(&mut engine, opened);
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED gate."), "{joined}");
        // The interrupt lands on the first round whose damage reaches the
        // threshold, so the earlier rounds saw less.
        let crossing = rounds
            .iter()
            .position(|(player_hp, _)| start - player_hp >= 4)
            .unwrap_or_else(|| panic!("the troll lands a hit: {rounds:?}"));
        assert_eq!(
            rounds.len(),
            crossing + 1,
            "the trigger waits for its round: {rounds:?}"
        );
    }

    #[test]
    fn an_enemy_hp_trigger_interrupts() {
        let mut engine = example_engine(&trigger_story("enemy_hp", 5, false, "orc"));
        engine.set_seed(0);
        let opened = engine.start().unwrap();
        let (rounds, event) = attack_rounds(&mut engine, opened);
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED gate."), "{joined}");
        let crossing = rounds
            .iter()
            .position(|(_, enemy_hp)| *enemy_hp <= 5)
            .unwrap_or_else(|| panic!("the enemy reaches the threshold: {rounds:?}"));
        assert_eq!(
            rounds.len(),
            crossing + 1,
            "the trigger waits for its round: {rounds:?}"
        );
        let (_, enemy_hp) = rounds[crossing];
        assert!(enemy_hp > 0, "the enemy still stands: {rounds:?}");
    }

    #[test]
    fn a_player_hp_trigger_interrupts() {
        let mut engine = example_engine(&trigger_story("player_hp", 8, false, "troll"));
        engine.set_seed(0);
        let opened = engine.start().unwrap();
        let (rounds, event) = attack_rounds(&mut engine, opened);
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED gate."), "{joined}");
        let crossing = rounds
            .iter()
            .position(|(player_hp, _)| *player_hp <= 8)
            .unwrap_or_else(|| panic!("the player drops to the threshold: {rounds:?}"));
        assert_eq!(
            rounds.len(),
            crossing + 1,
            "the trigger waits for its round: {rounds:?}"
        );
    }

    #[test]
    fn death_wins_over_a_trigger() {
        // The player_hp kind holds on the round the player dies, and death
        // checks first, so no trigger fires.
        let mut engine = example_engine(&trigger_story("player_hp", 0, false, "troll"));
        engine.set_seed(3);
        let opened = engine.start().unwrap();
        let (event, _) = fight_until_story(&mut engine, opened, 0);
        let joined = resumed_text(event);
        assert!(joined.contains("LOST."), "{joined}");
        assert!(joined.contains("trigger \"\""), "{joined}");
    }

    #[test]
    fn trigger_registration_is_gated() {
        let data = fixture_data();
        let rulebook = Rc::clone(&data.rulebook);
        let mut state = RuleState {
            character: Character::from_starting(&rulebook),
            rulebook: Rc::clone(&rulebook),
            dice: Box::new(SeededDice::new(1)),
            changes: Vec::new(),
            checks: Vec::new(),
            last_check: None,
            combat: Some(Fight::new(&rulebook, "orc").unwrap()),
            last_fight: None,
            fight_over: false,
            pending_triggers: Vec::new(),
            map_marks: MapMarks::default(),
            extensions: Extensions::load(&data, &Character::from_starting(&rulebook)).unwrap(),
            running: None,
            extension_outcome: String::new(),
        };
        let error = combat::register_trigger(&mut state, "gate", "rounds", 1, false).unwrap_err();
        assert!(error.to_string().contains("start_combat"), "{error}");
        assert!(state.pending_triggers.is_empty());
    }

    #[test]
    fn invalid_trigger_registrations_are_rejected() {
        let mut engine = example_engine(&trigger_story("rounds_left", 1, false, "orc"));
        let error = engine.start().unwrap_err();
        assert!(error.to_string().contains("rounds_left"), "{error}");

        let mut engine = example_engine(&trigger_story("rounds", -1, false, "orc"));
        let error = engine.start().unwrap_err();
        assert!(error.to_string().contains("nonnegative"), "{error}");

        // An empty name would read back the same as no interrupt, so the
        // registration refuses it.
        let story = trigger_story("rounds", 1, false, "orc").replace("\"gate\"", "\"\"");
        let mut engine = example_engine(&story);
        let error = engine.start().unwrap_err();
        assert!(error.to_string().contains("needs a name"), "{error}");

        // A name of spaces has the same problem.
        let story = trigger_story("rounds", 1, false, "orc").replace("\"gate\"", "\" \"");
        let mut engine = example_engine(&story);
        let error = engine.start().unwrap_err();
        assert!(error.to_string().contains("needs a name"), "{error}");
    }

    #[test]
    fn a_wide_hit_point_span_does_not_overflow_the_damage_trigger() {
        // A rulebook may give its hit points the whole `i32` range, so the
        // damage subtraction widens before it subtracts, and a heal is
        // never damage.
        let data = fixture_data();
        let mut fight = Fight::new(&data.rulebook, "orc").unwrap();
        fight.player_hp_start = -10;
        let trigger = CombatTrigger {
            name: "poison".to_string(),
            kind: "player_damage".to_string(),
            threshold: 1,
            continue_only: false,
        };
        assert!(
            !combat::trigger_holds(&trigger, &fight, i32::MAX),
            "a huge heal is not damage"
        );
        assert!(combat::trigger_holds(&trigger, &fight, -11));
    }

    #[test]
    fn combat_trigger_is_empty_before_an_interrupt() {
        let mut engine = example_engine(
            r#"
EXTERNAL combat_trigger()
Before "{combat_trigger()}".
+ [Go]
    -> END
"#,
        );
        let Event::Scene { text, .. } = engine.start().unwrap() else {
            panic!("expected the opening scene")
        };
        assert!(text.join(" ").contains("Before \"\"."), "{text:?}");
    }

    /// Two fights in a row. The second knot offers a choice gated on the
    /// trigger name, and Ink gathers that choice when the fight opens.
    const TWO_FIGHT_STORY: &str = r#"
EXTERNAL add_combat_trigger(name, kind, threshold, continue_only)
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
EXTERNAL combat_trigger()
EXTERNAL set_characteristic(id, value)
EXTERNAL set_ability(id, level)
~ set_characteristic("body", 9)
~ set_ability("might", 5)
~ add_combat_trigger("gate", "rounds", 1, 0)
-> first

=== first ===
# mode: combat
The first orc blocks the path.
~ start_combat("orc")
* [Fight]
    FIRST {combat_outcome()} {combat_trigger()}. -> second

=== second ===
# mode: combat
The second orc blocks the path.
~ start_combat("orc")
* { combat_trigger() == "gate" } [Stale]
    STALE. -> report
* [Real]
    REAL {combat_outcome()}. -> report

=== report ===
+ [Continue]
    -> END
"#;

    #[test]
    fn an_interrupt_name_does_not_leak_into_the_next_fight() {
        // The name belongs to the fight that ended, and the choices of the
        // knot are gathered when the new fight opens. The second fight
        // fires no trigger of its own, so the ungated choice is index 0.
        let mut engine = example_engine(TWO_FIGHT_STORY);
        engine.set_seed(0);
        engine.start().unwrap();
        // The gate fires on the first round of the first fight.
        let event = engine.choose(0).unwrap();
        assert!(
            matches!(&event, Event::Combat { actions, .. } if actions.is_empty()),
            "the first fight ends"
        );
        // The next pick resumes the story, which opens the second fight.
        let event = engine.choose(0).unwrap();
        assert!(
            matches!(&event, Event::Combat { actions, .. } if !actions.is_empty()),
            "the second fight opens"
        );
        let (event, _) = fight_until_story(&mut engine, event, 0);
        let joined = resumed_text(event);
        assert!(joined.contains("REAL won."), "{joined}");
        assert!(!joined.contains("STALE."), "{joined}");
    }

    #[test]
    fn a_trigger_fight_survives_save_and_restore() {
        let mut engine = example_engine(&trigger_story("rounds", 2, false, "troll"));
        engine.set_seed(4);
        engine.start().unwrap();
        let first_round = engine.choose(0).unwrap();
        let Event::Combat { actions, .. } = &first_round else {
            panic!("the fight runs after one round")
        };
        assert!(!actions.is_empty(), "the trigger waits for its round");
        let snapshot = engine.snapshot().unwrap();

        // Move the fight on, then step back into the snapshot.
        let _ = engine.choose(0).unwrap();
        let event = engine.restore(&snapshot).unwrap();
        assert!(matches!(event, Event::Combat { .. }));
        let (event, steps) = fight_until_story(&mut engine, event, 0);
        assert_eq!(steps, 1, "the restored trigger ends the fight on its round");
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED gate."), "{joined}");
    }

    #[test]
    fn an_interrupt_survives_a_save_on_the_last_screen() {
        // A player saves on the last screen of an interrupted fight. The
        // restore keeps both the outcome and the trigger name the story
        // branches on.
        let mut engine = example_engine(&trigger_story("rounds", 1, false, "orc"));
        engine.set_seed(0);
        engine.start().unwrap();
        let event = engine.choose(0).unwrap();
        assert!(
            matches!(&event, Event::Combat { actions, .. } if actions.is_empty()),
            "the last screen of the interrupted fight"
        );
        let snapshot = engine.snapshot().unwrap();

        // Step past the screen, then step back into the save.
        let first = resumed_text(engine.choose(0).unwrap());
        assert!(first.contains("INTERRUPTED gate."), "{first}");
        engine.restore(&snapshot).unwrap();
        let restored = resumed_text(engine.choose(0).unwrap());
        assert_eq!(restored, first);
    }

    #[test]
    fn save_version_is_four_and_three_is_rejected() {
        let mut engine = example_engine("A scene.\n+ [Go]\n    -> END\n");
        engine.start().unwrap();
        let snapshot = engine.snapshot().unwrap();
        let envelope: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
        assert_eq!(envelope["version"], 4, "{snapshot}");

        let older = snapshot.replace("\"version\":4", "\"version\":3");
        assert_ne!(older, snapshot, "the version sits in the envelope");
        let error = engine.restore(&older).unwrap_err();
        assert!(
            error.to_string().contains("unsupported save version 3"),
            "{error}"
        );
    }

    /// A story that registers a trigger in one scene and starts the fight
    /// from the next, so a save can sit between the two.
    const PENDING_STORY: &str = r#"
EXTERNAL add_combat_trigger(name, kind, threshold, continue_only)
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
EXTERNAL combat_trigger()
~ add_combat_trigger("gate", "rounds", 1, 0)
The ambush is ready.
+ [Fight]
    -> fight

=== fight ===
# mode: combat
A troll blocks the path.
~ start_combat("troll")
* [Fight]
    { combat_outcome() == "interrupted":
        INTERRUPTED {combat_trigger()}.
    - else:
        SETTLED.
    }
    -> END
"#;

    #[test]
    fn pending_triggers_survive_save_and_restore() {
        let mut engine = example_engine(PENDING_STORY);
        engine.set_seed(11);
        let Event::Scene { text, .. } = engine.start().unwrap() else {
            panic!("the registration scene opens")
        };
        assert!(text.join(" ").contains("The ambush is ready."));
        let snapshot = engine.snapshot().unwrap();

        // Start the fight, which empties the pending list, then step back
        // to the scene before it: the trigger comes from the save alone.
        let opened = engine.choose(0).unwrap();
        let _ = fight_until_story(&mut engine, opened, 0);
        assert!(
            engine.state.borrow().pending_triggers.is_empty(),
            "the fight took the pending trigger"
        );
        assert!(matches!(
            engine.restore(&snapshot).unwrap(),
            Event::Scene { .. }
        ));

        let opened = engine.choose(0).unwrap();
        let (event, steps) = fight_until_story(&mut engine, opened, 0);
        assert_eq!(steps, 1, "the restored trigger ends the fight at once");
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED gate."), "{joined}");
    }

    const MAP_STORY: &str = r#"
EXTERNAL mark_spot(id)
EXTERNAL unmark_spot(id)
-> camp

=== camp ===
# at: camp
~ mark_spot("shrine")
~ mark_spot("eyrie")
The camp.
+ [Walk]
    -> road

=== road ===
The road.
+ [Arrive]
    -> shrine

=== shrine ===
# at: shrine
~ unmark_spot("shrine")
~ unmark_spot("never_marked")
The shrine.
+ [Rest]
    -> END
"#;

    #[test]
    fn the_at_tag_and_mark_spot_set_the_map_marks() {
        let mut engine = example_engine(MAP_STORY);
        assert_eq!(*engine.map_marks(), MapMarks::default());

        engine.start().unwrap();
        assert_eq!(engine.map_marks().at.as_deref(), Some("camp"));
        let marked: Vec<String> = engine.map_marks().marked.iter().cloned().collect();
        assert_eq!(marked, ["eyrie", "shrine"]);

        engine.choose(0).unwrap();
        assert_eq!(
            engine.map_marks().at.as_deref(),
            Some("camp"),
            "a scene without the tag keeps the spot"
        );

        engine.choose(0).unwrap();
        assert_eq!(engine.map_marks().at.as_deref(), Some("shrine"));
        let marked: Vec<String> = engine.map_marks().marked.iter().cloned().collect();
        assert_eq!(marked, ["eyrie"], "unmarking an absent id does nothing");
    }

    #[test]
    fn map_marks_survive_save_and_restore() {
        let mut engine = example_engine(MAP_STORY);
        engine.start().unwrap();
        let snapshot = engine.snapshot().unwrap();
        let saved = engine.map_marks().clone();

        engine.choose(0).unwrap();
        engine.choose(0).unwrap();
        assert_ne!(*engine.map_marks(), saved);

        engine.restore(&snapshot).unwrap();
        assert_eq!(*engine.map_marks(), saved);
    }

    #[test]
    fn a_save_without_map_marks_keeps_its_format_and_loads() {
        let mut engine = example_engine("A scene.\n+ [Go]\n    -> END\n");
        engine.start().unwrap();
        let snapshot = engine.snapshot().unwrap();
        assert!(
            !snapshot.contains("map_marks"),
            "a save without marks has no marks field: {snapshot}"
        );

        engine.state.borrow_mut().map_marks.at = Some("stale".to_string());
        engine.restore(&snapshot).unwrap();
        assert_eq!(*engine.map_marks(), MapMarks::default());
        assert!(engine.choose(0).is_ok());
    }

    #[test]
    fn restore_replaces_pending_triggers() {
        let mut engine = example_engine(PENDING_STORY);
        engine.set_seed(11);
        engine.start().unwrap();
        let snapshot = engine.snapshot().unwrap();

        // A pending list of the engine's own must not survive the restore.
        engine
            .state
            .borrow_mut()
            .pending_triggers
            .push(CombatTrigger {
                name: "stale".to_string(),
                kind: "rounds".to_string(),
                threshold: 3,
                continue_only: false,
            });
        engine.restore(&snapshot).unwrap();
        let names: Vec<String> = engine
            .state
            .borrow()
            .pending_triggers
            .iter()
            .map(|trigger| trigger.name.clone())
            .collect();
        assert_eq!(names, vec!["gate".to_string()]);
    }

    #[test]
    fn flee_and_bribe_bypass_triggers() {
        // The orc allows both escapes, and the rounds trigger would fire
        // after the first round. A deliberate escape wins.
        let mut engine = example_engine(&trigger_story("rounds", 1, false, "orc"));
        engine.set_seed(11);
        engine.start().unwrap();
        let event = engine.choose(3).unwrap();
        let Event::Combat { actions, .. } = &event else {
            panic!("the last round of the flight shows")
        };
        assert!(actions.is_empty(), "the menu closes when the flight ends");
        let joined = resumed_text(engine.choose(0).unwrap());
        assert!(joined.contains("FLED."), "{joined}");
        assert!(joined.contains("trigger \"\""), "{joined}");

        let mut engine = example_engine(&trigger_story("rounds", 1, false, "orc"));
        engine.set_seed(11);
        engine.start().unwrap();
        let event = engine.choose(4).unwrap();
        let Event::Combat { actions, .. } = &event else {
            panic!("the last round of the bribe shows")
        };
        assert!(actions.is_empty(), "the menu closes when the bribe lands");
        let joined = resumed_text(engine.choose(0).unwrap());
        assert!(joined.contains("BRIBED."), "{joined}");
        assert!(joined.contains("trigger \"\""), "{joined}");
    }

    #[test]
    fn a_rejected_action_does_not_fire_a_round_trigger() {
        // The stick is not consumable, so the pick is refused before the
        // round resolves and the trigger stays armed.
        let mut engine = example_engine(&trigger_story("rounds", 1, false, "orc"));
        engine.set_seed(11);
        engine.start().unwrap();
        let error = engine.combat_use_item("stick").unwrap_err();
        assert!(error.to_string().contains("not consumable"), "{error}");

        let event = engine.start().unwrap();
        let Event::Combat { round, .. } = &event else {
            panic!("the fight still runs after the rejected pick")
        };
        assert!(round.is_empty(), "the rejected pick left no round log");

        let (event, steps) = fight_until_story(&mut engine, event.clone(), 0);
        assert_eq!(steps, 1, "the real action fires the trigger once");
        let joined = resumed_text(event);
        assert!(joined.contains("INTERRUPTED gate."), "{joined}");
    }

    #[test]
    fn a_story_without_an_end_stops_with_an_error() {
        for story in [
            "-> spin\n=== spin ===\nAgain.\n-> spin\n",
            "{again()}\n-> END\n=== function again() ===\n~ return again()\n",
        ] {
            let error = example_engine(story).start().unwrap_err();
            assert!(error.to_string().contains("without a choice"), "{error}");
        }
    }
}
