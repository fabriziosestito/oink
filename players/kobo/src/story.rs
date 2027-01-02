//! One open bundle: the engine, the scene, and the log.
//!
//! The engine comes from `oink-core`. The scene shape comes from
//! `oink_ui::content`, which both the terminal and the Kobo player read, so
//! the two players show the same tags, the same checks, and the same choices.
//! This module adds the page as a number and a log of state changes.

use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use oink_bundle::Archive;
use oink_core::data::GameData;
use oink_core::oink_rulebook::{Character, Rulebook, StateChange};
use oink_core::{CheckRecord, Component, Engine, Event, PageMap};
use oink_ui::config::UiConfig;
use oink_ui::content::{self, Log, Scene};
use oink_ui::map::{page_map, MapView};
use oink_ui::reader;
use serde::{Deserialize, Serialize};

use crate::pages::Block;
use kobo_sdk::TextPresentation;

/// The house line under every ending.
pub const THE_END_LINE: &str = oink_bundle::THE_END;

pub struct Story {
    /// The title from `config.yaml`.
    pub title: String,
    /// The shelf name this bundle came from, or `demo`.
    pub source: String,
    /// The pictures the archive carries, by bundle-relative path.
    pub images: BTreeMap<String, Vec<u8>>,
    /// The fingerprint of the story and rulebook that wrote a save.
    pub fingerprint: u64,
    pub engine: Engine,
    pub rulebook: Rc<Rulebook>,
    pub ui: UiConfig,
    pub scene: Scene,
    pub blocks: Vec<Block>,
    pub log: Log,
    pub page: usize,
    /// The active map of the fixed map page. It stays until a scene names
    /// another map.
    pub active_map: Option<String>,
    /// The active checks whose dice the scene asks to show as pictures, in
    /// roll order. Empty for a scene that keeps the text line.
    pub dice_queue: VecDeque<CheckRecord>,
    /// What the last action of an extension page changed.
    pub page_notes: Vec<Block>,
}

impl Story {
    /// Build the engine from a decoded envelope and start the story.
    pub fn open(archive: Archive, source: &str, seed: Option<u64>) -> Result<Self, String> {
        let fingerprint = archive.fingerprint();
        let data = GameData::from_yaml(&archive.config, &archive.rulebook)
            .map_err(|error| format!("the rulebook does not load: {error}"))?;
        let rulebook = Rc::clone(&data.rulebook);
        let warnings = data.warnings.clone();
        let title = if data.config.title.trim().is_empty() {
            archive.title.clone()
        } else {
            data.config.title.clone()
        };
        let mut engine = Engine::from_json(&archive.story_json, data.with_scripts(archive.scripts))
            .map_err(|error| format!("the story does not load: {error}"))?;
        if let Some(seed) = seed {
            engine.set_seed(seed);
        }
        // A bad `ui` block must fail the same way in every player, not open
        // with the defaults and different controls.
        let ui = UiConfig::from_config(&archive.config)
            .map_err(|error| format!("the ui block does not load: {error}"))?;
        ui.validate(&rulebook)
            .map_err(|error| format!("the ui block is not valid: {error}"))?;
        let mut story = Self {
            title,
            source: source.to_owned(),
            images: archive.images,
            fingerprint,
            engine,
            rulebook,
            ui,
            scene: Scene::default(),
            blocks: Vec::new(),
            log: Log::new(oink_ui::LOG_ENTRIES),
            page: 0,
            active_map: None,
            dice_queue: VecDeque::new(),
            page_notes: Vec::new(),
        };
        for warning in warnings {
            story.log.push(warning);
        }
        let event = story
            .engine
            .start()
            .map_err(|error| format!("the story does not start: {error}"))?;
        story.after(event);
        Ok(story)
    }

    /// Take a choice and move to its scene.
    pub fn choose(&mut self, index: usize) -> Result<(), String> {
        let event = self
            .engine
            .choose(index)
            .map_err(|error| format!("that choice does not work: {error}"))?;
        self.after(event);
        Ok(())
    }

    /// Send an action of the page that the story opened to its extension.
    pub fn play_extension(&mut self, action: &str) -> Result<(), String> {
        let event = self
            .engine
            .play_extension(action)
            .map_err(|error| format!("that does not work: {error}"))?;
        let page = self.page;
        self.after(event);
        if self.scene.extension.is_some() {
            self.page = page;
        }
        Ok(())
    }

    /// The content of the page `name`, which an extension draws.
    pub fn extension_page(&self, name: &str) -> Result<Component, String> {
        let id = self.extension_of(name)?;
        self.engine
            .extension_page(id, self.page_map().as_ref())
            .map_err(|error| error.to_string())
    }

