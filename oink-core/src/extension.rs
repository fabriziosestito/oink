//! Extensions: scripts in a game bundle that draw pages or change checks.
//!
//! A script never draws. It returns a tree of [`Component`] values, and each
//! player draws them in its own way.

#[cfg(feature = "extensions")]
mod script;

#[cfg(not(feature = "extensions"))]
use crate::{data::GameData, engine::EngineError};
use oink_rulebook::{Character, StateChange};
#[cfg(not(feature = "extensions"))]
use oink_rulebook::{CheckHooks, Dice};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[cfg(not(feature = "extensions"))]
use std::rc::Rc;

#[cfg(feature = "extensions")]
const MAX_DEPTH: usize = 8;
#[cfg(feature = "extensions")]
const MAX_COMPONENTS: usize = 600;
#[cfg(feature = "extensions")]
const MAX_BOARD_SIDE: u16 = 24;
#[cfg(feature = "extensions")]
const MAX_BOARDS: usize = 24;
#[cfg(feature = "extensions")]
const MAX_ROW: usize = 24;
#[cfg(feature = "extensions")]
const MAX_LABEL: usize = 200;
#[cfg(feature = "extensions")]
const MAX_DETAIL: usize = 1000;
#[cfg(feature = "extensions")]
const MAX_PAGE_TEXT: usize = 16 * 1024;
#[cfg(feature = "extensions")]
const MAX_LINES: usize = 1000;

/// One entry of the `extensions` list in `config.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionConfig {
    pub id: String,
    /// The script, relative to the bundle directory.
    pub script: String,
    /// Pictures that only the script names, so `oink pack` includes them.
    #[serde(default)]
    pub pictures: Vec<String>,
}

/// The map that an extension page can show. The player builds it, because the
/// maps belong to the `ui` block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageMap {
    pub id: String,
    pub label: String,
    /// The picture, relative to the bundle directory. Empty without one.
    pub image: String,
    pub here: Option<PageSpot>,
    pub marked: Vec<PageSpot>,
}

/// One spot of a [`PageMap`]. A spot that the map does not name has no place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageSpot {
    pub id: String,
    pub label: String,
    /// The place on the picture, in percent of its width and height.
    pub x: Option<u8>,
    pub y: Option<u8>,
}

/// One part of an extension page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Component {
    Heading {
        text: String,
    },
    Text {
        text: String,
        #[serde(default)]
        dim: bool,
    },
    Button {
        label: String,
        action: String,
    },
    Bar {
        label: String,
        value: i32,
        max: i32,
    },
    Picture {
        image: String,
        #[serde(default)]
        alt: String,
    },
    List {
        entries: Vec<Entry>,
    },
    Row {
        children: Vec<Component>,
    },
    Column {
        children: Vec<Component>,
    },
    /// A free area. The script gives every piece its place and size, in units
    /// of the board, and a later piece covers an earlier one.
    Board {
        columns: u16,
        rows: u16,
        pieces: Vec<Piece>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub label: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub selected: bool,
    /// Part of the background, such as an empty slot.
    #[serde(default)]
    pub dim: bool,
}

impl Entry {
    fn line(&self) -> String {
        if self.detail.is_empty() {
            self.label.clone()
        } else {
            format!("{}, {}", self.label, self.detail)
        }
    }
}

#[cfg(feature = "extensions")]
impl Piece {
    fn covers(&self, other: &Self) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.x + self.width >= other.x + other.width
            && self.y + self.height >= other.y + other.height
    }
}

impl Component {
    /// Drop each piece that a later one hides, so no player offers an action
    /// that the reader cannot see.
    #[cfg(feature = "extensions")]
    fn drop_covered_pieces(&mut self) {
        match self {
            Component::Row { children } | Component::Column { children } => {
                children.iter_mut().for_each(Self::drop_covered_pieces);
            }
            Component::Board { pieces, .. } => {
                let mut seen: Vec<Piece> = Vec::new();
                for piece in pieces.drain(..).rev() {
                    if !seen.iter().any(|above| above.covers(&piece)) {
                        seen.push(piece);
                    }
                }
                seen.reverse();
                *pieces = seen;
            }
            _ => {}
        }
    }

