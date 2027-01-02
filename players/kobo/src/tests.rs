//! What the player does, driven through the SDK's own runner.
//!
//! Every screen these tests see is the screen the runtime would be sent, and
//! every one is validated against a Clara BW panel: a layout issue is a
//! failure here, not something to notice on a reader.

use kobo_sdk::prelude::*;
use kobo_sdk::{action_id, PictureHandle, Screen, StoreResult, CLARA_BW_METRICS};

use crate::App;
use oink_core::oink_rulebook::{DiceRoll, Die, RollKind};

struct Harness {
    runner: AppRunner<App>,
    last: Option<Screen>,
    /// Every save the application wrote, as key and value.
    saves: Vec<(String, String)>,
    /// The saves still waiting for the runtime's acknowledgement.
    pending_saves: Vec<String>,
    loads: Vec<String>,
    /// Every shelf file the application asked to read.
    shelves: Vec<String>,
    /// Every picture handle the application released.
    drops: Vec<PictureHandle>,
}

impl Harness {
    fn new() -> Self {
        let mut runner = AppRunner::new(App::with_seed(7));
        let commands = runner.start();
        let mut harness = Self {
            runner,
            last: None,
            saves: Vec::new(),
            pending_saves: Vec::new(),
            loads: Vec::new(),
            shelves: Vec::new(),
            drops: Vec::new(),
        };
        harness.absorb(commands);
        harness
    }