    /// Send an action of the page `name` to its extension.
    pub fn extension_input(&mut self, name: &str, action: &str) -> Result<(), String> {
        let id = self.extension_of(name)?.to_owned();
        let map = self.page_map();
        self.engine
            .extension_input(&id, map.as_ref(), action)
            .map_err(|error| format!("that does not work: {error}"))?;
        let changes = self.engine.take_changes();
        self.page_notes = notice_blocks(&changes, &self.rulebook);
        self.log_changes(&changes);
        Ok(())
    }

    fn extension_of(&self, name: &str) -> Result<&str, String> {
        self.ui
            .pages
            .extension(name)
            .ok_or_else(|| format!("no extension draws the page {name}"))
    }

    fn page_map(&self) -> Option<PageMap> {
        let id = self.active_map.as_deref()?;
        Some(page_map(&self.ui.maps, id, &self.engine.map_marks()))
    }

    /// The pages that a button can open, by name.
    pub fn page_names(&self) -> Vec<String> {
        let new = self
            .ui
            .pages
            .names()
            .filter(|name| self.ui.pages.new_page(name).is_some());
        ["sheet", "map", "inventory", "log"]
            .into_iter()
            .chain(new)
            .map(str::to_owned)
            .collect()
    }

    pub fn page_title(&self, name: &str) -> Option<&str> {
        let view = self.ui.pages.view(name)?;
        Some(self.ui.pages.title(view))
    }

    /// The save state: the engine snapshot and the session state the engine
    /// does not hold.
    pub fn snapshot(&self) -> Result<String, String> {
        let engine = self
            .engine
            .snapshot()
            .map_err(|error| format!("the game does not save: {error}"))?;
        serde_json::to_string(&StoryState {
            engine,
            active_map: self.active_map.clone(),
        })
        .map_err(|error| format!("the game does not save: {error}"))
    }

    /// Restore a save state and show the scene it lands in.
    pub fn restore(&mut self, snapshot: &str) -> Result<(), String> {
        let state: StoryState = serde_json::from_str(snapshot)
            .map_err(|error| format!("the save does not load: {error}"))?;
        let event = self
            .engine
            .restore(&state.engine)
            .map_err(|error| format!("the save does not load: {error}"))?;
        self.after(event);
        // The engine does not know the map page, so the scene tag in the
        // restored event is not enough. The saved value wins.
        self.active_map = state.active_map;
        Ok(())
    }

    pub fn top_values(&self) -> Vec<content::BarValue> {
        self.bar_values(&self.ui.top_bar)
    }

    pub fn bottom_values(&self) -> Vec<content::BarValue> {
        self.bar_values(&self.ui.bottom_bar)
    }

    fn bar_values(&self, bar: &oink_ui::BarConfig) -> Vec<content::BarValue> {
        if bar.hidden {
            return Vec::new();
        }
        let character: std::cell::Ref<'_, Character> = self.engine.character();
        content::Header::new(&self.rulebook, &character, &bar.stats).values
    }

    /// The buttons of the fixed pages, from both visible bars in display
    /// order.
    ///
    /// An empty configured list means the author left the buttons out, which
    /// a keyboard player can do. On a touch panel that would leave the sheet,
    /// the map, the inventory, and the log unreachable, so the full set is
    /// the fallback. A hidden bar stays hidden, and a button listed on both
    /// bars appears once.
    pub fn buttons(&self) -> Vec<String> {
        let bars: Vec<&oink_ui::BarConfig> = [&self.ui.top_bar, &self.ui.bottom_bar]
            .into_iter()
            .filter(|bar| !bar.hidden)
            .collect();
        if bars.is_empty() {
            return Vec::new();
        }
        let mut buttons: Vec<String> = Vec::new();
        for bar in bars {
            for name in &bar.buttons {
                if !buttons.contains(name) {
                    buttons.push(name.clone());
                }
            }
        }
        if buttons.is_empty() {
            let mut names = self.page_names();
            names.push("menu".to_owned());
            return names;
        }
        buttons
    }

    /// The character sheet as text lines and headings.
    pub fn sheet_lines(&self) -> Vec<PanelLine> {
        let character = self.engine.character();
        panel_lines(content::Panel::sheet(&self.rulebook, &character, 1000).lines)
    }

    /// The carried items as text lines and headings.
    pub fn inventory_lines(&self) -> Vec<PanelLine> {
        let character = self.engine.character();
        panel_lines(content::Panel::inventory(&self.rulebook, &character, 1000).lines)
    }

    /// The session log, newest first.
    pub fn log_lines(&self) -> Vec<PanelLine> {
        let entries: Vec<&str> = self.log.entries().collect();
        panel_lines(content::Panel::log(entries, 1000).lines)
    }

    pub fn map_view(&self) -> Option<MapView> {
        let id = self.active_map.as_deref()?;
        Some(MapView::new(&self.ui.maps, id, &self.engine.map_marks()))
    }

