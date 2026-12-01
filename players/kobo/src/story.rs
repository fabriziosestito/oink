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
use oink_core::oink_rulebook::{Character, Rulebook};
use oink_core::{CheckRecord, Engine, Event};
use oink_ui::config::UiConfig;
use oink_ui::content::{self, Log, Scene};

use crate::pages::Block;

/// The house line under every ending.
pub const THE_END_LINE: &str = oink_bundle::THE_END;

pub struct Story {
    /// The title from `config.yaml`.
    pub title: String,
    /// The shelf name this bundle came from, or `demo`.
    pub source: String,
    /// The pictures the archive carries, by bundle-relative path.
    pub images: BTreeMap<String, Vec<u8>>,
    pub engine: Engine,
    pub rulebook: Rc<Rulebook>,
    pub ui: UiConfig,
    pub scene: Scene,
    pub blocks: Vec<Block>,
    pub log: Log,
    pub page: usize,
    /// The active checks whose dice the scene asks to show as pictures, in
    /// roll order. Empty for a scene that keeps the text line.
    pub dice_queue: VecDeque<CheckRecord>,
}

impl Story {
    /// Build the engine from a decoded envelope and start the story.
    pub fn open(archive: Archive, source: &str, seed: Option<u64>) -> Result<Self, String> {
        let data = GameData::from_yaml(&archive.config, &archive.rulebook)
            .map_err(|error| format!("the rulebook does not load: {error}"))?;
        let rulebook = Rc::clone(&data.rulebook);
        let warnings = data.warnings.clone();
        let title = if data.config.title.trim().is_empty() {
            archive.title.clone()
        } else {
            data.config.title.clone()
        };
        let mut engine = Engine::from_json(&archive.story_json, data)
            .map_err(|error| format!("the story does not load: {error}"))?;
        if let Some(seed) = seed {
            engine.set_seed(seed);
        }
        let ui = UiConfig::from_config(&archive.config).unwrap_or_default();
        let mut story = Self {
            title,
            source: source.to_owned(),
            images: archive.images,
            engine,
            rulebook,
            ui,
            scene: Scene::default(),
            blocks: Vec::new(),
            log: Log::new(oink_ui::LOG_ENTRIES),
            page: 0,
            dice_queue: VecDeque::new(),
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

    /// The save state, as the versioned envelope the engine writes.
    pub fn snapshot(&self) -> Result<String, String> {
        self.engine
            .snapshot()
            .map_err(|error| format!("the game does not save: {error}"))
    }

    /// Restore a save state and show the scene it lands in.
    pub fn restore(&mut self, snapshot: &str) -> Result<(), String> {
        let event = self
            .engine
            .restore(snapshot)
            .map_err(|error| format!("the save does not load: {error}"))?;
        self.after(event);
        Ok(())
    }

    /// The character sheet values, one line, from the `ui` block of config.
    ///
    /// Both bars contribute: the top bar holds the values a player shows
    /// above the prose and the bottom bar the ones it shows below, and this
    /// player shows them all in one line over the prose.
    pub fn header(&self) -> String {
        let character: std::cell::Ref<'_, Character> = self.engine.character();
        let stats: Vec<oink_ui::Stat> = [&self.ui.top_bar, &self.ui.bottom_bar]
            .iter()
            .filter(|bar| !bar.hidden)
            .flat_map(|bar| bar.stats.iter().cloned())
            .collect();
        content::Header::new(&self.rulebook, &character, &stats).text()
    }

    /// The buttons of the fixed pages.
    ///
    /// An empty configured list means the author left the buttons out, which
    /// a keyboard player can do. On a touch panel that would leave the sheet,
    /// the map, the inventory, and the log unreachable, so the full set is
    /// the fallback. A hidden bar stays hidden.
    pub fn buttons(&self) -> Vec<String> {
        if self.ui.bottom_bar.hidden {
            return Vec::new();
        }
        if self.ui.bottom_bar.buttons.is_empty() {
            return oink_ui::BarConfig::BUTTONS
                .iter()
                .map(|name| (*name).to_owned())
                .collect();
        }
        self.ui.bottom_bar.buttons.clone()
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

    /// The configured maps, with the active one marked.
    pub fn map_lines(&self) -> Vec<PanelLine> {
        let active = self.scene.map.as_deref();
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

    /// The speaker of a dialog scene, by the display name the `ui` block
    /// gives the id.
    pub fn speaker_name(&self) -> Option<&str> {
        let id = self.scene.speaker.as_deref()?;
        self.ui
            .characters
            .get(id)
            .map(|character| character.name.as_str())
    }

    /// The portrait of a dialog scene.
    ///
    /// An explicit `# portrait:` tag wins, then the mood's own picture, then
    /// the character's base portrait. A picture the archive does not carry is
    /// not a portrait: the page then shows prose only.
    pub fn portrait_image(&self) -> Option<&str> {
        let id = self.scene.speaker.as_deref();
        let explicit = self.scene.portrait.as_deref();
        let mood = id
            .and_then(|id| self.ui.characters.get(id))
            .and_then(|character| {
                self.scene
                    .mood
                    .as_deref()
                    .and_then(|mood| character.moods.get(mood))
            })
            .and_then(|mood| mood.portrait.as_deref());
        let base = id
            .and_then(|id| self.ui.characters.get(id))
            .and_then(|character| character.portrait.as_deref());
        let name = explicit.or(mood).or(base)?;
        self.images.contains_key(name).then_some(name)
    }

    /// The one picture that stands above the prose of this scene.
    ///
    /// A dialog names its speaker with a portrait; any other layout uses the
    /// scene picture.
    pub fn page_picture(&self) -> Option<&str> {
        if self.scene.mode == "dialog" {
            self.portrait_image()
        } else {
            self.scene_image()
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
        self.scene = Scene::from_event(&event, checks);
        // The overlay shows the rolls that have dice. A scene without the tag
        // keeps its text lines, which is the behavior every other player has.
        self.dice_queue.clear();
        if self.scene.dice.as_deref() == Some("overlay") {
            for check in &self.scene.checks {
                if check.dice.is_some() {
                    self.dice_queue.push_back(check.clone());
                }
            }
        }
        self.blocks = scene_blocks(&self.scene);
        // The sheet values open the page, so the reader sees what the story
        // changed without leaving the prose. They are a block like any other,
        // so the paginator measures them and nothing runs off the bottom.
        let header = self.header();
        if !header.is_empty() {
            self.blocks.insert(0, Block::plain(header));
        }
        // A dialog names its speaker above the prose, and the block carries
        // the name so it is measured with everything else.
        if self.scene.mode == "dialog" {
            if let Some(name) = self.speaker_name().map(str::to_owned) {
                self.blocks.insert(0, Block::plain(name));
            }
        }
        self.page = 0;
        for change in self.engine.take_changes() {
            self.log.push(change.to_string());
        }
        if self.scene.ending {
            self.log.push(THE_END_LINE);
        }
    }
}

/// The scene as prose blocks: paragraphs first, then the check records.
fn scene_blocks(scene: &Scene) -> Vec<Block> {
    let mut blocks: Vec<Block> = scene
        .paragraphs
        .iter()
        .map(|runs| Block::from_runs(runs))
        .filter(|block| !block.is_empty())
        .collect();
    for check in &scene.checks {
        blocks.push(Block::plain(check.describe().replace('_', " ")));
    }
    blocks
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
    fn the_sheet_values_open_the_page_and_the_bar_has_all_the_buttons() {
        let story = Story::open(demo(), "demo", Some(7)).expect("the demo starts");
        // The demo config puts its values on the bottom bar and leaves the
        // buttons out on purpose.
        assert!(story.header().contains("Focus"), "{}", story.header());
        assert_eq!(story.buttons().len(), 5);
        let first = &story.blocks[0].text;
        assert!(first.contains("Focus"), "{first}");
    }
}
