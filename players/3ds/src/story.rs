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
use oink_core::{CombatAction, Component, Engine, PageMap};
use oink_ui::config::{TextStyle, UiConfig};
use oink_ui::content;
use oink_ui::content::{Log, Scene};
use oink_ui::map::{page_map, MapView};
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
    /// The prose of the page: the paragraphs first, then the compact passive
    /// results, the fight lines, and the reader notices.
    pub blocks: Vec<Block>,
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
    /// What the last action of an extension page changed.
    pub page_notes: Vec<Block>,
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
            page_notes: Vec::new(),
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

    /// Send an action of the page that the story opened to its extension.
    pub fn play_extension(&mut self, action: &str) -> Result<(), String> {
        let event = self
            .engine
            .play_extension(action)
            .map_err(|error| format!("that does not work: {error}"))?;
        self.after(event);
        Ok(())
    }

    /// The content of the page `name`, when an extension draws it.
    pub fn extension_page(&self, name: &str) -> Option<Result<Component, String>> {
        let id = self.ui.pages.extension(name)?;
        Some(
            self.engine
                .extension_page(id, self.page_map().as_ref())
                .map_err(|error| error.to_string()),
        )
    }

    /// Send an action of the page `name` to its extension.
    pub fn extension_input(&mut self, name: &str, action: &str) -> Result<(), String> {
        let id = self
            .ui
            .pages
            .extension(name)
            .ok_or_else(|| format!("no extension draws the page {name}"))?
            .to_owned();
        let map = self.page_map();
        self.engine
            .extension_input(&id, map.as_ref(), action)
            .map_err(|error| format!("that does not work: {error}"))?;
        self.page_notes.clear();
        for change in &self.engine.take_changes() {
            if let Some(notice) = reader::notice(change, &self.rulebook) {
                self.page_notes.push(notice_block(&notice));
                self.log.push(notice.text);
            }
        }
        Ok(())
    }

    fn page_map(&self) -> Option<PageMap> {
        let id = self.active_map.as_deref()?;
        Some(page_map(&self.ui.maps, id, &self.engine.map_marks()))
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

    /// The running fight, when the scene shows one.
    pub fn combat(&self) -> Option<&content::CombatScene> {
        self.scene.combat.as_ref()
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

    /// The prose style of the speaker's mood, or normal when the scene has
    /// no mood variant with a style.
    fn mood_style(&self) -> TextStyle {
        self.scene
            .speaker
            .as_deref()
            .and_then(|id| self.ui.characters.get(id))
            .and_then(|character| {
                self.scene
                    .mood
                    .as_deref()
                    .and_then(|mood| character.moods.get(mood))
            })
            .and_then(|mood| mood.style)
            .unwrap_or_default()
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
            .map(|text| Block::new(None, &[(&text, BOLD)]))
            .into_iter()
            .collect();
        let style = self.mood_style();
        for paragraph in &self.scene.paragraphs {
            if paragraph.iter().any(|run| !run.text.trim().is_empty()) {
                let mut block = Block::from_runs(paragraph);
                apply_style(&mut block, style);
                self.blocks.push(block);
            }
        }
        for check in &self.scene.checks {
            if check.dice.is_none() {
                self.blocks.push(check_block(check, &self.rulebook));
            }
        }
        if let Some(combat) = &self.scene.combat {
            self.blocks.extend(fight_blocks(combat));
        }
        for change in &changes {
            if let Some(notice) = reader::notice(change, &self.rulebook) {
                self.blocks.push(notice_block(&notice));
                self.log.push(notice.text);
            }
        }
        if self.scene.ending {
            self.log.push(oink_bundle::THE_END.to_owned());
            self.blocks
                .push(Block::new(None, &[(oink_bundle::THE_END, Look::default())]));
        }
    }
}

/// How a piece of the reading page looks: its emphasis, the lighter grey of
/// the reader's lines, and the grey wash behind the words that matter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    pub emphasis: Emphasis,
    pub muted: bool,
    pub washed: bool,
}

