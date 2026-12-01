//! What the player does, driven through the SDK's own runner.
//!
//! Every screen these tests see is the screen the runtime would be sent, and
//! every one is validated against a Clara BW panel: a layout issue is a
//! failure here, not something to notice on a reader.

use kobo_sdk::prelude::*;
use kobo_sdk::{action_id, Screen, StoreResult, CLARA_BW_METRICS};

use crate::App;

struct Harness {
    runner: AppRunner<App>,
    last: Option<Screen>,
    saves: Vec<String>,
    loads: Vec<String>,
}

impl Harness {
    fn new() -> Self {
        let mut runner = AppRunner::new(App::with_seed(7));
        let commands = runner.start();
        let mut harness = Self {
            runner,
            last: None,
            saves: Vec::new(),
            loads: Vec::new(),
        };
        harness.absorb(commands);
        harness
    }

    fn absorb(&mut self, commands: Vec<Command>) {
        for command in commands {
            match command {
                Command::SetScreen(screen) => self.last = Some(screen),
                Command::Store(StoreRequest::Save { key, .. }) => self.saves.push(key),
                Command::Store(StoreRequest::Load { key }) => self.loads.push(key),
                _ => {}
            }
        }
    }

    fn action(&mut self, name: &str) {
        let commands = self.runner.action(action_id(name));
        self.absorb(commands);
    }

    /// Answer the shelf list the application asks for at start-up.
    fn shelf(&mut self, entries: Vec<(String, u32)>) {
        let commands = self.runner.store_result(StoreResult::Shelf(entries));
        self.absorb(commands);
    }

    /// Answer the requests a first run makes, in the order they were made:
    /// an empty shelf, then no last bundle, then no autosave.
    fn fresh(&mut self) {
        self.shelf(Vec::new());
        let loads = std::mem::take(&mut self.loads);
        for key in loads {
            self.answer_load(&key, None);
        }
    }

    /// Answer every save the application asked for.
    fn answer_saves(&mut self) {
        for key in std::mem::take(&mut self.saves) {
            let commands = self.runner.store_result(StoreResult::Saved { key });
            self.absorb(commands);
        }
    }

    fn answer_load(&mut self, key: &str, value: Option<&str>) {
        self.loads.retain(|load| load != key);
        let commands = self.runner.store_result(StoreResult::Loaded {
            key: key.to_owned(),
            value: value.map(|text| text.as_bytes().to_vec()),
        });
        self.absorb(commands);
    }

    fn screen(&self) -> &Screen {
        self.last.as_ref().expect("a screen was set")
    }

    /// Every screen so far must fit a Clara BW at the reader's text size.
    fn check(&self, what: &str) {
        let issues = self.screen().validate(&CLARA_BW_METRICS);
        assert!(issues.is_empty(), "{what} does not fit: {issues:?}");
    }

    fn open_demo(&mut self) {
        self.fresh();
        self.action("open-demo");
        self.check("the reading screen");
        self.answer_saves();
        self.check("the reading screen after the last bundle write");
    }
}

#[test]
fn the_library_offers_the_demo() {
    let harness = Harness::new();
    harness.check("the library");
}

#[test]
fn the_library_lists_shelf_entries() {
    let mut harness = Harness::new();
    harness.shelf(vec![
        ("high-pass.oink".to_owned(), 250_317),
        ("other.oink".to_owned(), 1024),
    ]);
    harness.check("the library with two bundles");
    harness.action("open.0");
    harness.check("a shelf bundle loading");
}

#[test]
fn the_demo_opens_and_a_choice_moves_the_story() {
    let mut harness = Harness::new();
    harness.open_demo();
    let before = format!("{:?}", harness.screen());
    harness.action("choice.0");
    harness.check("the next scene");
    assert_ne!(before, format!("{:?}", harness.screen()));
}

#[test]
fn every_panel_fits() {
    let mut harness = Harness::new();
    harness.open_demo();
    for name in ["panel.sheet", "panel.map", "panel.inventory", "panel.log"] {
        harness.action(name);
        harness.check(name);
        harness.action("panel-next");
        harness.check(name);
    }
}

#[test]
fn page_turns_stay_on_the_page() {
    let mut harness = Harness::new();
    harness.open_demo();
    for _ in 0..12 {
        harness.action("page-next");
        harness.check("a later page");
    }
    for _ in 0..12 {
        harness.action("page-back");
        harness.check("an earlier page");
    }
}

#[test]
fn a_slot_saves_and_loads() {
    let mut harness = Harness::new();
    harness.open_demo();
    harness.action("menu");
    harness.check("the menu");
    // The screen names each row with its slot number, so slot 1 is `save.1`.
    harness.action("save.1");
    assert_eq!(harness.saves, vec!["save.1".to_owned()]);
    harness.answer_saves();
    harness.check("the menu after a save");
    harness.action("load.1");
    assert!(harness.loads.iter().any(|key| key == "save.1"));
}

