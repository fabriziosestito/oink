//! The `oink extension` command, which shows and tries a script.

use std::path::{Path, PathBuf};
use std::process::Command;

fn oink(bundle: &Path, args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_oink"))
        .arg("extension")
        .arg(bundle)
        .args(args)
        .output()
        .unwrap();
    let text = [output.stdout, output.stderr].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

fn tower() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/sealed-tower")
}

fn template() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.agents/skills/write-extension/template")
}

/// A game with one extension and the script of the test.
fn game(name: &str, script: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("config.yaml"),
        "title: T\nextensions: [{ id: page, script: page.rhai }]\n",
    )
    .unwrap();
    std::fs::write(dir.join("rulebook.yaml"), "{}").unwrap();
    std::fs::write(dir.join("story.ink"), "Here.\n+ [Wait]\n-> END\n").unwrap();
    std::fs::write(dir.join("page.rhai"), script).unwrap();
    dir
}

#[test]
fn actions_change_the_page_and_the_state() {
    let (ok, text) = oink(
        &tower(),
        &[
            "backpack",
            "--choices",
            "5,3,1",
            "--actions",
            "take:rod,wear:hand",
        ],
    );
    assert!(ok, "{text}");
    assert!(text.contains("-> take:rod"), "{text}");
    assert!(text.contains("> wear:hand"), "{text}");
    assert!(text.contains(r#""rod":{"slot":"hand"}"#), "{text}");
}

#[test]
fn random_actions_reach_the_outcomes_of_a_game() {
    let (ok, text) = oink(&tower(), &["--choices", "5,3,1,4", "--explore", "800"]);
    assert!(ok, "{text}");
    for outcome in ["outcome open", "outcome broken", "outcome left"] {
        assert!(text.contains(outcome), "{outcome}: {text}");
    }
}

#[test]
fn an_error_names_the_actions_that_lead_to_it() {
    let dir = game(
        "broken-extension",
        r#"
fn init(hero) { #{ count: 0 } }
fn view(state, hero) { button("More", "more") }
fn input(state, hero, action) {
    state.count += 1;
    if state.count == 3 { throw "too many"; }
    state
}
"#,
    );
    let (ok, text) = oink(&dir, &["page", "--explore", "10"]);
    assert!(!ok);
    assert!(text.contains("too many"), "{text}");
    assert!(
        text.contains("to repeat it: --seed 1 --actions more,more,more"),
        "{text}"
    );
}

#[test]
fn a_picture_that_no_archive_would_hold_is_an_error() {
    let dir = game(
        "bare-picture",
        r#"fn view(state, hero) { picture("art/moon.png", "The moon") }"#,
    );
    let (ok, text) = oink(&dir, &["page"]);
    assert!(!ok);
    assert!(
        text.contains("leaves out pictures of the page: art/moon.png"),
        "{text}"
    );
}

#[test]
fn the_template_of_the_skill_works() {
    let (ok, text) = oink(&template(), &["satchel", "--explore", "100"]);
    assert!(ok, "{text}");
    let (ok, text) = oink(&template(), &["--choices", "1", "--explore", "400"]);
    assert!(ok, "{text}");
    for outcome in ["outcome won", "outcome lost", "outcome left"] {
        assert!(text.contains(outcome), "{outcome}: {text}");
    }
}

#[test]
fn a_game_that_opens_at_once_gets_new_dice_and_an_error_repeats() {
    let dir = game(
        "opening-game",
        r#"
fn start(state, hero, argument) { #{ card: roll(4) } }
fn view(state, hero) { button("Turn the card", "turn") }
fn input(state, hero, action) {
    if state.card == 4 { throw "a joker"; }
    state.outcome = "card " + state.card;
    state
}
"#,
    );
    std::fs::write(
        dir.join("story.ink"),
        "EXTERNAL start_extension(id, argument)\nA card.\n~ start_extension(\"page\", \"\")\n+ [Play]\n-> END\n",
    )
    .unwrap();
    let (ok, text) = oink(&dir, &["--explore", "200"]);
    assert!(!ok, "{text}");
    let repeat = text.split("to repeat it: ").nth(1).unwrap();
    let arguments: Vec<&str> = repeat.lines().next().unwrap().split(' ').collect();
    let (ok, text) = oink(&dir, &arguments);
    assert!(!ok && text.contains("a joker"), "{text}");
}

#[test]
fn each_random_walk_rolls_new_dice_when_the_game_starts() {
    let dir = game(
        "dealt-game",
        r#"
fn start(state, hero, argument) { #{ card: roll(4) } }
fn view(state, hero) { button("Turn the card", "turn") }
fn input(state, hero, action) { state.outcome = "card " + state.card; state }
"#,
    );
    std::fs::write(
        dir.join("story.ink"),
        "EXTERNAL start_extension(id, argument)\nA card.\n+ [Sit]\n~ start_extension(\"page\", \"\")\n+ + [Play]\n-> END\n",
    )
    .unwrap();
    let (ok, text) = oink(&dir, &["--choices", "1", "--explore", "100"]);
    assert!(ok, "{text}");
    for card in 1..=4 {
        assert!(text.contains(&format!("outcome card {card}")), "{text}");
    }
}