    /// Replace the control characters, which some players cannot draw. Only a
    /// text keeps its line breaks.
    #[cfg(feature = "extensions")]
    fn clean(&mut self) {
        match self {
            Self::Text { text, .. } => clean(text, true),
            Self::Heading { text } => clean(text, false),
            Self::Button { label, .. } | Self::Bar { label, .. } => clean(label, false),
            Self::Picture { alt, .. } => clean(alt, false),
            Self::List { entries } => {
                for entry in entries {
                    clean(&mut entry.label, false);
                    clean(&mut entry.detail, false);
                }
            }
            Self::Board { pieces, .. } => {
                for piece in pieces {
                    clean(&mut piece.label, false);
                }
            }
            Self::Row { children } | Self::Column { children } => {
                children.iter_mut().for_each(Self::clean);
            }
        }
    }

    /// The labels, the longer texts, and the actions of this part alone.
    #[cfg(feature = "extensions")]
    fn words(&self) -> (Vec<&str>, Vec<&str>, Vec<&str>) {
        let (mut labels, mut texts, mut actions) = (Vec::new(), Vec::new(), Vec::new());
        match self {
            Self::Text { text, .. } => texts.push(text.as_str()),
            Self::Heading { text } => labels.push(text.as_str()),
            Self::Bar { label, .. } => labels.push(label),
            Self::Button { label, action } => {
                labels.push(label);
                actions.push(action.as_str());
            }
            Self::Picture { alt, .. } => labels.push(alt),
            Self::List { entries } => {
                for entry in entries {
                    labels.push(&entry.label);
                    texts.push(&entry.detail);
                    actions.extend(entry.action.as_deref());
                }
            }
            Self::Board { pieces, .. } => {
                for piece in pieces {
                    labels.push(&piece.label);
                    actions.extend(piece.action.as_deref());
                }
            }
            Self::Row { .. } | Self::Column { .. } => {}
        }
        (labels, texts, actions)
    }

    /// Every action that the page offers, in drawing order.
    pub fn actions(&self) -> Vec<&str> {
        self.choices()
            .into_iter()
            .map(|(_, action)| action)
            .collect()
    }

    /// Every action with its label, for a player that shows a plain list.
    pub fn choices(&self) -> Vec<(String, &str)> {
        let mut choices = Vec::new();
        self.visit(&mut |component| match component {
            Self::Button { label, action } => choices.push((label.clone(), action.as_str())),
            Self::List { entries } => choices.extend(
                entries
                    .iter()
                    .filter_map(|entry| Some((entry.line(), entry.action.as_deref()?))),
            ),
            Self::Board { pieces, .. } => {
                choices.extend(pieces.iter().filter_map(|piece| {
                    let action = piece.action.as_deref()?;
                    let label = if piece.label.is_empty() {
                        action
                    } else {
                        &piece.label
                    };
                    Some((label.to_string(), action))
                }));
            }
            _ => {}
        });
        choices
    }

