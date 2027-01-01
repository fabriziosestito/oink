//! Extensions: scripts in a game bundle that replace a page or change checks.
//!
//! A script never draws. It returns a tree of [`Component`] values, and each
//! player draws them in its own way.

#[cfg(feature = "extensions")]
mod script;

#[cfg(not(feature = "extensions"))]
use crate::{data::GameData, engine::EngineError};
#[cfg(not(feature = "extensions"))]
use oink_rulebook::{Character, CheckHooks};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MAX_DEPTH: usize = 8;
const MAX_COMPONENTS: usize = 600;
const MAX_BOARD_SIDE: u16 = 24;

/// One entry of the `extensions` list in `config.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionConfig {
    pub id: String,
    /// The script, relative to the bundle directory.
    pub script: String,
    /// The fixed page that the script draws instead of the player.
    #[serde(default)]
    pub replaces: Option<ExtensionPage>,
    /// Pictures that only the script names, so `oink pack` includes them.
    #[serde(default)]
    pub pictures: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExtensionPage {
    Inventory,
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

    /// Every action that the page offers, in drawing order.
    pub fn actions(&self) -> Vec<&str> {
        let mut actions = Vec::new();
        self.visit(&mut |component| match component {
            Self::Button { action, .. } => actions.push(action.as_str()),
            Self::List { entries } => {
                actions.extend(entries.iter().filter_map(|entry| entry.action.as_deref()));
            }
            Self::Board { pieces, .. } => {
                actions.extend(pieces.iter().filter_map(|piece| piece.action.as_deref()));
            }
            _ => {}
        });
        actions
    }

    fn visit<'a>(&'a self, see: &mut impl FnMut(&'a Self)) {
        see(self);
        if let Self::Row { children } | Self::Column { children } = self {
            for child in children {
                child.visit(see);
            }
        }
    }

    #[cfg_attr(not(feature = "extensions"), allow(dead_code))]
    fn validate(&self) -> Result<(), String> {
        if self.depth() > MAX_DEPTH {
            return Err(format!("the page nests more than {MAX_DEPTH} levels"));
        }
        let mut count = 0;
        let mut problem = None;
        self.visit(&mut |component| {
            count += match component {
                Self::List { entries } => 1 + entries.len(),
                Self::Board { pieces, .. } => 1 + pieces.len(),
                _ => 1,
            };
            if let Self::Board {
                columns,
                rows,
                pieces,
            } = component
            {
                problem = problem
                    .take()
                    .or_else(|| board_problem(*columns, *rows, pieces));
            }
        });
        if count > MAX_COMPONENTS {
            return Err(format!("the page has more than {MAX_COMPONENTS} parts"));
        }
        problem.map_or(Ok(()), Err)
    }

    fn depth(&self) -> usize {
        match self {
            Self::Row { children } | Self::Column { children } => {
                1 + children.iter().map(Self::depth).max().unwrap_or(0)
            }
            _ => 1,
        }
    }
}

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

pub(crate) type SavedStates = BTreeMap<String, serde_json::Value>;

/// The running extensions of one engine.
#[cfg(feature = "extensions")]
pub(crate) use script::Extensions;

/// The stand-in for a player that is built without the script engine.
#[cfg(not(feature = "extensions"))]
pub(crate) struct Extensions;

#[cfg(not(feature = "extensions"))]
impl Extensions {
    pub(crate) fn load(data: &GameData, _character: &Character) -> Result<Self, EngineError> {
        match data.config.extensions.first() {
            None => Ok(Self),
            Some(extension) => Err(EngineError::Story(format!(
                "this player cannot run the extension `{}` that the game needs",
                extension.id
            ))),
        }
    }

    pub(crate) fn hooks(&self) -> Option<&dyn CheckHooks> {
        None
    }

    pub(crate) fn update(&self, _character: &Character) -> Result<(), EngineError> {
        Ok(())
    }

    pub(crate) fn page(
        &self,
        _page: ExtensionPage,
        _character: &Character,
    ) -> Result<Option<Component>, EngineError> {
        Ok(None)
    }

    pub(crate) fn input(
        &self,
        _page: ExtensionPage,
        _character: &Character,
        _action: &str,
    ) -> Result<(), EngineError> {
        Err(EngineError::Story("no extension draws this page".into()))
    }

    pub(crate) fn save(&self) -> SavedStates {
        SavedStates::new()
    }

    pub(crate) fn restore(
        &self,
        _saved: &SavedStates,
        _character: &Character,
    ) -> Result<(), EngineError> {
        Ok(())
    }
}
