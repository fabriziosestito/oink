//! The Sealed Tower example: its extensions, its archive, and its rules together.

use std::collections::BTreeSet;
use std::path::PathBuf;

use oink_bundle::Archive;
use oink_core::{Component, Engine, Event};

fn packed() -> Archive {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/sealed-tower");
    let text = Archive::pack(&dir).unwrap().encode().unwrap();
    Archive::decode(&text).unwrap()
}

fn page(engine: &Engine) -> Component {
    engine.extension_page("backpack", None).unwrap()
}

fn send(engine: &mut Engine, action: &str) {
    engine.extension_input("backpack", None, action).unwrap();
}

/// Start the game and spend one point on each ability.
fn begin(engine: &mut Engine) {
    engine.start().unwrap();
    for ability in ["sorcery", "ward", "sight"] {
        engine.play_extension(&format!("more:{ability}")).unwrap();
    }
    engine.play_extension("done").unwrap();
}

/// The sums of the three abilities, as the story reads them.
fn chances(engine: &mut Engine) -> String {
    let Event::Scene { choices, .. } = engine.last_event().unwrap().clone() else {
        panic!("expected the hall")
    };
    let weigh = choices
        .iter()
        .position(|choice| choice.text == "Weigh your chances")
        .unwrap();
    match engine.choose(weigh).unwrap() {
        Event::Scene { text, .. } => text.join("\n"),
        other => panic!("expected the hall, got {other:?}"),
    }
}

#[test]
fn only_worn_gear_counts_and_a_full_set_adds_a_bonus() {
    let mut engine = packed().load(Some(1)).unwrap();
    begin(&mut engine);
    engine.choose(0).unwrap();

    let before = chances(&mut engine);
    assert!(
        before.contains("Sorcery: sorcery ability +1 = +1."),
        "{before}"
    );
    assert!(!before.contains("item"), "packed gear counts: {before}");

    for (id, slot) in [("rod", "hand"), ("hood", "head"), ("robe", "body")] {
        send(&mut engine, &format!("take:{id}"));
        send(&mut engine, &format!("wear:{slot}"));
    }
    let after = chances(&mut engine);
    assert!(after.contains("item rod (sorcery) +2 = +3."), "{after}");
    assert!(after.contains("hood and robe +1 = +5."), "{after}");
}

#[test]
fn an_item_moves_only_to_a_place_where_it_fits() {
    let mut engine = packed().load(Some(1)).unwrap();
    begin(&mut engine);
    send(&mut engine, "take:rod");

    let free = page(&engine);
    assert!(free.actions().contains(&"put:4:2"), "{:?}", free.actions());
    assert!(!free.actions().contains(&"put:2:0"), "the bow lies there");
    assert!(!free.actions().contains(&"put:7:3"), "the edge is too near");

    assert!(
        !free.actions().contains(&"put:0:0"),
        "the rod covers this cell"
    );

    send(&mut engine, "put:4:2");
    send(&mut engine, "take:bow");
    assert!(!page(&engine).actions().contains(&"put:3:2"));
}

#[test]
fn a_worn_weapon_does_more_damage() {
    let fight = |wear: bool| {
        let mut engine = packed().load(Some(4)).unwrap();
        begin(&mut engine);
        engine.choose(1).unwrap();
        if wear {
            send(&mut engine, "take:rod");
            send(&mut engine, "wear:hand");
        }
        let mut event = engine.choose(2).unwrap();
        for _ in 0..30 {
            let Event::Combat { round, .. } = &event else {
                break;
            };
            if let Some(hit) = round.iter().find(|line| line.starts_with("You hit")) {
                return hit.clone();
            }
            event = engine.choose(0).unwrap();
        }
        panic!("no round hit the armour")
    };
    assert_eq!(fight(true), "You hit the Empty Armour for 3.");
    assert_eq!(fight(false), "You hit the Empty Armour for no damage.");
}