    /// The configured maps, with the active one marked.
    pub fn map_lines(&self) -> Vec<PanelLine> {
        let active = self.active_map.as_deref();
        let mut lines = Vec::new();
        for (id, map) in &self.ui.maps {
            let mark = if Some(id.as_str()) == active {
                "* "
            } else {
                "  "
            };
            lines.push(PanelLine::text(format!("{mark}{}", map.label)));
        }
        if lines.is_empty() {
            lines.push(PanelLine::text("This game has no maps."));
        } else if let Some(active) = active.and_then(|id| self.ui.maps.get(id)) {
            lines.insert(0, PanelLine::text(format!("Now: {}", active.label)));
            lines.insert(1, PanelLine::text(String::new()));
        }
        lines
    }

    /// The check whose dice the overlay is showing.
    pub fn dice_check(&self) -> Option<&CheckRecord> {
        self.dice_queue.front()
    }

    /// Take the shown check off the queue and say whether another follows.
    pub fn next_dice(&mut self) -> bool {
        self.dice_queue.pop_front();
        !self.dice_queue.is_empty()
    }

    /// The picture of the current scene, when a tag names one the archive
    /// carries.
    pub fn scene_image(&self) -> Option<&str> {
        let name = self.scene.image.as_deref()?;
        self.images.contains_key(name).then_some(name)
    }

    pub fn speaker_name(&self) -> Option<&str> {
        if self.scene.mode != "dialog" {
            return None;
        }
        let id = self.scene.speaker.as_deref()?;
        self.ui
            .characters
            .get(id)
            .map(|character| character.name.as_str())
    }

    /// The portrait of a dialog scene.
    ///
    /// The `# portrait:` tag names a character, not a file. That character
    /// wins over the speaker, then its mood picture, then its base portrait.
    /// A picture the archive does not carry is not a portrait: the page then
    /// shows prose only.
    pub fn portrait_image(&self) -> Option<&str> {
        let id = self
            .scene
            .portrait
            .as_deref()
            .or(self.scene.speaker.as_deref())?;
        let character = self.ui.characters.get(id)?;
        let mood = self
            .scene
            .mood
            .as_deref()
            .and_then(|mood| character.moods.get(mood))
            .and_then(|mood| mood.portrait.as_deref());
        let name = mood.or(character.portrait.as_deref())?;
        self.images.contains_key(name).then_some(name)
    }

    /// The one picture that stands above the prose of this scene.
    ///
    /// The mode decides: a dialog shows its portrait, an image layout shows
    /// the scene picture, and a prose layout shows no picture even when the
    /// scene has an `image` tag.
    pub fn page_picture(&self) -> Option<&str> {
        match self.scene.mode.as_str() {
            "dialog" => self.portrait_image(),
            "image" => self.scene_image(),
            _ => None,
        }
    }

    /// The carried items, in the order the inventory lists them.
    pub fn item_ids(&self) -> Vec<String> {
        let mut items: Vec<(String, String)> = self
            .engine
            .character()
            .item_stacks()
            .filter_map(|(id, _count)| {
                let definition = self.rulebook.items.get(id)?;
                Some((definition.name.clone(), id.to_string()))
            })
            .collect();
        items.sort();
        items.into_iter().map(|(_, id)| id).collect()
    }

    /// One item's name, description, weight, tags, and picture.
    pub fn item_detail(&self, id: &str) -> Option<ItemDetail> {
        let definition = self.rulebook.items.get(id)?;
        let count = self.engine.character().item_count(id);
        Some(ItemDetail {
            name: definition.name.clone(),
            description: definition.description.clone(),
            weight: definition.weight,
            tags: definition.tags.clone(),
            consumable: definition.consumable,
            count,
            image: definition
                .image
                .clone()
                .filter(|name| self.images.contains_key(name)),
        })
    }

    /// Plain choice text, for the rows.
    pub fn choice_texts(&self) -> Vec<String> {
        self.scene
            .choices
            .iter()
            .map(|runs| runs.iter().map(|run| run.text.as_str()).collect::<String>())
            .collect()
    }

    /// True when the story has ended.
    pub fn ended(&self) -> bool {
        self.scene.ending
    }

    /// Turn the page by one, clamped to the page count.
    pub fn turn(&mut self, forward: bool, pages: usize) {
        if forward {
            self.page = (self.page + 1).min(pages.saturating_sub(1));
        } else {
            self.page = self.page.saturating_sub(1);
        }
    }

