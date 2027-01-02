//! The Rhai scripts behind the extensions.

use super::{Component, ExtensionConfig, ExtensionPage, SavedStates};
use crate::data::GameData;
use crate::engine::EngineError;
use oink_rulebook::{BreakdownEntry, Character, CheckHooks, Dice, Rulebook, SeededDice};
use rhai::{Array, CallFnOptions, Dynamic, EvalAltResult, FuncArgs, Map, Scope, AST};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Counted in script steps and not in time, so a script that is too slow
/// fails at the same point on every device.
const MAX_OPERATIONS: u64 = 500_000;
const MAX_CALL_LEVELS: usize = 32;
/// Rhai picks a lower limit for a debug build, so a script could load in one
/// build and fail in the other.
const MAX_EXPRESSION_DEPTH: usize = 64;
const MAX_TEXT: usize = 16 * 1024;
const MAX_ENTRIES: usize = 2048;
/// The state field that ends an extension the story opened.
const OUTCOME: &str = "outcome";

/// The functions that the engine calls, with their argument counts.
const FUNCTIONS: [(&str, usize); 7] = [
    ("init", 1),
    ("start", 3),
    ("update", 2),
    ("view", 2),
    ("input", 3),
    ("item_active", 3),
    ("check_modifiers", 3),
];

/// Holds the dice of the game while a function that may roll them runs.
type DiceCup = Rc<RefCell<Option<Box<dyn Dice>>>>;

pub(crate) struct Extensions {
    runtime: rhai::Engine,
    cup: DiceCup,
    rulebook: Rc<Rulebook>,
    scripts: Vec<Script>,
}

struct Script {
    config: ExtensionConfig,
    ast: AST,
    functions: BTreeSet<String>,
    state: RefCell<Dynamic>,
}

impl Extensions {
    pub(crate) fn load(data: &GameData, character: &Character) -> Result<Self, EngineError> {
        let cup = DiceCup::default();
        let runtime = runtime(&cup);
        let mut scripts: Vec<Script> = Vec::new();
        for config in &data.config.extensions {
            let fail = |problem: String| failure(&config.id, problem);
            if scripts.iter().any(|script| script.config.id == config.id) {
                return Err(fail("another extension has the same id".into()));
            }
            if config.replaces.is_some()
                && scripts
                    .iter()
                    .any(|script| script.config.replaces == config.replaces)
            {
                return Err(fail("another extension replaces the same page".into()));
            }
            let source = data
                .scripts
                .get(&config.script)
                .ok_or_else(|| fail(format!("the game has no script {}", config.script)))?;
            let ast = runtime
                .compile(source)
                .map_err(|error| fail(error.to_string()))?;
            let functions = functions(&ast).map_err(fail)?;
            if config.replaces.is_some() && !functions.contains("view") {
                return Err(fail("a script that replaces a page needs view()".into()));
            }
            scripts.push(Script {
                config: config.clone(),
                ast,
                functions,
                state: RefCell::new(Dynamic::UNIT),
            });
        }
        let extensions = Self {
            runtime,
            cup,
            rulebook: Rc::clone(&data.rulebook),
            scripts,
        };
        extensions.restore(&SavedStates::new(), character)?;
        Ok(extensions)
    }

    pub(crate) fn hooks(&self) -> Option<&dyn CheckHooks> {
        self.scripts
            .iter()
            .any(|script| script.has("item_active") || script.has("check_modifiers"))
            .then_some(self)
    }

    /// Let every script follow the changes of the character.
    pub(crate) fn update(&self, character: &Character) -> Result<(), EngineError> {
        if !self.scripts.iter().any(|script| script.has("update")) {
            return Ok(());
        }
        let hero = self.hero(character);
        let mut states = Vec::new();
        for script in self.scripts.iter().filter(|script| script.has("update")) {
            let state = self.call(script, "update", (script.state(), hero.clone()))?;
            script.check_state(&state)?;
            states.push((script, state));
        }
        for (script, state) in states {
            *script.state.borrow_mut() = state;
        }
        Ok(())
    }

    pub(crate) fn page(
        &self,
        page: ExtensionPage,
        character: &Character,
    ) -> Result<Option<Component>, EngineError> {
        let Some(script) = self.replacing(page) else {
            return Ok(None);
        };
        self.view(script, self.hero(character)).map(Some)
    }