    /// The parts without an action as lines of text, for a player that shows
    /// no layout.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        self.visit(&mut |component| match component {
            Self::Heading { text } | Self::Text { text, .. } => lines.push(text.clone()),
            Self::Bar { label, value, max } => lines.push(format!("{label} {value}/{max}")),
            Self::Picture { alt, .. } if !alt.is_empty() => lines.push(format!("[ {alt} ]")),
            Self::List { entries } => lines.extend(
                entries
                    .iter()
                    .filter(|entry| entry.action.is_none())
                    .map(Entry::line),
            ),
            Self::Board { pieces, .. } => {
                let labels: Vec<&str> = pieces
                    .iter()
                    .filter(|piece| piece.action.is_none() && !piece.label.is_empty())
                    .map(|piece| piece.label.as_str())
                    .collect();
                if !labels.is_empty() {
                    lines.push(labels.join(", "));
                }
            }
            _ => {}
        });
        lines
    }

    fn visit<'a>(&'a self, see: &mut impl FnMut(&'a Self)) {
        see(self);
        if let Self::Row { children } | Self::Column { children } = self {
            for child in children {
                child.visit(see);
            }
        }
    }

    #[cfg(feature = "extensions")]
    fn validate(&self) -> Result<(), String> {
        if self.depth() > MAX_DEPTH {
            return Err(format!("the page nests more than {MAX_DEPTH} levels"));
        }
        let (mut count, mut boards, mut size, mut lines) = (0, 0, 0, 0);
        let mut problem = None;
        self.visit(&mut |component| {
            count += match component {
                Self::List { entries } => 1 + entries.len(),
                Self::Board { pieces, .. } => 1 + pieces.len(),
                _ => 1,
            };
            let (labels, texts, actions) = component.words();
            for text in labels.iter().chain(&texts) {
                size += text.len();
                lines += text.matches('\n').count();
            }
            problem = problem
                .take()
                .or_else(|| words_problem(component, &labels, &texts, &actions));
            if let Self::Board {
                columns,
                rows,
                pieces,
            } = component
            {
                boards += 1;
                problem = problem
                    .take()
                    .or_else(|| board_problem(*columns, *rows, pieces));
            }
        });
        if count > MAX_COMPONENTS {
            return Err(format!("the page has more than {MAX_COMPONENTS} parts"));
        }
        if boards > MAX_BOARDS {
            return Err(format!("the page has more than {MAX_BOARDS} boards"));
        }
        if size > MAX_PAGE_TEXT || lines > MAX_LINES {
            return Err(format!(
                "the page has more than {} KB or {MAX_LINES} lines of text",
                MAX_PAGE_TEXT / 1024
            ));
        }
        problem.map_or(Ok(()), Err)
    }

    #[cfg(feature = "extensions")]
    fn depth(&self) -> usize {
        match self {
            Self::Row { children } | Self::Column { children } => {
                1 + children.iter().map(Self::depth).max().unwrap_or(0)
            }
            _ => 1,
        }
    }
}

#[cfg(feature = "extensions")]
fn clean(text: &mut String, breaks: bool) {
    if text.chars().any(char::is_control) {
        *text = text
            .chars()
            .map(|letter| match letter {
                '\n' if breaks => letter,
                letter if letter.is_control() => ' ',
                letter => letter,
            })
            .collect();
    }
}

#[cfg(feature = "extensions")]
fn words_problem(
    component: &Component,
    labels: &[&str],
    details: &[&str],
    actions: &[&str],
) -> Option<String> {
    let longer = |words: &[&str], most: usize| words.iter().any(|text| text.chars().count() > most);
    if longer(labels, MAX_LABEL) {
        return Some(format!("a label has more than {MAX_LABEL} characters"));
    }
    if matches!(component, Component::List { .. }) && longer(details, MAX_DETAIL) {
        return Some(format!("a detail has more than {MAX_DETAIL} characters"));
    }
    if actions.iter().any(|action| action.is_empty()) {
        return Some("an action is empty".to_string());
    }
    if longer(actions, MAX_LABEL) || actions.iter().any(|text| text.contains(char::is_control)) {
        return Some(format!(
            "an action has a line break or more than {MAX_LABEL} characters"
        ));
    }
    match component {
        Component::Row { children } if children.len() > MAX_ROW => {
            Some(format!("a row has more than {MAX_ROW} children"))
        }
        _ => None,
    }
}

#[cfg(feature = "extensions")]
fn board_problem(columns: u16, rows: u16, pieces: &[Piece]) -> Option<String> {
    let sides = 1..=MAX_BOARD_SIDE;
    if !sides.contains(&columns) || !sides.contains(&rows) {
        return Some(format!(
            "a board needs 1 to {MAX_BOARD_SIDE} columns and rows, not {columns} by {rows}"
        ));
    }
    pieces
        .iter()
        .find(|piece| {
            piece.width == 0
                || piece.height == 0
                || piece.x.saturating_add(piece.width) > columns
                || piece.y.saturating_add(piece.height) > rows
        })
        .map(|piece| {
            format!(
                "the piece `{}` at {},{} with size {} by {} does not fit a board of {columns} by {rows}",
                piece.label, piece.x, piece.y, piece.width, piece.height
            )
        })
}

