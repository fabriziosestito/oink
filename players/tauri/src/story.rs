use std::collections::BTreeMap;
use std::rc::Rc;

use oink_bundle::Archive;
use oink_core::data::GameData;
use oink_core::markup::Run;
use oink_core::oink_rulebook::{DiceRoll, Die, RollKind, Rulebook};
use oink_core::{CheckRecord, CombatAction, Component, Engine, Event, PageMap};
use oink_ui::config::{BarConfig, CharacterConfig, TextStyle, UiConfig};
use oink_ui::content::{Header, Log, Panel, Scene, Tone};
use oink_ui::map::{page_map, LegendMark, MapView};
use oink_ui::pages::PageIcon;
use oink_ui::reader::{self, NoticeKind, NoticeSubject};
use serde::{Deserialize, Serialize};

const MOST_PIXELS: usize = 32_000_000;

pub struct Story {
    title: String,
    archive: Archive,
    engine: Engine,
    rulebook: Rc<Rulebook>,
    ui: UiConfig,
    scene: Scene,
    actions: Vec<CombatAction>,
    notes: Vec<Note>,
    log: Log,
    active_map: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub warning: Option<String>,
    pub title: String,
    pub speaker: Option<String>,
    pub style: &'static str,
    pub picture: Option<Picture>,
    pub missing_picture_alt: Option<String>,
    pub paragraphs: Vec<Vec<Piece>>,
    pub notes: Vec<Note>,
    pub fight: Option<Fight>,
    pub choices: Vec<Choice>,
    pub ending: bool,
    pub rolls: Vec<Roll>,
    pub top: Vec<Value>,
    pub bottom: Vec<Value>,
    pub buttons: Vec<String>,
    pub map: Option<Map>,
    pub sheet: Vec<Group>,
    pub items: Vec<Item>,
    /// The pages that extensions draw, by their name in the bars.
    pub pages: BTreeMap<String, ExtensionPage>,
    /// The page of the extension that the story opened.
    pub extension: Option<Component>,
    pub log: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ExtensionPage {
    /// The title and the icon of a page that the player does not have itself.
    pub title: Option<String>,
    pub icon: Option<PageIcon>,
    pub content: Component,
}

#[derive(Debug, Serialize)]
pub struct Picture {
    pub name: String,
    pub alt: String,
    pub place: Place,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Scene,
    Left,
    Right,
}

#[derive(Debug, Serialize)]
pub struct Piece {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Note {
    pub mark: &'static str,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct Fight {
    pub player: Fighter,
    pub enemy: Fighter,
    pub round: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Fighter {
    pub name: String,
    pub hp: i32,
    pub hp_max: i32,
    pub attack: String,
}

#[derive(Debug, Serialize)]
pub struct Choice {
    pub pieces: Vec<Piece>,
    pub pick: Option<Pick>,
}

#[derive(Debug, Serialize)]
pub struct Pick {
    pub kind: &'static str,
    pub options: Vec<Named>,
}

#[derive(Debug, Serialize)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct Roll {
    pub ability: String,
    pub dice: Vec<Face>,
    pub total: i32,
    pub score: i32,
    pub target: i32,
    pub outcome: String,
    pub failed: bool,
}

#[derive(Debug, Serialize)]
pub struct Face {
    pub photo: Option<String>,
    pub label: String,
    pub kept: bool,
}

#[derive(Debug, Serialize)]
pub struct Value {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct Map {
    pub label: String,
    pub image: Option<String>,
    pub markers: Vec<Marker>,
    pub legend: Vec<Legend>,
}

#[derive(Debug, Serialize)]
pub struct Marker {
    pub kind: MarkerKind,
    pub x_percent: u8,
    pub y_percent: u8,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MarkerKind {
    Here,
    Number(usize),
}

#[derive(Debug, Serialize)]
pub struct Legend {
    pub mark: String,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct Group {
    pub title: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Item {
    pub name: String,
    pub count: u32,
    pub weight: u32,
    pub description: Option<String>,
    pub image: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Save {
    pub engine: String,
    pub active_map: Option<String>,
    pub label: String,
}

impl Story {
    pub fn open(archive: Archive, seed: Option<u64>) -> Result<Self, String> {
        let data = GameData::from_yaml(&archive.config, &archive.rulebook)
            .map_err(|error| format!("The rulebook does not load: {error}"))?;
        let rulebook = Rc::clone(&data.rulebook);
        let title = title_of(&archive, &data.config.title);
        let mut engine = engine_of(&archive, data)?;
        if let Some(seed) = seed {
            engine.set_seed(seed);
        }
        let ui = UiConfig::from_config(&archive.config)
            .map_err(|error| format!("The ui block does not load: {error}"))?;
        ui.validate(&rulebook)
            .map_err(|error| format!("The ui block is not valid: {error}"))?;
        let mut story = Self {
            title,
            archive,
            engine,
            rulebook,
            ui,
            scene: Scene::default(),
            actions: Vec::new(),
            notes: Vec::new(),
            log: Log::default(),
            active_map: None,
        };
        let event = story
            .engine
            .start()
            .map_err(|error| format!("The story does not start: {error}"))?;
        story.read(&event);
        Ok(story)
    }

    pub fn choose(&mut self, index: usize) -> Result<(), String> {
        let event = self.engine.choose(index).map_err(refused)?;
        self.read(&event);
        Ok(())
    }

    pub fn use_item(&mut self, id: &str) -> Result<(), String> {
        let event = self.engine.combat_use_item(id).map_err(refused)?;
        self.read(&event);
        Ok(())
    }

    pub fn cast_spell(&mut self, id: &str) -> Result<(), String> {
        let event = self.engine.combat_cast_spell(id).map_err(refused)?;
        self.read(&event);
        Ok(())
    }

    pub fn extension_input(&mut self, page: &str, action: &str) -> Result<(), String> {
        let id = self
            .ui
            .pages
            .extension(page)
            .ok_or_else(|| format!("No extension draws the page {page}."))?;
        let map = self.page_map();
        self.engine
            .extension_input(id, map.as_ref(), action)
            .map_err(refused)?;
        self.note_changes();
        Ok(())
    }

    pub fn play_extension(&mut self, action: &str) -> Result<(), String> {
        let event = self.engine.play_extension(action).map_err(refused)?;
        self.read(&event);
        Ok(())
    }

    pub fn save(&self) -> Result<Save, String> {
        let engine = self
            .engine
            .snapshot()
            .map_err(|error| format!("The game does not save: {error}"))?;
        let label = self
            .scene
            .paragraphs
            .iter()
            .map(|runs| runs.iter().map(|run| run.text.as_str()).collect::<String>())
            .find(|text| !text.trim().is_empty())
            .unwrap_or_else(|| self.title.clone());
        Ok(Save {
            engine,
            active_map: self.active_map.clone(),
            label,
        })
    }

    pub fn restore(&mut self, save: &Save) -> Result<(), String> {
        let event = self
            .engine
            .restore(&save.engine)
            .map_err(|error| format!("The save does not load: {error}"))?;
        self.read(&event);
        self.active_map.clone_from(&save.active_map);
        Ok(())
    }

    pub fn rewind(&mut self, before: &Save) -> Result<(), String> {
        let data = GameData::from_yaml(&self.archive.config, &self.archive.rulebook)
            .map_err(|error| error.to_string())?;
        self.engine = engine_of(&self.archive, data)?;
        let (log, notes) = (
            std::mem::take(&mut self.log),
            std::mem::take(&mut self.notes),
        );
        self.restore(before)?;
        self.log = log;
        self.notes = notes;
        Ok(())
    }

    pub fn image(&self, name: &str) -> Option<&[u8]> {
        let bytes = self.archive.images.get(name)?;
        let huge = imagesize::blob_size(bytes)
            .is_ok_and(|size| size.width.saturating_mul(size.height) > MOST_PIXELS);
        (!huge).then_some(bytes)
    }

    fn read(&mut self, event: &Event) {
        self.actions = match event {
            Event::Combat { actions, .. } => actions.clone(),
            _ => Vec::new(),
        };
        let checks = self.engine.take_checks();
        self.scene = Scene::from_event(event, checks);
        if let Some(map) = &self.scene.map {
            self.active_map = Some(map.clone());
        }
        self.notes = self
            .scene
            .checks
            .iter()
            .filter(|check| check.dice.is_none())
            .map(|check| Note {
                mark: "die",
                text: reader::passive_result(check, &self.rulebook),
            })
            .collect();
        self.note_changes();
        if self.scene.ending {
            self.log.push(oink_bundle::THE_END);
        }
    }

    /// Show what changed since the last step below the scene, and log it.
    fn note_changes(&mut self) {
        for change in self.engine.take_changes() {
            if let Some(notice) = reader::notice(&change, &self.rulebook) {
                self.log.push(notice.text.clone());
                self.notes.push(Note {
                    mark: mark_of(notice.subject, notice.kind),
                    text: notice.text,
                });
            }
        }
    }

    pub fn page(&self) -> Page {
        let (pages, warning) = self.extension_pages();
        let picture = self.picture();
        let missing_picture_alt = (picture.is_none() && self.scene.mode == "image")
            .then(|| self.scene.alt.clone())
            .flatten();
        Page {
            warning,
            pages,
            extension: self.scene.extension.clone(),
            title: self.title.clone(),
            speaker: self.speaker(),
            style: self.style(),
            picture,
            missing_picture_alt,
            paragraphs: self
                .scene
                .paragraphs
                .iter()
                .filter(|runs| runs.iter().any(|run| !run.text.trim().is_empty()))
                .map(|runs| pieces(runs))
                .collect(),
            notes: self.notes.clone(),
            fight: self.fight(),
            choices: self.choices(),
            ending: self.scene.ending,
            rolls: self.rolls(),
            top: self.values(&self.ui.top_bar),
            bottom: self.values(&self.ui.bottom_bar),
            buttons: self.buttons(),
            map: self.map(),
            sheet: self.sheet(),
            items: self.items(),
            log: self.log.entries().rev().map(str::to_owned).collect(),
        }
    }

    /// The pages that extensions draw, and the problem of a script. A standard
    /// page with a problem is left out, so the reader gets the plain one.
    fn extension_pages(&self) -> (BTreeMap<String, ExtensionPage>, Option<String>) {
        let map = self.page_map();
        let mut pages = BTreeMap::new();
        let mut warning = None;
        for name in self.ui.pages.names() {
            let Some(id) = self.ui.pages.extension(name) else {
                continue;
            };
            let new = self.ui.pages.new_page(name);
            let content = match self.engine.extension_page(id, map.as_ref()) {
                Ok(content) => content,
                Err(error) if new.is_some() => Component::Text {
                    text: error.to_string(),
                    dim: true,
                },
                Err(error) => {
                    warning = Some(error.to_string());
                    continue;
                }
            };
            pages.insert(
                name.to_owned(),
                ExtensionPage {
                    title: new.map(|page| page.title.clone()),
                    icon: new.map(|page| page.icon),
                    content,
                },
            );
        }
        (pages, warning)
    }

    fn page_map(&self) -> Option<PageMap> {
        let id = self.active_map.as_deref()?;
        Some(page_map(&self.ui.maps, id, &self.engine.map_marks()))
    }

    fn character(&self, id: Option<&str>) -> Option<&CharacterConfig> {
        self.ui.characters.get(id?)
    }

    fn speaker(&self) -> Option<String> {
        if self.scene.mode != "dialog" {
            return None;
        }
        let id = self.scene.speaker.as_deref()?;
        let name = self
            .character(Some(id))
            .map_or(id, |character| character.name.as_str());
        Some(name.to_owned())
    }

    fn style(&self) -> &'static str {
        let style = self
            .character(self.scene.speaker.as_deref())
            .and_then(|character| character.moods.get(self.scene.mood.as_deref()?))
            .and_then(|mood| mood.style)
            .unwrap_or_default();
        match style {
            TextStyle::Normal => "normal",
            TextStyle::Bold => "bold",
            TextStyle::Italic => "italic",
            TextStyle::Dim => "dim",
        }
    }

    fn picture(&self) -> Option<Picture> {
        let (name, alt, place) = match self.scene.mode.as_str() {
            "image" => (
                self.scene.image.as_deref()?,
                self.scene.alt.clone().unwrap_or_default(),
                Place::Scene,
            ),
            "dialog" => {
                let id = self.scene.portrait.as_deref();
                let character = self.character(id.or(self.scene.speaker.as_deref()))?;
                let mood = self
                    .scene
                    .mood
                    .as_deref()
                    .and_then(|mood| character.moods.get(mood))
                    .and_then(|mood| mood.portrait.as_deref());
                let side = match self.scene.side.as_deref() {
                    Some("right") => Place::Right,
                    _ => Place::Left,
                };
                (
                    mood.or(character.portrait.as_deref())?,
                    character.name.clone(),
                    side,
                )
            }
            _ => return None,
        };
        self.archive.images.contains_key(name).then(|| Picture {
            name: name.to_owned(),
            alt,
            place,
        })
    }

    fn fight(&self) -> Option<Fight> {
        let combat = self.scene.combat.as_ref()?;
        let fighter = |fighter: &oink_core::Combatant| Fighter {
            name: fighter.name.clone(),
            hp: fighter.hp,
            hp_max: fighter.hp_max,
            attack: fighter.attack.clone(),
        };
        Some(Fight {
            player: fighter(&combat.player),
            enemy: fighter(&combat.enemy),
            round: combat.round.clone(),
        })
    }

    fn choices(&self) -> Vec<Choice> {
        self.scene
            .choices
            .iter()
            .enumerate()
            .map(|(index, runs)| Choice {
                pieces: pieces(runs),
                pick: match self.actions.get(index) {
                    Some(CombatAction::UseItem) => Some(Pick {
                        kind: "item",
                        options: named(self.engine.combat_item_ids(), |id| {
                            self.rulebook.items.get(id).map(|item| item.name.clone())
                        }),
                    }),
                    Some(CombatAction::Special) => Some(Pick {
                        kind: "spell",
                        options: named(self.engine.combat_spell_ids(), |id| {
                            self.rulebook.spells.get(id).map(|spell| spell.name.clone())
                        }),
                    }),
                    _ => None,
                },
            })
            .collect()
    }

    fn rolls(&self) -> Vec<Roll> {
        if self.scene.dice.as_deref() != Some("overlay") {
            return Vec::new();
        }
        self.scene
            .checks
            .iter()
            .filter_map(|check| Some(self.roll(check, check.dice.as_ref()?)))
            .collect()
    }

    fn roll(&self, check: &CheckRecord, roll: &DiceRoll) -> Roll {
        Roll {
            ability: self
                .rulebook
                .abilities
                .get(&check.ability)
                .map_or_else(|| check.ability.clone(), |ability| ability.name.clone()),
            dice: roll
                .dice
                .iter()
                .enumerate()
                .map(|(index, face)| {
                    let tens = roll.kind == RollKind::Percentile && index == 0;
                    Face {
                        photo: photo_of(roll.kind, roll.die, index, *face),
                        label: if tens {
                            format!("{face}0")
                        } else {
                            face.to_string()
                        },
                        kept: roll.kept.get(index).copied().unwrap_or(true),
                    }
                })
                .collect(),
            total: roll.total,
            score: check.score,
            target: check.target,
            outcome: reader::outcome_word(&check.outcome),
            failed: matches!(
                check.outcome.as_str(),
                "fail" | "failure" | "critical_failure"
            ),
        }
    }

    fn values(&self, bar: &BarConfig) -> Vec<Value> {
        if bar.hidden {
            return Vec::new();
        }
        Header::new(&self.rulebook, &self.engine.character(), &bar.stats)
            .values
            .into_iter()
            .map(|value| Value {
                label: value.label,
                value: value.value,
            })
            .collect()
    }

    fn buttons(&self) -> Vec<String> {
        let mut buttons: Vec<String> = Vec::new();
        for bar in [&self.ui.top_bar, &self.ui.bottom_bar] {
            for button in bar.buttons.iter().filter(|_| !bar.hidden) {
                if button != "menu" && !buttons.contains(button) {
                    buttons.push(button.clone());
                }
            }
        }
        buttons
    }

    fn map(&self) -> Option<Map> {
        let id = self.active_map.as_deref()?;
        let view = MapView::new(&self.ui.maps, id, &self.engine.map_marks());
        let numbered = view
            .marked
            .iter()
            .filter_map(|spot| spot.at)
            .enumerate()
            .map(|(index, (x, y))| Marker {
                kind: MarkerKind::Number(index + 1),
                x_percent: x,
                y_percent: y,
            });
        let here = view
            .here
            .iter()
            .filter_map(|spot| spot.at)
            .map(|(x, y)| Marker {
                kind: MarkerKind::Here,
                x_percent: x,
                y_percent: y,
            });
        Some(Map {
            markers: numbered.chain(here).collect(),
            legend: view
                .legend()
                .into_iter()
                .map(|line| Legend {
                    mark: match line.mark {
                        LegendMark::Here => "here".to_owned(),
                        LegendMark::Number(number) => number.to_string(),
                        LegendMark::Unnamed => "·".to_owned(),
                    },
                    text: line.text,
                })
                .collect(),
            image: view
                .image
                .filter(|name| self.archive.images.contains_key(name)),
            label: view.label,
        })
    }

    fn sheet(&self) -> Vec<Group> {
        let panel = Panel::sheet(&self.rulebook, &self.engine.character(), usize::MAX);
        let mut groups: Vec<Group> = Vec::new();
        for line in panel.lines {
            let heading = line.spans.iter().all(|span| span.tone == Tone::Accent);
            match groups.last_mut() {
                Some(group) if !heading => group.lines.push(line.text()),
                _ => groups.push(Group {
                    title: line.text(),
                    lines: Vec::new(),
                }),
            }
        }
        groups
    }

    fn items(&self) -> Vec<Item> {
        let mut items: Vec<Item> = self
            .engine
            .character()
            .item_stacks()
            .filter_map(|(id, count)| {
                let item = self.rulebook.items.get(id)?;
                Some(Item {
                    name: item.name.clone(),
                    count,
                    weight: item.weight,
                    description: item.description.clone(),
                    image: item
                        .image
                        .clone()
                        .filter(|name| self.archive.images.contains_key(name)),
                })
            })
            .collect();
        items.sort_by(|left, right| left.name.cmp(&right.name));
        items
    }
}

fn engine_of(archive: &Archive, data: GameData) -> Result<Engine, String> {
    Engine::from_json(
        &archive.story_json,
        data.with_scripts(archive.scripts.clone()),
    )
    .map_err(|error| format!("The story does not load: {error}"))
}

pub fn title_of(archive: &Archive, configured: &str) -> String {
    if configured.trim().is_empty() {
        archive.title.clone()
    } else {
        configured.to_owned()
    }
}

fn refused(error: oink_core::EngineError) -> String {
    format!("That choice does not work: {error}")
}

fn pieces(runs: &[Run]) -> Vec<Piece> {
    runs.iter()
        .map(|run| Piece {
            text: run.text.clone(),
            bold: run.emphasis.bold,
            italic: run.emphasis.italic,
        })
        .collect()
}

fn named(ids: Vec<String>, name: impl Fn(&str) -> Option<String>) -> Vec<Named> {
    ids.into_iter()
        .map(|id| Named {
            name: name(&id).unwrap_or_else(|| id.clone()),
            id,
        })
        .collect()
}

fn mark_of(subject: NoticeSubject, kind: NoticeKind) -> &'static str {
    match (subject, kind) {
        (NoticeSubject::Item, _) => "item",
        (NoticeSubject::Perk, _) => "perk",
        (NoticeSubject::Ability, _) => "ability",
        (NoticeSubject::Condition, _) => "condition",
        (NoticeSubject::Resource, NoticeKind::Loss) => "loss",
        (NoticeSubject::Resource, _) => "gain",
        (NoticeSubject::Rules, _) => "rules",
    }
}

fn photo_of(kind: RollKind, die: Die, index: usize, face: u16) -> Option<String> {
    let (prefix, sides) = match (kind, index) {
        (RollKind::Percentile, 0) => return (face <= 9).then(|| format!("d10_{face}0")),
        (RollKind::Percentile, 1) => return (face <= 9).then(|| format!("d10_{face}")),
        (RollKind::Percentile, _) => return None,
        _ => match die {
            Die::D2 | Die::D4 => ("d4", 4),
            Die::D6 => ("d6", 6),
            Die::D8 | Die::D10 => ("d10", 10),
            Die::D12 | Die::D20 => ("d20", 20),
            Die::Percentile => return None,
        },
    };
    (1..=sides)
        .contains(&face)
        .then(|| format!("{prefix}_{face}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The Sealed Tower after its creation page, with `from` replaced in the
    /// script of one extension.
    fn tower(script: &str, from: &str, to: &str) -> Story {
        let mut archive = Archive::pack(Path::new("../../examples/sealed-tower")).unwrap();
        let source = archive.scripts.get_mut(script).unwrap();
        assert!(source.contains(from));
        *source = source.replace(from, to);
        let mut story = Story::open(archive, Some(7)).unwrap();
        for action in ["preset:burglar", "done"] {
            story.play_extension(action).unwrap();
        }
        story
    }

    #[test]
    fn a_page_of_an_extension_takes_its_actions() {
        let mut story = tower("extensions/backpack.rhai", "", "");
        let before = story.page();
        assert!(before.warning.is_none());
        assert!(before.pages["spells"].title.is_some());
        assert!(before.pages["inventory"].title.is_none());
        story.extension_input("inventory", "take:rod").unwrap();
        let after = story.page();
        assert_ne!(
            before.pages["inventory"].content,
            after.pages["inventory"].content
        );
        assert!(story.extension_input("inventory", "take:moon").is_err());
        assert!(story.extension_input("sheet", "take:rod").is_err());
    }

    #[test]
    fn a_failed_view_leaves_the_plain_page_and_says_why() {
        let view = "fn view(state, hero) {";
        let story = tower(
            "extensions/backpack.rhai",
            view,
            &format!("{view} throw \"torn\";"),
        );
        let page = story.page();
        assert!(!page.pages.contains_key("inventory"));
        assert!(page.warning.unwrap().contains("torn"));
    }

    #[test]
    fn a_minigame_that_does_not_start_leaves_the_choices() {
        let start = "fn start(state, hero, argument) {";
        let mut story = tower(
            "extensions/lockpick.rhai",
            start,
            &format!("{start} throw \"jammed\";"),
        );
        story.choose(1).unwrap();
        let before = story.page();
        let lock = before
            .choices
            .iter()
            .position(|choice| format!("{choice:?}").contains("Pick the lock"))
            .unwrap();
        assert!(story.choose(lock).unwrap_err().contains("jammed"));
        let after = story.page();
        assert!(after.extension.is_none());
        assert_eq!(before.choices.len(), after.choices.len());
        story.choose(0).unwrap();
    }
}