    pub(crate) fn input(
        &self,
        page: ExtensionPage,
        character: &Character,
        action: &str,
        dice: &mut Box<dyn Dice>,
    ) -> Result<(), EngineError> {
        let script = self
            .replacing(page)
            .ok_or_else(|| EngineError::Story("no extension draws this page".into()))?;
        let state = self.answer(script, self.hero(character), action, dice)?;
        *script.state.borrow_mut() = state;
        Ok(())
    }

    /// Open the extension that the story names.
    pub(crate) fn start(
        &self,
        id: &str,
        argument: &str,
        character: &Character,
        dice: &mut Box<dyn Dice>,
    ) -> Result<(), EngineError> {
        let script = self.playable(id)?;
        let mut before = script.state();
        if let Some(mut fields) = before.write_lock::<Map>() {
            fields.remove(OUTCOME);
        }
        let arguments = (before, self.hero(character), argument.to_string());
        let state = self.call_with_dice(script, "start", arguments, dice)?;
        script.check_state(&state)?;
        if script.outcome(&state)?.is_some() {
            return Err(script.failure("start() set an outcome before the reader could play"));
        }
        *script.state.borrow_mut() = state;
        Ok(())
    }

    /// The page of the extension that the story opened.
    pub(crate) fn playing(
        &self,
        id: &str,
        character: &Character,
    ) -> Result<Component, EngineError> {
        let script = self.playable(id)?;
        let page = self.view(script, self.hero(character))?;
        if page.actions().is_empty() {
            return Err(script.failure("the page offers no action, so the reader is stuck"));
        }
        Ok(page)
    }

    /// Send one action to the extension that the story opened. Returns the
    /// outcome when the action ends it. A failure leaves the state as it was.
    pub(crate) fn play(
        &self,
        id: &str,
        character: &Character,
        action: &str,
        dice: &mut Box<dyn Dice>,
    ) -> Result<Option<String>, EngineError> {
        let script = self.playable(id)?;
        let state = self.answer(script, self.hero(character), action, dice)?;
        let outcome = script.outcome(&state)?;
        let before = script.state.replace(state);
        if outcome.is_none() {
            if let Err(error) = self.playing(id, character) {
                *script.state.borrow_mut() = before;
                return Err(error);
            }
        }
        Ok(outcome)
    }

    fn playable(&self, id: &str) -> Result<&Script, EngineError> {
        let script = self
            .scripts
            .iter()
            .find(|script| script.config.id == id)
            .ok_or_else(|| EngineError::Story(format!("unknown extension `{id}`")))?;
        if script.config.replaces.is_some() {
            return Err(script.failure("it replaces a page, so the story cannot open it"));
        }
        for function in ["start", "view", "input"] {
            if !script.has(function) {
                return Err(
                    script.failure(format!("a script that the story opens needs {function}()"))
                );
            }
        }
        Ok(script)
    }

    /// The state after one action, which the page must offer.
    fn answer(
        &self,
        script: &Script,
        hero: Dynamic,
        action: &str,
        dice: &mut Box<dyn Dice>,
    ) -> Result<Dynamic, EngineError> {
        if !self.view(script, hero.clone())?.actions().contains(&action) {
            return Err(script.failure(format!("the page does not offer the action `{action}`")));
        }
        if !script.has("input") {
            return Err(script.failure("the script has actions but no input()"));
        }
        let arguments = (script.state(), hero, action.to_string());
        let state = self.call_with_dice(script, "input", arguments, dice)?;
        script.check_state(&state)?;
        Ok(state)
    }

    fn call_with_dice(
        &self,
        script: &Script,
        function: &str,
        arguments: impl FuncArgs,
        dice: &mut Box<dyn Dice>,
    ) -> Result<Dynamic, EngineError> {
        let lent = std::mem::replace(dice, Box::new(SeededDice::new(0)));
        *self.cup.borrow_mut() = Some(lent);
        let answer = self.call(script, function, arguments);
        if let Some(returned) = self.cup.borrow_mut().take() {
            *dice = returned;
        }
        answer
    }