    fn absorb(&mut self, commands: Vec<Command>) {
        for command in commands {
            match command {
                Command::SetScreen(screen) => self.last = Some(screen),
                Command::Store(StoreRequest::Save { key, value }) => {
                    self.pending_saves.push(key.clone());
                    self.saves
                        .push((key, String::from_utf8(value).unwrap_or_default()));
                }
                Command::Store(StoreRequest::Load { key }) => self.loads.push(key),
                Command::Store(StoreRequest::ShelfRead { name, .. }) => self.shelves.push(name),
                Command::DropPicture(handle) => self.drops.push(handle),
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
    /// an empty shelf, then no autosave.
    fn fresh(&mut self) {
        self.shelf(Vec::new());
        let loads = std::mem::take(&mut self.loads);
        for key in loads {
            self.answer_load(&key, None);
        }
    }

    /// Answer every save the application asked for.
    fn answer_saves(&mut self) {
        for key in std::mem::take(&mut self.pending_saves) {
            let commands = self.runner.store_result(StoreResult::Saved { key });
            self.absorb(commands);
        }
    }

    fn answer_load(&mut self, key: &str, value: Option<&str>) {
        // The runtime answers store requests in order, so settle any earlier
        // save first and this load reaches `on_load`.
        self.answer_saves();
        self.loads.retain(|load| load != key);
        let commands = self.runner.store_result(StoreResult::Loaded {
            key: key.to_owned(),
            value: value.map(|text| text.as_bytes().to_vec()),
        });
        self.absorb(commands);
    }

    /// The last value written under a key.
    fn saved(&self, key: &str) -> Option<&str> {
        self.saves
            .iter()
            .rev()
            .find(|(saved, _)| saved == key)
            .map(|(_, value)| value.as_str())
    }

    /// The last save record written under a key.
    fn saved_record(&self, key: &str) -> crate::SaveRecord {
        let text = self
            .saved(key)
            .unwrap_or_else(|| panic!("no save at {key}"));
        crate::SaveRecord::decode(text.as_bytes())
            .unwrap_or_else(|error| panic!("{key} is not a save record: {error}"))
    }

    /// Serve one shelf file and let the application finish the download.
    fn open_shelf(&mut self, name: &str, text: &str) {
        self.shelf(vec![(
            name.to_owned(),
            u32::try_from(text.len()).unwrap_or(u32::MAX),
        )]);
        self.action("open.0");
        self.finish_download(name, text);
    }

    fn finish_download(&mut self, name: &str, text: &str) {
        // Settle earlier saves so the shelf answers reach `on_shelf`.
        self.answer_saves();
        // The runtime sends a shelf file in chunks of at most
        // `MAX_SHELF_CHUNK`, so the harness does too.
        let bytes = text.as_bytes();
        let size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        let mut offset = 0usize;
        loop {
            let end = (offset + kobo_sdk::MAX_SHELF_CHUNK).min(bytes.len());
            let commands = self.runner.store_result(StoreResult::ShelfRead {
                name: name.to_owned(),
                offset: u32::try_from(offset).unwrap_or(u32::MAX),
                bytes: bytes[offset..end].to_vec(),
                size,
            });
            self.absorb(commands);
            if end >= bytes.len() {
                break;
            }
            offset = end;
        }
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
    let before = harness.saves.len();
    harness.action("save.1");
    let wrote: Vec<&str> = harness.saves[before..]
        .iter()
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(wrote, vec!["save.1"]);
    harness.answer_saves();
    harness.check("the menu after a save");
    harness.action("load.1");
    assert!(harness.loads.iter().any(|key| key == "save.1"));
}

#[test]
fn a_save_record_names_its_bundle() {
    let mut harness = Harness::new();
    harness.open_demo();
    harness.action("menu");
    harness.action("save.1");
    let record = harness.saved_record("save.1");
    assert_eq!(record.source, "demo");
    assert!(!record.snapshot.is_empty());
}

#[test]
fn a_save_record_checks_its_version_and_bundle() {
    let record = crate::SaveRecord::new("demo", 7, "{}");
    let text = record.encode().expect("the record writes");
    assert_eq!(
        crate::SaveRecord::decode(text.as_bytes()).expect("the record reads"),
        record
    );
    assert!(crate::SaveRecord::decode(b"not a save").is_err());

    let mut value: serde_json::Value = serde_json::from_str(&text).expect("json");
    value["version"] = serde_json::json!(99);
    assert!(crate::SaveRecord::decode(value.to_string().as_bytes()).is_err());

    let mut value: serde_json::Value = serde_json::from_str(&text).expect("json");
    value["source"] = serde_json::json!("");
    assert!(crate::SaveRecord::decode(value.to_string().as_bytes()).is_err());
}

#[test]
fn a_malformed_slot_reports_it_and_keeps_the_bundle() {
    let mut harness = Harness::new();
    harness.open_demo();
    harness.action("menu");
    harness.action("load.1");
    harness.answer_load("save.1", Some("not a save"));
    harness.check("the menu after a bad save");
    assert!(
        format!("{:?}", harness.screen()).contains("does not load"),
        "the notice is on the menu screen: {:?}",
        harness.screen()
    );
    assert_eq!(harness.runner.app().story.as_ref().unwrap().source, "demo");
}

#[test]
fn a_slot_from_another_content_version_is_refused() {
    let mut harness = Harness::new();
    harness.open_demo();
    harness.action("menu");
    harness.action("save.1");
    harness.answer_saves();
    let mut record = harness.saved_record("save.1");
    record.fingerprint = record.fingerprint.wrapping_add(1);
    let text = record.encode().expect("the record writes");

    // Load the altered record while the same bundle is open.
    harness.action("load.1");
    harness.answer_load("save.1", Some(&text));
    harness.check("the menu after a refused save");
    assert!(
        format!("{:?}", harness.screen()).contains("another version"),
        "the notice names the version mismatch: {:?}",
        harness.screen()
    );
    assert_eq!(harness.runner.app().story.as_ref().unwrap().source, "demo");
}

#[test]
fn back_leaves_a_download_and_ignores_its_answer() {
    let mut harness = Harness::new();
    harness.fresh();
    harness.shelf(vec![("other.oink".to_owned(), 100)]);
    harness.action("open.0");
    assert!(matches!(harness.runner.app().view, crate::View::Loading));

    let commands = harness.runner.action(ActionId::BACK);
    harness.absorb(commands);
    assert!(matches!(harness.runner.app().view, crate::View::Library));
    assert!(harness.runner.app().download.is_none());

    // The runtime may still answer the read it was asked for. That answer
    // must not open the bundle or write an autosave.
    let commands = harness.runner.store_result(StoreResult::ShelfRead {
        name: "other.oink".to_owned(),
        offset: 0,
        bytes: b"x".to_vec(),
        size: 1,
    });
    harness.absorb(commands);
    assert!(matches!(harness.runner.app().view, crate::View::Library));
    assert!(harness.runner.app().story.is_none());
    assert!(!harness.saves.iter().any(|(key, _)| key == "save.auto"));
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
        harness.saves.iter().any(|(key, _)| key == "save.auto"),
        "{:?}",
        harness.saves
    );
    // The autosave carries the bundle, so a separate last-bundle key would
    // be a second source of truth that can disagree with it.
    assert!(
        !harness.saves.iter().any(|(key, _)| key == "last.bundle"),
        "{:?}",
        harness.saves
    );
}

#[test]
fn the_autosave_holds_its_bundle() {
    let mut harness = Harness::new();
    harness.open_demo();
    let record = harness.saved_record("save.auto");
    assert_eq!(record.source, "demo");
    assert!(!record.snapshot.is_empty());
}

#[test]
fn the_more_menu_opens_a_fixed_page_and_back_returns_to_the_story() {
    let mut harness = Harness::new();
    harness.open_demo();
    harness.action("more");
    assert!(harness.runner.app().more_open, "the dots open the menu");
    harness.action("panel.inventory");
    assert!(!harness.runner.app().more_open, "a pick closes the menu");
    assert!(
        matches!(
            harness.runner.app().view,
            crate::View::Panel(crate::Panel::Inventory)
        ),
        "the pick opens its page"
    );
    let commands = harness.runner.action(ActionId::BACK);
    harness.absorb(commands);
    assert!(matches!(harness.runner.app().view, crate::View::Reading));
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
    // The start-up path from the runtime's point of view: the store hands
    // over one autosave record that names its bundle and its snapshot.
    let archive =
        oink_bundle::Archive::decode(include_str!("../assets/high-pass.oink")).expect("demo");
    let story = crate::story::Story::open(archive, "demo", Some(7)).expect("demo opens");
    let snapshot = story.snapshot().expect("the demo saves");
    let record = crate::SaveRecord::new("demo", story.fingerprint, snapshot)
        .encode()
        .expect("the record writes");

    let mut harness = Harness::new();
    harness.shelf(Vec::new());
    harness.answer_load("save.auto", Some(&record));
    harness.check("the reading screen restored from the autosave");
    assert_eq!(harness.runner.app().story.as_ref().unwrap().source, "demo");
}

#[test]
fn a_slot_reopens_its_own_bundle() {
    let demo_text = include_str!("../assets/high-pass.oink");
    let mut harness = Harness::new();
    harness.open_demo();
    harness.action("menu");
    harness.action("save.1");
    harness.answer_saves();
    let demo_save = harness.saved("save.1").expect("the demo save").to_owned();

    // The same archive under another shelf name is another bundle source.
    harness.open_shelf("other.oink", demo_text);
    assert_eq!(
        harness.runner.app().story.as_ref().unwrap().source,
        "other.oink"
    );
    harness.action("menu");
    harness.action("save.2");
    harness.answer_saves();
    let other_save = harness.saved("save.2").expect("the shelf save").to_owned();

    // Slot 1 belongs to the demo, so loading it opens the demo first.
    harness.action("menu");
    harness.action("load.1");
    harness.answer_load("save.1", Some(&demo_save));
    harness.check("the demo restored from its slot");
    assert_eq!(harness.runner.app().story.as_ref().unwrap().source, "demo");

    // Slot 2 belongs to the shelf bundle, so loading it reads that file.
    harness.action("menu");
    harness.action("load.2");
    harness.answer_load("save.2", Some(&other_save));
    assert!(
        harness.shelves.iter().any(|name| name == "other.oink"),
        "the shelf bundle is read: {:?}",
        harness.shelves
    );
    harness.finish_download("other.oink", demo_text);
    harness.check("the shelf bundle restored from its slot");
    assert_eq!(
        harness.runner.app().story.as_ref().unwrap().source,
        "other.oink"
    );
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
        let before = harness.saves.len();
        harness.action(&format!("save.{slot}"));
        let wrote: Vec<&str> = harness.saves[before..]
            .iter()
            .map(|(key, _)| key.as_str())
            .collect();
        assert_eq!(
            wrote,
            vec![format!("save.{slot}")],
            "save.{slot} wrote {:?}",
            &harness.saves[before..]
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
    crate::story::load_mark_font();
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

/// The die size the overlay prepares its pictures at, in pixels.
fn die_pixels() -> u32 {
    u32::try_from(CLARA_BW_METRICS.tenth_mm(250).max(32)).unwrap_or(200)
}

/// Decode and fit one photo to the die tile, the way the overlay uploads it.
fn prepared(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let picture = kobo_image::decode(bytes).expect("the photo decodes");
    let fitted = picture
        .prepare(die_pixels(), die_pixels(), kobo_image::FitMode::Contain)
        .expect("the photo fits the tile");
    (fitted.width(), fitted.height(), fitted.into_grey())
}

/// The upload the overlay makes for `face` of die `index`: the shared photo of
/// that face, decoded and fitted to the tile.
fn prepared_photo(roll: &DiceRoll, index: usize) -> (u32, u32, Vec<u8>) {
    let bytes = crate::dice_faces::bytes(roll.kind, roll.die, index, roll.dice[index])
        .expect("the shared photos ship for this face");
    prepared(bytes)
}

/// Every picture the application handed over, in order.
fn uploads(commands: &[Command]) -> Vec<(u32, u32, Vec<u8>)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::PutPicture {
                width,
                height,
                pixels,
                ..
            } => Some((*width, *height, pixels.clone())),
            _ => None,
        })
        .collect()
}

fn expect_face_photos(commands: &[Command], roll: &DiceRoll) {
    let uploaded = uploads(commands);
    let dice: Vec<crate::dice_art::RolledDie> = (0..roll.dice.len())
        .map(|index| {
            let (width, height, grey) = prepared_photo(roll, index);
            crate::dice_art::RolledDie {
                width,
                height,
                grey,
                kept: roll.kept[index],
            }
        })
        .collect();
    let strips: Vec<(u32, u32, Vec<u8>)> = dice
        .chunks(crate::view::DICE_PER_PAGE)
        .map(|page| crate::dice_art::dice_strip(page, die_pixels()))
        .collect();
    assert_eq!(uploaded.len(), strips.len(), "one picture per page of dice");
    for (index, ((width, height, pixels), (want_width, want_height, want_pixels))) in
        uploaded.iter().zip(strips.iter()).enumerate()
    {
        assert_eq!(
            (*width, *height),
            (*want_width, *want_height),
            "dice page {index} is the size of its strip"
        );
        let differing = pixels
            .iter()
            .zip(want_pixels.iter())
            .filter(|(uploaded, photo)| uploaded != photo)
            .count();
        assert_eq!(
            differing,
            0,
            "dice page {index} must show the photos of its faces: {differing} of {} pixels differ",
            want_pixels.len()
        );
    }
}

#[test]
fn the_dice_overlay_shows_the_rolled_dice() {
    let story = story_until(|story| story.dice_check().is_some());
    let check = story.dice_check().cloned().expect("a check");
    let roll = check.dice.clone().expect("a roll");
    let app = App {
        view: crate::View::Dice,
        story: Some(story),
        ..App::default()
    };
    let mut runner = AppRunner::new(app);
    let commands = runner.start();
    expect_face_photos(&commands, &roll);
    let screen = screen_from(&commands);
    let issues = screen.validate(&CLARA_BW_METRICS);
    assert!(issues.is_empty(), "the dice screen fits: {issues:?}");
    let debug = format!("{screen:?}");
    let pictures = debug.matches("handle: PictureHandle").count();
    assert_eq!(pictures, 1, "the dice are one picture: {debug}");
    assert!(
        debug.contains("framed: false"),
        "the dice picture has no rule around it: {debug}"
    );
    assert!(
        debug.contains("total"),
        "the total is on the dice screen: {debug}"
    );
    assert!(
        debug.contains(&format!(
            "{} against {}: {}",
            check.score,
            check.target,
            crate::view::ability_outcome(&check.outcome)
        )),
        "the score, the target, and the outcome are on the dice screen: {debug}"
    );
    assert!(debug.contains("Continue"), "there is a way on: {debug}");

    // Continue walks the queue and lands back on the page.
    let commands = runner.action(kobo_sdk::action_id("dice-next"));
    let screen = screen_from(&commands);
    let issues = screen.validate(&CLARA_BW_METRICS);
    assert!(issues.is_empty(), "the next screen fits: {issues:?}");
}

#[test]
fn the_percentile_dice_overlay_uses_tens_and_units_photos() {
    let mut story = story_until(|story| story.dice_check().is_some());
    let mut check = story.dice_check().cloned().expect("a check");
    let roll = check.dice.as_mut().expect("a roll");
    // A roll of 47: the tens die shows 4, the units die shows 7.
    roll.kind = RollKind::Percentile;
    roll.die = Die::Percentile;
    roll.dice = vec![4, 7];
    roll.kept = vec![true, true];
    roll.total = 47;
    let roll = roll.clone();
    story.dice_queue.clear();
    story.dice_queue.push_back(check);

    let app = App {
        view: crate::View::Dice,
        story: Some(story),
        ..App::default()
    };
    let mut runner = AppRunner::new(app);
    let commands = runner.start();
    expect_face_photos(&commands, &roll);

    let uploaded = uploads(&commands);
    let tens = prepared(
        crate::dice_faces::bytes(RollKind::Percentile, Die::Percentile, 0, 4)
            .expect("the tens photo"),
    );
    let units = prepared(
        crate::dice_faces::bytes(RollKind::Percentile, Die::Percentile, 1, 7)
            .expect("the units photo"),
    );
    let want = crate::dice_art::dice_strip(
        &[tens, units].map(|(width, height, grey)| crate::dice_art::RolledDie {
            width,
            height,
            grey,
            kept: true,
        }),
        die_pixels(),
    );
    assert!(uploaded[0].2 == want.2, "d10_40.png, then d10_7.png");

    let screen = screen_from(&commands);
    let issues = screen.validate(&CLARA_BW_METRICS);
    assert!(
        issues.is_empty(),
        "the percentile dice screen fits: {issues:?}"
    );
    let debug = format!("{screen:?}");
    assert!(
        debug.contains("total 47"),
        "the percentile total is on screen: {debug}"
    );
}

#[test]
fn opening_another_bundle_releases_the_pictures_of_the_old_one() {
    let app = image_scene();
    let mut runner = AppRunner::new(app);
    let commands = runner.start();
    let handle = commands
        .iter()
        .find_map(|command| match command {
            Command::PutPicture { handle, .. } => Some(*handle),
            _ => None,
        })
        .expect("the picture is handed over");
    assert!(
        runner
            .app()
            .pictures
            .values()
            .any(|picture| picture.handle == handle),
        "the picture is cached under its handle"
    );

    let commands = runner.action(action_id("open-demo"));
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, Command::DropPicture(dropped) if *dropped == handle)),
        "the old picture is released: {commands:?}"
    );
    assert!(runner.app().pictures.is_empty());
}

