//! Extensions, through the public engine API.
#![cfg(feature = "extensions")]

use std::collections::BTreeMap;

use oink_core::data::GameData;
use oink_core::{Component, Engine, EngineError, ExtensionPage};

const RULEBOOK: &str = r#"
dice:
  default: standard
  profiles:
    standard:
      notation: "2d6"
      direction: over
      degrees: none
      passive: 6
      outcomes: [{ margin_at_least: 0, outcome: success }, { outcome: failure }]
characteristics:
  body: { name: Body, min: 1, max: 10, default: 5 }
abilities:
  might: { name: Might, characteristic: body }
items:
  sword: { name: Sword, modifiers: { abilities: { might: 3 } }, effects: { damage: 2 }, data: { slot: hand } }
  rope: { name: Rope, modifiers: { abilities: { might: 1 } } }
starting_character:
  inventory: [sword, rope]
"#;

const STORY: &str = r#"
EXTERNAL check_breakdown(ability, tags, modifier)
EXTERNAL add_item(id)
-> room
=== room ===
Sum {check_breakdown("might", "", 0)}.
+ [Look]
    -> room
+ [Take]
    ~ add_item("rope")
    -> room
"#;

const SCRIPT: &str = r#"
fn init(hero) { #{ worn: false, seen: 0 } }
fn update(state, hero) {
    state.seen = 0;
    for item in hero.items { state.seen += item.count; }
    state
}
fn view(state, hero) {
    column([text("Seen " + state.seen), button("Sword", "wear")])
}
fn input(state, hero, action) { state.worn = !state.worn; state }
fn item_active(state, hero, id) { id != "sword" || state.worn }
fn check_modifiers(state, hero, check) {
    if state.worn { [#{ source: "stance", value: 1 }] } else { [] }
}
"#;

fn engine(script: &str) -> Result<Engine, EngineError> {
    let config = "title: T\nextensions: [{ id: gear, script: gear.rhai, replaces: inventory }]";
    let data = GameData::from_yaml(config, RULEBOOK)
        .unwrap()
        .with_scripts(BTreeMap::from([("gear.rhai".into(), script.into())]));
    Engine::new(STORY, data)
}

fn text(event: oink_core::Event) -> String {
    match event {
        oink_core::Event::Scene { text, .. } => text.join(" "),
        other => panic!("expected a scene, got {other:?}"),
    }
}

fn first_line(engine: &Engine) -> String {
    match engine.extension_page(ExtensionPage::Inventory).unwrap() {
        Some(Component::Column { children }) => match &children[0] {
            Component::Text { text, .. } => text.clone(),
            other => panic!("expected text, got {other:?}"),
        },
        other => panic!("expected a column, got {other:?}"),
    }
}

/// The message of a script that loads and then draws its page.
fn refused(script: &str) -> String {
    match engine(script) {
        Err(error) => error.to_string(),
        Ok(engine) => engine
            .extension_page(ExtensionPage::Inventory)
            .unwrap_err()
            .to_string(),
    }
}

#[test]
fn an_item_counts_only_while_the_script_says_so() {
    let mut engine = engine(SCRIPT).unwrap();
    let packed = text(engine.start().unwrap());
    assert_eq!(packed, "Sum item rope (might) +1 = +1.");

    engine
        .extension_input(ExtensionPage::Inventory, "wear")
        .unwrap();
    let worn = text(engine.choose(0).unwrap());
    assert!(worn.contains("item sword (might) +3"), "{worn}");
    assert!(worn.contains("stance +1 = +5"), "{worn}");
}

#[test]
fn the_script_follows_the_inventory() {
    let mut engine = engine(SCRIPT).unwrap();
    engine.start().unwrap();
    assert_eq!(first_line(&engine), "Seen 2");
    engine.choose(1).unwrap();
    assert_eq!(first_line(&engine), "Seen 3");
}

#[test]
fn a_save_keeps_the_state_of_the_script() {
    let mut played = engine(SCRIPT).unwrap();
    played.start().unwrap();
    played
        .extension_input(ExtensionPage::Inventory, "wear")
        .unwrap();
    let save = played.snapshot().unwrap();

    let mut loaded = engine(SCRIPT).unwrap();
    loaded.restore(&save).unwrap();
    let worn = text(loaded.choose(0).unwrap());
    assert!(worn.contains("sword"), "{worn}");
}

#[test]
fn an_action_that_the_page_does_not_offer_is_refused() {
    let mut engine = engine(SCRIPT).unwrap();
    let error = engine
        .extension_input(ExtensionPage::Inventory, "cheat")
        .unwrap_err();
    assert!(error.to_string().contains("cheat"), "{error}");
}

#[test]
fn a_wrong_script_reports_its_id_and_its_problem() {
    for (script, problem) in [
        ("fn view(state, hero) { ", "extension `gear`"),
        ("fn view(state) { text(\"\") }", "view() takes 2 arguments"),
        ("fn init(hero) { #{} }", "needs view()"),
        (
            "fn init(hero) { 1 } fn view(s, h) { text(\"\") }",
            "object map",
        ),
        ("fn view(s, h) { loop {} }", "Too many operations"),
        (
            "fn view(s, h) { let t = text(\"\"); t.colour = 1; t }",
            "unknown field `colour`",
        ),
        (
            "fn view(s, h) { board(2, 2, [piece(1, 0, 2, 1, \"Axe\")]) }",
            "does not fit",
        ),
        ("fn view(s, h) { open_file(\"/etc/passwd\") }", "open_file"),
        ("fn view(s, h) { eval(\"1\") }", "eval"),
    ] {
        let message = refused(script);
        assert!(message.contains(problem), "{script}: {message}");
    }
}

#[test]
fn a_game_without_its_script_does_not_load() {
    let config = "title: T\nextensions: [{ id: gear, script: gear.rhai }]";
    let data = GameData::from_yaml(config, RULEBOOK).unwrap();
    let error = Engine::new(STORY, data).err().unwrap();
    assert!(error.to_string().contains("gear.rhai"), "{error}");
}