#[test]
fn an_empty_slot_says_so() {
    let mut harness = Harness::new();
    harness.open_demo();
    harness.action("menu");
    harness.action("load.2");
    harness.answer_load("save.2", None);
    harness.check("the menu with an empty slot notice");
    assert!(
        format!("{:?}", harness.screen()).contains("That slot is empty."),
        "the notice is on the menu screen: {:?}",
        harness.screen()
    );
}

#[test]
fn background_saves_the_autosave() {
    let mut harness = Harness::new();
    harness.open_demo();
    let commands = harness.runner.suspend();
    harness.absorb(commands);
    assert!(
        harness.saves.iter().any(|key| key == "save.auto"),
        "{:?}",
        harness.saves
    );
    assert!(
        harness.saves.iter().any(|key| key == "last.bundle"),
        "{:?}",
        harness.saves
    );
}

#[test]
fn back_walks_from_panel_to_story_to_library() {
    let mut harness = Harness::new();
    harness.open_demo();
    harness.action("panel.sheet");
    harness.check("the sheet");
    let commands = harness.runner.action(ActionId::BACK);
    harness.absorb(commands);
    harness.check("the story after the sheet");
    let commands = harness.runner.action(ActionId::BACK);
    harness.absorb(commands);
    harness.check("the library after the story");
}

#[test]
fn a_broken_archive_reports_that_it_will_not_open() {
    let mut harness = Harness::new();
    harness.fresh();
    harness.action("open.0");
    let commands = harness.runner.store_result(StoreResult::ShelfRead {
        name: "bundle.oink".to_owned(),
        offset: 0,
        bytes: b"not a bundle".to_vec(),
        size: 12,
    });
    harness.absorb(commands);
    harness.check("the library with a failed bundle");
}

#[test]
fn the_autosave_restores_the_last_bundle() {
    // The start-up path from the runtime's point of view: the store says the
    // last bundle was the demo, and then hands over an autosave.
    let archive =
        oink_bundle::Archive::decode(include_str!("../assets/high-pass.oink")).expect("demo");
    let story = crate::story::Story::open(archive, "demo", Some(7)).expect("demo opens");
    let snapshot = story.snapshot().expect("the demo saves");

    let mut harness = Harness::new();
    harness.shelf(Vec::new());
    harness.answer_load("last.bundle", Some("demo"));
    harness.check("the reading screen from a remembered bundle");
    harness.answer_load("save.auto", Some(&snapshot));
    harness.check("the reading screen restored from the autosave");
}

#[test]
fn opening_the_demo_answers_inside_the_callback_deadline() {
    // The runtime intervenes when a callback runs longer than 250 ms. Decode,
    // YAML, and story load all happen inside `on_action`, so the demo is the
    // measurement that says whether that fits.
    let mut harness = Harness::new();
    let started = std::time::Instant::now();
    harness.action("open-demo");
    let elapsed = started.elapsed();
    assert!(
        elapsed < kobo_sdk::CALLBACK_DEADLINE,
        "opening the demo took {elapsed:?}, over the {} ms deadline",
        kobo_sdk::CALLBACK_DEADLINE.as_millis()
    );
}

#[test]
fn each_slot_action_writes_its_own_slot() {
    // A row named for slot one must not write slot two: the screen and the
    // handler use the same number.
    for slot in 1..=crate::SLOTS {
        let mut harness = Harness::new();
        harness.open_demo();
        harness.action("menu");
        harness.action(&format!("save.{slot}"));
        assert_eq!(
            harness.saves,
            vec![format!("save.{slot}")],
            "save.{slot} wrote {:?}",
            harness.saves
        );
    }
}

#[test]
fn the_demo_reaches_the_end_and_the_ending_fits() {
    let archive =
        oink_bundle::Archive::decode(include_str!("../assets/high-pass.oink")).expect("demo");
    let mut story = crate::story::Story::open(archive, "demo", Some(7)).expect("demo opens");
    // First choices only: the demo plays to an ending this way, as the CLI's
    // own tests show.
    for _ in 0..200 {
        if story.ended() {
            break;
        }
        if story.choose(0).is_err() {
            break;
        }
    }
    assert!(story.ended(), "the demo reached no ending");

    let app = App {
        view: crate::View::Reading,
        story: Some(story),
        ..App::default()
    };
    let mut runner = AppRunner::new(app);
    let commands = runner.start();
    let screen = commands
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::SetScreen(screen) => Some(screen.clone()),
            _ => None,
        })
        .expect("the ending screen is set");
    let issues = screen.validate(&CLARA_BW_METRICS);
    assert!(issues.is_empty(), "the ending does not fit: {issues:?}");
}

/// The app at the first scene of the demo that names a picture.
fn image_scene() -> App {
    let archive =
        oink_bundle::Archive::decode(include_str!("../assets/high-pass.oink")).expect("demo");
    let mut story = crate::story::Story::open(archive, "demo", Some(7)).expect("demo opens");
    for _ in 0..40 {
        if story.scene_image().is_some() {
            break;
        }
        if story.choose(0).is_err() {
            break;
        }
    }
    assert!(
        story.scene_image().is_some(),
        "the demo has a scene with a picture"
    );
    App {
        view: crate::View::Reading,
        story: Some(story),
        ..App::default()
    }
}