#[test]
fn the_documented_minigame_runs() {
    let page = include_str!("../../docs/reference/extensions.md");
    let script = page
        .split("```js\n")
        .find(|block| block.starts_with("fn start"))
        .and_then(|block| block.split("```").next())
        .unwrap();
    let knot = page
        .split("```text\n")
        .nth(1)
        .and_then(|block| block.split("```").next())
        .unwrap();
    let story = format!("-> side_door\n{knot}\n=== hall ===\nHall.\n-> END\n");
    let config = "title: T\nextensions: [{ id: lockpick, script: game.rhai }]";
    let data = oink_core::data::GameData::from_yaml(config, "{}")
        .unwrap()
        .with_scripts([("game.rhai".to_string(), script.to_string())].into());
    let endings: BTreeSet<String> = (1..=20)
        .map(|seed| {
            let mut engine = Engine::new(&story, data.clone()).unwrap();
            engine.set_seed(seed);
            let mut event = engine.start().unwrap();
            for number in 1..=3 {
                if matches!(event, Event::Extension { .. }) {
                    event = engine.play_extension(&format!("guess:{number}")).unwrap();
                }
            }
            let Event::TheEnd { text, .. } = event else {
                panic!("expected the ending, got {event:?}")
            };
            text[0].clone()
        })
        .collect();
    let both = ["The door stays shut.", "The door swings open."];
    assert_eq!(endings, both.map(str::to_owned).into());
}

fn right_pins(a: &[i32; 4], b: &[i32; 4]) -> usize {
    a.iter().zip(b).filter(|(a, b)| a == b).count()
}

/// The guess that leaves the fewest secrets after its worst answer.
fn best_guess(all: &[[i32; 4]], left: &[[i32; 4]]) -> [i32; 4] {
    let worst = |guess: &[i32; 4]| {
        let mut answers = [0; 5];
        for secret in left {
            answers[right_pins(guess, secret)] += 1;
        }
        (answers.into_iter().max(), !left.contains(guess))
    };
    *all.iter().min_by_key(|guess| worst(guess)).unwrap()
}

/// Play the lock with the best guess each time.
#[test]
fn the_lock_can_be_solved_from_its_answers() {
    for seed in 1..=20 {
        let mut engine = packed().load(Some(seed)).unwrap();
        begin(&mut engine);
        engine.choose(1).unwrap();
        let mut event = engine.choose(3).unwrap();
        let mut heights = [1; 4];
        let all: Vec<[i32; 4]> = (0..81)
            .map(|n| [n / 27 % 3 + 1, n / 9 % 3 + 1, n / 3 % 3 + 1, n % 3 + 1])
            .collect();
        let mut left = all.clone();
        while matches!(event, Event::Extension { .. }) {
            let guess = best_guess(&all, &left);
            for pin in 0..4 {
                while heights[pin] != guess[pin] {
                    engine.play_extension(&format!("push:{pin}")).unwrap();
                    heights[pin] = heights[pin] % 3 + 1;
                }
            }
            event = engine.play_extension("try").unwrap();
            if let Event::Extension { page, .. } = &event {
                let told = page.lines().last().unwrap().clone();
                let right: usize = told
                    .strip_suffix(" right")
                    .and_then(|line| line.rsplit(' ').next())
                    .and_then(|count| count.parse().ok())
                    .unwrap_or_else(|| panic!("{told}"));
                left.retain(|other| right_pins(other, &guess) == right);
            }
        }
        assert!(
            engine.character().has_item("spellbook"),
            "seed {seed} stayed locked"
        );
    }
}

#[test]
fn a_potion_from_the_backpack_heals_only_between_the_fights() {
    let mut engine = packed().load(Some(3)).unwrap();
    begin(&mut engine);
    engine.choose(0).unwrap();
    engine.choose(4).unwrap();
    while engine.character().resource("health") == Some(12) {
        engine.play_extension("gather").ok();
        engine.play_extension("bolt").unwrap();
    }
    let hurt = engine.character().resource("health").unwrap();

    send(&mut engine, "take:potion");
    assert!(!page(&engine).actions().contains(&"drink:potion"));
    engine.play_extension("leave").unwrap();
    engine.take_changes();
    send(&mut engine, "drink:potion");
    assert_eq!(
        engine.character().resource("health"),
        Some((hurt + 6).min(12))
    );
    assert_eq!(engine.character().item_count("potion"), 1);
    assert_eq!(engine.take_changes().len(), 2);
    send(&mut engine, "drink:potion");
    assert!(!page(&engine).lines().join(" ").contains("Healing Potion"));
}