    /// Read one engine event into the scene, the blocks, and the log.
    fn after(&mut self, event: Event) {
        let checks = self.engine.take_checks();
        let changes = self.engine.take_changes();
        self.scene = Scene::from_event(&event, checks);
        // The overlay shows the rolls that have dice. A scene without the tag
        // shows no active check at all: its calculation is a diagnostic the
        // reader never sees.
        self.dice_queue = dice_queue_for(&self.scene);
        self.blocks = scene_blocks(&self.scene, &changes, &self.rulebook);
        // The active map persists until a later scene names another one.
        if let Some(map) = &self.scene.map {
            self.active_map = Some(map.clone());
        }
        self.page = 0;
        // The log holds reader notices only, with display names.
        // Environments and tags are internal rules details that the prose
        // describes; check calculations never reach the log either.
        self.log_changes(&changes);
        if self.scene.ending {
            self.log.push(THE_END_LINE);
        }
    }

    fn log_changes(&mut self, changes: &[StateChange]) {
        for change in changes {
            if let Some(notice) = reader::notice(change, &self.rulebook) {
                self.log.push(notice.text);
            }
        }
    }
}

/// The checks whose dice the overlay shows, in roll order.
///
/// An ending scene carries its `# dice:` tag like any other, so a check that
/// ends the story reaches the overlay too.
fn dice_queue_for(scene: &Scene) -> VecDeque<CheckRecord> {
    let mut queue = VecDeque::new();
    if scene.dice.as_deref() == Some("overlay") {
        for check in &scene.checks {
            if check.dice.is_some() {
                queue.push_back(check.clone());
            }
        }
    }
    queue
}

/// The scene as prose blocks: paragraphs first, then the compact passive
/// results, the fight status and round log, and the reader notices.
///
/// Active checks never add a block: a scene tagged `# dice: overlay` shows
/// them through the dice overlay, and an untagged one hides their
/// calculations, which are diagnostics. Passive checks have no dice and
/// show one compact result each. A running fight adds the fighter status
/// and the lines of the last round, so a resolved attack changes the page.
/// Reader notices close the page, before the choices, so the paginator
/// keeps everything reachable.
fn scene_blocks(scene: &Scene, changes: &[StateChange], rulebook: &Rulebook) -> Vec<Block> {
    let mut blocks: Vec<Block> = scene
        .paragraphs
        .iter()
        .map(|runs| Block::from_runs(runs))
        .filter(|block| !block.is_empty())
        .collect();
    for check in &scene.checks {
        if check.dice.is_none() {
            blocks.push(check_block(check, rulebook));
        }
    }
    if let Some(combat) = &scene.combat {
        blocks.extend(fight_blocks(combat));
    }
    blocks.extend(notice_blocks(changes, rulebook));
    blocks
}

fn notice_blocks(changes: &[StateChange], rulebook: &Rulebook) -> Vec<Block> {
    changes
        .iter()
        .filter_map(|change| reader::notice(change, rulebook))
        .map(|notice| notice_block(&notice))
        .collect()
}

fn fight_blocks(combat: &content::CombatScene) -> Vec<Block> {
    let strong = TextPresentation {
        strong: true,
        ..TextPresentation::default()
    };
    let muted = TextPresentation {
        muted: true,
        ..TextPresentation::default()
    };
    let fighter = |fighter: &oink_core::Combatant| {
        let low = fighter.hp_max > 0 && fighter.hp * 4 <= fighter.hp_max;
        (
            format!("{} {}/{}", fighter.name, fighter.hp, fighter.hp_max),
            TextPresentation {
                highlighted: low,
                ..strong
            },
        )
    };
    let (player, player_style) = fighter(&combat.player);
    let (enemy, enemy_style) = fighter(&combat.enemy);
    let mut blocks = vec![Block::styled(&[
        (SWORDS, MARK),
        (&player, player_style),
        (" vs ", muted),
        (&enemy, enemy_style),
    ])];
    blocks.extend(
        combat
            .round
            .iter()
            .map(|line| Block::styled(&[(line, muted)])),
    );
    blocks
}

/// The mark in front of a check line. The reading faces have no symbols, so
/// Cobalt draws this one, and every mark below, from its DejaVu Sans Mono
/// fallback.
const DIE: &str = "⚄ ";

const SWORDS: &str = "⚔ ";

const MARK: TextPresentation = TextPresentation {
    strong: true,
    emphasis: false,
    underline: false,
    superscript: false,
    subscript: false,
    highlighted: false,
    muted: false,
};

/// Cobalt parses the fallback face that draws the marks on first use, and that
/// parse is slow. Calling this from the cheap library callback keeps the cost
/// out of the first story page and under Cobalt's callback deadline.
pub fn load_mark_font() {
    let _ = kobo_ui::measure_text_in(DIE, kobo_ui::FontSize::Body, kobo_ui::Face::Reading);
}