    pub(crate) fn save(&self) -> SavedStates {
        self.scripts
            .iter()
            .filter_map(|script| {
                let state = to_json(&script.state.borrow()).ok()?;
                Some((script.config.id.clone(), state))
            })
            .collect()
    }

    /// Take the saved states. A script without one starts from `init`.
    pub(crate) fn restore(
        &self,
        saved: &SavedStates,
        character: &Character,
    ) -> Result<(), EngineError> {
        let mut states = Vec::new();
        for script in &self.scripts {
            let state = match saved.get(&script.config.id) {
                Some(state) => to_dynamic(state),
                None if script.has("init") => self.call(script, "init", (self.hero(character),))?,
                None => Map::new().into(),
            };
            script.check_state(&state)?;
            states.push(state);
        }
        for (script, state) in self.scripts.iter().zip(states) {
            *script.state.borrow_mut() = state;
        }
        Ok(())
    }

    fn replacing(&self, page: ExtensionPage) -> Option<&Script> {
        self.scripts
            .iter()
            .find(|script| script.config.replaces == Some(page))
    }

    fn view(&self, script: &Script, hero: Dynamic) -> Result<Component, EngineError> {
        let tree = self.call(script, "view", (script.state(), hero))?;
        let mut page: Component = to_json(&tree)
            .and_then(|tree| serde_json::from_value(tree).map_err(|error| error.to_string()))
            .map_err(|error| script.failure(format!("view() returned a wrong page: {error}")))?;
        page.validate().map_err(|error| script.failure(error))?;
        page.drop_covered_pieces();
        Ok(page)
    }

    fn call(
        &self,
        script: &Script,
        function: &str,
        arguments: impl FuncArgs,
    ) -> Result<Dynamic, EngineError> {
        // The statements outside the functions never run, so a script has no
        // hidden state beside the value that the engine saves.
        let options = CallFnOptions::new().eval_ast(false);
        self.runtime
            .call_fn_with_options(options, &mut Scope::new(), &script.ast, function, arguments)
            .map_err(|error| script.failure(format!("{function}() failed: {error}")))
    }

    /// The read-only view of the character that every function receives.
    fn hero(&self, character: &Character) -> Dynamic {
        let rulebook = &self.rulebook;
        let items: Vec<Value> = character
            .item_stacks()
            .map(|(id, count)| match rulebook.items.get(id) {
                Some(item) => json!({
                    "id": id,
                    "count": count,
                    "name": item.name,
                    "description": item.description.as_deref().unwrap_or_default(),
                    "image": item.image.as_deref().unwrap_or_default(),
                    "weight": item.weight,
                    "tags": item.tags,
                    "consumable": item.consumable,
                    "damage": item.effects.damage,
                    "modifiers": {
                        "characteristics": item.modifiers.characteristics,
                        "abilities": item.modifiers.abilities,
                        "tags": item.modifiers.tags,
                    },
                    "data": item.data,
                }),
                None => json!({ "id": id, "count": count, "name": id, "data": {} }),
            })
            .collect();
        let characteristics: BTreeMap<&String, i32> = rulebook
            .characteristics
            .keys()
            .filter_map(|id| Some((id, character.characteristic(id)?)))
            .collect();
        let abilities: BTreeMap<&String, i32> = character
            .ability_ids()
            .map(|id| (id, character.ability_level(id)))
            .collect();
        let resources: BTreeMap<&String, Value> = rulebook
            .resources
            .keys()
            .filter_map(|id| {
                let value = character.resource(id)?;
                let max = character.resource_max(rulebook, id).unwrap_or(value);
                Some((id, json!({ "value": value, "max": max })))
            })
            .collect();
        to_dynamic(&json!({
            "items": items,
            "characteristics": characteristics,
            "abilities": abilities,
            "resources": resources,
            "perks": character.perk_ids().collect::<Vec<_>>(),
            "conditions": character.condition_ids().collect::<Vec<_>>(),
            "level": character.level(),
        }))
    }
}