#[test]
fn an_ending_turns_pages_in_both_directions() {
    let archive =
        oink_bundle::Archive::decode(include_str!("../assets/high-pass.oink")).expect("demo");
    let mut story = crate::story::Story::open(archive, "demo", Some(7)).expect("demo opens");
    story.scene.ending = true;
    story.blocks = (0..80)
        .map(|n| crate::pages::Block::plain(format!("Ending {n}. {}", "word ".repeat(30))))
        .collect();
    let app = App {
        view: crate::View::Reading,
        story: Some(story),
        ..App::default()
    };
    let mut runner = AppRunner::new(app);
    let commands = runner.start();
    let screen = screen_from(&commands);
    assert!(
        screen.validate(&CLARA_BW_METRICS).is_empty(),
        "the first ending page fits: {:?}",
        screen.validate(&CLARA_BW_METRICS)
    );
    let total =
        crate::view::ending_pages(CLARA_BW_METRICS, runner.app().story.as_ref().unwrap()).len();
    assert!(total > 1, "the ending spans pages");
    assert!(
        format!("{screen:?}").contains("page_turns: Some"),
        "the ending offers a page turn: {screen:?}"
    );

    // The page count the navigation uses includes the house ending line and
    // the ending reservation, so the last page is reachable.
    let mut screen = screen;
    for _ in 1..total {
        let commands = runner.action(action_id("page-next"));
        screen = screen_from(&commands);
        assert!(
            screen.validate(&CLARA_BW_METRICS).is_empty(),
            "an ending page fits: {:?}",
            screen.validate(&CLARA_BW_METRICS)
        );
    }
    assert_eq!(runner.app().story.as_ref().unwrap().page, total - 1);

    // The last page keeps its controls, so a touch-only reader can go back.
    runner.action(action_id("page-next"));
    assert_eq!(runner.app().story.as_ref().unwrap().page, total - 1);
    let debug = format!("{screen:?}");
    assert!(
        debug.contains("page_turns: Some"),
        "the last page keeps its turns: {debug}"
    );
    assert!(
        debug.contains(&format!("position: Some(({total}, {total}))")),
        "the last page says it is the last page: {debug}"
    );

    let commands = runner.action(action_id("page-back"));
    screen_from(&commands);
    assert_eq!(runner.app().story.as_ref().unwrap().page, total - 2);
}