fn check_block(check: &CheckRecord, rulebook: &Rulebook) -> Block {
    let text = reader::passive_result(check, rulebook);
    let word = reader::outcome_word(&check.outcome);
    let muted = TextPresentation {
        muted: true,
        ..TextPresentation::default()
    };
    let Some(at) = text.find(&format!(": {word}")).map(|at| at + 2) else {
        return Block::styled(&[(DIE, MARK), (&text, muted)]);
    };
    let end = at + word.len();
    Block::styled(&[
        (DIE, MARK),
        (&text[..at], muted),
        (&text[at..end], outcome_presentation(&check.outcome)),
        (&text[end..], muted),
    ])
}

pub fn outcome_presentation(outcome: &str) -> TextPresentation {
    let failed = matches!(outcome, "fail" | "failure" | "critical_failure");
    TextPresentation {
        strong: !failed || outcome == "critical_failure",
        emphasis: failed,
        highlighted: true,
        ..TextPresentation::default()
    }
}

fn notice_block(notice: &reader::ReaderNotice) -> Block {
    use reader::{NoticeKind, NoticeSubject};
    let sign = match (notice.subject, notice.kind) {
        (NoticeSubject::Item, _) => "▣ ",
        (NoticeSubject::Perk, _) => "★ ",
        (NoticeSubject::Ability, _) => "✦ ",
        (NoticeSubject::Condition, _) => "◐ ",
        (NoticeSubject::Resource, NoticeKind::Loss) => "▼ ",
        (NoticeSubject::Resource, _) => "▲ ",
        (NoticeSubject::Rules, _) => "⚙ ",
    };
    let washed = TextPresentation {
        highlighted: true,
        ..TextPresentation::default()
    };
    Block::styled(&[
        (
            sign,
            TextPresentation {
                strong: true,
                ..washed
            },
        ),
        (&notice.text, washed),
    ])
}

/// The saved state of one story: the engine snapshot and the map page.
#[derive(Debug, Serialize, Deserialize)]
struct StoryState {
    engine: String,
    active_map: Option<String>,
}

/// What the item page shows about one carried item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemDetail {
    pub name: String,
    pub description: Option<String>,
    pub weight: u32,
    pub tags: Vec<String>,
    pub consumable: bool,
    pub count: u32,
    pub image: Option<String>,
}

/// One line of a fixed page, and whether it is a group heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelLine {
    pub text: String,
    pub heading: bool,
}

impl PanelLine {
    /// A body line.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            heading: false,
        }
    }
}

