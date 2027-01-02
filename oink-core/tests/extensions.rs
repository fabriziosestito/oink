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

const GAME_STORY: &str = r#"
EXTERNAL start_extension(id, argument)
EXTERNAL extension_outcome()
-> table
=== table ===
A table. Before: "{extension_outcome()}".
~ start_extension("cards", "3")
+ [Play]
    It ends: {extension_outcome()}.
    + + [Again]
        -> table
"#;

const GAME: &str = r#"
fn start(state, hero, argument) { #{ left: parse_int(argument), rolls: [] } }
fn view(state, hero) {
    column([
        text("Left " + state.left),
        text("Rolls " + state.rolls),
        board(9, 3, [piece(0, 0, 2, 3, "Ace")]),
        button("Roll", "roll"),
        button("Stop", "stop"),
    ])
}
fn input(state, hero, action) {
    if action == "stop" {
        state.outcome = "stopped";
    } else {
        state.rolls.push(roll(1000));
        state.left -= 1;
        if state.left == 0 { state.outcome = "played"; }
    }
    state
}
"#;

fn game(script: &str) -> Engine {
    game_from(GAME_STORY, script, "")
}

fn game_from(story: &str, script: &str, options: &str) -> Engine {
    let config = format!("title: T\nextensions: [{{ id: cards, script: cards.rhai, {options} }}]");
    let data = GameData::from_yaml(&config, RULEBOOK)
        .unwrap()
        .with_scripts(BTreeMap::from([("cards.rhai".into(), script.into())]));
    let mut engine = Engine::new(story, data).unwrap();
    engine.set_seed(5);
    engine
}

fn page_lines(event: &oink_core::Event) -> Vec<String> {
    match event {
        oink_core::Event::Extension { page, .. } => page.lines(),
        other => panic!("expected the extension, got {other:?}"),
    }
}

#[test]
fn the_story_waits_for_the_extension_and_reads_its_outcome() {
    let mut engine = game(GAME);
    let opened = engine.start().unwrap();
    let oink_core::Event::Extension { text: prose, page } = &opened else {
        panic!("expected the extension")
    };
    assert_eq!(prose, &["A table. Before: \"\"."]);
    assert_eq!(page.lines(), ["Left 3", "Rolls []", "Ace"]);
    assert_eq!(page.actions(), ["roll", "stop"]);

    engine.play_extension("roll").unwrap();
    // A player without a page picks the same action by its number.
    let second = engine.choose(0).unwrap();
    assert_eq!(page_lines(&second)[0], "Left 1");
    assert_eq!(
        text(engine.play_extension("roll").unwrap()),
        "It ends: played."
    );

    // The next round starts clean.
    let again = engine.choose(0).unwrap();
    assert_eq!(page_lines(&again)[0], "Left 3");
    assert_eq!(
        text(engine.play_extension("stop").unwrap()),
        "It ends: stopped."
    );
    assert!(engine.play_extension("stop").is_err(), "nothing is running");
}

#[test]
fn a_save_inside_an_extension_continues_the_same_dice() {
    let mut played = game(GAME);
    played.start().unwrap();
    played.play_extension("roll").unwrap();
    let save = played.snapshot().unwrap();

    let mut loaded = game(GAME);
    loaded.set_seed(99);
    let restored = loaded.restore(&save).unwrap();
    assert_eq!(page_lines(&restored)[0], "Left 2");
    let (here, there) = (
        played.play_extension("roll").unwrap(),
        loaded.play_extension("roll").unwrap(),
    );
    assert_eq!(page_lines(&here), page_lines(&there));
    assert_ne!(page_lines(&here)[1], page_lines(&restored)[1]);
}

#[test]
fn a_failed_action_leaves_the_extension_where_it_was() {
    let broken = GAME.replace(
        "state.left -= 1;",
        "state.left -= 1; if state.left == 1 { state.left = (); }",
    );
    let broken = broken.replace("+ state.left)", "+ (state.left + 0))");
    let mut engine = game(&broken);
    engine.start().unwrap();
    engine.play_extension("roll").unwrap();
    assert!(engine.play_extension("roll").is_err());
    let event = engine.start().unwrap();
    assert_eq!(page_lines(&event)[0], "Left 2");
    engine.play_extension("stop").unwrap();
}

#[test]
fn a_wrong_story_extension_reports_its_problem() {
    for (script, options, problem) in [
        (
            GAME.replace("    column(", "    roll(6); column("),
            "",
            "only in start() and input()",
        ),
        (GAME.replace("fn start", "fn begin"), "", "needs start()"),
        (GAME.to_string(), "replaces: inventory", "replaces a page"),
        (
            GAME.replace("rolls: []", "rolls: [], outcome: \"won\""),
            "",
            "before the reader could play",
        ),
        (
            "fn start(s, h, a) { #{} } fn view(s, h) { text(\"\") } fn input(s, h, a) { s }".into(),
            "",
            "offers no action",
        ),
        (
            GAME.replace("rolls: [] }", "rolls: [roll(0)] }"),
            "",
            "number of sides",
        ),
    ] {
        let error = game_from(GAME_STORY, &script, options)
            .start()
            .unwrap_err()
            .to_string();
        assert!(error.contains(problem), "{problem}: {error}");
    }

    let story = GAME_STORY.replace("\"cards\"", "\"dominoes\"");
    let error = game_from(&story, GAME, "").start().unwrap_err().to_string();
    assert!(error.contains("unknown extension `dominoes`"), "{error}");
}