/// A demo archive whose rulebook carries many extra items, so the inventory
/// needs more than one page.
fn crowded_archive() -> oink_bundle::Archive {
    let mut archive =
        oink_bundle::Archive::decode(include_str!("../assets/high-pass.oink")).expect("demo");
    let extra: String = (0..30)
        .map(|n| format!("  extra_{n}:\n    name: Extra {n}\n    weight: 1\n"))
        .collect();
    let carried: Vec<String> = (0..30).map(|n| format!("extra_{n}")).collect();
    archive.rulebook = archive
        .rulebook
        .replacen("items:\n", &format!("items:\n{extra}"), 1);
    archive.rulebook = archive.rulebook.replacen(
        "  inventory: [rusty_cleaver, cigarette]",
        &format!(
            "  inventory: [rusty_cleaver, cigarette, {}]",
            carried.join(", ")
        ),
        1,
    );
    archive
}

#[test]
fn a_long_inventory_turns_pages_and_opens_a_later_item() {
    let story = crate::story::Story::open(crowded_archive(), "demo", Some(7)).expect("opens");
    let app = App {
        view: crate::View::Panel(crate::Panel::Inventory),
        story: Some(story),
        ..App::default()
    };
    let mut runner = AppRunner::new(app);
    let commands = runner.start();
    let screen = screen_from(&commands);
    assert!(
        screen.validate(&CLARA_BW_METRICS).is_empty(),
        "the inventory fits: {:?}",
        screen.validate(&CLARA_BW_METRICS)
    );

    let pages =
        crate::view::inventory_pages(&runner.context(), runner.app().story.as_ref().unwrap());
    assert!(pages.len() > 1, "the inventory spans pages");
    assert!(
        format!("{screen:?}").contains("page_turns: Some"),
        "the inventory offers page turns: {screen:?}"
    );

    // Walk to the last page and open its first item.
    for _ in 1..pages.len() {
        let commands = runner.action(action_id("panel-next"));
        let screen = screen_from(&commands);
        assert!(
            screen.validate(&CLARA_BW_METRICS).is_empty(),
            "an inventory page fits: {:?}",
            screen.validate(&CLARA_BW_METRICS)
        );
    }
    let index = *pages.last().unwrap().first().unwrap();
    let action = crate::view::inventory_rows(runner.app().story.as_ref().unwrap())[index]
        .0
        .clone();
    let commands = runner.action(action_id(&action));
    let screen = screen_from(&commands);
    assert!(
        matches!(runner.app().view, crate::View::Item(_)),
        "a later item opens: {screen:?}"
    );
}

