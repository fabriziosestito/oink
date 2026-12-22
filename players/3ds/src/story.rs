//! One open bundle: the engine and the scene.
//!
//! The engine comes from `oink-core` and the scene shape from
//! `oink-ui::content`, the same modules the terminal and the Kobo players
//! read, so the three players show the same tags, the same checks, and the
//! same choices. This module keeps the page state plain: the prose as text
//! blocks, the choices as text, and the picture name when the scene has
//! one.
//!
//! The pictures of a game can travel in two ways. A game packed the plain
//! way carries their bytes inside the archive, and the player decodes the
//! PNGs at runtime. A game packed with `--no-images` carries none, and a
//! folder named `art` beside the archive holds the converted tex3ds
//! textures with an `index.txt` that names them. [`Story::open`]
//! reads that index, so the game knows what its folder carries without
//! walking the file system, and [`Story::has_picture`] joins the two
//! sources.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use oink_bundle::Archive;
use oink_core::data::GameData;
use oink_core::markup::{Emphasis, Run};
use oink_core::oink_rulebook::Rulebook;
use oink_core::{CombatAction, Engine};
use oink_ui::config::UiConfig;
use oink_ui::content;
use oink_ui::content::{Log, Scene};
use oink_ui::map::MapView;
use oink_ui::reader;

pub struct Story {
    /// The title from `config.yaml`.
    pub title: String,
    /// The pictures the archive carries, by bundle-relative path.
    pub images: BTreeMap<String, Vec<u8>>,
    pub engine: Engine,
    pub rulebook: Rc<Rulebook>,
    pub ui: UiConfig,
    pub scene: Scene,
    /// The prose of the page as blocks of emphasis runs: the paragraphs first,
    /// then the compact passive results, the fight lines, and the reader
    /// notices.
    pub blocks: Vec<Vec<Run>>,
    /// The action menu of the running fight, in the order the touch page
    /// shows it. Empty outside a fight.
    pub combat_actions: Vec<CombatAction>,
    /// The session log, newest first: the reader notices of the scenes.
    pub log: Log,
    /// The checks whose dice the overlay shows, in roll order. Empty for a
    /// scene that keeps the text line.
    pub dice_queue: std::collections::VecDeque<oink_core::CheckRecord>,
    /// The active map of the fixed map panel. It stays until a scene names
    /// another one.
    pub active_map: Option<String>,
    /// The root that holds the `art` folder of the game: `romfs:` for the
    /// built-in game, `sdmc:/3ds/oink/<game>` for a game from the card.
    pub art_root: String,
    /// The pictures the game carries as converted textures, by
    /// bundle-relative path, read from `<art_root>/art/index.txt`. Empty
    /// when the game keeps its pictures inside the archive.
    pub art_names: BTreeSet<String>,
}

