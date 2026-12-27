//! The shipped demo plays through the real binary.

use std::path::PathBuf;
use std::process::{Command, Output};

const THE_END: &str = "~ La tua vita e la tua missione terminano qui ~";

fn example() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/high-pass")
}

fn oink(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_oink"))
        .args(args)
        .output()
        .expect("the oink binary runs")
}

#[test]
fn the_high_pass_plays_to_an_ending() {
    let example = example();
    let output = oink(&[
        "run",
        example.to_str().unwrap(),
        "--seed",
        "7",
        "--choices",
        "1,1,1,1,1,1,1,1",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stderr.is_empty(),
        "the demo must load without warnings:\n{stderr}"
    );
    assert!(
        stdout.starts_with("The High Pass\n=============\n"),
        "{stdout}"
    );
    assert!(stdout.contains("Snow on the high pass."), "{stdout}");
    assert!(stdout.contains("Logic check: passed (7 vs 5)"), "{stdout}");
    assert!(
        !stdout.contains("logic sense"),
        "no modifier breakdown by default:\n{stdout}"
    );
    assert!(stdout.contains("> 1\n"), "{stdout}");
    assert!(stdout.trim_end().ends_with(THE_END), "{stdout}");
}

#[test]
fn the_cairn_cache_adds_a_stack_of_rations() {
    let example = example();
    let output = oink(&[
        "run",
        example.to_str().unwrap(),
        "--seed",
        "7",
        "--choices",
        "1,1,3,1,1,1,1",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stderr.is_empty(), "{stderr}");
    assert!(stdout.contains("three rations"), "{stdout}");
    assert_eq!(
        stdout.matches("Added to inventory: Trail Ration").count(),
        3,
        "the cache adds three rations to one stack:\n{stdout}"
    );
}

#[test]
fn the_waybill_choices_follow_story_state() {
    let example = example();
    let output = oink(&[
        "run",
        example.to_str().unwrap(),
        "--seed",
        "7",
        "--debug",
        "--choices",
        "1,2,1,1,1,4",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stderr.is_empty(), "{stderr}");
    assert!(stdout.contains("counter notes: 0 -> 1"), "{stdout}");
    assert!(stdout.contains("counter notes: 1 -> 2"), "{stdout}");
    assert!(stdout.contains("flag warned: false -> true"), "{stdout}");
    assert!(
        stdout.contains("1. Read the second warning\n2. Put the waybill away\n"),
        "reading one warning removes the first choice: {stdout}"
    );
    assert!(
        stdout.contains("1. Fold the waybill and mark it read\n2. Put the waybill away\n"),
        "two notes open the folding choice: {stdout}"
    );
    assert!(
        stdout.contains("4. Take the waybill's safe path"),
        "{stdout}"
    );
    assert!(
        stdout.contains("The margin route winds past the rockfall."),
        "{stdout}"
    );

    let output = oink(&[
        "run",
        example.to_str().unwrap(),
        "--seed",
        "7",
        "--choices",
        "1,2,1,2",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}");
    assert!(
        !stdout.contains("Take the waybill's safe path"),
        "an unread waybill hides the safe path: {stdout}"
    );
}

#[test]
fn the_demo_explains_the_ravine_without_diagnostics() {
    let example = example();
    let output = oink(&[
        "run",
        example.to_str().unwrap(),
        "--seed",
        "7",
        "--choices",
        "1,1,1,1,1,1,1,1",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}");
    assert!(stdout.contains("warning cairn"), "{stdout}");
    assert!(stdout.contains("You go through the pack"), "{stdout}");
    assert!(
        !stdout.contains("INT "),
        "no raw character summary: {stdout}"
    );
    assert!(
        !stdout.contains("PSY "),
        "no raw character summary: {stdout}"
    );
    assert!(
        !stdout.contains("Roll "),
        "no literal roll result lines: {stdout}"
    );
    assert!(!stdout.contains("Warm light."), "{stdout}");
}

#[test]
fn the_debug_walk_reaches_the_same_ending() {
    let example = example();
    let args = |debug: bool| {
        let mut args = vec![
            "run",
            example.to_str().unwrap(),
            "--seed",
            "7",
            "--choices",
            "1,1,1,1,1,1,1,1",
        ];
        if debug {
            args.push("--debug");
        }
        args
    };
    let quiet = oink(&args(false));
    let loud = oink(&args(true));
    assert!(
        quiet.status.success(),
        "{}",
        String::from_utf8_lossy(&quiet.stdout)
    );
    assert!(
        loud.status.success(),
        "{}",
        String::from_utf8_lossy(&loud.stdout)
    );
    let quiet = String::from_utf8_lossy(&quiet.stdout);
    let loud = String::from_utf8_lossy(&loud.stdout);
    // The humanized lines are the same in both modes.
    for line in [
        "Logic check: passed (7 vs 5)",
        "Added to inventory: Climbing Rope",
        "Added to inventory: Rusty Cleaver",
    ] {
        assert_eq!(
            quiet.matches(line).count(),
            loud.matches(line).count(),
            "{line}"
        );
    }
    // Debug adds the details and the diagnostics.
    assert!(loud.contains("↳ * logic sense"), "{loud}");
    assert!(loud.contains("Environment entered: Dark"), "{loud}");
    assert!(!quiet.contains('↳'), "{quiet}");
    // Both walks end the same way.
    assert!(quiet.trim_end().ends_with(THE_END), "{quiet}");
    assert!(loud.trim_end().ends_with(THE_END), "{loud}");
}

#[test]
fn the_demo_fight_crosses_the_bridge() {
    let example = example();
    let output = oink(&[
        "run",
        example.to_str().unwrap(),
        "--seed",
        "7",
        "--choices",
        "1,1,1,1,1,1,1,1",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stderr.is_empty(), "{stderr}");
    // The combat screen shows both columns, the round resolves, and the
    // story resumes through the placeholder choice.
    assert!(stdout.contains("[combat] You 12/12"), "{stdout}");
    assert!(stdout.contains("vs Orc 4/4"), "{stdout}");
    assert!(stdout.contains("You hit the Orc for"), "{stdout}");
    assert!(stdout.contains("The orc drops its cleaver"), "{stdout}");
    assert!(stdout.trim_end().ends_with(THE_END), "{stdout}");
}

#[test]
fn the_demo_images_load() {
    let example = example();
    for path in [
        "art/cleaver.png",
        "art/keeper.png",
        "art/keeper-calm.png",
        "art/lantern.png",
        "art/map.png",
        "art/pass.png",
        "art/ravine.png",
        "art/rope.png",
        "art/shrine.png",
    ] {
        let image = image::open(example.join(path))
            .unwrap_or_else(|error| panic!("{path} does not load: {error}"));
        assert!(image.width() > 0, "{path} has no width");
        assert!(image.height() > 0, "{path} has no height");
    }
}

#[test]
fn the_demo_config_matches_the_ui_schema() {
    let example = example();
    let config = std::fs::read_to_string(example.join("config.yaml")).unwrap();
    let rulebook = std::fs::read_to_string(example.join("rulebook.yaml")).unwrap();
    let ui = oink_ui::UiConfig::from_config(&config).expect("the ui block parses");
    let data = oink_core::data::GameData::from_yaml(&config, &rulebook).expect("the data parses");
    ui.validate(&data.rulebook)
        .expect("the ui block names known rulebook ids");
    assert!(ui.characters.contains_key("keeper"));
    assert_eq!(ui.maps["ravine"].label, "The Ravine");
    assert_eq!(ui.maps["ravine"].image.as_deref(), Some("art/map.png"));
    assert!(
        ui.bottom_bar.buttons.is_empty(),
        "the demo keeps its fixed-page buttons on the top bar"
    );
    let all_buttons: Vec<String> = oink_ui::BarConfig::BUTTONS
        .iter()
        .map(|name| name.to_string())
        .collect();
    assert_eq!(ui.top_bar.buttons, all_buttons);
}

#[test]
fn the_demo_marks_the_ravine_map() {
    let example = example();
    let config = std::fs::read_to_string(example.join("config.yaml")).unwrap();
    let spots = oink_ui::UiConfig::from_config(&config)
        .expect("the ui block parses")
        .maps
        .remove("ravine")
        .expect("the demo has the ravine map")
        .spots;
    let bundle = oink_bundle::Bundle::open(&example).expect("the demo opens");
    let mut engine = oink_bundle::load(&bundle, Some(7)).expect("the demo loads");
    let marks = |engine: &oink_core::Engine| {
        let marks = engine.map_marks().clone();
        for id in marks.at.iter().chain(&marks.marked) {
            assert!(spots.contains_key(id), "`{id}` is not a ravine spot");
        }
        (marks.at, marks.marked.into_iter().collect::<Vec<_>>())
    };

    engine.start().unwrap();
    engine.choose(0).unwrap();
    assert_eq!(
        marks(&engine),
        (None, Vec::new()),
        "the pack scene is off the map"
    );

    engine.choose(0).unwrap();
    assert_eq!(
        marks(&engine),
        (Some("cairn".to_string()), vec!["shrine".to_string()]),
        "the ravine opens at the cairn with the shrine as the goal"
    );

    engine.choose(0).unwrap();
    assert_eq!(
        marks(&engine),
        (Some("shrine".to_string()), vec!["eyrie".to_string()]),
        "the keeper points on to the eyrie"
    );
}

#[test]
fn the_same_seed_gives_the_same_transcript() {
    let example = example();
    let args = [
        "run",
        example.to_str().unwrap(),
        "--seed",
        "11",
        "--choices",
        "1,1,1,1,1,1,1,1",
    ];
    let first = oink(&args);
    let second = oink(&args);
    assert!(first.status.success());
    assert_eq!(first.stdout, second.stdout);
}

#[test]
fn a_pick_out_of_range_fails() {
    let example = example();
    let output = oink(&["run", example.to_str().unwrap(), "--choices", "9"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        stderr.contains("choice 9 is out of range: this scene has 2 choices"),
        "{stderr}"
    );
}

#[test]
fn a_zero_pick_fails() {
    let example = example();
    let output = oink(&["run", example.to_str().unwrap(), "--choices", "0"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("choice numbers start at 1"), "{stderr}");
}

#[test]
fn a_missing_bundle_fails() {
    let output = oink(&["run", "no/such/bundle"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("is not a directory"), "{stderr}");
}