#[test]
fn the_largest_dice_pool_fits_the_overlay() {
    // The rulebook allows ten dice in a pool. Ten vertical picture blocks put
    // the total and Continue off a Clara panel; one measured grid keeps them.
    let mut story = story_until(|story| story.dice_check().is_some());
    let mut check = story.dice_check().cloned().expect("a check");
    let roll = check.dice.as_mut().expect("a roll");
    roll.dice = vec![1, 2, 3, 4, 5, 6, 1, 2, 3, 4];
    roll.kept = vec![true; 10];
    roll.total = 31;
    let roll = roll.clone();
    story.dice_queue.clear();
    story.dice_queue.push_back(check);

    let app = App {
        view: crate::View::Dice,
        story: Some(story),
        ..App::default()
    };
    let mut runner = AppRunner::new(app);
    // Ten decodes and ten fits happen inside the start callback, so the pool
    // is the measurement that says whether the photos fit that budget.
    let started = std::time::Instant::now();
    let commands = runner.start();
    let elapsed = started.elapsed();
    assert!(
        elapsed < kobo_sdk::CALLBACK_DEADLINE,
        "preparing ten dice photos took {elapsed:?}, over the {} ms deadline",
        kobo_sdk::CALLBACK_DEADLINE.as_millis()
    );
    expect_face_photos(&commands, &roll);
    let mut screen = screen_from(&commands);
    for page in 0..3 {
        let issues = screen.validate(&CLARA_BW_METRICS);
        assert!(issues.is_empty(), "dice page {page} fits: {issues:?}");
        let debug = format!("{screen:?}");
        let pictures = debug.matches("handle: PictureHandle").count();
        assert_eq!(pictures, 1, "dice page {page}: {debug}");
        assert!(
            debug.contains("total 31"),
            "the total is on screen: {debug}"
        );
        assert!(debug.contains("Continue"), "there is a way on: {debug}");
        if page < 2 {
            let commands = runner.action(action_id("dice-page-next"));
            screen = screen_from(&commands);
        }
    }
    // The overlay still closes with Continue from a later page.
    let commands = runner.action(action_id("dice-next"));
    assert!(
        !format!("{:?}", screen_from(&commands)).contains("total 31"),
        "Continue leaves the overlay"
    );
}