pub const BOLD: Look = Look {
    emphasis: Emphasis {
        bold: true,
        italic: false,
    },
    muted: false,
    washed: false,
};

pub const MUTED: Look = Look {
    emphasis: Emphasis {
        bold: false,
        italic: false,
    },
    muted: true,
    washed: false,
};

/// The faint italic of hints and empty values, like the desktop theme's
/// `.hint` and `.none`.
pub const HINT: Look = Look {
    emphasis: Emphasis {
        bold: false,
        italic: true,
    },
    muted: true,
    washed: false,
};

/// One run of text with one look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub look: Look,
}

/// The mark in front of a check, fight, or notice line, as the Kobo player
/// draws it. Each mark is a texture in `romfs:/marks`, because the console
/// font has none of these symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Die,
    Swords,
    Item,
    Perk,
    Ability,
    Condition,
    Gain,
    Loss,
    Rules,
}

impl Mark {
    pub fn stem(self) -> &'static str {
        match self {
            Self::Die => "die",
            Self::Swords => "swords",
            Self::Item => "item",
            Self::Perk => "perk",
            Self::Ability => "ability",
            Self::Condition => "condition",
            Self::Gain => "gain",
            Self::Loss => "loss",
            Self::Rules => "rules",
        }
    }
}

/// One block of the reading page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub mark: Option<Mark>,
    pub pieces: Vec<Piece>,
}

impl Block {
    fn new(mark: Option<Mark>, pieces: &[(&str, Look)]) -> Self {
        Self {
            mark,
            pieces: pieces
                .iter()
                .filter(|(text, _)| !text.is_empty())
                .map(|(text, look)| Piece {
                    text: (*text).to_owned(),
                    look: *look,
                })
                .collect(),
        }
    }

    fn from_runs(runs: &[Run]) -> Self {
        Self {
            mark: None,
            pieces: runs
                .iter()
                .map(|run| Piece {
                    text: run.text.clone(),
                    look: Look {
                        emphasis: run.emphasis,
                        ..Look::default()
                    },
                })
                .collect(),
        }
    }
}

/// Applies the mood style of the speaker to one prose block, keeping the
/// emphasis the markup already set.
fn apply_style(block: &mut Block, style: TextStyle) {
    for piece in &mut block.pieces {
        match style {
            TextStyle::Normal => {}
            TextStyle::Bold => piece.look.emphasis.bold = true,
            TextStyle::Italic => piece.look.emphasis.italic = true,
            TextStyle::Dim => piece.look.muted = true,
        }
    }
}

/// A passive check: the die mark, the line in muted grey, and the outcome
/// word washed, bold for a success and italic for a failure.
fn check_block(check: &oink_core::CheckRecord, rulebook: &Rulebook) -> Block {
    let text = reader::passive_result(check, rulebook);
    let word = reader::outcome_word(&check.outcome);
    let Some(at) = text.find(&format!(": {word}")).map(|at| at + 2) else {
        return Block::new(Some(Mark::Die), &[(&text, MUTED)]);
    };
    let end = at + word.len();
    let outcome = outcome_look(&check.outcome);
    Block::new(
        Some(Mark::Die),
        &[
            (&text[..at], MUTED),
            (&text[at..end], outcome),
            (&text[end..], MUTED),
        ],
    )
}

/// The look of a check outcome: washed, bold for a success and italic for a
/// failure, and both for a critical failure.
pub fn outcome_look(outcome: &str) -> Look {
    let failed = matches!(outcome, "fail" | "failure" | "critical_failure");
    Look {
        emphasis: Emphasis {
            bold: !failed || outcome == "critical_failure",
            italic: failed,
        },
        muted: false,
        washed: true,
    }
}