impl CheckHooks for Extensions {
    fn inactive_items(&self, character: &Character) -> Result<BTreeSet<String>, String> {
        let mut inactive = BTreeSet::new();
        let asked: Vec<&Script> = self
            .scripts
            .iter()
            .filter(|script| script.has("item_active"))
            .collect();
        if asked.is_empty() {
            return Ok(inactive);
        }
        let hero = self.hero(character);
        for script in asked {
            for id in character.item_ids() {
                let arguments = (script.state(), hero.clone(), id.clone());
                let active = self
                    .call(script, "item_active", arguments)
                    .and_then(|answer| {
                        answer.as_bool().map_err(|kind| {
                            script.failure(format!(
                                "item_active() returned {kind}, not true or false"
                            ))
                        })
                    })
                    .map_err(|error| error.to_string())?;
                if !active {
                    inactive.insert(id.clone());
                }
            }
        }
        Ok(inactive)
    }

    fn modifiers(
        &self,
        character: &Character,
        ability: &str,
        tags: &BTreeSet<String>,
    ) -> Result<Vec<BreakdownEntry>, String> {
        let mut entries = Vec::new();
        for script in self
            .scripts
            .iter()
            .filter(|script| script.has("check_modifiers"))
        {
            let check = to_dynamic(&json!({ "ability": ability, "tags": tags }));
            let arguments = (script.state(), self.hero(character), check);
            let answer = self
                .call(script, "check_modifiers", arguments)
                .map_err(|error| error.to_string())?;
            entries.extend(modifiers(&answer).map_err(|error| script.failure(error).to_string())?);
        }
        Ok(entries)
    }
}

impl Script {
    fn has(&self, function: &str) -> bool {
        self.functions.contains(function)
    }

    fn state(&self) -> Dynamic {
        self.state.borrow().clone()
    }

    fn outcome(&self, state: &Dynamic) -> Result<Option<String>, EngineError> {
        let Some(outcome) = state
            .as_map_ref()
            .ok()
            .and_then(|fields| fields.get(OUTCOME).cloned())
        else {
            return Ok(None);
        };
        if outcome.is_unit() {
            return Ok(None);
        }
        outcome
            .into_string()
            .map(|outcome| Some(outcome).filter(|outcome| !outcome.is_empty()))
            .map_err(|kind| self.failure(format!("the outcome must be a text, not {kind}")))
    }

    fn check_state(&self, state: &Dynamic) -> Result<(), EngineError> {
        if !state.is_map() {
            return Err(self.failure(format!(
                "the state must be an object map, not {}. End the function with the state",
                state.type_name()
            )));
        }
        to_json(state)
            .map(|_| ())
            .map_err(|error| self.failure(format!("the state cannot be saved: {error}")))
    }

    fn failure(&self, problem: impl std::fmt::Display) -> EngineError {
        failure(&self.config.id, problem)
    }
}

fn failure(id: &str, problem: impl std::fmt::Display) -> EngineError {
    EngineError::Story(format!("extension `{id}`: {problem}"))
}

fn runtime(cup: &DiceCup) -> rhai::Engine {
    let mut runtime = rhai::Engine::new();
    let cup = Rc::clone(cup);
    runtime.register_fn(
        "roll",
        move |sides: i32| -> Result<i32, Box<EvalAltResult>> {
            let sides = u16::try_from(sides)
                .ok()
                .filter(|sides| *sides > 0)
                .ok_or("roll() needs a number of sides from 1 to 65535")?;
            match cup.borrow_mut().as_mut() {
                Some(dice) => Ok(dice.roll(sides).into()),
                None => Err("roll() works only in start() and input()".into()),
            }
        },
    );
    runtime.set_max_operations(MAX_OPERATIONS);
    runtime.set_max_call_levels(MAX_CALL_LEVELS);
    runtime.set_max_expr_depths(MAX_EXPRESSION_DEPTH, MAX_EXPRESSION_DEPTH);
    runtime.set_max_string_size(MAX_TEXT);
    runtime.set_max_array_size(MAX_ENTRIES);
    runtime.set_max_map_size(MAX_ENTRIES);
    runtime.disable_symbol("eval");
    runtime.on_print(|_| {});
    runtime.on_debug(|_, _, _| {});

    runtime.register_fn("heading", |text: &str| {
        part("heading", [("text", text.into())])
    });
    runtime.register_fn("text", |text: &str| part("text", [("text", text.into())]));
    runtime.register_fn("button", |label: &str, action: &str| {
        part(
            "button",
            [("label", label.into()), ("action", action.into())],
        )
    });
    runtime.register_fn("bar", |label: &str, value: i32, max: i32| {
        part(
            "bar",
            [
                ("label", label.into()),
                ("value", value.into()),
                ("max", max.into()),
            ],
        )
    });
    runtime.register_fn("picture", |image: &str, alt: &str| {
        part("picture", [("image", image.into()), ("alt", alt.into())])
    });
    runtime.register_fn("list", |entries: Array| {
        part("list", [("entries", entries.into())])
    });
    runtime.register_fn("row", |children: Array| {
        part("row", [("children", children.into())])
    });
    runtime.register_fn("column", |children: Array| {
        part("column", [("children", children.into())])
    });
    runtime.register_fn("board", |columns: i32, rows: i32, pieces: Array| {
        part(
            "board",
            [
                ("columns", columns.into()),
                ("rows", rows.into()),
                ("pieces", pieces.into()),
            ],
        )
    });
    runtime.register_fn("entry", |label: &str, action: &str| {
        map([("label", label.into()), ("action", action.into())])
    });
    runtime.register_fn(
        "piece",
        |x: i32, y: i32, width: i32, height: i32, label: &str| {
            map([
                ("x", x.into()),
                ("y", y.into()),
                ("width", width.into()),
                ("height", height.into()),
                ("label", label.into()),
            ])
        },
    );
    runtime
}