/// The extension that the story opened, while the story waits for it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Running {
    pub(crate) id: String,
    /// The scene text read before the story paused.
    pub(crate) text: Vec<String>,
}

/// The character after a script ran, and what changed.
pub(crate) struct Effects {
    pub(crate) character: Character,
    pub(crate) changes: Vec<StateChange>,
    /// Also set by a change without a notice, such as a spent point.
    pub(crate) changed: bool,
}

/// A text of a script, short enough for a message.
#[cfg(feature = "extensions")]
fn shortened(problem: &str) -> String {
    const MOST: usize = 500;
    let mut short: String = problem.chars().take(MOST).collect();
    clean(&mut short, false);
    if problem.chars().nth(MOST).is_some() {
        short.push('…');
    }
    short
}

pub(crate) type SavedStates = BTreeMap<String, serde_json::Value>;

/// The running extensions of one engine.
#[cfg(feature = "extensions")]
pub(crate) use script::Extensions;

/// The stand-in for a player that is built without the script engine.
#[cfg(not(feature = "extensions"))]
pub(crate) struct Extensions;

#[cfg(not(feature = "extensions"))]
impl Extensions {
    pub(crate) fn load(data: &GameData, _character: &Character) -> Result<Rc<Self>, EngineError> {
        match data.config.extensions.first() {
            None => Ok(Rc::new(Self)),
            Some(extension) => Err(EngineError::Story(format!(
                "this player cannot run the extension `{}` that the game needs",
                extension.id
            ))),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        true
    }

    pub(crate) fn together<T>(&self, work: impl FnOnce() -> T) -> T {
        work()
    }

    pub(crate) fn hooks(&self) -> Option<&dyn CheckHooks> {
        None
    }

    pub(crate) fn update(&self, _character: &Character) -> Result<(), EngineError> {
        Ok(())
    }

    pub(crate) fn page(
        &self,
        id: &str,
        _character: &Character,
        _busy: bool,
        _map: Option<&PageMap>,
    ) -> Result<Component, EngineError> {
        Err(EngineError::Story(format!("unknown extension `{id}`")))
    }

    pub(crate) fn input(
        &self,
        id: &str,
        _character: &Character,
        _busy: bool,
        _map: Option<&PageMap>,
        _action: &str,
        _dice: &mut Box<dyn Dice>,
    ) -> Result<Effects, EngineError> {
        Err(EngineError::Story(format!("unknown extension `{id}`")))
    }

    pub(crate) fn start(
        &self,
        id: &str,
        _argument: &str,
        _character: &Character,
        _dice: &mut Box<dyn Dice>,
    ) -> Result<Effects, EngineError> {
        Err(EngineError::Story(format!("unknown extension `{id}`")))
    }

    pub(crate) fn playing(
        &self,
        id: &str,
        _character: &Character,
    ) -> Result<Component, EngineError> {
        Err(EngineError::Story(format!("unknown extension `{id}`")))
    }

    pub(crate) fn play(
        &self,
        id: &str,
        _character: &Character,
        _action: &str,
        _dice: &mut Box<dyn Dice>,
    ) -> Result<(Option<String>, Effects), EngineError> {
        Err(EngineError::Story(format!("unknown extension `{id}`")))
    }

    pub(crate) fn save(&self) -> SavedStates {
        SavedStates::new()
    }

    pub(crate) fn read(
        &self,
        _saved: &SavedStates,
        _character: &Character,
    ) -> Result<Vec<()>, EngineError> {
        Ok(Vec::new())
    }

    pub(crate) fn put(&self, _states: Vec<()>) {}

    pub(crate) fn check_running(&self, id: &str) -> Result<(), EngineError> {
        Err(EngineError::Story(format!("unknown extension `{id}`")))
    }
}