#[test]
fn a_scene_picture_is_decoded_and_drawn() {
    let app = image_scene();
    let name = app
        .story
        .as_ref()
        .and_then(|story| story.scene_image())
        .expect("a picture")
        .to_owned();
    let mut runner = AppRunner::new(app);
    let started = std::time::Instant::now();
    let commands = runner.start();
    let elapsed = started.elapsed();
    let screen = commands
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::SetScreen(screen) => Some(screen.clone()),
            _ => None,
        })
        .expect("the reading screen is set");
    let issues = screen.validate(&CLARA_BW_METRICS);
    assert!(issues.is_empty(), "the picture page fits: {issues:?}");
    let debug = format!("{screen:?}");
    assert!(
        debug.contains("PictureHandle(1)"),
        "the picture is on the page: {debug}"
    );
    assert!(
        elapsed < kobo_sdk::CALLBACK_DEADLINE,
        "decoding {name} and drawing the page took {elapsed:?}"
    );
}

/// Walk the demo, taking the first choice, until `done` is true.
fn story_until(done: impl Fn(&crate::story::Story) -> bool) -> crate::story::Story {
    let archive =
        oink_bundle::Archive::decode(include_str!("../assets/high-pass.oink")).expect("demo");
    let mut story = crate::story::Story::open(archive, "demo", Some(7)).expect("demo opens");
    for _ in 0..250 {
        if done(&story) {
            return story;
        }
        if story.choose(0).is_err() {
            break;
        }
    }
    panic!("the demo never reached the state the test needs");
}

fn screen_from(commands: &[Command]) -> Screen {
    commands
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::SetScreen(screen) => Some(screen.clone()),
            _ => None,
        })
        .expect("a screen was set")
}

#[test]
fn the_dice_overlay_shows_the_rolled_dice() {
    let story = story_until(|story| story.dice_check().is_some());
    let faces = story
        .dice_check()
        .and_then(|check| check.dice.as_ref())
        .map(|roll| roll.dice.clone())
        .expect("a roll");
    let app = App {
        view: crate::View::Dice,
        story: Some(story),
        ..App::default()
    };
    let mut runner = AppRunner::new(app);
    let screen = screen_from(&runner.start());
    let issues = screen.validate(&CLARA_BW_METRICS);
    assert!(issues.is_empty(), "the dice screen fits: {issues:?}");
    let debug = format!("{screen:?}");
    let pictures = debug.matches("handle: PictureHandle").count();
    assert_eq!(pictures, faces.len(), "one picture per rolled die: {debug}");
    assert!(
        debug.contains("total"),
        "the total is on the dice screen: {debug}"
    );
    assert!(debug.contains("Continue"), "there is a way on: {debug}");

    // Continue walks the queue and lands back on the page.
    let commands = runner.action(kobo_sdk::action_id("dice-next"));
    let screen = screen_from(&commands);
    let issues = screen.validate(&CLARA_BW_METRICS);
    assert!(issues.is_empty(), "the next screen fits: {issues:?}");
}

#[test]
fn a_dialog_shows_the_speaker_and_the_portrait() {
    let story =
        story_until(|story| story.scene.mode == "dialog" && story.portrait_image().is_some());
    let speaker = story.speaker_name().expect("a speaker").to_owned();
    let app = App {
        view: crate::View::Reading,
        story: Some(story),
        ..App::default()
    };
    let mut runner = AppRunner::new(app);
    let screen = screen_from(&runner.start());
    let issues = screen.validate(&CLARA_BW_METRICS);
    assert!(issues.is_empty(), "the dialog page fits: {issues:?}");
    let debug = format!("{screen:?}");
    assert!(
        debug.contains("PictureHandle"),
        "the portrait is drawn: {debug}"
    );
    assert!(debug.contains(&speaker), "the speaker is named: {debug}");
}

#[test]
fn an_item_page_shows_its_picture() {
    let story = story_until(|story| {
        story.item_ids().iter().any(|id| {
            story
                .item_detail(id)
                .is_some_and(|item| item.image.is_some())
        })
    });
    let id = story
        .item_ids()
        .into_iter()
        .find(|id| {
            story
                .item_detail(id)
                .is_some_and(|item| item.image.is_some())
        })
        .expect("an item with a picture");
    let app = App {
        view: crate::View::Item(id),
        story: Some(story),
        ..App::default()
    };
    let mut runner = AppRunner::new(app);
    let screen = screen_from(&runner.start());
    let issues = screen.validate(&CLARA_BW_METRICS);
    assert!(issues.is_empty(), "the item page fits: {issues:?}");
    assert!(
        format!("{screen:?}").contains("PictureHandle"),
        "the item picture is drawn: {screen:?}"
    );
}