fn part<const N: usize>(kind: &str, fields: [(&str, Dynamic); N]) -> Map {
    let mut part = map(fields);
    part.insert("type".into(), kind.into());
    part
}

fn map<const N: usize>(fields: [(&str, Dynamic); N]) -> Map {
    fields
        .into_iter()
        .map(|(name, value)| (name.into(), value))
        .collect()
}

fn functions(ast: &AST) -> Result<BTreeSet<String>, String> {
    let mut found = BTreeSet::new();
    for function in ast.iter_functions() {
        let Some((name, count)) = FUNCTIONS.iter().find(|(name, _)| *name == function.name) else {
            continue;
        };
        if function.params.len() != *count {
            return Err(format!(
                "{name}() takes {count} arguments, not {}",
                function.params.len()
            ));
        }
        found.insert((*name).to_string());
    }
    Ok(found)
}

fn modifiers(answer: &Dynamic) -> Result<Vec<BreakdownEntry>, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Modifier {
        source: String,
        value: i32,
    }
    let wrong = |error: String| format!("check_modifiers() returned a wrong list: {error}");
    let entries: Vec<Modifier> = to_json(answer)
        .and_then(|list| serde_json::from_value(list).map_err(|error| error.to_string()))
        .map_err(wrong)?;
    Ok(entries
        .into_iter()
        .map(|Modifier { source, value }| BreakdownEntry { source, value })
        .collect())
}

fn to_dynamic(value: &Value) -> Dynamic {
    match value {
        Value::Null => Dynamic::UNIT,
        Value::Bool(value) => (*value).into(),
        Value::Number(number) => number
            .as_i64()
            .and_then(|number| i32::try_from(number).ok())
            .map_or_else(|| number.to_string().into(), Dynamic::from),
        Value::String(text) => text.as_str().into(),
        Value::Array(items) => items.iter().map(to_dynamic).collect::<Array>().into(),
        Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| (name.as_str().into(), to_dynamic(value)))
            .collect::<Map>()
            .into(),
    }
}

fn to_json(value: &Dynamic) -> Result<Value, String> {
    if value.is_unit() {
        return Ok(Value::Null);
    }
    if let Ok(value) = value.as_bool() {
        return Ok(value.into());
    }
    if let Ok(value) = value.as_int() {
        return Ok(value.into());
    }
    if let Ok(character) = value.as_char() {
        return Ok(character.to_string().into());
    }
    if let Ok(text) = value.as_immutable_string_ref() {
        return Ok(text.as_str().into());
    }
    if let Ok(items) = value.as_array_ref() {
        return items.iter().map(to_json).collect();
    }
    if let Ok(fields) = value.as_map_ref() {
        return fields
            .iter()
            .map(|(name, value)| Ok((name.to_string(), to_json(value)?)))
            .collect::<Result<serde_json::Map<_, _>, String>>()
            .map(Value::Object);
    }
    Err(format!("a value of type {} is not data", value.type_name()))
}
