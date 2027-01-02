//! Extensions, through the public engine API.
#![cfg(feature = "extensions")]

use std::collections::BTreeMap;

use oink_core::data::GameData;
use oink_core::{Component, Engine, EngineError, PageMap, PageSpot};

#[global_allocator]
static MEMORY: oink_core::memory::Counted = oink_core::memory::Counted;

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
  tonic: { name: Tonic, consumable: true, effects: { resources: { health: 4 } } }
resources:
  health: { name: Health, max: 10, start: 10 }
enemies:
  wolf: { name: Wolf, hp: 5, attack: { ability: might, level: 2 }, defense: 8, damage: 3 }
combat: { hp_resource: health, attack_ability: might, player_defense: 9 }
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
    let config = "title: T\nextensions: [{ id: gear, script: gear.rhai}]";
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
    match engine.extension_page("gear", None).unwrap() {
        Component::Column { children } => match &children[0] {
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
        Ok(engine) => engine.extension_page("gear", None).unwrap_err().to_string(),
    }
}

#[test]
fn an_item_counts_only_while_the_script_says_so() {
    let mut engine = engine(SCRIPT).unwrap();
    let packed = text(engine.start().unwrap());
    assert_eq!(packed, "Sum item rope (might) +1 = +1.");

    engine.extension_input("gear", None, "wear").unwrap();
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
    played.extension_input("gear", None, "wear").unwrap();
    let save = played.snapshot().unwrap();

    let mut loaded = engine(SCRIPT).unwrap();
    loaded.restore(&save).unwrap();
    let worn = text(loaded.choose(0).unwrap());
    assert!(worn.contains("sword"), "{worn}");
}

#[test]
fn an_action_that_the_page_does_not_offer_is_refused() {
    let mut engine = engine(SCRIPT).unwrap();
    let error = engine.extension_input("gear", None, "cheat").unwrap_err();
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
        ("fn view(s, h) { loop {} }", "view() takes too many steps"),
        (
            "fn view(s, h) { let f = Fn(\"a\"); f.curry(1) }",
            "property",
        ),
        (
            "fn view(s, h) { let n = 1; text(\"\" + [1].map(|i| i + n)) }",
            "Variable not found: n",
        ),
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
    game_from(GAME_STORY, script)
}

fn game_from(story: &str, script: &str) -> Engine {
    let config = "title: T\nextensions: [{ id: cards, script: cards.rhai }]";
    let data = GameData::from_yaml(config, RULEBOOK)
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
    for (script, problem) in [
        (
            GAME.replace("    column(", "    roll(6); column("),
            "only in start() and input()",
        ),
        (GAME.replace("fn start", "fn begin"), "needs start()"),
        (
            GAME.replace("rolls: []", "rolls: [], outcome: \"won\""),
            "before the reader could play",
        ),
        (
            "fn start(s, h, a) { #{} } fn view(s, h) { text(\"\") } fn input(s, h, a) { s }".into(),
            "offers no action",
        ),
        (
            GAME.replace("rolls: [] }", "rolls: [roll(0)] }"),
            "number of sides",
        ),
    ] {
        let error = game_from(GAME_STORY, &script)
            .start()
            .unwrap_err()
            .to_string();
        assert!(error.contains(problem), "{problem}: {error}");
    }

    let story = GAME_STORY.replace("\"cards\"", "\"dominoes\"");
    let error = game_from(&story, GAME).start().unwrap_err().to_string();
    assert!(error.contains("unknown extension `dominoes`"), "{error}");
}