/// A running fight: the swords mark with both fighters, a fighter close to
/// defeat washed, then the lines of the last round in muted grey.
fn fight_blocks(combat: &content::CombatScene) -> Vec<Block> {
    let fighter = |fighter: &oink_core::Combatant| {
        let low = fighter.hp_max > 0 && fighter.hp * 4 <= fighter.hp_max;
        (
            format!("{} {}/{}", fighter.name, fighter.hp, fighter.hp_max),
            Look {
                washed: low,
                ..BOLD
            },
        )
    };
    let (player, player_look) = fighter(&combat.player);
    let (enemy, enemy_look) = fighter(&combat.enemy);
    let mut blocks = vec![Block::new(
        Some(Mark::Swords),
        &[
            (&player, player_look),
            (" vs ", MUTED),
            (&enemy, enemy_look),
        ],
    )];
    blocks.extend(
        combat
            .round
            .iter()
            .map(|line| Block::new(None, &[(line, MUTED)])),
    );
    blocks
}

/// A reader notice: the mark of its subject, and the line washed.
fn notice_block(notice: &reader::ReaderNotice) -> Block {
    use reader::{NoticeKind, NoticeSubject};
    let mark = match (notice.subject, notice.kind) {
        (NoticeSubject::Item, _) => Mark::Item,
        (NoticeSubject::Perk, _) => Mark::Perk,
        (NoticeSubject::Ability, _) => Mark::Ability,
        (NoticeSubject::Condition, _) => Mark::Condition,
        (NoticeSubject::Resource, NoticeKind::Loss) => Mark::Loss,
        (NoticeSubject::Resource, _) => Mark::Gain,
        (NoticeSubject::Rules, _) => Mark::Rules,
    };
    Block::new(
        Some(mark),
        &[(
            &notice.text,
            Look {
                washed: true,
                ..Look::default()
            },
        )],
    )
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

    /// The name of an ability, from the rulebook, or its id when the
    /// rulebook does not name it.
    pub fn ability_name(&self, id: &str) -> String {
        self.rulebook
            .abilities
            .get(id)
            .map_or_else(|| id.to_owned(), |ability| ability.name.clone())
    }

    /// The values of the top bar, as the reading page shows them.
    pub fn top_values(&self) -> Vec<content::BarValue> {
        self.bar_values(&self.ui.top_bar)
    }

    /// The values of the bottom bar, as the reading page shows them.
    pub fn bottom_values(&self) -> Vec<content::BarValue> {
        self.bar_values(&self.ui.bottom_bar)
    }

    fn bar_values(&self, bar: &oink_ui::BarConfig) -> Vec<content::BarValue> {
        if bar.hidden {
            return Vec::new();
        }
        content::Header::new(&self.rulebook, &self.engine.character(), &bar.stats).values
    }

    /// The active map, with the reader's place and the marked spots.
    pub fn map_view(&self) -> Option<MapView> {
        let id = self.active_map.as_deref()?;
        Some(MapView::new(&self.ui.maps, id, &self.engine.map_marks()))
    }

    /// The picture of the active map, when the game includes it. The Map
    /// view shows it full page.
    pub fn map_picture(&self) -> Option<String> {
        let name = self.map_view()?.image?;
        self.has_picture(&name).then_some(name)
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
        self.inventory_entries()
            .into_iter()
            .map(|entry| entry.id)
            .collect()
    }

    /// The carried items, in display order (by name), with the fields the
    /// inventory list shows and the picture when the game carries one.
    pub fn inventory_entries(&self) -> Vec<InventoryEntry> {
        let mut items: Vec<(String, String, InventoryEntry)> = self
            .engine
            .character()
            .item_stacks()
            .filter_map(|(id, count)| {
                let definition = self.rulebook.items.get(id)?;
                let image = definition
                    .image
                    .clone()
                    .filter(|name| self.has_picture(name));
                Some((
                    definition.name.clone(),
                    id.to_string(),
                    InventoryEntry {
                        id: id.to_string(),
                        name: definition.name.clone(),
                        description: definition.description.clone(),
                        count,
                        weight: definition.weight,
                        image,
                    },
                ))
            })
            .collect();
        items.sort_by(|left, right| (&left.0, &left.1).cmp(&(&right.0, &right.1)));
        items.into_iter().map(|(_, _, entry)| entry).collect()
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

/// One carried item in the inventory list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryEntry {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub count: u32,
    pub weight: u32,
    /// The item picture, when the rulebook names one the game carries.
    pub image: Option<String>,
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