impl Story {
    /// Build the engine from a decoded archive and start the story.
    ///
    /// `art_root` holds the `art` folder of the game: `romfs:` for the
    /// built-in game and the game folder on the card otherwise.
    pub fn open(archive: Archive, art_root: &str, seed: Option<u64>) -> Result<Self, String> {
        let data = GameData::from_yaml(&archive.config, &archive.rulebook)
            .map_err(|error| format!("the rulebook does not load: {error}"))?;
        let rulebook = Rc::clone(&data.rulebook);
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
        // A bad `ui` block must fail the same way in every player, not open
        // with the defaults and different controls.
        let ui = UiConfig::from_config(&archive.config)
            .map_err(|error| format!("the ui block does not load: {error}"))?;
        ui.validate(&rulebook)
            .map_err(|error| format!("the ui block is not valid: {error}"))?;
        let mut story = Self {
            title,
            images: archive.images,
            engine,
            rulebook,
            ui,
            scene: Scene::default(),
            blocks: Vec::new(),
            combat_actions: Vec::new(),
            log: Log::new(oink_ui::LOG_ENTRIES),
            dice_queue: std::collections::VecDeque::new(),
            active_map: None,
            art_root: art_root.to_owned(),
            art_names: read_art_index(art_root),
        };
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

    /// The action the fight menu offers at one index. `None` outside a
    /// fight, where the index picks a story choice instead.
    pub fn combat_action(&self, index: usize) -> Option<CombatAction> {
        self.combat_actions.get(index).copied()
    }

    /// True while the engine runs a fight.
    pub fn in_combat(&self) -> bool {
        self.scene.combat.is_some()
    }

    /// The consumables the fight can use, as id and display name, in the
    /// order the engine lists them.
    pub fn combat_items(&self) -> Vec<(String, String)> {
        self.engine
            .combat_item_ids()
            .into_iter()
            .map(|id| {
                let name = self
                    .rulebook
                    .items
                    .get(&id)
                    .map(|item| item.name.clone())
                    .unwrap_or_else(|| id.clone());
                (id, name)
            })
            .collect()
    }

    /// The spells the fight can cast, as id and display name.
    pub fn combat_spells(&self) -> Vec<(String, String)> {
        self.engine
            .combat_spell_ids()
            .into_iter()
            .map(|id| {
                let name = self
                    .rulebook
                    .spells
                    .get(&id)
                    .map(|spell| spell.name.clone())
                    .unwrap_or_else(|| id.clone());
                (id, name)
            })
            .collect()
    }

    /// Use one consumable as the combat action. The round resolves, and a
    /// standing enemy answers.
    pub fn combat_use_item(&mut self, id: &str) -> Result<(), String> {
        let event = self
            .engine
            .combat_use_item(id)
            .map_err(|error| format!("that item does not work: {error}"))?;
        self.after(event);
        Ok(())
    }

    /// Cast one spell as the combat action. The call pays the cost, and a
    /// standing enemy answers.
    pub fn combat_cast_spell(&mut self, id: &str) -> Result<(), String> {
        let event = self
            .engine
            .combat_cast_spell(id)
            .map_err(|error| format!("that spell does not work: {error}"))?;
        self.after(event);
        Ok(())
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

    /// The picture the scene puts on the page: an image layout shows the
    /// scene picture, a dialog its portrait, and a prose layout nothing,
    /// even when the scene carries an `image` tag. The picture counts only
    /// when the game carries the file.
    pub fn page_picture(&self) -> Option<&str> {
        match self.scene.mode.as_str() {
            "image" => self.scene_image(),
            "dialog" => self.portrait_image(),
            _ => None,
        }
    }

    /// The check whose dice the overlay is showing.
    pub fn dice_check(&self) -> Option<&oink_core::CheckRecord> {
        self.dice_queue.front()
    }

    /// Take the shown check off the queue and say whether another follows.
    pub fn next_dice(&mut self) -> bool {
        self.dice_queue.pop_front();
        !self.dice_queue.is_empty()
    }

    /// The first words of the scene, for the label of a save.
    pub fn first_words(&self) -> Option<String> {
        self.scene
            .paragraphs
            .iter()
            .map(|runs| runs.iter().map(|run| run.text.as_str()).collect::<String>())
            .find(|text| !text.trim().is_empty())
    }

    /// The line above the prose: the speaker of a dialog scene, or the
    /// `# alt:` text of a picture the game does not carry.
    fn scene_heading(&self) -> Option<String> {
        match self.scene.mode.as_str() {
            "dialog" => {
                let id = self.scene.speaker.as_deref()?;
                let character = self.ui.characters.get(id);
                Some(
                    character
                        .map_or(id, |character| character.name.as_str())
                        .to_owned(),
                )
            }
            "image" if self.scene_image().is_none() => {
                Some(format!("[ {} ]", self.scene.alt.as_deref()?))
            }
            _ => None,
        }
    }

    /// The converted texture of a picture, when the game's art folder
    /// carries one.
    pub fn art_path(&self, name: &str) -> Option<String> {
        if !self.art_names.contains(name) {
            return None;
        }
        Some(format!("{}/art/{name}.t3x", self.art_root))
    }

    /// A picture exists when the archive carries it (a game packed the
    /// plain way) or the art index of the game names it (a game packed
    /// with `--no-images`).
    pub fn has_picture(&self, name: &str) -> bool {
        self.images.contains_key(name) || self.art_names.contains(name)
    }

    /// The scene picture, when the mode names one the game carries.
    fn scene_image(&self) -> Option<&str> {
        let name = self.scene.image.as_deref()?;
        self.has_picture(name).then_some(name)
    }

    /// The portrait of a dialog scene, by the `ui` block's character ids.
    fn portrait_image(&self) -> Option<&str> {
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
        self.has_picture(name).then_some(name)
    }

    /// Read one engine event into the scene and the prose blocks. Active
    /// checks with dice add no block: their rolls reach the dice overlay in
    /// M2, and a check without dice stays hidden, its calculation being a
    /// diagnostic. Passive checks show one compact result each, and the
    /// reader notices close the page.
    fn after(&mut self, event: oink_core::Event) {
        self.combat_actions = match &event {
            oink_core::Event::Combat { actions, .. } => actions.clone(),
            _ => Vec::new(),
        };
        let checks = self.engine.take_checks();
        let changes = self.engine.take_changes();
        self.scene = Scene::from_event(&event, checks);
        // The active map stays until a scene names another one.
        if let Some(map) = &self.scene.map {
            self.active_map = Some(map.clone());
        }
        // The overlay shows the rolls that have dice. A scene without the
        // tag shows no active check at all: its calculation is a diagnostic
        // the reader never sees.
        self.dice_queue = dice_queue_for(&self.scene);
        self.blocks = self
            .scene_heading()
            .map(|text| bold(&text))
            .into_iter()
            .collect();
        for paragraph in &self.scene.paragraphs {
            if paragraph.iter().any(|run| !run.text.trim().is_empty()) {
                self.blocks.push(paragraph.clone());
            }
        }
        for check in &self.scene.checks {
            if check.dice.is_none() {
                self.blocks
                    .push(plain(&reader::passive_result(check, &self.rulebook)));
            }
        }
        if let Some(combat) = &self.scene.combat {
            for line in combat.lines() {
                self.blocks.push(plain(&line));
            }
        }
        for change in &changes {
            if let Some(notice) = reader::notice(change, &self.rulebook) {
                self.blocks.push(plain(&notice.text));
                self.log.push(notice.text);
            }
        }
        if self.scene.ending {
            self.log.push(oink_bundle::THE_END.to_owned());
            self.blocks.push(plain(oink_bundle::THE_END));
        }
    }
}

/// One block of text without emphasis.
fn plain(text: &str) -> Vec<Run> {
    vec![Run {
        text: text.to_owned(),
        emphasis: Emphasis::default(),
    }]
}

/// One block of bold text.
fn bold(text: &str) -> Vec<Run> {
    vec![Run {
        text: text.to_owned(),
        emphasis: Emphasis {
            bold: true,
            italic: false,
        },
    }]
}

/// Read the texture index of the game from `<root>/art/index.txt`. An absent
/// index is fine: the game keeps its pictures inside the archive, or carries
/// none.
fn read_art_index(root: &str) -> BTreeSet<String> {
    std::fs::read_to_string(format!("{root}/art/index.txt"))
        .map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The checks whose dice the overlay shows, in roll order.
///
/// An ending scene carries its `# dice:` tag like any other, so a check that
/// ends the story reaches the overlay too.
fn dice_queue_for(scene: &Scene) -> std::collections::VecDeque<oink_core::CheckRecord> {
    let mut queue = std::collections::VecDeque::new();
    if scene.dice.as_deref() == Some("overlay") {
        for check in &scene.checks {
            if check.dice.is_some() {
                queue.push_back(check.clone());
            }
        }
    }
    queue
}

/// One line of a fixed panel, and whether it is a group heading.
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

/// Panel lines, with the group headings marked.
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

impl Story {
    /// The character sheet as panel lines.
    pub fn sheet_lines(&self) -> Vec<PanelLine> {
        let character = self.engine.character();
        panel_lines(content::Panel::sheet(&self.rulebook, &character, 1000).lines)
    }

    /// The carried items as panel lines.
    pub fn inventory_lines(&self) -> Vec<PanelLine> {
        let character = self.engine.character();
        panel_lines(content::Panel::inventory(&self.rulebook, &character, 1000).lines)
    }

    /// The session log, newest first, as panel lines.
    pub fn log_lines(&self) -> Vec<PanelLine> {
        let entries: Vec<&str> = self.log.entries().collect();
        panel_lines(content::Panel::log(entries, 1000).lines)
    }

    /// The active map, with the reader's place and the marked spots.
    pub fn map_view(&self) -> Option<MapView> {
        let id = self.active_map.as_deref()?;
        Some(MapView::new(&self.ui.maps, id, &self.engine.map_marks()))
    }

    /// The map page as text, for a map without a picture: the map name,
    /// then the legend.
    pub fn map_lines(&self) -> Vec<PanelLine> {
        let Some(map) = self.map_view() else {
            return vec![PanelLine::text("No map referenced yet.")];
        };
        let mut lines = vec![PanelLine {
            text: map.label.clone(),
            heading: true,
        }];
        lines.extend(
            map.legend()
                .into_iter()
                .map(|line| PanelLine::text(format!("{}{}", line.mark.lead(""), line.text))),
        );
        lines
    }

    /// The carried items, in display order (by name), as ids.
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

    /// What the item page shows about one carried item.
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
                .filter(|name| self.has_picture(name)),
        })
    }

    /// Restore a save state and show the scene it lands in. The file is the
    /// saves module's envelope: the raw engine snapshot (with its own
    /// version field) plus the map panel, and the label this module
    /// ignores.
    pub fn restore(&mut self, snapshot: &str) -> Result<(), String> {
        let state: StoryState = serde_json::from_str(snapshot)
            .map_err(|error| format!("the save does not load: {error}"))?;
        let event = self
            .engine
            .restore(&state.engine)
            .map_err(|error| format!("the save does not load: {error}"))?;
        self.after(event);
        // The engine does not know the map panel, so the saved value wins.
        self.active_map = state.active_map;
        Ok(())
    }
}

/// The parts of a save file the story reads: the raw engine snapshot and
/// the map panel. The label field is ignored here.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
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
    /// The item picture, when the rulebook names one the game carries.
    pub image: Option<String>,
}