#[test]
fn a_dialog_shows_the_speaker_and_the_portrait() {
    let story =
        story_until(|story| story.scene.mode == "dialog" && story.portrait_image().is_some());
    let speaker = story.speaker_name().expect("a speaker").to_owned();
    assert!(
        story.blocks.iter().all(|block| block.text != speaker),
        "the name is a heading, not a paragraph of the speech"
    );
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
fn a_split_scene_fills_each_page_before_the_next() {
    let mut story =
        story_until(|story| story.scene.mode == "dialog" && story.portrait_image().is_some());
    story.blocks = (0..12)
        .map(|index| {
            crate::pages::Block::plain(format!(
                "Paragraph {index} of a long speech, with enough words to wrap twice on the panel."
            ))
        })
        .collect();
    let app = App {
        view: crate::View::Reading,
        story: Some(story),
        ..App::default()
    };
    let mut runner = AppRunner::new(app);
    let _ = runner.start();
    let app = runner.app();
    let story = app.story.as_ref().unwrap();
    let pages = crate::view::reading_pages(app, &runner.context(), story);
    assert!(pages.len() > 1, "the dialog needs more than one page");
    for (index, pair) in pages.windows(2).enumerate() {
        let Some(next) = pair[1].blocks.first() else {
            continue;
        };
        let mut fuller = pair[0].clone();
        fuller.blocks.push(next.clone());
        let screen =
            crate::view::reading_builder(app, story, &fuller, (index, pages.len())).build();
        assert!(
            !screen.validate(&CLARA_BW_METRICS).is_empty(),
            "page {index} had room for the next page's first block"
        );
    }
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

fn ravine(archive: oink_bundle::Archive) -> App {
    let mut story = crate::story::Story::open(archive, "demo", Some(7)).expect("demo opens");
    for _ in 0..40 {
        if story
            .map_view()
            .and_then(|map| map.here)
            .is_some_and(|here| here.label == "Warning cairn")
        {
            return App {
                view: crate::View::Panel(crate::Panel::Map),
                story: Some(story),
                ..App::default()
            };
        }
        story.choose(0).expect("a choice");
    }
    panic!("the demo never reached the ravine");
}

fn demo_archive() -> oink_bundle::Archive {
    oink_bundle::Archive::decode(include_str!("../assets/high-pass.oink")).expect("demo")
}

fn spot_pixel((x, y): (u32, u32), width: u32, height: u32) -> (u32, u32) {
    (x * width / 100, y * height / 100)
}

#[test]
fn the_map_page_draws_the_marked_map_unframed() {
    let mut runner = AppRunner::new(ravine(demo_archive()));
    crate::story::load_mark_font();
    let started = std::time::Instant::now();
    let commands = runner.start();
    let first = started.elapsed();
    let screen = screen_from(&commands);
    let issues = screen.validate(&CLARA_BW_METRICS);
    assert!(issues.is_empty(), "the map page fits: {issues:?}");
    let uploaded = uploads(&commands);
    assert_eq!(uploaded.len(), 1, "one map picture");
    let debug = format!("{screen:?}");
    assert_eq!(debug.matches("handle: PictureHandle").count(), 1, "{debug}");
    assert!(
        debug.contains("framed: false"),
        "the map is unframed: {debug}"
    );
    assert!(debug.contains("You are here: Warning cairn"), "{debug}");
    assert!(debug.contains("1  The shrine"), "{debug}");
    assert!(
        debug.contains("The Ravine"),
        "the map label heads the page: {debug}"
    );
    assert!(
        first < kobo_sdk::CALLBACK_DEADLINE,
        "drawing the map took {first:?}"
    );

    let (width, height, pixels) = &uploaded[0];
    let plain = kobo_image::decode(&demo_archive().images["art/map.png"])
        .expect("the map decodes")
        .prepare(*width + 1, *height, kobo_image::FitMode::ContainEnlarging)
        .expect("the map fits");
    assert_eq!((plain.width(), plain.height()), (*width, *height));
    let plain = plain.into_grey();
    let cairn = spot_pixel((54, 71), *width, *height);
    let shrine = spot_pixel((68, 32), *width, *height);
    assert_eq!(
        pixels[(cairn.1 * width + cairn.0) as usize],
        0,
        "the here marker is ink"
    );
    let reach = width.min(height) / 10;
    let near = |(x, y): (u32, u32), (cx, cy): (u32, u32)| {
        x.abs_diff(cx) <= reach && y.abs_diff(cy) <= reach
    };
    let mut changed = 0;
    for y in 0..*height {
        for x in 0..*width {
            let index = (y * width + x) as usize;
            if pixels[index] != plain[index] {
                changed += 1;
                assert!(
                    near((x, y), cairn) || near((x, y), shrine),
                    "pixel {x},{y} changed away from the marks"
                );
            }
        }
    }
    assert!(changed > 0, "the marks are drawn");

    let _ = runner.action(ActionId::BACK);
    let started = std::time::Instant::now();
    let again = runner.action(action_id("panel.map"));
    let cached = started.elapsed();
    assert!(uploads(&again).is_empty(), "the map is not uploaded again");
    assert!(format!("{:?}", screen_from(&again)).contains("PictureHandle"));
    eprintln!("map page: first {first:?}, cached {cached:?}, picture {width}x{height}");
}

#[test]
fn a_new_mark_redraws_the_map_and_releases_the_old_one() {
    let mut runner = AppRunner::new(ravine(demo_archive()));
    let first = runner.start();
    let Some(Command::PutPicture { handle: old, .. }) = first
        .iter()
        .find(|command| matches!(command, Command::PutPicture { .. }))
    else {
        panic!("the map is uploaded");
    };
    let old = *old;
    let _ = runner.action(ActionId::BACK);
    let _ = runner.action(action_id("choice.0"));
    let commands = runner.action(action_id("panel.map"));
    let debug = format!("{:?}", screen_from(&commands));
    assert!(
        !debug.contains("Warning cairn"),
        "the reader moved on: {debug}"
    );
    assert_eq!(uploads(&commands).len(), 1, "the new marks are drawn");
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, Command::DropPicture(dropped) if *dropped == old)),
        "the old map is released"
    );
}