/// Panel lines, with the accent-tone group headings marked.
fn panel_lines(lines: Vec<content::Line>) -> Vec<PanelLine> {
    lines
        .into_iter()
        .filter(|line| !line.text().trim().is_empty())
        .map(|line| {
            let heading = !line.spans.is_empty()
                && line
                    .spans
                    .iter()
                    .all(|span| span.tone == content::Tone::Accent);
            PanelLine {
                text: line.text(),
                heading,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> Archive {
        Archive::decode(include_str!("../assets/high-pass.oink")).expect("the demo archive decodes")
    }

    #[test]
    fn the_demo_opens_on_a_scene_with_choices() {
        let story = Story::open(demo(), "demo", Some(7)).expect("the demo starts");
        assert_eq!(story.title, "The High Pass");
        assert!(!story.blocks.is_empty(), "the first scene has prose");
        assert!(
            !story.choice_texts().is_empty(),
            "the first scene has choices"
        );
        assert!(!story.ended());
    }

    #[test]
    fn a_choice_moves_the_scene_and_the_log_records_changes() {
        let mut story = Story::open(demo(), "demo", Some(7)).expect("the demo starts");
        let first = story.blocks[0].text.clone();
        story.choose(0).expect("the first choice works");
        assert_ne!(story.blocks[0].text, first);
        assert!(!story.log.is_empty());
    }

    #[test]
    fn a_snapshot_restores_the_same_scene() {
        let mut story = Story::open(demo(), "demo", Some(7)).expect("the demo starts");
        story.choose(0).expect("the first choice works");
        let text = story.blocks[0].text.clone();
        let snapshot = story.snapshot().expect("the game saves");
        story.choose(0).expect("another choice works");
        story.restore(&snapshot).expect("the save loads");
        assert_eq!(story.blocks[0].text, text);
    }

    #[test]
    fn the_panels_have_lines() {
        let story = Story::open(demo(), "demo", Some(7)).expect("the demo starts");
        assert!(!story.sheet_lines().is_empty());
        assert!(
            story.sheet_lines().iter().any(|line| line.heading),
            "the sheet keeps its group headings"
        );
        assert!(!story.map_lines().is_empty());
        assert!(!story.log_lines().is_empty());
    }

    #[test]
    fn the_sheet_values_stay_out_of_the_prose_and_the_bar_has_all_the_buttons() {
        let story = Story::open(demo(), "demo", Some(7)).expect("the demo starts");
        // The demo config puts its values on the bottom bar and leaves the
        // buttons out on purpose.
        let bottom = story.bottom_values();
        assert!(
            bottom.iter().any(|value| value.label == "Focus"),
            "{bottom:?}"
        );
        assert!(story.top_values().is_empty(), "{:?}", story.top_values());
        assert_eq!(story.buttons().len(), 5);
        assert!(
            story
                .blocks
                .iter()
                .all(|block| !block.text.contains("Focus")),
            "the values are drawn as a bar, not as prose"
        );
    }

    /// A demo archive with another `config.yaml`.
    fn with_config(config: &str) -> Archive {
        let mut archive = demo();
        archive.config = config.to_owned();
        archive
    }

    /// A demo story whose `ui` block is `ui`.
    fn with_ui(ui: &str) -> Story {
        let config = format!("title: The High Pass\n{ui}");
        Story::open(with_config(&config), "demo", Some(7)).expect("the demo starts")
    }

    #[test]
    fn a_bad_ui_block_fails_to_open() {
        let config = "title: The High Pass\nui:\n  top_bar:\n    buttons: [bogus]\n";
        let Err(error) = Story::open(with_config(config), "demo", Some(7)) else {
            panic!("a bad ui block must not open");
        };
        assert!(error.contains("ui"), "{error}");
    }

    #[test]
    fn an_unknown_stat_reference_fails_to_open() {
        let config = "title: The High Pass\nui:\n  top_bar:\n    stats:\n      - { type: resource, name: nope }\n";
        let Err(error) = Story::open(with_config(config), "demo", Some(7)) else {
            panic!("an unknown stat reference must not open");
        };
        assert!(error.contains("nope"), "{error}");
    }

    #[test]
    fn each_bar_shows_only_its_own_values() {
        let story = with_ui(
            "ui:\n  top_bar:\n    stats:\n      - { type: resource, name: health }\n  bottom_bar:\n    stats:\n      - { type: resource, name: focus }\n",
        );
        let labels = |values: Vec<content::BarValue>| {
            values
                .into_iter()
                .map(|value| value.label)
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(story.top_values()), vec!["Health"]);
        assert_eq!(labels(story.bottom_values()), vec!["Focus"]);

        let story = with_ui(
            "ui:\n  top_bar:\n    hidden: true\n    stats:\n      - { type: resource, name: health }\n",
        );
        assert!(story.top_values().is_empty());
    }

    #[test]
    fn the_buttons_come_from_both_visible_bars() {
        let story = with_ui(
            "ui:\n  top_bar:\n    buttons: [sheet, map]\n  bottom_bar:\n    buttons: [map, inventory]\n",
        );
        assert_eq!(story.buttons(), vec!["sheet", "map", "inventory"]);
    }

    #[test]
    fn a_hidden_bar_contributes_no_buttons() {
        let story = with_ui(
            "ui:\n  top_bar:\n    buttons: [sheet, map]\n  bottom_bar:\n    hidden: true\n",
        );
        assert_eq!(story.buttons(), vec!["sheet", "map"]);

        let story =
            with_ui("ui:\n  top_bar:\n    hidden: true\n  bottom_bar:\n    buttons: [log]\n");
        assert_eq!(story.buttons(), vec!["log"]);
    }

    #[test]
    fn no_configured_buttons_fall_back_to_the_full_set() {
        let story = with_ui("ui:\n  top_bar:\n    buttons: []\n  bottom_bar:\n    buttons: []\n");
        assert_eq!(story.buttons(), oink_ui::BarConfig::BUTTONS);
    }

    #[test]
    fn two_hidden_bars_leave_no_buttons() {
        let story = with_ui("ui:\n  top_bar:\n    hidden: true\n  bottom_bar:\n    hidden: true\n");
        assert!(story.buttons().is_empty());
    }

    #[test]
    fn the_active_map_stays_until_another_scene_names_one() {
        let mut story = Story::open(demo(), "demo", Some(7)).expect("the demo starts");
        let mut mapped = false;
        for _ in 0..250 {
            if story.scene.map.as_deref() == Some("ravine") {
                mapped = true;
                break;
            }
            if story.choose(0).is_err() {
                break;
            }
        }
        assert!(mapped, "the demo names a map");
        assert_eq!(story.active_map.as_deref(), Some("ravine"));

        let mut moved = false;
        for _ in 0..50 {
            if story.choose(0).is_err() {
                break;
            }
            if story.scene.map.is_none() {
                moved = true;
                break;
            }
        }
        assert!(moved, "a later scene leaves the tag out");
        assert_eq!(story.active_map.as_deref(), Some("ravine"));
        assert!(story.map_lines()[0].text.contains("The Ravine"));
    }

    #[test]
    fn a_portrait_override_names_a_character() {
        let mut story = Story::open(demo(), "demo", Some(7)).expect("the demo starts");
        story.scene.speaker = Some("oka".to_owned());
        story.scene.portrait = Some("keeper".to_owned());

        story.scene.mood = Some("calm".to_owned());
        assert_eq!(story.portrait_image(), Some("art/keeper-calm.png"));

        story.scene.mood = None;
        assert_eq!(story.portrait_image(), Some("art/keeper.png"));

        // A character without a portrait does not turn its id into a file.
        story.scene.portrait = Some("oka".to_owned());
        assert_eq!(story.portrait_image(), None);
    }

    fn check_with_dice() -> CheckRecord {
        use oink_core::oink_rulebook::{Breakdown, DiceRoll, Die, RollKind};
        CheckRecord {
            ability: "logic".to_owned(),
            difficulty: 8,
            outcome: "success".to_owned(),
            pool: "standard".to_owned(),
            score: 9,
            target: 7,
            margin: 2,
            degrees: 1,
            dice: Some(DiceRoll {
                kind: RollKind::Sum,
                die: Die::D6,
                dice: vec![3, 4],
                kept: vec![true, true],
                total: 7,
            }),
            breakdown: Breakdown::default(),
        }
    }

    #[test]
    fn a_snapshot_keeps_the_active_map() {
        let mut story = Story::open(demo(), "demo", Some(7)).expect("the demo starts");
        story.active_map = Some("ravine".to_owned());
        // An untagged scene, as after the map was entered.
        story.scene.map = None;
        let snapshot = story.snapshot().expect("the game saves");
        story.active_map = None;
        story.restore(&snapshot).expect("the save loads");
        assert_eq!(story.active_map.as_deref(), Some("ravine"));
    }

    #[test]
    fn only_an_image_scene_shows_the_scene_picture() {
        let mut story = Story::open(demo(), "demo", Some(7)).expect("the demo starts");
        story.scene.image = Some("art/pass.png".to_owned());
        story.scene.mode = "prose".to_owned();
        assert_eq!(story.page_picture(), None);
        story.scene.mode = "image".to_owned();
        assert_eq!(story.page_picture(), Some("art/pass.png"));
    }

    #[test]
    fn the_overlay_replaces_active_check_text() {
        let rulebook = named_rulebook();
        let scene = Scene {
            dice: Some("overlay".to_owned()),
            checks: vec![check_with_dice()],
            ..Scene::default()
        };
        assert!(
            scene_blocks(&scene, &[], &rulebook)
                .iter()
                .all(|block| !block.text.contains("logic")),
            "the overlay check adds no text line"
        );
        // An active check adds no block without the tag either.
        let scene = Scene {
            checks: vec![check_with_dice()],
            ..Scene::default()
        };
        assert!(
            scene_blocks(&scene, &[], &rulebook).is_empty(),
            "an untagged active check is hidden: its calculation is a diagnostic"
        );
    }

    #[test]
    fn a_combat_scene_projects_the_fighters_and_the_round() {
        let rulebook = named_rulebook();
        let scene = Scene {
            paragraphs: vec![oink_core::markup::parse("The orc blocks the pass.")],
            combat: Some(content::CombatScene {
                player: oink_core::Combatant {
                    name: "You".to_owned(),
                    hp: 9,
                    hp_max: 12,
                    attack: "Might +5".to_owned(),
                },
                enemy: oink_core::Combatant {
                    name: "Orc".to_owned(),
                    hp: 4,
                    hp_max: 6,
                    attack: "Might +2".to_owned(),
                },
                round: vec!["You hit the Orc for 2.".to_owned()],
            }),
            ..Scene::default()
        };
        let blocks = scene_blocks(&scene, &[], &rulebook);
        let texts: Vec<&str> = blocks.iter().map(|block| block.text.as_str()).collect();
        assert!(
            texts.contains(&"⚔ You 9/12 vs Orc 4/6"),
            "the fighter status reaches the page: {texts:?}"
        );
        assert!(
            texts.contains(&"You hit the Orc for 2."),
            "the round log reaches the page: {texts:?}"
        );
    }

    #[test]
    fn a_fight_marks_a_fighter_near_defeat_and_mutes_the_round() {
        let fighter = |name: &str, hp: i32| oink_core::Combatant {
            name: name.to_owned(),
            hp,
            hp_max: 12,
            attack: String::new(),
        };
        let combat = content::CombatScene {
            player: fighter("You", 9),
            enemy: fighter("Orc", 3),
            round: vec!["You hit the Orc for 2.".to_owned()],
        };
        let blocks = fight_blocks(&combat);
        let marked = |block: &Block, word: &str| {
            block
                .spans
                .iter()
                .find(|span| block.text[span.start..span.end].starts_with(word))
                .map(|span| span.presentation)
        };
        let you = marked(&blocks[0], "You").expect("the player is styled");
        let orc = marked(&blocks[0], "Orc").expect("the enemy is styled");
        assert!(you.strong && !you.highlighted, "{you:?}");
        assert!(
            orc.strong && orc.highlighted,
            "a quarter of the hit points is marked: {orc:?}"
        );
        assert!(blocks[1].spans.iter().all(|span| span.presentation.muted));
    }

    #[test]
    fn a_passive_check_shows_one_compact_result() {
        let rulebook = named_rulebook();
        let scene = Scene {
            checks: vec![passive_record()],
            ..Scene::default()
        };
        let blocks = scene_blocks(&scene, &[], &rulebook);
        let result = blocks
            .iter()
            .find(|block| block.text == "⚄ Logic check: passed (7 vs 5)")
            .expect("the compact result");
        assert!(
            result.spans.iter().any(|span| {
                &result.text[span.start..span.end] == "passed"
                    && span.presentation.highlighted
                    && span.presentation.strong
            }),
            "the outcome word is marked: {:?}",
            result.spans
        );
        assert!(
            blocks
                .iter()
                .all(|block| !block.text.contains("sense") && !block.text.contains("bonus")),
            "no modifier breakdown reaches the reading page: {blocks:?}"
        );
    }

    #[test]
    fn item_changes_become_notice_blocks() {
        let rulebook = named_rulebook();
        let changes = vec![
            StateChange::ItemAdded("lantern".to_owned()),
            StateChange::EnvironmentEntered("dark".to_owned()),
        ];
        let blocks = scene_blocks(&Scene::default(), &changes, &rulebook);
        assert_eq!(blocks.len(), 1, "{blocks:?}");
        assert_eq!(blocks[0].text, "▣ Added to inventory: Lantern");
        assert!(
            blocks[0]
                .spans
                .iter()
                .all(|span| span.presentation.highlighted),
            "the notice is marked: {:?}",
            blocks[0].spans
        );
    }

    #[test]
    fn the_log_holds_reader_notices_only() {
        let mut story = Story::open(demo(), "demo", Some(7)).expect("the demo starts");
        for pick in [0usize, 0, 2] {
            if story.choose(pick).is_err() {
                break;
            }
        }
        let entries: Vec<String> = story.log.entries().map(str::to_string).collect();
        assert_eq!(
            entries
                .iter()
                .filter(|entry| **entry == "Added to inventory: Trail Ration")
                .count(),
            3,
            "the cache notices carry the display name: {entries:?}"
        );
        assert!(
            entries.iter().all(|entry| !entry.contains("environment")
                && !entry.contains("tag ")
                && !entry.contains("Environment")
                && !entry.contains("Tag ")
                && !entry.contains("sense")),
            "no internal rules lines or calculations reach the log: {entries:?}"
        );
    }

    #[test]
    fn the_packed_demo_carries_the_new_prose() {
        let archive =
            Archive::decode(include_str!("../assets/high-pass.oink")).expect("demo decodes");
        for line in [
            "A warning cairn stands beside the rockfall.",
            "You go through the pack before the climb",
            "You light the lantern and push back the darkness.",
            "The cairn looks recently disturbed",
        ] {
            assert!(
                archive.story_json.contains(line),
                "the packed story lost: {line}"
            );
        }
        assert!(
            !archive.story_json.contains("Roll "),
            "no literal roll result lines in the packed story"
        );
        assert!(
            !archive.story_json.contains("INT "),
            "no raw character summary in the packed story"
        );
    }

    fn named_rulebook() -> Rulebook {
        oink_core::oink_rulebook::Rulebook::load(
            "characteristics:\n  intellect: { name: Intellect, min: 1, max: 14, default: 5 }\nabilities:\n  logic: { name: Logic, characteristic: intellect }\nitems:\n  lantern: { name: Lantern }\n",
        )
        .expect("rulebook loads")
        .rulebook
    }

    fn passive_record() -> CheckRecord {
        use oink_core::oink_rulebook::Breakdown;
        CheckRecord {
            ability: "logic".to_owned(),
            difficulty: 5,
            outcome: "pass".to_owned(),
            pool: "standard".to_owned(),
            score: 7,
            target: 5,
            margin: 2,
            degrees: 0,
            dice: None,
            breakdown: Breakdown::default(),
        }
    }

    #[test]
    fn an_ending_check_enters_the_dice_queue() {
        let scene = Scene {
            ending: true,
            dice: Some("overlay".to_owned()),
            checks: vec![check_with_dice()],
            ..Scene::default()
        };
        let queue = dice_queue_for(&scene);
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].ability, "logic");
    }

    #[test]
    fn a_scene_without_the_tag_keeps_its_checks_as_text() {
        let scene = Scene {
            checks: vec![check_with_dice()],
            ..Scene::default()
        };
        assert!(dice_queue_for(&scene).is_empty());
    }
}