/// Answer the move that the reflection shows, with the worn gear or without.
fn duels_won(wear: bool) -> usize {
    let archive = packed();
    (1..=12)
        .filter(|seed| {
            let mut engine = archive.load(Some(*seed)).unwrap();
            begin(&mut engine);
            engine.choose(0).unwrap();
            if wear {
                for (id, slot) in [
                    ("rod", "hand"),
                    ("hood", "head"),
                    ("robe", "body"),
                    ("ring", "finger"),
                ] {
                    send(&mut engine, &format!("take:{id}"));
                    send(&mut engine, &format!("wear:{slot}"));
                }
            }
            let mut event = engine.choose(4).unwrap();
            while let Event::Extension { page, .. } = &event {
                let lines = page.lines().join(" ");
                let hurt = engine.character().resource("health").unwrap() <= 6;
                let action = if hurt && page.actions().contains(&"drink:potion") {
                    "drink:potion"
                } else if lines.contains("aims") || lines.contains("double bolt") {
                    "ward"
                } else if page.actions().contains(&"gather") && !lines.contains("Focus 2") {
                    "gather"
                } else {
                    "bolt"
                };
                event = engine.play_extension(action).unwrap();
            }
            match event {
                Event::Scene { text, .. } => {
                    assert!(text.join(" ").contains("glass cracks"), "{text:?}");
                    true
                }
                Event::TheEnd { .. } => {
                    assert_eq!(engine.character().resource("health"), Some(0));
                    false
                }
                other => panic!("the duel ended in {other:?}"),
            }
        })
        .count()
}

#[test]
fn worn_gear_decides_the_duel() {
    let (bare, worn) = (duels_won(false), duels_won(true));
    assert!(bare < worn && worn < 12, "{bare}, {worn}");
}

#[test]
fn the_reader_spends_the_points_and_takes_them_back() {
    let mut engine = packed().load(Some(1)).unwrap();
    engine.start().unwrap();
    let levels = |engine: &Engine| {
        let hero = engine.character();
        ["sorcery", "ward", "sight"].map(|id| hero.ability_level(id))
    };
    let actions = |engine: &Engine| match engine.last_event() {
        Some(Event::Extension { page, .. }) => page.actions().join(" "),
        other => panic!("expected the studies, got {other:?}"),
    };
    assert_eq!(levels(&engine), [0, 0, 0]);
    assert!(!actions(&engine).contains("less"));
    assert!(!actions(&engine).contains("done"));

    for action in ["more:sorcery", "more:sorcery", "more:ward"] {
        engine.play_extension(action).unwrap();
    }
    assert_eq!(levels(&engine), [2, 1, 0]);
    assert!(!actions(&engine).contains("more"));
    assert!(engine.play_extension("more:sight").is_err());

    engine.play_extension("less:sorcery").unwrap();
    assert_eq!(levels(&engine), [1, 1, 0]);
    assert!(!actions(&engine).contains("done"));

    engine.play_extension("preset:burglar").unwrap();
    assert_eq!(levels(&engine), [0, 1, 2]);
    engine.play_extension("less:sight").unwrap();
    assert_eq!(levels(&engine), [0, 1, 1]);
    engine.play_extension("more:sight").unwrap();
    engine.play_extension("done").unwrap();
    assert_eq!(engine.character().resource("health"), Some(12));
    assert!(engine.character().has_item("rod"));
}

#[test]
fn a_hero_without_an_ability_can_pick_the_lock() {
    let mut engine = packed().load(Some(1)).unwrap();
    engine.start().unwrap();
    engine.play_extension("preset:duellist").unwrap();
    engine.play_extension("done").unwrap();
    let Event::Scene { choices, .. } = engine.choose(0).unwrap() else {
        panic!("expected the hall")
    };
    let lock = choices
        .iter()
        .position(|choice| choice.text.contains("lock"))
        .unwrap();
    assert!(matches!(
        engine.choose(lock).unwrap(),
        Event::Extension { .. }
    ));
}

#[test]
fn a_ready_spell_counts_in_the_checks_and_costs_health() {
    let mut engine = packed().load(Some(1)).unwrap();
    begin(&mut engine);
    engine.choose(1).unwrap();
    let health = engine.character().resource("health").unwrap();
    engine
        .extension_input("spells", None, "ready:veil")
        .unwrap();
    assert_eq!(engine.character().resource("health"), Some(health - 1));
    assert!(chances(&mut engine).contains("Veil +1"));

    engine.extension_input("spells", None, "ready:owl").unwrap();
    let text = chances(&mut engine);
    assert!(
        text.contains("Owl Eyes +1") && !text.contains("Veil"),
        "{text}"
    );
}