#[test]
fn a_map_without_a_picture_shows_the_legend_alone() {
    let mut archive = demo_archive();
    archive.config = archive.config.replacen("      image: art/map.png\n", "", 1);
    let mut runner = AppRunner::new(ravine(archive));
    let commands = runner.start();
    let screen = screen_from(&commands);
    assert!(screen.validate(&CLARA_BW_METRICS).is_empty());
    assert!(uploads(&commands).is_empty(), "no picture to upload");
    let debug = format!("{screen:?}");
    assert!(!debug.contains("PictureHandle"), "{debug}");
    assert!(debug.contains("You are here: Warning cairn"), "{debug}");
}

#[test]
fn an_unknown_spot_is_named_by_its_id_and_has_no_marker() {
    let mut app = ravine(demo_archive());
    let config = &mut app
        .story
        .as_mut()
        .unwrap()
        .ui
        .maps
        .get_mut("ravine")
        .unwrap()
        .spots;
    config.remove("shrine");
    let mut runner = AppRunner::new(app);
    let commands = runner.start();
    let debug = format!("{:?}", screen_from(&commands));
    assert!(debug.contains("·  shrine"), "{debug}");
    let (width, height, pixels) = &uploads(&commands)[0];
    let plain = kobo_image::decode(&demo_archive().images["art/map.png"])
        .expect("the map decodes")
        .prepare(*width + 1, *height, kobo_image::FitMode::ContainEnlarging)
        .expect("the map fits")
        .into_grey();
    let shrine = spot_pixel((68, 32), *width, *height);
    let index = (shrine.1 * width + shrine.0) as usize;
    let ring = ((*width).min(*height) as f32 / 18.0 * 0.7) as u32;
    let on_ring = ((shrine.1) * width + shrine.0 + ring) as usize;
    assert_eq!(pixels[index], plain[index]);
    assert_eq!(
        pixels[on_ring], plain[on_ring],
        "no ring at the unknown spot"
    );
}

/// The Sealed Tower, whose pages are all extensions.
struct Tower {
    runner: AppRunner<App>,
    screen: Option<Screen>,
    pictures: std::collections::BTreeMap<PictureHandle, (u32, u32, Vec<u8>)>,
    uploads: usize,
}

impl Tower {
    fn open() -> Self {
        Self::with(|_| {})
    }

    fn with(change: impl FnOnce(&mut oink_bundle::Archive)) -> Self {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sealed-tower");
        let mut archive =
            oink_bundle::Archive::pack(std::path::Path::new(root)).expect("the game packs");
        change(&mut archive);
        let story = crate::story::Story::open(archive, "tower", Some(7)).expect("the game opens");
        let mut tower = Self {
            runner: AppRunner::new(App {
                view: crate::View::Reading,
                story: Some(story),
                ..App::default()
            }),
            screen: None,
            pictures: std::collections::BTreeMap::new(),
            uploads: 0,
        };
        crate::story::load_mark_font();
        let commands = tower.runner.start();
        tower.absorb(commands, "the start");
        tower
    }

    fn absorb(&mut self, commands: Vec<Command>, what: &str) {
        self.uploads = 0;
        for command in commands {
            match command {
                Command::SetScreen(screen) => self.screen = Some(screen),
                Command::PutPicture {
                    handle,
                    width,
                    height,
                    pixels,
                    ..
                } => {
                    self.uploads += 1;
                    self.pictures.insert(handle, (width, height, pixels));
                }
                Command::DropPicture(handle) => {
                    self.pictures.remove(&handle);
                }
                _ => {}
            }
        }
        let screen = self.screen.as_ref().expect("a screen was set");
        let issues = screen.validate(&CLARA_BW_METRICS);
        assert!(issues.is_empty(), "{what} does not fit: {issues:?}");
    }