const HERO_GAME: &str = r#"
fn start(state, hero, argument) { #{ said: "" } }
fn view(state, hero) {
    let parts = [text(state.said), text("Health " + hero.resources.health.value)];
    for action in ["hit", "pay", "heal", "find", "drop", "drink", "check", "wolf", "fail", "end"] {
        parts.push(button(action, action));
    }
    column(parts)
}
fn input(state, hero, action) {
    state.said = "" + switch action {
        "hit" => damage_resource("health", 7),
        "pay" => spend_resource("health", 5),
        "heal" => restore_resource("health", 2),
        "find" => add_item("tonic"),
        "drop" => remove_item("rope"),
        "drink" => use_item("tonic"),
        "check" => { let c = roll_check("might", 9, "", 1); c.breakdown + " " + c.success + " " + c.dice.len() },
        "wolf" => enemy("wolf").name + enemy("wolf").attack.level,
        "fail" => { damage_resource("health", 1); add_item("moon") },
        "end" => { state.outcome = "over"; "" },
    };
    state
}
"#;

#[test]
fn a_script_changes_the_character_under_the_rules() {
    let mut engine = game(HERO_GAME);
    engine.start().unwrap();
    let mut said = |action: &str| page_lines(&engine.play_extension(action).unwrap());
    assert_eq!(said("hit"), ["3", "Health 3"]);
    assert_eq!(said("pay"), ["false", "Health 3"]);
    assert_eq!(said("hit"), ["0", "Health 0"]);
    assert_eq!(said("heal"), ["2", "Health 2"]);
    assert_eq!(said("drink"), ["false", "Health 2"]);
    said("find");
    assert_eq!(said("drink"), ["true", "Health 6"]);
    assert_eq!(said("wolf")[0], "Wolf2");
    said("drop");
    assert!(!engine.character().has_item("rope"));
    assert!(!engine.character().has_item("tonic"));
    let changes: Vec<String> = engine
        .take_changes()
        .iter()
        .map(|c| c.to_string())
        .collect();
    assert_eq!(
        changes,
        [
            "resource health: 10 -> 3",
            "resource health: 3 -> 0",
            "resource health: 0 -> 2",
            "item added: tonic",
            "resource health: 2 -> 6",
            "item removed: tonic",
            "item removed: rope",
        ]
    );
}

#[test]
fn a_failed_action_changes_nothing() {
    let mut engine = game(HERO_GAME);
    engine.start().unwrap();
    let error = engine.play_extension("fail").unwrap_err().to_string();
    assert!(error.contains("unknown item `moon`"), "{error}");
    assert_eq!(engine.character().resource("health"), Some(10));
    assert!(engine.take_changes().is_empty());
    engine.play_extension("hit").unwrap();
}

#[test]
fn a_check_of_a_script_uses_the_rules_of_the_scripts() {
    let hooks = "fn item_active(s, h, id) { id != \"rope\" }
        fn check_modifiers(s, h, c) { [#{ source: \"song\", value: 2 }] }";
    let mut engine = game(&format!("{HERO_GAME}{hooks}"));
    engine.start().unwrap();
    let lines = page_lines(&engine.play_extension("check").unwrap());
    assert!(lines[0].contains("item sword (might) +3"), "{lines:?}");
    assert!(lines[0].contains("song +2"), "{lines:?}");
    assert!(!lines[0].contains("rope"), "{lines:?}");
    assert!(lines[0].ends_with(" 2"), "{lines:?}");
}

#[test]
fn a_hook_cannot_roll_or_change_the_character() {
    for (call, name) in [
        ("roll(6)", "roll"),
        ("damage_resource(\"health\", 1)", "damage_resource"),
    ] {
        let hook = format!("fn check_modifiers(s, h, c) {{ {call}; [] }}");
        let mut engine = game(&format!("{HERO_GAME}{hook}"));
        engine.start().unwrap();
        let error = engine.play_extension("check").unwrap_err().to_string();
        assert!(
            error.contains(&format!("{name}() works only in")),
            "{error}"
        );
        engine.play_extension("hit").unwrap();
    }
}

const PAGE: &str = r#"
fn view(state, hero) { column([text("Busy " + hero.busy), button("Hit", "hit")]) }
fn input(state, hero, action) { damage_resource("health", 1); state }
"#;

#[test]
fn a_page_changes_the_character_only_while_the_story_waits_for_a_choice() {
    let story = r#"
EXTERNAL start_combat(enemy)
-> room
=== room ===
Room.
+ [Fight]
    -> den
+ [Leave]
    -> END
=== den ===
Den.
~ start_combat("wolf")
+ [On]
    -> END
"#;
    let open = || {
        let config = "title: T\nextensions: [{ id: gear, script: gear.rhai}]";
        let data = GameData::from_yaml(config, RULEBOOK)
            .unwrap()
            .with_scripts(BTreeMap::from([("gear.rhai".into(), PAGE.into())]));
        let mut engine = Engine::new(story, data).unwrap();
        engine.start().unwrap();
        engine
    };
    for next in [0, 1] {
        let mut engine = open();
        assert_eq!(first_line(&engine), "Busy false");
        engine.extension_input("gear", None, "hit").unwrap();
        assert_eq!(engine.character().resource("health"), Some(9));

        engine.choose(next).unwrap();
        assert_eq!(first_line(&engine), "Busy true");
        let error = engine
            .extension_input("gear", None, "hit")
            .unwrap_err()
            .to_string();
        assert!(error.contains("hero.busy"), "{error}");
        assert_eq!(engine.character().resource("health"), Some(9));
    }
}

#[test]
fn a_script_builds_the_character_from_points() {
    let script = r#"
fn start(state, hero, argument) { reset_character(); #{ said: "" } }
fn view(state, hero) {
    let parts = [text(state.said + " might " + hero.abilities.might + ", left " + hero.points.ability)];
    for action in ["spend", "preset", "wrong", "names", "kind"] { parts.push(button(action, action)); }
    column(parts)
}
fn input(state, hero, action) {
    state.said = "" + switch action {
        "spend" => spend_point("ability", "might"),
        "preset" => apply_preset("strong"),
        "wrong" => apply_preset("weak"),
        "names" => definitions("ability")[0].name + " " + definitions("characteristic")[0].max + " " + definitions("preset")[0].name,
        "kind" => definitions("moon"),
    };
    state
}
"#;
    let rules = format!(
        "{RULEBOOK}character_creation:\n  base: {{ abilities: {{ might: 1 }} }}\n  pools: {{ ability_points: 1 }}\n  presets: {{ strong: {{ name: Strong, abilities: {{ might: 4 }} }} }}\n"
    );
    let data = GameData::from_yaml(
        "title: T\nextensions: [{ id: cards, script: cards.rhai }]",
        &rules,
    )
    .unwrap()
    .with_scripts(BTreeMap::from([("cards.rhai".into(), script.into())]));
    let mut engine = Engine::new(GAME_STORY, data).unwrap();
    assert_eq!(page_lines(&engine.start().unwrap()), [" might 1, left 1"]);
    assert!(!engine.character().has_item("sword"));
    let mut said = |action: &str| page_lines(&engine.play_extension(action).unwrap()).remove(0);
    assert_eq!(said("spend"), "true might 2, left 0");
    assert_eq!(said("spend"), "false might 2, left 0");
    assert_eq!(said("wrong"), "false might 2, left 0");
    assert_eq!(said("preset"), "true might 4, left 0");
    assert!(said("names").starts_with("Might 10 Strong"));
    let error = engine.play_extension("kind").unwrap_err().to_string();
    assert!(error.contains("not `moon`"), "{error}");
}

#[test]
fn a_page_shows_the_map_that_the_player_gives() {
    let script = r#"
fn view(state, hero) {
    if hero.map == () { return column([text("No map")]); }
    let spot = hero.map.marked[0];
    column([text(hero.map.label + ": " + hero.map.here.label + ", " + spot.id + " at " + spot.x)])
}
"#;
    let mut engine = engine(script).unwrap();
    engine.start().unwrap();
    assert_eq!(first_line(&engine), "No map");

    let spot = |id: &str, label: &str| PageSpot {
        id: id.into(),
        label: label.into(),
        x: Some(40),
        y: Some(60),
    };
    let map = PageMap {
        id: "ravine".into(),
        label: "Ravine".into(),
        image: String::new(),
        here: Some(spot("bridge", "The bridge")),
        marked: vec![spot("cave", "A cave")],
    };
    let page = engine.extension_page("gear", Some(&map)).unwrap();
    assert_eq!(page.lines(), ["Ravine: The bridge, cave at 40"]);
}

#[test]
fn one_script_can_be_a_page_and_a_game_of_the_story() {
    let mut engine = game(GAME);
    engine.start().unwrap();
    assert!(engine.extension_page("cards", None).is_ok());
    let error = engine.extension_input("cards", None, "roll").unwrap_err();
    assert!(error.to_string().contains("open"), "{error}");
    engine.play_extension("roll").unwrap();

    engine.play_extension("stop").unwrap();
    engine.extension_input("cards", None, "stop").unwrap();
    let save = engine.snapshot().unwrap();
    assert!(!save.contains("\"outcome\":"), "{save}");
}

#[test]
fn a_script_that_fails_to_start_leaves_the_story_at_the_choice() {
    let story = r#"
EXTERNAL start_extension(id, argument)
EXTERNAL add_item(id)
Hall.
+ [Play]
    ~ add_item("tonic")
    ~ start_extension("gear", "")
    + + [On]
    - - Done.
    -> END
+ [Leave]
    Outside.
    -> END
"#;
    let script =
        "fn start(s, h, a) { throw \"torn\" } fn view(s, h) { text(\"\") } fn input(s, h, a) { s }";
    let config = "title: T\nextensions: [{ id: gear, script: gear.rhai}]";
    let data = GameData::from_yaml(config, RULEBOOK)
        .unwrap()
        .with_scripts(BTreeMap::from([("gear.rhai".into(), script.into())]));
    let mut engine = Engine::new(story, data).unwrap();
    let hall = format!("{:?}", engine.start().unwrap());
    for _ in 0..2 {
        let error = engine.choose(0).unwrap_err().to_string();
        assert!(error.contains("torn"), "{error}");
        assert_eq!(format!("{:?}", engine.last_event().unwrap()), hall);
        assert_eq!(engine.character().item_count("tonic"), 0);
        assert!(engine.take_changes().is_empty());
    }
    let outside = format!("{:?}", engine.choose(1).unwrap());
    assert!(outside.contains("Outside."), "{outside}");
}

/// Runs a page of one script, with one button, until `input` returns.
fn press(script: &str) -> Result<(), EngineError> {
    let page = format!("fn view(s, h) {{ button(\"Go\", \"go\") }}\n{script}");
    let mut engine = engine(&page)?;
    engine.start()?;
    engine.extension_input("gear", None, "go")?;
    let save = engine.snapshot()?;
    engine.restore(&save).map(|_| ())
}

#[test]
fn a_hostile_script_fails_and_does_not_take_the_player_with_it() {
    let long = format!("fn init(h) {{ #{{}} }} // {}", "x".repeat(70_000));
    let variables: String = (0..200).map(|n| format!("let v{n} = 0;")).collect();
    let many = format!("fn input(s, h, a) {{ {variables} s }}");
    for (script, problem) in [
        (
            "fn input(s, h, a) { let d = []; for i in 0..3000 { d = [take(d)]; } s }",
            "",
        ),
        (
            "fn input(s, h, a) { let d = #{}; for i in 0..40 { d = #{ d: d }; } s.d = d; s }",
            "nests more than",
        ),
        (
            "fn input(s, h, a) { let d = []; d.pad(2000, 7); loop { let c = d; c.sort(); } }",
            "too many steps",
        ),
        (
            "fn check_modifiers(s, h, c) { for i in 0..50000 {} [] }
             fn input(s, h, a) { loop { roll_check(\"might\", 9, \"\", 0); } }",
            "too many steps",
        ),
        (
            "fn f(n) { f(n + 1) } fn input(s, h, a) { f(0) }",
            "Stack overflow",
        ),
        (many.as_str(), "Too many variables"),
        (long.as_str(), "larger than 64 KB"),
    ] {
        match press(script) {
            Ok(()) => assert!(problem.is_empty(), "{problem} did not stop the script"),
            Err(error) => assert!(error.to_string().contains(problem), "{problem}: {error}"),
        }
    }
}

#[test]
fn the_deepest_calls_fit_a_small_stack() {
    let sum = "(1 + ".repeat(19);
    let close = ")".repeat(19);
    let script = format!(
        "fn f(n) {{ if n == 0 {{ 1 }} else {{ {sum} f(n - 1) {close} }} }}
         fn check_modifiers(s, h, c) {{ f(10); [] }}
         fn g(n) {{ if n == 0 {{ roll_check(\"might\", 9, \"\", 0); 1 }} else {{ {sum} g(n - 1) {close} }} }}
         fn input(s, h, a) {{ g(9); s }}"
    );
    on_a_small_stack(move || press(&script).unwrap());
}

#[test]
fn a_chain_of_maps_fits_a_small_stack() {
    let script = "fn copy(d) { let e = d; 0 }
        fn input(s, h, a) { let d = #{}; for i in 0..5990 { d = #{ d: take(d) }; } copy(d); s }";
    on_a_small_stack(move || {
        let _ = press(script);
    });
}

/// The 3DS has the smallest stack, 4 MB. A debug build needs far more.
fn on_a_small_stack(work: impl FnOnce() + Send + 'static) {
    let megabytes = if cfg!(debug_assertions) { 16 } else { 4 };
    std::thread::Builder::new()
        .stack_size(megabytes * 1024 * 1024)
        .spawn(work)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn a_page_that_a_player_cannot_show_is_refused() {
    let list = |entry: &str| format!("fn view(s, h) {{ list([{entry}]) }}");
    for (script, problem) in [
        (
            "fn view(s, h) { button(\"Go\", \"\") }".to_string(),
            "an action is empty",
        ),
        (list("entry(\"Go\", \"\")"), "an action is empty"),
        (
            "fn view(s, h) { let t = \"\"; t.pad(201, \"x\"); button(t, \"go\") }".into(),
            "more than 200 characters",
        ),
        (
            "fn view(s, h) { let all = []; all.pad(25, text(\"\")); row(all) }".into(),
            "more than 24 children",
        ),
        (
            "fn view(s, h) { let all = []; all.pad(25, board(1, 1, [])); column(all) }".into(),
            "more than 24 boards",
        ),
        (
            "fn view(s, h) { let t = \"\"; t.pad(1100, \"\\n\"); text(t) }".into(),
            "1000 lines",
        ),
        (
            "fn view(s, h) { sleep(1); text(\"\") }".into(),
            "sleep() is not available",
        ),
    ] {
        let error = refused(&script);
        assert!(error.contains(problem), "{problem}: {error}");
    }
    let error = refused("fn view(s, h) { let t = \"\"; t.pad(9000, \"x\"); throw t }");
    assert!(error.chars().count() < 600, "{error}");

    let odd = "fn view(s, h) { column([text(\"a\\tb\\nc\"), button(\"d\\ne\\x00\", \"go\")]) }";
    let page = engine(odd).unwrap().extension_page("gear", None).unwrap();
    assert_eq!(page.lines(), ["a b\nc"]);
    assert_eq!(page.choices()[0].0, "d e ");
}

#[test]
fn a_save_that_does_not_load_leaves_the_game_as_it_was() {
    let script = GAME.replace(
        "fn view(state, hero) {",
        "fn view(state, hero) { if state.left == 3 { throw \"torn\" }",
    );
    let mut first = game(GAME);
    first.start().unwrap();
    let save = first.snapshot().unwrap();
    assert!(save.contains("\"left\":3"), "{save}");

    let story = GAME_STORY.replace("\"3\"", "\"2\"");
    assert_ne!(story, GAME_STORY);
    let mut second = game_from(&story, &script);
    let before = page_lines(&second.start().unwrap());
    let kept = second.snapshot().unwrap();
    assert!(second
        .restore(&save)
        .unwrap_err()
        .to_string()
        .contains("torn"));
    assert_eq!(second.snapshot().unwrap(), kept);
    assert_eq!(page_lines(second.last_event().unwrap()), before);
    second.play_extension("roll").unwrap();
}

#[test]
fn a_script_cannot_hold_much_memory() {
    let copies: String = (0..28).map(|n| format!("let v{n} = m;")).collect();
    let script = format!(
        "fn f(n, m) {{ {copies} if n > 0 {{ f(n - 1, m); }} 0 }}
         fn input(s, h, a) {{
             let m = []; for i in 0..1990 {{ m.push(#{{ a: #{{ b: #{{ c: 0 }} }} }}); }}
             f(9, m); s
         }}"
    );
    let error = press(&script).unwrap_err().to_string();
    assert!(error.contains("too much memory"), "{error}");
}

#[test]
fn many_extensions_share_the_steps_of_one_choice() {
    let config = |count: usize| {
        let entries: Vec<String> = (0..count)
            .map(|n| format!("{{ id: e{n}, script: a.rhai }}"))
            .collect();
        format!("title: T\nextensions: [{}]", entries.join(", "))
    };
    let load = |count: usize, script: &str| {
        let data = GameData::from_yaml(&config(count), RULEBOOK)
            .unwrap()
            .with_scripts(BTreeMap::from([("a.rhai".into(), script.into())]));
        Engine::new(STORY, data)
    };
    let error = load(17, "").err().unwrap().to_string();
    assert!(error.contains("more than 16 extensions"), "{error}");
    let slow = "fn update(s, h) { for i in 0..60000 { } s }";
    assert!(load(1, slow).unwrap().start().is_ok());
    let error = load(16, slow).unwrap().start().unwrap_err().to_string();
    assert!(error.contains("too many steps"), "{error}");
}

#[test]
fn a_backpack_with_long_descriptions_works() {
    let items: String = (0..60)
        .map(|n| {
            format!(
                "  i{n}: {{ name: N{n}, description: \"{}\" }}\n",
                "word ".repeat(60)
            )
        })
        .collect();
    let starting: Vec<String> = (0..60).map(|n| format!("i{n}")).collect();
    let rulebook = format!(
        "items:\n{items}starting_character: {{ inventory: [{}] }}\n",
        starting.join(", ")
    );
    let script =
        "fn update(s, h) { let all = h.items; s.seen = all.filter(|i| i.count > 0).len(); s }
        fn view(s, h) { text(\"\" + s.seen) }";
    let data = GameData::from_yaml(
        "title: T\nextensions: [{ id: gear, script: gear.rhai }]",
        &rulebook,
    )
    .unwrap()
    .with_scripts(BTreeMap::from([("gear.rhai".into(), script.into())]));
    let mut engine = Engine::new("Hello.\n* [Go] -> END\n", data).unwrap();
    engine.start().unwrap();
    let page = engine.extension_page("gear", None).unwrap();
    assert_eq!(page.lines(), ["60"]);
}

#[test]
fn a_first_scene_that_fails_changes_nothing() {
    let script = GAME.replace(
        "fn start(state, hero, argument) {",
        "fn start(state, hero, argument) { damage_resource(\"health\", 1); throw \"no\";",
    );
    let mut engine = game(&script);
    let before = engine.character().resource("health");
    assert!(engine.start().is_err());
    assert_eq!(engine.character().resource("health"), before);
    assert!(engine.start().unwrap_err().to_string().contains("no"));
}

#[test]
fn a_short_script_with_nested_switches_loads_at_once() {
    let nested = format!(
        "{}0{}",
        "switch n { -1 => 0, _ => ".repeat(24),
        " }".repeat(24)
    );
    let start = std::time::Instant::now();
    let _ = engine(&format!("fn init(h) {{ let n = 1; {nested}; #{{}} }}"));
    assert!(start.elapsed().as_secs() < 2);
}

#[test]
fn a_page_holds_as_many_parts_as_the_reference_says() {
    let script = "fn view(s, h) {
        let pieces = [];
        for n in 0..576 {
            let it = piece(n % 24, n / 24, 1, 1, \"\" + n);
            it.action = \"go\";
            it.dim = true;
            pieces.push(it);
        }
        board(24, 24, pieces)
    }";
    let engine = engine(script).unwrap();
    let page = engine.extension_page("gear", None).unwrap();
    assert_eq!(page.actions().len(), 576);
}

#[test]
fn a_page_action_that_fails_later_changes_nothing() {
    let script = r#"
fn init(hero) { #{ n: 0 } }
fn update(state, hero) { if hero.resources.health.value < 10 { throw "boom"; } state }
fn view(state, hero) { button("Go", "go") }
fn input(state, hero, action) { state.n = roll(100); damage_resource("health", 1); state }
"#;
    let mut engine = engine(script).unwrap();
    engine.start().unwrap();
    engine.set_seed(3);
    let before = engine.snapshot().unwrap();
    let error = engine.extension_input("gear", None, "go").unwrap_err();
    assert!(error.to_string().contains("boom"), "{error}");
    assert_eq!(engine.snapshot().unwrap(), before);
}

#[test]
fn a_fight_action_that_a_script_breaks_changes_nothing() {
    let story = r#"
EXTERNAL start_combat(enemy)
EXTERNAL add_item(id)
~ add_item("tonic")
Den.
~ start_combat("wolf")
+ [On]
    -> END
"#;
    let script = r#"
fn update(state, hero) {
    if !hero.items.some(|it| it.id == "tonic") { throw "boom"; }
    state
}
"#;
    let mut engine = game_from(story, script);
    engine.start().unwrap();
    engine.take_changes();
    let before = engine.snapshot().unwrap();
    assert!(engine.combat_use_item("tonic").is_err());
    assert_eq!(engine.snapshot().unwrap(), before);
    assert_eq!(engine.character().item_count("tonic"), 1);
    assert!(engine.take_changes().is_empty());
}

#[test]
fn a_failed_step_keeps_the_last_check_of_the_story() {
    let story = r#"
EXTERNAL start_extension(id, argument)
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL check_margin()
{ roll_check("might", 8, "", 0): Yes. | No. }
+ [Play]
    ~ start_extension("cards", "")
    + + [On]
    - - -> END
+ [Look]
    Margin {check_margin()}.
    -> END
"#;
    let script =
        "fn start(s, h, a) { throw \"torn\" } fn view(s, h) { text(\"\") } fn input(s, h, a) { s }";
    let mut engine = game_from(story, script);
    engine.start().unwrap();
    engine.choose(0).unwrap_err();
    let event = format!("{:?}", engine.choose(1).unwrap());
    assert!(event.contains("Margin"), "{event}");
}

#[test]
fn only_input_ends_a_game_and_a_state_is_the_same_after_a_load() {
    let script = r#"
fn start(state, hero, argument) { #{ first: "abc"[0] } }
fn update(state, hero) { state.outcome = "early"; state }
fn view(state, hero) { column([text(type_of(state.first)), button("Go", "go")]) }
fn input(state, hero, action) { state }
"#;
    let mut engine = game(script);
    let before = page_lines(&engine.start().unwrap());
    let after = page_lines(&engine.play_extension("go").unwrap());
    assert_eq!(before, after);
    let save = engine.snapshot().unwrap();
    assert_eq!(page_lines(&engine.restore(&save).unwrap()), before);
}
