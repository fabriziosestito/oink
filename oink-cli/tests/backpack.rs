//! The backpack example: the extension, its archive, and its rules together.

use std::path::PathBuf;

use oink_bundle::Archive;
use oink_core::{Component, Engine, Event, ExtensionPage};

fn packed() -> Archive {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/backpack");
    let text = Archive::pack(&dir).unwrap().encode().unwrap();
    Archive::decode(&text).unwrap()
}

fn page(engine: &Engine) -> Component {
    engine
        .extension_page(ExtensionPage::Inventory)
        .unwrap()
        .expect("the extension draws the inventory")
}

fn send(engine: &mut Engine, action: &str) {
    engine
        .extension_input(ExtensionPage::Inventory, action)
        .unwrap();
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
    engine.start().unwrap();
    engine.choose(0).unwrap();

    let before = chances(&mut engine);
    assert!(before.contains("Might: might ability +1 = +1."), "{before}");
    assert!(before.contains("item rope (search) +1"), "{before}");

    for (id, slot) in [("cleaver", "hand"), ("helmet", "head"), ("mail", "body")] {
        send(&mut engine, &format!("take:{id}"));
        send(&mut engine, &format!("wear:{slot}"));
    }
    let after = chances(&mut engine);
    assert!(after.contains("item cleaver (might) +2 = +3."), "{after}");
    assert!(after.contains("full armour +1 = +5."), "{after}");
}

#[test]
fn an_item_moves_only_to_a_place_where_it_fits() {
    let mut engine = packed().load(Some(1)).unwrap();
    engine.start().unwrap();
    send(&mut engine, "take:cleaver");

    let free = page(&engine);
    assert!(free.actions().contains(&"put:4:3"), "{:?}", free.actions());
    assert!(!free.actions().contains(&"put:2:0"), "the rope lies there");
    assert!(!free.actions().contains(&"put:7:0"), "the edge is too near");

    assert!(
        !free.actions().contains(&"put:0:0"),
        "the cleaver covers this cell"
    );

    send(&mut engine, "put:4:3");
    send(&mut engine, "take:rope");
    assert!(!page(&engine).actions().contains(&"put:4:2"));
}

#[test]
fn a_worn_weapon_does_more_damage() {
    let fight = |wear: bool| {
        let mut engine = packed().load(Some(4)).unwrap();
        engine.start().unwrap();
        engine.choose(1).unwrap();
        if wear {
            send(&mut engine, "take:cleaver");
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