    fn tap(&mut self, action: &str) {
        let started = std::time::Instant::now();
        let commands = if action == "back" {
            self.runner.action(ActionId::BACK)
        } else {
            self.runner.action(action_id(action))
        };
        let elapsed = started.elapsed();
        self.absorb(commands, action);
        // A test build is too slow for the long scenes of the story.
        assert!(
            !action.starts_with("part.") || elapsed < kobo_sdk::CALLBACK_DEADLINE,
            "{action} took {elapsed:?}"
        );
    }

    fn story(&self) -> &crate::story::Story {
        self.runner.app().story.as_ref().expect("the story is open")
    }

    /// Choose the line of the scene that has `words`.
    fn choose(&mut self, words: &str) {
        let choices = self.story().choice_texts();
        let index = choices
            .iter()
            .position(|choice| choice.contains(words))
            .unwrap_or_else(|| panic!("no choice has {words}: {choices:?}"));
        self.tap(&format!("choice.{index}"));
    }

    fn health(&self) -> i32 {
        self.story()
            .engine
            .character()
            .resource("health")
            .expect("the hero has health")
    }
}

/// The tower after the creation of the character, with the gear of the wardrobe.
fn dressed_tower() -> Tower {
    let mut tower = Tower::open();
    tower.tap("part.preset:duellist");
    tower.tap("part.done");
    tower.choose("wardrobe");
    tower
}

#[test]
fn an_extension_page_opens_from_its_button_and_takes_taps() {
    let mut tower = dressed_tower();
    tower.tap("panel.inventory");
    assert_eq!(tower.uploads, 1, "both boards are one picture");
    tower.tap("part.take:hood");
    tower.tap("part.wear:head");
    assert_eq!(tower.pictures.len(), 1, "the old boards are released");
    tower.tap("panel-next");
    assert_eq!(tower.uploads, 0, "the same boards are not sent again");
    tower.tap("back");
    assert!(tower.pictures.is_empty());
    assert!(matches!(tower.runner.app().view, crate::View::Reading));
}

#[test]
fn a_new_page_has_a_button_and_shows_what_it_changed() {
    let mut tower = dressed_tower();
    assert!(tower.story().buttons().contains(&"spells".to_owned()));
    let before = tower.health();
    tower.tap("panel.spells");
    tower.tap("part.ready:ember");
    assert_eq!(tower.health(), before - 1);
    let debug = format!("{:?}", tower.screen);
    assert!(debug.contains("Health: 12"), "{debug}");
    assert!(tower
        .story()
        .log
        .entries()
        .any(|line| line.contains("Health")));
    tower.tap("back");
    tower.tap("panel.spells");
    assert!(tower.story().page_notes.is_empty(), "old notes are gone");
}

#[test]
fn the_story_opens_a_minigame_and_goes_on_after_it() {
    let mut tower = dressed_tower();
    tower.choose("lock");
    tower.tap("part.push:1");
    assert_eq!(tower.uploads, 1);
    tower.tap("part.try");
    assert_eq!(tower.uploads, 0, "the pins did not move");

    let snapshot = tower.story().snapshot().expect("the game saves");
    tower.tap("part.leave");
    assert!(tower.story().scene.extension.is_none());
    tower.tap("part.try");
    assert!(
        tower.story().scene.extension.is_none(),
        "a late tap is ignored"
    );
    let story = tower.runner.app_mut().story.as_mut().unwrap();
    story.restore(&snapshot).expect("the save loads");
    assert!(story.scene.extension.is_some());
}

#[test]
fn a_duel_shows_each_round() {
    let mut tower = dressed_tower();
    tower.choose("mirror");
    tower.tap("part.bolt");
    let debug = format!("{:?}", tower.screen);
    assert!(debug.contains("Your bolt"), "{debug}");
    tower.tap("part.leave");
    assert!(tower.story().scene.extension.is_none());
}

#[test]
fn a_failed_script_leads_to_the_plain_page() {
    let mut tower = Tower::with(|archive| {
        let script = archive.scripts.get_mut("extensions/backpack.rhai").unwrap();
        *script = script.replacen(
            "fn view(state, hero) {",
            "fn view(state, hero) { throw \"torn\";",
            1,
        );
    });
    tower.tap("panel.inventory");
    let debug = format!("{:?}", tower.screen);
    assert!(debug.contains("torn"), "{debug}");
    tower.tap("plain-page");
    assert!(matches!(
        tower.runner.app().view,
        crate::View::Panel(crate::Panel::Inventory)
    ));
}

#[test]
fn a_minigame_that_does_not_start_leaves_the_choices_working() {
    let mut tower = Tower::with(|archive| {
        let script = archive.scripts.get_mut("extensions/lockpick.rhai").unwrap();
        *script = script.replacen(
            "fn start(state, hero, argument) {",
            "fn start(state, hero, argument) { throw \"torn\";",
            1,
        );
    });
    tower.tap("part.preset:duellist");
    tower.tap("part.done");
    tower.choose("wardrobe");
    tower.choose("lock");
    let notice = format!("{:?}", tower.runner.app().notice);
    assert!(notice.contains("torn"), "{notice}");
    tower.choose("mirror");
    assert!(tower.story().scene.extension.is_some());
}
