//! Player state for the full-screen player: the current page, the
//! highlighted choice, the scroll position, and the character status. The
//! event loop turns terminal events into `Action`s and the view reads the
//! state back.

use oink_core::markup::{self, Run};
use oink_core::oink_rulebook::{Character, Item, Rulebook};
use oink_core::{
    CheckRecord, CombatAction, Combatant, Component, Engine, EngineError, Event, PageMap,
    DEFAULT_MODE,
};
use oink_ui::{
    page_map,
    reader::{self, ReaderNotice},
    BarConfig, CharacterConfig, Log, MapConfig, MapView, Pager, PagesConfig, Panel, Stat, StatKind,
    TextStyle, Tone, View, LOG_ENTRIES,
};
use ratatui::layout::{Position, Rect};
use std::collections::{BTreeMap, VecDeque};
use unicode_width::UnicodeWidthStr;

use super::extension::ExtensionView;
use super::theme::Marks;
use crate::saves::{Saves, SlotState};

/// The `# dice: <id>` id that shows the checks of a scene as the dice
/// overlay. A scene without the tag, or with an id the player does not
/// know, shows its checks as text lines only.
const DICE_OVERLAY: &str = "overlay";

/// The presentation settings the player reads from the `ui` block.
#[derive(Debug, Clone)]
pub struct Presentation {
    pub top_bar: BarConfig,
    pub bottom_bar: BarConfig,
    /// The characters a scene can speak with, keyed by id.
    pub characters: BTreeMap<String, CharacterConfig>,
    /// The maps of the fixed map page, keyed by id.
    pub maps: BTreeMap<String, MapConfig>,
    /// The pages that extensions draw.
    pub pages: PagesConfig,
    pub marks: Marks,
}

impl Default for Presentation {
    fn default() -> Self {
        Self {
            top_bar: BarConfig {
                buttons: Vec::new(),
                ..BarConfig::default()
            },
            bottom_bar: BarConfig::default(),
            characters: BTreeMap::new(),
            maps: BTreeMap::new(),
            pages: PagesConfig::default(),
            marks: Marks::default(),
        }
    }
}

/// Which screen is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// An extension that the story opened.
    Extension,
    /// The cover picture and the title, before the first scene.
    Cover,
    /// A scene with choices.
    Page,
    /// The ending.
    End,
    /// The save and load slots.
    Menu,
    /// The detail page of one inventory item.
    Item,
    /// A fixed page over the scene: the sheet, map, inventory, or log.
    Panel(View),
    /// The dice of a check, over the page or the ending.
    Dice,
    /// A running fight, with its two columns and the action menu.
    Combat,
    /// The pick list of the item or the spell inside a fight.
    CombatPick(PickKind),
}

/// What the pick list of a fight offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickKind {
    Item,
    Spell,
}

impl PickKind {
    /// The title of the pick screen.
    pub fn title(self) -> &'static str {
        match self {
            Self::Item => "Use item",
            Self::Spell => "Special",
        }
    }
}

/// One entry of a fight pick list: the id and the display name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickEntry {
    pub id: String,
    pub name: String,
}

/// The pick list of a fight, ready to choose from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickList {
    pub kind: PickKind,
    pub entries: Vec<PickEntry>,
}

/// What the player did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    /// A choice by 0-based index, from a number key.
    Pick(usize),
    /// Take the highlighted choice, or leave the cover and ending screens.
    /// A click also leaves the cover.
    Confirm,
    ScrollUp(u16),
    ScrollDown(u16),
    PageUp,
    PageDown,
    ScrollTop,
    ScrollBottom,
    Click(Position),
    Hover(Position),
    /// Open a fixed page: the sheet, map, inventory, log, or menu.
    Open(View),
    /// Open the next page of the bars, so each page has a key.
    NextPage,
    /// Leave the open page.
    Close,
    Quit,
}

/// One record line on the page, after the prose and before the choices.
///
/// The page shows the humanized layers in both modes: a compact passive
/// result and a reader notice. In debug mode the raw detail sits beside
/// each humanized record for the hover to reveal, and diagnostics without
/// a humanized form draw as lines of their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    /// A compact passive result. `ability` is the display name from the
    /// rulebook; `check` keeps the raw record for the hover detail.
    Passive { check: CheckRecord, ability: String },
    /// A reader notice. `detail` is the raw state change.
    Notice {
        notice: ReaderNotice,
        detail: String,
    },
    /// A diagnostic, drawn in debug mode only: the calculation of an
    /// active check that no overlay shows, or an environment or tag
    /// change.
    Diagnostic(DiagnosticRecord),
}

/// A diagnostic with no humanized line to hover: it draws as its own line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticRecord {
    /// The full calculation of an active check.
    Check(CheckRecord),
    /// An environment or tag change, with display names.
    Note(ReaderNotice),
}

/// What a menu row does with its slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Save,
    Load,
}

/// One row of the save and load menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuRow {
    /// The slot number, starting at 1.
    pub slot: usize,
    pub kind: MenuKind,
}

/// The side of the dialog portrait column.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// One scene, ready to draw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// The page layout from the `# mode: <id>` tag, `prose` by default.
    pub mode: String,
    pub paragraphs: Vec<Vec<Run>>,
    pub records: Vec<Record>,
    pub choices: Vec<Vec<Run>>,
    /// The name of the character speaking, resolved from the
    /// `# speaker: <id>` tag.
    pub speaker: Option<String>,
    /// The character id whose portrait to draw, from the
    /// `# portrait: <id>` tag or the speaker.
    pub portrait: Option<String>,
    /// The mood variant, from the `# mood: <id>` tag.
    pub mood: Option<String>,
    /// The dialog portrait side, from the `# side: <left|right>` tag.
    pub side: Side,
    /// The prose text style of the mood variant.
    pub style: TextStyle,
    /// The scene picture, from the `# image: <file>` tag, relative to the
    /// bundle directory. Only the `image` layout draws it.
    pub image: Option<String>,
    /// The alt text of the scene picture, from the `# alt: <text>` tag.
    /// The view draws it as a bracketed line when no picture sits above
    /// the prose.
    pub alt: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceStatus {
    pub name: String,
    pub value: i32,
    pub max: Option<i32>,
}

/// One running fight, ready to draw: the paused scene, both fighters, the
/// last round, and the action menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatView {
    pub paragraphs: Vec<Vec<Run>>,
    pub player: Combatant,
    pub enemy: Combatant,
    pub round: Vec<String>,
    pub actions: Vec<CombatAction>,
}

/// One value of a bar, in configuration order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatEntry {
    Resource(ResourceStatus),
    Characteristic { name: String, value: i32 },
    Conditions(Vec<String>),
    Level(u32),
}

/// The values of one bar, built from its `stats` list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub entries: Vec<StatEntry>,
}

pub struct App {
    pub title: String,
    pub screen: Screen,
    pub page: Page,
    /// Show check calculations and internal state changes. Humanized
    /// records keep the page in both modes; debug mode reveals the raw
    /// detail on hover and draws the diagnostics that have no humanized
    /// line.
    pub debug: bool,
    /// The values of the top bar.
    pub top_status: Status,
    /// The values of the bottom bar.
    pub bottom_status: Status,
    /// The highlighted choice.
    pub selected: usize,
    /// Rows scrolled off the top of the prose.
    pub scroll: u16,
    /// The largest useful scroll, set by the view on every draw.
    pub max_scroll: u16,
    /// Rows the prose area holds, set by the view on every draw.
    pub viewport: u16,
    /// Where each choice was drawn, set by the view on every draw.
    pub choice_areas: Vec<Rect>,
    /// Where each bar button was drawn, set by the view on every draw.
    pub button_areas: Vec<(View, Rect)>,
    /// The open panel, paged by the view.
    pub panel_pager: Pager,
    /// The pages that extensions draw.
    pub pages: PagesConfig,
    /// The open panel, when an extension draws it.
    pub extension: Option<ExtensionView>,
    /// The page of the extension that the story opened.
    pub story_extension: Option<ExtensionView>,
    /// The session log behind the log panel.
    pub log: Log,
    pub quit: bool,
    /// The highlighted row of the save and load menu.
    pub menu_selection: usize,
    /// The last message of the menu, when a slot failed or a save worked.
    pub menu_message: Option<String>,
    /// A warning for the status bar, shown on the next draw and then cleared.
    pub notice: Option<String>,
    /// Where each menu row was drawn, with its row index, set by the view on
    /// every draw.
    pub menu_areas: Vec<(usize, Rect)>,
    /// The inventory item whose detail page is open.
    pub item_detail: Option<String>,
    /// The highlighted inventory item.
    pub item_selection: usize,
    /// The item ids of the open inventory, in drawing order.
    pub panel_items: Vec<String>,
    /// Where each inventory row was drawn, set by the view on every draw.
    pub item_areas: Vec<(String, Rect)>,
    /// The paged detail of the open item.
    pub item_pager: Pager,
    /// The column width the item detail was built for.
    item_columns: usize,
    /// The rows the item detail was built for.
    item_rows: usize,
    /// The numbered save slots of the bundle.
    saves: Saves,
    /// The top bar settings.
    pub top_bar: BarConfig,
    /// The bottom bar settings.
    pub bottom_bar: BarConfig,
    /// The characters a scene can speak with, keyed by id.
    characters: BTreeMap<String, CharacterConfig>,
    /// The maps of the fixed map page, keyed by id.
    maps: BTreeMap<String, MapConfig>,
    /// The active map of the map page, from the last `# map: <id>` tag.
    active_map: Option<String>,
    marks: Marks,
    engine: Engine,
    /// The column width the panel lines were built for.
    panel_columns: usize,
    /// The view the panel lines were built for.
    panel_view: Option<View>,
    /// Set when the character or the log changed and the panel must rebuild.
    panel_stale: bool,
    /// The screen the panel was opened from.
    panel_return: Screen,
    /// Active checks waiting for their dice overlay, in roll order.
    pub dice_queue: VecDeque<CheckRecord>,
    /// The screen under the dice overlay.
    pub dice_return: Screen,
    /// The screen the first event produced, under the cover.
    cover_return: Screen,
    /// The running fight, ready to draw.
    pub combat: Option<CombatView>,
    /// The open pick list of the fight.
    pub combat_pick: Option<PickList>,
    /// The highlighted row of the pick list.
    pub pick_selection: usize,
    /// Where each combat action row was drawn, set by the view.
    pub combat_areas: Vec<Rect>,
    /// Where each pick row was drawn, with its id, set by the view.
    pub pick_areas: Vec<(String, Rect)>,
    /// The record the pointer rests on, in debug mode.
    pub hovered: Option<usize>,
    /// Where each record was drawn, with its page index, set by the view
    /// on every draw.
    pub record_areas: Vec<(usize, Rect)>,
}

impl App {
    /// Start the story. With a cover the player opens on the cover screen.
    pub fn new(
        mut engine: Engine,
        has_cover: bool,
        presentation: Presentation,
        saves: Saves,
        debug: bool,
    ) -> Result<Self, EngineError> {
        let Presentation {
            top_bar,
            bottom_bar,
            characters,
            maps,
            pages,
            marks,
        } = presentation;
        let event = engine.start()?;
        let mut app = Self {
            title: engine.data.config.title.clone(),
            screen: Screen::Page,
            page: Page::default(),
            debug,
            top_status: Status::default(),
            bottom_status: Status::default(),
            selected: 0,
            scroll: 0,
            max_scroll: 0,
            viewport: 0,
            choice_areas: Vec::new(),
            button_areas: Vec::new(),
            panel_pager: Pager::new(Vec::new(), 0),
            pages,
            extension: None,
            story_extension: None,
            log: Log::new(LOG_ENTRIES),
            quit: false,
            menu_selection: 0,
            menu_message: None,
            notice: None,
            menu_areas: Vec::new(),
            item_detail: None,
            item_selection: 0,
            panel_items: Vec::new(),
            item_areas: Vec::new(),
            item_pager: Pager::new(Vec::new(), 0),
            item_columns: 0,
            item_rows: 0,
            saves,
            top_bar,
            bottom_bar,
            characters,
            maps,
            active_map: None,
            marks,
            engine,
            panel_columns: 0,
            panel_view: None,
            panel_stale: false,
            panel_return: Screen::Page,
            dice_queue: VecDeque::new(),
            dice_return: Screen::Page,
            cover_return: Screen::Page,
            combat: None,
            combat_pick: None,
            pick_selection: 0,
            combat_areas: Vec::new(),
            pick_areas: Vec::new(),
            hovered: None,
            record_areas: Vec::new(),
        };
        app.show(event);
        if has_cover {
            // The cover sits in front of the screen the first event
            // produced. The dice overlay may have opened on top of it:
            // the base screen waits under the overlay, and the overlay
            // reopens once the player leaves the cover.
            app.cover_return = if app.screen == Screen::Dice {
                app.dice_return
            } else {
                app.screen
            };
            app.screen = Screen::Cover;
        }
        Ok(app)
    }

    pub fn update(&mut self, action: Action) -> Result<(), EngineError> {
        if action == Action::Quit {
            self.quit = true;
            return Ok(());
        }
        let action = match action {
            Action::NextPage => match self.next_page() {
                Some(view) => Action::Open(view),
                None => return Ok(()),
            },
            action => action,
        };
        match self.screen {
            Screen::Cover => {
                if matches!(action, Action::Confirm | Action::Click(_)) {
                    // Return to the screen the first event produced: a
                    // scene, a fight, or the ending. The page cannot
                    // tell a fight from an ending, so show() decides.
                    self.screen = self.cover_return;
                    self.open_dice();
                }
            }
            Screen::End => match action {
                Action::Confirm => self.quit = true,
                Action::Open(view) => self.open_panel(view),
                Action::Click(position) => {
                    if let Some(view) = self.button_at(position) {
                        self.open_panel(view);
                    }
                }
                Action::Hover(position) => {
                    self.hovered = if self.debug {
                        self.record_at(position)
                    } else {
                        None
                    };
                }
                other => self.scroll_by(other),
            },
            Screen::Menu => match action {
                Action::Up => self.menu_selection = self.menu_selection.saturating_sub(1),
                Action::Down => {
                    let last = self.menu_rows().len().saturating_sub(1);
                    self.menu_selection = (self.menu_selection + 1).min(last);
                }
                Action::Confirm => self.activate_menu()?,
                Action::Click(position) => {
                    if let Some(index) = self.menu_at(position) {
                        self.menu_selection = index;
                        self.activate_menu()?;
                    } else if let Some(view) = self.button_at(position) {
                        self.open_panel(view);
                    }
                }
                Action::Hover(position) => {
                    if let Some(index) = self.menu_at(position) {
                        self.menu_selection = index;
                    }
                }
                Action::Close => self.screen = self.panel_return,
                Action::Open(view) => self.open_panel(view),
                _ => {}
            },
            Screen::Item => match action {
                Action::Close => self.screen = Screen::Panel(View::Inventory),
                Action::Open(view) => {
                    self.item_detail = None;
                    self.open_panel(view);
                }
                Action::PageUp | Action::ScrollUp(_) => {
                    self.item_pager.previous_page();
                }
                Action::PageDown | Action::ScrollDown(_) => {
                    self.item_pager.next_page();
                }
                Action::ScrollTop => while self.item_pager.previous_page() {},
                Action::ScrollBottom => while self.item_pager.next_page() {},
                Action::Click(position) => {
                    if let Some(view) = self.button_at(position) {
                        self.open_panel(view);
                    }
                }
                _ => {}
            },
            Screen::Extension => self.update_extension(action),
            Screen::Panel(_) if self.extension.is_some() => {
                self.update_extension(action);
            }
            Screen::Panel(view) => match action {
                Action::Close => self.screen = self.panel_return,
                Action::Open(view) => self.open_panel(view),
                Action::PageUp | Action::ScrollUp(_) => {
                    self.panel_pager.previous_page();
                }
                Action::PageDown | Action::ScrollDown(_) => {
                    self.panel_pager.next_page();
                }
                Action::ScrollTop => while self.panel_pager.previous_page() {},
                Action::ScrollBottom => while self.panel_pager.next_page() {},
                Action::Up if view == View::Inventory => {
                    self.select_item(self.item_selection.saturating_sub(1));
                }
                Action::Down if view == View::Inventory => {
                    self.select_item(self.item_selection + 1);
                }
                Action::Confirm if view == View::Inventory => {
                    if let Some(id) = self.panel_items.get(self.item_selection).cloned() {
                        self.open_item(&id);
                    }
                }
                Action::Click(position) if view == View::Inventory => {
                    if let Some((index, id)) = self.item_at(position) {
                        self.item_selection = index;
                        self.open_item(&id);
                    } else if let Some(view) = self.button_at(position) {
                        self.open_panel(view);
                    }
                }
                Action::Click(position) => {
                    if let Some(view) = self.button_at(position) {
                        self.open_panel(view);
                    }
                }
                Action::Hover(position) if view == View::Inventory => {
                    if let Some((index, _)) = self.item_at(position) {
                        self.select_item(index);
                    }
                }
                _ => {}
            },
            Screen::Dice => {
                // A mouse move only highlights, so it never closes the
                // overlay. Every other key or click shows the next check,
                // or the screen under the overlay.
                if !matches!(action, Action::Hover(_)) {
                    self.dice_queue.pop_front();
                    if self.dice_queue.is_empty() {
                        self.screen = self.dice_return;
                    }
                }
            }
            Screen::Combat => match action {
                Action::Up if self.menu_open() => self.selected = self.selected.saturating_sub(1),
                Action::Down if self.menu_open() => {
                    let last = self
                        .combat
                        .as_ref()
                        .map(|view| view.actions.len().saturating_sub(1))
                        .unwrap_or(0);
                    self.selected = (self.selected + 1).min(last);
                }
                Action::Pick(index) => self.combat_choose(index)?,
                Action::Confirm => self.combat_choose(self.selected)?,
                Action::Click(position) => {
                    if let Some(index) = self.combat_at(position) {
                        self.combat_choose(index)?;
                    } else if let Some(view) = self.button_at(position) {
                        self.open_panel(view);
                    } else if !self.menu_open() {
                        // The fight is over: any click hands the story back.
                        self.combat_choose(0)?;
                    }
                }
                Action::Hover(position) => {
                    if let Some(index) = self.combat_at(position) {
                        self.selected = index;
                    }
                }
                Action::Open(view) => self.open_panel(view),
                other => self.scroll_by(other),
            },
            Screen::CombatPick(kind) => {
                match action {
                    Action::Up => self.pick_selection = self.pick_selection.saturating_sub(1),
                    Action::Down => {
                        let last = self
                            .combat_pick
                            .as_ref()
                            .map(|list| list.entries.len().saturating_sub(1))
                            .unwrap_or(0);
                        self.pick_selection = (self.pick_selection + 1).min(last);
                    }
                    Action::Pick(index)
                        if self
                            .combat_pick
                            .as_ref()
                            .is_some_and(|list| index < list.entries.len()) =>
                    {
                        self.pick_selection = index;
                        self.combat_pick_confirm(kind)?;
                    }
                    Action::Pick(_) => {}
                    Action::Confirm => self.combat_pick_confirm(kind)?,
                    Action::Click(position) => {
                        if let Some(id) = self.pick_at(position) {
                            if let Some(index) = self.combat_pick.as_ref().and_then(|list| {
                                list.entries.iter().position(|entry| entry.id == id)
                            }) {
                                self.pick_selection = index;
                                self.combat_pick_confirm(kind)?;
                            }
                        } else if let Some(view) = self.button_at(position) {
                            self.open_panel(view);
                        }
                    }
                    Action::Hover(position) => {
                        if let Some(id) = self.pick_at(position) {
                            if let Some(index) = self.combat_pick.as_ref().and_then(|list| {
                                list.entries.iter().position(|entry| entry.id == id)
                            }) {
                                self.pick_selection = index;
                            }
                        }
                    }
                    Action::Close => {
                        self.combat_pick = None;
                        self.pick_areas.clear();
                        self.screen = Screen::Combat;
                    }
                    Action::Open(view) => self.open_panel(view),
                    _ => {}
                }
            }
            Screen::Page => match action {
                Action::Up => self.selected = self.selected.saturating_sub(1),
                Action::Down => {
                    let last = self.page.choices.len().saturating_sub(1);
                    self.selected = (self.selected + 1).min(last);
                }
                Action::Pick(index) if index < self.page.choices.len() => self.choose(index)?,
                Action::Pick(_) => {}
                Action::Confirm => {
                    if self.selected < self.page.choices.len() {
                        self.choose(self.selected)?;
                    }
                }
                Action::Open(view) => self.open_panel(view),
                Action::Click(position) => {
                    if let Some(index) = self.choice_at(position) {
                        self.choose(index)?;
                    } else if let Some(view) = self.button_at(position) {
                        self.open_panel(view);
                    }
                }
                Action::Hover(position) => {
                    if let Some(index) = self.choice_at(position) {
                        self.selected = index;
                        self.hovered = None;
                    } else if self.debug {
                        self.hovered = self.record_at(position);
                    } else {
                        self.hovered = None;
                    }
                }
                other => self.scroll_by(other),
            },
        }
        Ok(())
    }

    fn open_panel(&mut self, view: View) {
        match view {
            View::Sheet | View::Map | View::Inventory | View::Log | View::New(_) => {
                if !matches!(self.screen, Screen::Panel(_) | Screen::Menu | Screen::Item) {
                    self.panel_return = self.screen;
                }
                self.item_detail = None;
                self.extension = None;
                self.read_extension(view);
                self.screen = Screen::Panel(view);
            }
            View::Menu => {
                if !matches!(self.screen, Screen::Panel(_) | Screen::Menu | Screen::Item) {
                    self.panel_return = self.screen;
                }
                self.item_detail = None;
                self.menu_selection = 0;
                self.menu_message = None;
                self.menu_areas.clear();
                self.screen = Screen::Menu;
            }
            View::Reader => {}
        }
    }

    /// Read the page of the extension again, when one draws `view`. When the
    /// script fails, the reader gets the plain page and a notice. A new page
    /// has no plain form, so it shows the problem.
    fn read_extension(&mut self, view: View) {
        let Some(id) = self.pages.extension(self.pages.name(view)) else {
            return;
        };
        let page = match self.engine.extension_page(id, self.page_map().as_ref()) {
            Ok(page) => page,
            Err(error) if matches!(view, View::New(_)) => Component::Text {
                text: error.to_string(),
                dim: true,
            },
            Err(error) => {
                self.extension = None;
                self.notice = Some(error.to_string());
                return;
            }
        };
        match &mut self.extension {
            Some(view) => view.replace_page(page),
            None => self.extension = Some(ExtensionView::new(page)),
        }
    }

    fn page_map(&self) -> Option<PageMap> {
        let id = self.active_map.as_deref()?;
        Some(page_map(&self.maps, id, &self.engine.map_marks()))
    }

    /// The page after the open one, in the order of the bars.
    fn next_page(&self) -> Option<View> {
        let mut views: Vec<View> = Vec::new();
        for (view, _) in self.top_buttons().into_iter().chain(self.bottom_buttons()) {
            if view != View::Menu && !views.contains(&view) {
                views.push(view);
            }
        }
        let open = match self.screen {
            Screen::Panel(view) => views.iter().position(|other| *other == view),
            _ => None,
        };
        let next = open.map_or(0, |open| (open + 1) % views.len());
        views.get(next).copied()
    }

    pub fn shown_extension(&self) -> Option<&ExtensionView> {
        match self.screen {
            Screen::Extension => self.story_extension.as_ref(),
            Screen::Panel(_) => self.extension.as_ref(),
            _ => None,
        }
    }

    /// The extension page on the screen: a panel, or the one that the story
    /// opened.
    fn open_extension(&mut self) -> Option<&mut ExtensionView> {
        match self.screen {
            Screen::Extension => self.story_extension.as_mut(),
            _ => self.extension.as_mut(),
        }
    }

    fn update_extension(&mut self, action: Action) {
        match action {
            Action::Close if self.screen != Screen::Extension => self.screen = self.panel_return,
            Action::Open(view) => self.open_panel(view),
            Action::Click(position) if self.button_at(position).is_some() => {
                if let Some(view) = self.button_at(position) {
                    self.open_panel(view);
                }
            }
            action => {
                let selected = self.open_extension().and_then(|view| {
                    let selected = view.update(&action);
                    view.focus().filter(|_| selected).map(str::to_string)
                });
                if let Some(selected) = selected {
                    self.send_to_extension(&selected);
                }
            }
        }
    }

    fn send_to_extension(&mut self, action: &str) {
        let sent = match self.screen {
            Screen::Panel(view) => self.send_to_page(view, action),
            _ => self
                .engine
                .play_extension(action)
                .map(|event| self.show(event)),
        };
        if let Err(error) = sent {
            self.notice = Some(error.to_string());
        }
    }

    fn send_to_page(&mut self, view: View, action: &str) -> Result<(), EngineError> {
        let map = self.page_map();
        if let Some(id) = self.pages.extension(self.pages.name(view)) {
            self.engine.extension_input(id, map.as_ref(), action)?;
            self.log_changes();
            self.read_extension(view);
        }
        Ok(())
    }

    /// Log what a page changed, and show the new values in the bars.
    fn log_changes(&mut self) {
        for change in self.engine.take_changes() {
            if let Some(notice) = reader::notice(&change, &self.engine.data.rulebook) {
                self.log.push(notice.text);
            }
        }
        self.top_status = status(&self.engine, &self.top_bar.stats);
        self.bottom_status = status(&self.engine, &self.bottom_bar.stats);
        self.panel_stale = true;
    }

    /// Show the page that the story opened, below the prose of its scene.
    fn show_extension(&mut self, text: &[String], page: Component) {
        let prose = text.iter().map(|paragraph| Component::Text {
            text: markup::parse(paragraph)
                .into_iter()
                .map(|run| run.text)
                .collect(),
            dim: false,
        });
        let page = Component::Column {
            children: prose.chain([page]).collect(),
        };
        match &mut self.story_extension {
            Some(view) => view.replace_page(page),
            None => self.story_extension = Some(ExtensionView::new(page)),
        }
        self.open_scene(Screen::Extension);
    }

    /// Show the dice overlay when checks are waiting. The cover keeps its
    /// place until the player leaves it, so the overlay opens only after.
    fn open_dice(&mut self) {
        if !self.dice_queue.is_empty() {
            self.dice_return = self.screen;
            self.screen = Screen::Dice;
        }
    }

    /// The check whose dice overlay is showing.
    pub fn dice_check(&self) -> Option<&CheckRecord> {
        self.dice_queue.front()
    }

    /// The combat action the pointer rests on.
    fn combat_at(&self, position: Position) -> Option<usize> {
        self.combat_areas
            .iter()
            .position(|area| area.contains(position))
    }

    /// True while the fight still offers an action menu.
    pub(crate) fn menu_open(&self) -> bool {
        self.combat
            .as_ref()
            .map(|view| !view.actions.is_empty())
            .unwrap_or(false)
    }

    /// The pick entry the pointer rests on.
    fn pick_at(&self, position: Position) -> Option<String> {
        self.pick_areas
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(id, _)| id.clone())
    }

    /// Resolve one combat action. The pick actions open their list; the
    /// others resolve a round right away. A failed action, for example a
    /// spell the balance cannot pay, stays in the fight with a notice.
    fn combat_choose(&mut self, index: usize) -> Result<(), EngineError> {
        let Some(view) = self.combat.as_ref() else {
            return Ok(());
        };
        if view.actions.is_empty() {
            // The last screen of the fight: any pick hands the story back.
            let result = self.engine.choose(0);
            return self.take_step(result);
        }
        let Some(action) = view.actions.get(index).copied() else {
            return Ok(());
        };
        match action {
            CombatAction::UseItem => {
                let entries: Vec<_> = self
                    .engine
                    .combat_item_ids()
                    .into_iter()
                    .map(|id| {
                        let name = self
                            .engine
                            .data
                            .rulebook
                            .items
                            .get(&id)
                            .map(|item| item.name.clone())
                            .unwrap_or_else(|| id.clone());
                        PickEntry { id, name }
                    })
                    .collect();
                if entries.is_empty() {
                    // No consumable to use: stay on the menu and say so,
                    // without installing an empty pick screen or
                    // spending the round.
                    self.notice = Some("Nothing to use.".to_string());
                    return Ok(());
                }
                self.combat_pick = Some(PickList {
                    kind: PickKind::Item,
                    entries,
                });
                self.pick_selection = 0;
                self.screen = Screen::CombatPick(PickKind::Item);
            }
            CombatAction::Special => {
                let entries: Vec<_> = self
                    .engine
                    .combat_spell_ids()
                    .into_iter()
                    .map(|id| {
                        let name = self
                            .engine
                            .data
                            .rulebook
                            .spells
                            .get(&id)
                            .map(|spell| spell.name.clone())
                            .unwrap_or_else(|| id.clone());
                        PickEntry { id, name }
                    })
                    .collect();
                if entries.is_empty() {
                    // No spells at all: stay on the menu and say so.
                    self.notice = Some("No spells.".to_string());
                    return Ok(());
                }
                self.combat_pick = Some(PickList {
                    kind: PickKind::Spell,
                    entries,
                });
                self.pick_selection = 0;
                self.screen = Screen::CombatPick(PickKind::Spell);
            }
            _ => {
                let result = self.engine.choose(index);
                self.take_step(result)?;
            }
        }
        Ok(())
    }

    /// Apply the highlighted entry of the open pick list. The call
    /// resolves a round, and a standing enemy answers. A failed pick, for
    /// example a spell the balance cannot pay, keeps the list open with a
    /// notice.
    fn combat_pick_confirm(&mut self, kind: PickKind) -> Result<(), EngineError> {
        let id = self
            .combat_pick
            .as_ref()
            .and_then(|list| list.entries.get(self.pick_selection))
            .map(|entry| entry.id.clone());
        let Some(id) = id else {
            return Ok(());
        };
        let result = match kind {
            PickKind::Item => self.engine.combat_use_item(&id),
            PickKind::Spell => self.engine.combat_cast_spell(&id),
        };
        match result {
            // A resolved round redraws the fight, and `show()` closes the
            // list.
            Ok(event) => self.show(event),
            Err(error) => {
                self.notice = Some(error.to_string());
            }
        }
        Ok(())
    }

    /// Move the inventory highlight and page it into view.
    fn select_item(&mut self, index: usize) {
        if self.panel_items.is_empty() {
            return;
        }
        self.item_selection = index.min(self.panel_items.len() - 1);
        self.reveal_item();
    }

    /// Turn the inventory to the page that holds the selected item.
    fn reveal_item(&mut self) {
        let Some(id) = self.panel_items.get(self.item_selection) else {
            return;
        };
        let Some(index) = self
            .panel_pager
            .lines()
            .iter()
            .position(|line| line.item.as_deref() == Some(id.as_str()))
        else {
            return;
        };
        let page = self.panel_pager.page_of_line(index);
        self.panel_pager.set_page(page);
    }

    /// The item under a clicked or hovered position of the inventory.
    fn item_at(&self, position: Position) -> Option<(usize, String)> {
        let (id, _) = self
            .item_areas
            .iter()
            .find(|(_, area)| area.contains(position))?;
        let index = self.panel_items.iter().position(|item| item == id)?;
        Some((index, id.clone()))
    }

    /// The fixed page under a clicked bar button.
    fn button_at(&self, position: Position) -> Option<View> {
        self.button_areas
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(view, _)| *view)
    }

    /// Open the detail page of one item.
    fn open_item(&mut self, id: &str) {
        self.item_detail = Some(id.to_string());
        self.item_columns = 0;
        self.item_rows = 0;
        self.item_pager = Pager::new(Vec::new(), 0);
        self.screen = Screen::Item;
    }

    /// The item whose detail page is open.
    pub fn detail_item(&self) -> Option<&Item> {
        let id = self.item_detail.as_deref()?;
        self.engine.data.rulebook.items.get(id)
    }

    /// The name of the open item, for the header.
    pub fn detail_title(&self) -> String {
        self.detail_item()
            .map(|item| item.name.clone())
            .unwrap_or_else(|| "Item".to_string())
    }

    /// The picture of the open item, relative to the bundle directory.
    pub fn detail_image(&self) -> Option<&str> {
        self.detail_item()?.image.as_deref()
    }

    /// The scene picture, relative to the bundle directory.
    pub fn scene_image(&self) -> Option<&str> {
        self.page.image.as_deref()
    }

    /// The picture to draw on the current screen, relative to the bundle.
    /// Only the `image` layout draws the scene picture; the item detail
    /// always draws its own.
    pub fn image_path(&self) -> Option<&str> {
        match self.screen {
            Screen::Item => self.detail_image(),
            Screen::Page | Screen::End if self.page.mode == "image" => self.scene_image(),
            _ => None,
        }
    }

    /// The rows of the save and load menu: save and load for every slot.
    pub fn menu_rows(&self) -> Vec<MenuRow> {
        (1..=self.saves.slots())
            .flat_map(|slot| {
                [
                    MenuRow {
                        slot,
                        kind: MenuKind::Save,
                    },
                    MenuRow {
                        slot,
                        kind: MenuKind::Load,
                    },
                ]
            })
            .collect()
    }

    /// True when a slot holds a save file.
    pub fn slot_filled(&self, slot: usize) -> bool {
        self.saves.exists(slot)
    }

    /// The label of one menu row.
    pub fn menu_label(&self, row: MenuRow) -> String {
        match row.kind {
            MenuKind::Save => format!("Save to slot {}", row.slot),
            MenuKind::Load if self.slot_filled(row.slot) => format!("Load slot {}", row.slot),
            MenuKind::Load => format!("Load slot {} (empty)", row.slot),
        }
    }

    /// Run the selected menu row. A save stays in the menu to show its
    /// message; a load returns to the restored scene.
    fn activate_menu(&mut self) -> Result<(), EngineError> {
        let rows = self.menu_rows();
        let Some(row) = rows.get(self.menu_selection).copied() else {
            return Ok(());
        };
        match row.kind {
            MenuKind::Save => {
                let result = self
                    .engine
                    .snapshot()
                    .map_err(|error| error.to_string())
                    .and_then(|engine| {
                        SlotState {
                            engine,
                            active_map: self.active_map.clone(),
                        }
                        .to_json()
                    })
                    .and_then(|text| self.saves.write(row.slot, &text));
                self.menu_message = Some(match result {
                    Ok(()) => format!("Saved slot {}.", row.slot),
                    Err(error) => format!("Cannot save: {error}"),
                });
            }
            MenuKind::Load => {
                let text = match self.saves.read(row.slot) {
                    Ok(Some(text)) => text,
                    Ok(None) => {
                        self.menu_message = Some(format!("Slot {} is empty.", row.slot));
                        return Ok(());
                    }
                    Err(error) => {
                        self.menu_message = Some(format!("Cannot load: {error}"));
                        return Ok(());
                    }
                };
                let state = SlotState::from_json(text);
                match self.engine.restore(&state.engine) {
                    Ok(event) => {
                        self.active_map = state.active_map;
                        self.log.push(format!("Loaded slot {}.", row.slot));
                        self.show(event);
                    }
                    Err(error) => {
                        self.menu_message = Some(format!("Cannot load: {error}"));
                    }
                }
            }
        }
        Ok(())
    }

    fn menu_at(&self, position: Position) -> Option<usize> {
        self.menu_areas
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(index, _)| *index)
    }

    fn choice_at(&self, position: Position) -> Option<usize> {
        self.choice_areas
            .iter()
            .position(|area| area.contains(position))
    }

    /// The record under a hovered position, when the view drew one.
    fn record_at(&self, position: Position) -> Option<usize> {
        self.record_areas
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(record, _)| *record)
    }

    /// The raw detail the debug hover reveals for the record under the
    /// pointer: the full calculation for a passive check, the raw state
    /// change for a notice. A diagnostic draws its own line and needs no
    /// hover.
    pub fn hover_detail(&self) -> Option<String> {
        if !self.debug {
            return None;
        }
        let index = self.hovered?;
        match self.page.records.get(index)? {
            Record::Passive { check, .. } => Some(check.describe()),
            Record::Notice { detail, .. } => Some(detail.clone()),
            Record::Diagnostic(_) => None,
        }
    }

    fn scroll_by(&mut self, action: Action) {
        let page = self.viewport.saturating_sub(1).max(1);
        self.scroll = match action {
            Action::ScrollUp(rows) => self.scroll.saturating_sub(rows),
            Action::ScrollDown(rows) => self.scroll.saturating_add(rows),
            Action::PageUp => self.scroll.saturating_sub(page),
            Action::PageDown => self.scroll.saturating_add(page),
            Action::ScrollTop => 0,
            Action::ScrollBottom => self.max_scroll,
            _ => self.scroll,
        }
        .min(self.max_scroll);
    }

    fn choose(&mut self, index: usize) -> Result<(), EngineError> {
        let result = self.engine.choose(index);
        self.take_step(result)
    }

    /// Show the event of a step. In a game with extensions the engine undoes a
    /// step that fails, so the reader stays where the step began.
    fn take_step(&mut self, result: Result<Event, EngineError>) -> Result<(), EngineError> {
        match result {
            Ok(event) => self.show(event),
            Err(error) if self.engine.data.config.extensions.is_empty() => return Err(error),
            Err(error) => self.notice = Some(error.to_string()),
        }
        Ok(())
    }

    /// The panel for `view` at `columns` cells wide.
    fn panel(&self, view: View, columns: usize) -> Panel {
        let rulebook = &self.engine.data.rulebook;
        let character = self.engine.character();
        match view {
            View::Sheet => Panel::sheet(rulebook, &character, columns),
            View::Inventory => Panel::inventory(rulebook, &character, columns),
            View::Map => self.map_panel(columns),
            _ => self.log.panel(columns),
        }
    }

    fn map_panel(&self, columns: usize) -> Panel {
        let lines = match self.map_view() {
            None => text_lines("No map referenced yet.", columns, Tone::Dim),
            Some(map) => map
                .legend()
                .iter()
                .flat_map(|line| {
                    legend_lines(&line.mark.lead(self.marks.map_here()), &line.text, columns)
                })
                .collect(),
        };
        Panel {
            title: self.map_title(),
            lines,
        }
    }

    pub fn map_view(&self) -> Option<MapView> {
        let id = self.active_map.as_deref()?;
        Some(MapView::new(&self.maps, id, &self.engine.map_marks()))
    }

    /// The label of the active map, or `Map` without one.
    pub fn map_title(&self) -> String {
        self.active_map
            .as_deref()
            .map(|id| self.map_label(id))
            .unwrap_or_else(|| "Map".to_string())
    }

    /// Rebuild the open panel when the content, the view, or the column
    /// width changed. The view calls this on every draw with the column
    /// geometry; the page position survives a rebuild.
    pub fn sync_panel(&mut self, view: View, columns: usize, rows: usize) {
        if self.panel_view != Some(view) || self.panel_columns != columns || self.panel_stale {
            let page = self.panel_pager.page();
            let selected = self.panel_items.get(self.item_selection).cloned();
            let panel = self.panel(view, columns);
            self.panel_items = item_ids(&panel.lines);
            self.item_selection = selected
                .and_then(|id| self.panel_items.iter().position(|item| *item == id))
                .unwrap_or(0);
            self.panel_pager = Pager::new(panel.lines, rows);
            let last = self.panel_pager.pages().saturating_sub(1);
            while self.panel_pager.page() < page.min(last) {
                self.panel_pager.next_page();
            }
            self.panel_view = Some(view);
            self.panel_columns = columns;
            self.panel_stale = false;
            self.item_areas.clear();
            self.reveal_item();
        } else {
            self.panel_pager.set_rows(rows);
        }
    }

    /// Rebuild the open item detail when the item or the geometry changed.
    /// The current page survives a rebuild.
    pub fn sync_item(&mut self, columns: usize, rows: usize) {
        if self.item_columns != columns
            || self.item_rows != rows
            || self.item_pager.lines().is_empty()
        {
            let page = self.item_pager.page();
            let panel = self.item_panel(columns);
            self.item_pager = Pager::new(panel.lines, rows);
            self.item_pager.set_page(page);
            self.item_columns = columns;
            self.item_rows = rows;
        } else {
            self.item_pager.set_rows(rows);
        }
    }

    /// The detail page of the open item: description, weight, tags, and
    /// modifiers. The picture draws above this text, so the lines start
    /// with the description.
    fn item_panel(&self, columns: usize) -> Panel {
        let Some(item) = self.detail_item() else {
            return Panel {
                title: "Item".to_string(),
                lines: text_lines("This item is not in the rulebook.", columns, Tone::Dim),
            };
        };
        let rulebook = &self.engine.data.rulebook;
        let mut lines = Vec::new();
        if let Some(description) = &item.description {
            lines.extend(text_lines(description, columns, Tone::Ink));
            lines.push(oink_ui::Line::blank());
        }
        let weight = if item.weight > 0 {
            format!("Weight {}", item.weight)
        } else {
            "Weightless".to_string()
        };
        lines.extend(text_lines(&weight, columns, Tone::Dim));
        if !item.tags.is_empty() {
            let tags: Vec<&str> = item
                .tags
                .iter()
                .map(|id| {
                    rulebook
                        .tags
                        .get(id)
                        .map(|tag| tag.name.as_str())
                        .unwrap_or(id)
                })
                .collect();
            lines.extend(text_lines(
                &format!("Tags: {}", tags.join(", ")),
                columns,
                Tone::Dim,
            ));
        }
        if item.consumable {
            lines.extend(text_lines("Consumable", columns, Tone::Dim));
        }
        let modifiers = item_modifiers(item, rulebook);
        if !modifiers.is_empty() {
            lines.push(oink_ui::Line::blank());
            lines.extend(text_lines("Modifiers", columns, Tone::Accent));
            for modifier in modifiers {
                lines.extend(text_lines(&modifier, columns, Tone::Ink));
            }
        }
        Panel {
            title: item.name.clone(),
            lines,
        }
    }

    /// The character id whose portrait the view should draw, if any. Only a
    /// dialog scene draws a portrait.
    pub fn portrait(&self) -> Option<&str> {
        if self.page.mode == "dialog" {
            self.page.portrait.as_deref()
        } else {
            None
        }
    }

    /// The portrait file of a character, relative to the bundle directory.
    /// A configured mood portrait wins over the base portrait.
    pub fn portrait_path(&self, id: &str) -> Option<&str> {
        let character = self.characters.get(id)?;
        if let Some(mood) = self
            .page
            .mood
            .as_deref()
            .and_then(|mood| character.moods.get(mood))
        {
            if let Some(portrait) = &mood.portrait {
                return Some(portrait);
            }
        }
        character.portrait.as_deref()
    }

    /// The fixed-page buttons of the bottom bar, in display order.
    pub fn bottom_buttons(&self) -> Vec<(View, String)> {
        self.buttons(&self.bottom_bar)
    }

    /// The fixed-page buttons of the top bar, in display order.
    pub fn top_buttons(&self) -> Vec<(View, String)> {
        self.buttons(&self.top_bar)
    }

    fn buttons(&self, bar: &BarConfig) -> Vec<(View, String)> {
        bar.buttons
            .iter()
            .filter_map(|name| self.pages.view(name))
            .map(|view| (view, self.pages.title(view).to_string()))
            .collect()
    }

    fn display_name(&self, id: &str) -> String {
        self.characters
            .get(id)
            .map(|character| character.name.clone())
            .unwrap_or_else(|| id.to_string())
    }

    fn map_label(&self, id: &str) -> String {
        self.maps
            .get(id)
            .map(|map| map.label.clone())
            .unwrap_or_else(|| id.to_string())
    }

    /// The text style of a mood variant, or `normal` without one.
    fn mood_style(&self, character_id: Option<&str>, mood: Option<&str>) -> TextStyle {
        let Some(character) = character_id.and_then(|id| self.characters.get(id)) else {
            return TextStyle::Normal;
        };
        let Some(mood) = mood.and_then(|mood| character.moods.get(mood)) else {
            return TextStyle::Normal;
        };
        mood.style.unwrap_or_default()
    }

    /// Open a screen that the story pauses for, with nothing left from the
    /// screen before it.
    fn open_scene(&mut self, screen: Screen) {
        self.top_status = status(&self.engine, &self.top_bar.stats);
        self.bottom_status = status(&self.engine, &self.bottom_bar.stats);
        self.dice_return = screen;
        self.screen = screen;
        self.open_dice();
        self.selected = 0;
        self.scroll = 0;
        self.combat_areas.clear();
        self.pick_areas.clear();
        self.choice_areas.clear();
        self.button_areas.clear();
        self.hovered = None;
        self.record_areas.clear();
        self.menu_message = None;
        self.menu_areas.clear();
        self.item_detail = None;
        self.item_selection = 0;
        self.panel_items.clear();
        self.item_areas.clear();
    }

    fn show(&mut self, event: Event) {
        let checks = self.engine.take_checks();
        let changes = self.engine.take_changes();
        let rulebook = &self.engine.data.rulebook;
        self.panel_stale = true;
        let event = match event {
            Event::Extension { text, page } => {
                for change in &changes {
                    if let Some(notice) = reader::notice(change, rulebook) {
                        self.log.push(notice.text.clone());
                    }
                }
                let passive = checks
                    .iter()
                    .filter(|check| check.dice.is_none())
                    .map(|check| reader::passive_result(check, rulebook));
                let text: Vec<String> = text.into_iter().chain(passive).collect();
                self.show_extension(&text, page);
                return;
            }
            event => event,
        };
        self.story_extension = None;
        // A running fight draws its own screen: the paused scene, both
        // columns, the round log, and the action menu. Notices still reach
        // the log, and the dice of the round open the overlay when the
        // scene tags it.
        if let Event::Combat {
            text,
            dice,
            enemy,
            player,
            round,
            actions,
        } = event
        {
            for change in &changes {
                if let Some(notice) = reader::notice(change, rulebook) {
                    self.log.push(notice.text.clone());
                }
            }
            let overlay = dice.as_deref() == Some(DICE_OVERLAY);
            for check in checks {
                if overlay && check.dice.is_some() {
                    self.dice_queue.push_back(check);
                }
            }
            self.combat = Some(CombatView {
                paragraphs: text.iter().map(|p| markup::parse(p)).collect(),
                player,
                enemy,
                round,
                actions,
            });
            self.combat_pick = None;
            self.pick_selection = 0;
            self.open_scene(Screen::Combat);
            return;
        }
        let (mode, speaker, mood, portrait_tag, side, map, image, alt, dice, text, choices, screen) =
            match event {
                Event::Scene {
                    mode,
                    speaker,
                    mood,
                    portrait,
                    side,
                    map,
                    image,
                    alt,
                    dice,
                    text,
                    choices,
                } => (
                    mode,
                    speaker,
                    mood,
                    portrait,
                    side,
                    map,
                    image,
                    alt,
                    dice,
                    text,
                    choices,
                    Screen::Page,
                ),
                Event::TheEnd { text, dice, .. } => (
                    DEFAULT_MODE.to_string(),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    dice,
                    text,
                    Vec::new(),
                    Screen::End,
                ),
                Event::Combat { .. } | Event::Extension { .. } => {
                    unreachable!("the paused screens returned above")
                }
            };
        // The `# dice: overlay` tag makes the overlay the only
        // presentation of the scene's active checks: the page draws no
        // record for them, in either mode. Passive checks show one compact
        // line in both modes. An untagged active check is a diagnostic: it
        // draws its calculation only in debug mode.
        let overlay = dice.as_deref() == Some(DICE_OVERLAY);
        let mut records = Vec::new();
        for check in checks {
            if overlay && check.dice.is_some() {
                self.dice_queue.push_back(check);
                continue;
            }
            if check.dice.is_none() {
                let ability = rulebook
                    .abilities
                    .get(&check.ability)
                    .map(|definition| definition.name.clone())
                    .unwrap_or_else(|| check.ability.clone());
                records.push(Record::Passive { check, ability });
            } else if self.debug {
                records.push(Record::Diagnostic(DiagnosticRecord::Check(check)));
            }
        }
        // Reader notices reach the page and the log in both modes, with the
        // raw change beside each one for the debug hover. Environments, tags,
        // and story variables are internal rules details: they draw as
        // diagnostics in debug mode only and never reach the log.
        for change in changes {
            if let Some(notice) = reader::notice(&change, rulebook) {
                self.log.push(notice.text.clone());
                records.push(Record::Notice {
                    detail: change.to_string(),
                    notice,
                });
            } else if self.debug {
                records.push(Record::Diagnostic(DiagnosticRecord::Note(
                    reader::diagnostic(&change, rulebook),
                )));
            }
        }
        // The active map persists until a later scene names another one.
        if let Some(map) = &map {
            self.active_map = Some(map.clone());
        }
        let speaker_name = speaker.as_deref().map(|id| self.display_name(id));
        // The portrait to draw: the explicit tag wins, then the speaker.
        let portrait_id = portrait_tag.or(speaker);
        let side = match side.as_deref() {
            Some("right") => Side::Right,
            _ => Side::Left,
        };
        let style = self.mood_style(portrait_id.as_deref(), mood.as_deref());
        self.page = Page {
            mode,
            paragraphs: text.iter().map(|p| markup::parse(p)).collect(),
            records,
            choices: choices.iter().map(|c| markup::parse(&c.text)).collect(),
            speaker: speaker_name,
            portrait: portrait_id,
            mood,
            side,
            style,
            image,
            alt,
        };
        self.top_status = status(&self.engine, &self.top_bar.stats);
        self.bottom_status = status(&self.engine, &self.bottom_bar.stats);
        self.dice_return = screen;
        self.screen = screen;
        self.open_dice();
        self.selected = 0;
        self.scroll = 0;
        self.choice_areas.clear();
        self.button_areas.clear();
        self.hovered = None;
        self.record_areas.clear();
        self.menu_message = None;
        self.menu_areas.clear();
        self.item_detail = None;
        self.item_selection = 0;
        self.panel_items.clear();
        self.item_areas.clear();
    }
}

/// The item ids of a panel, in drawing order. Wrapped lines repeat the id
/// and only the first keeps it.
fn item_ids(lines: &[oink_ui::Line]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for line in lines {
        let Some(id) = &line.item else {
            continue;
        };
        if ids.last() != Some(id) {
            ids.push(id.clone());
        }
    }
    ids
}

fn legend_lines(mark: &str, label: &str, columns: usize) -> Vec<oink_ui::Line> {
    let span = |text: String, tone: Tone| oink_ui::Span {
        text,
        emphasis: markup::Emphasis::default(),
        tone,
    };
    let lead = mark.width();
    let indent = " ".repeat(lead);
    crate::wrap::wrap_plain(label, columns.saturating_sub(lead).max(1))
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            let first = match index {
                0 => span(mark.to_owned(), Tone::Accent),
                _ => span(indent.clone(), Tone::Ink),
            };
            oink_ui::Line {
                spans: vec![first, span(text, Tone::Ink)],
                ..Default::default()
            }
        })
        .collect()
}

fn text_lines(text: &str, columns: usize, tone: Tone) -> Vec<oink_ui::Line> {
    crate::wrap::wrap_plain(text, columns)
        .into_iter()
        .map(|text| oink_ui::Line {
            spans: vec![oink_ui::Span {
                text,
                emphasis: markup::Emphasis::default(),
                tone,
            }],
            ..Default::default()
        })
        .collect()
}

/// The readable flat modifiers of an item, one line each.
fn item_modifiers(item: &Item, rulebook: &Rulebook) -> Vec<String> {
    let name = |display: Option<&str>, id: &str| display.unwrap_or(id).to_string();
    let mut lines = Vec::new();
    for (id, value) in &item.modifiers.characteristics {
        let label = name(
            rulebook.characteristics.get(id).map(|c| c.name.as_str()),
            id,
        );
        lines.push(format!("{label} {value:+}"));
    }
    for (id, value) in &item.modifiers.abilities {
        let label = name(rulebook.abilities.get(id).map(|a| a.name.as_str()), id);
        lines.push(format!("{label} {value:+}"));
    }
    for (id, value) in &item.modifiers.tags {
        let label = name(rulebook.tags.get(id).map(|t| t.name.as_str()), id);
        lines.push(format!("{label} tag {value:+}"));
    }
    lines
}

/// Build the values of one bar from its `stats` list, in order.
fn status(engine: &Engine, stats: &[Stat]) -> Status {
    let rulebook = &engine.data.rulebook;
    let character = engine.character();
    let mut entries = Vec::new();
    for stat in stats {
        match stat.kind {
            StatKind::Resource => {
                if let Some(id) = &stat.name {
                    if let Some(resource) = resource_status(rulebook, &character, id) {
                        entries.push(StatEntry::Resource(resource));
                    }
                }
            }
            StatKind::Characteristic => {
                if let Some(id) = &stat.name {
                    if let Some(definition) = rulebook.characteristics.get(id) {
                        if let Some(value) = character.characteristic(id) {
                            entries.push(StatEntry::Characteristic {
                                name: definition.name.clone(),
                                value,
                            });
                        }
                    }
                }
            }
            StatKind::Level => {
                if rulebook.levelling.is_some() {
                    entries.push(StatEntry::Level(character.level()));
                }
            }
            StatKind::Conditions => {
                let conditions: Vec<String> = character
                    .condition_ids()
                    .map(|id| name(rulebook.conditions.get(id).map(|c| c.name.as_str()), id))
                    .collect();
                if !conditions.is_empty() {
                    entries.push(StatEntry::Conditions(conditions));
                }
            }
        }
    }
    Status { entries }
}

fn resource_status(rulebook: &Rulebook, character: &Character, id: &str) -> Option<ResourceStatus> {
    let resource = rulebook.resources.get(id)?;
    character.resource(id).map(|value| ResourceStatus {
        name: resource.name.clone(),
        value,
        max: character.resource_max(rulebook, id),
    })
}

fn name(display: Option<&str>, id: &str) -> String {
    display.unwrap_or(id).to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use oink_core::data::GameData;
    use oink_core::oink_rulebook::{Breakdown, DiceRoll, Die, RollKind};
    use oink_ui::reader::{NoticeKind, NoticeSubject};

    pub(crate) const RULEBOOK: &str = "
characteristics:
  body:
    name: Body
    min: 1
    max: 9
    default: 5
    bonus:
      thresholds:
        - { at: 1, bonus: 0 }
abilities:
  might: { name: Might, characteristic: body }
items:
  key:
    name: Brass Key
    description: A small brass key.
    image: art/key.png
    weight: 1
  rope:
    name: Rope
    description: Hemp rope, dry and strong.
    weight: 2
conditions:
  bruised: { name: Bruised, duration: 2 }
environments:
  dark: { name: Dark, tags: [dark] }
resources:
  health: { name: Health, min: 0, max: 10 }
starting_character:
  characteristics: { body: 5 }
  abilities: { might: 1 }
  inventory: [rope]
  resources: { health: 10 }
";

    pub(crate) const STORY: &str = r#"
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL passive_check(ability, dc, tags, modifier)
EXTERNAL check_roll()
EXTERNAL add_item(id)
EXTERNAL add_condition(id)
EXTERNAL enter_environment(id)
EXTERNAL spend_resource(id, amount)
VAR outcome = ""
A door, and a *long* corridor behind it.
+ [Open the **door**]
    ~ add_item("key")
    ~ add_condition("bruised")
    ~ spend_resource("health", 7)
    ~ roll_check("might", 7, "", 0)
    -> inside
+ [Leave]
    ~ outcome = roll_check("might", 5, "", 0)
    You leave. Roll {check_roll()}: {outcome}.
    -> END
=== inside ===
# mode: dialog
# speaker: keeper
# mood: calm
# side: right
# dice: overlay
# image: art/inside.png
~ enter_environment("dark")
Inside.
{ passive_check("might", 3, "", 0):
    A quiet hum of sense.
}
+ [Sit]
    -> crossroads
=== crossroads ===
# mode: image
# image: art/valley.png
# alt: the valley under fresh snow
# map: valley
# portrait: keeper
Two ways down.
+ [The bridge]
    -> END
+ [The scree]
    # dice: overlay
    ~ outcome = roll_check("might", 9, "", 0)
    Scree. Roll {check_roll()}: {outcome}.
    -> END
"#;

    pub(crate) fn engine() -> Engine {
        let data = GameData::from_yaml("title: Têst", RULEBOOK).unwrap();
        let mut engine = Engine::new(STORY, data).unwrap();
        engine.set_seed(7);
        engine
    }

    /// A presentation that shows the health resource, the conditions, and
    /// the level on the bottom bar, with every fixed-page button.
    pub(crate) fn presentation() -> Presentation {
        Presentation {
            bottom_bar: BarConfig {
                stats: vec![
                    Stat {
                        kind: StatKind::Resource,
                        name: Some("health".to_string()),
                    },
                    Stat {
                        kind: StatKind::Conditions,
                        name: None,
                    },
                    Stat {
                        kind: StatKind::Level,
                        name: None,
                    },
                ],
                ..BarConfig::default()
            },
            ..Presentation::default()
        }
    }

    #[test]
    fn a_script_that_fails_keeps_the_reader_at_the_choice() {
        let data = GameData::from_yaml(
            "title: T\nextensions: [{ id: game, script: game.rhai }]",
            "{}",
        )
        .unwrap()
        .with_scripts(
            [(
                "game.rhai".to_string(),
                "fn start(s, h, a) { throw \"torn\" } fn view(s, h) { text(\"\") } fn input(s, h, a) { s }"
                    .to_string(),
            )]
            .into(),
        );
        let story = r#"
EXTERNAL start_extension(id, argument)
-> hall
=== hall ===
Hall.
+ [Play]
    -> table
+ [Leave]
    -> yard
=== table ===
Table.
~ start_extension("game", "")
+ [On]
    -> END
=== yard ===
Outside.
+ [On]
    -> END
"#;
        let engine = Engine::new(story, data).unwrap();
        let mut app = App::new(engine, false, Presentation::default(), saves(), false).unwrap();
        assert_eq!(app.page.choices.len(), 2, "{:?}", app.page);
        app.update(Action::Pick(0)).unwrap();
        assert!(app.notice.as_deref().unwrap().contains("torn"));
        assert_eq!(app.page.choices.len(), 2);
        app.update(Action::Pick(1)).unwrap();
        assert_eq!(app.page.choices.len(), 1);
    }

    pub(crate) fn app() -> App {
        App::new(engine(), false, presentation(), saves(), false).unwrap()
    }

    pub(crate) fn app_debug() -> App {
        App::new(engine(), false, presentation(), saves(), true).unwrap()
    }

    fn saves() -> Saves {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "oink-app-saves-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        Saves::new(dir, 3)
    }

    /// A synthetic active check, for tests that queue an overlay by hand.
    fn dice_record() -> CheckRecord {
        let mut breakdown = Breakdown::default();
        breakdown.push("might", 1);
        CheckRecord {
            ability: "might".to_string(),
            difficulty: 7,
            outcome: "success".to_string(),
            pool: "standard".to_string(),
            score: 9,
            target: 7,
            margin: 2,
            degrees: 1,
            dice: Some(DiceRoll {
                kind: RollKind::Sum,
                die: Die::D6,
                dice: vec![3, 6],
                kept: vec![true, true],
                total: 9,
            }),
            breakdown,
        }
    }

    fn resources(status: &Status) -> Vec<&ResourceStatus> {
        status
            .entries
            .iter()
            .filter_map(|entry| match entry {
                StatEntry::Resource(resource) => Some(resource),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_first_page_parses_markup_and_reads_the_sheet() {
        let app = app();
        assert_eq!(app.screen, Screen::Page);
        assert_eq!(app.page.paragraphs.len(), 1);
        assert_eq!(app.page.paragraphs[0][1].text, "long");
        assert!(app.page.paragraphs[0][1].emphasis.italic);
        assert_eq!(app.page.choices.len(), 2);
        assert!(app.page.choices[0][1].emphasis.bold);
        assert_eq!(
            resources(&app.bottom_status),
            vec![&ResourceStatus {
                name: "Health".to_string(),
                value: 10,
                max: Some(10),
            }]
        );
        assert_eq!(app.page.mode, "prose");
        assert_eq!(app.page.side, Side::Left);
        assert_eq!(app.page.style, TextStyle::Normal);
    }

    #[test]
    fn the_bar_stats_follow_the_ui_config() {
        let presentation = Presentation {
            bottom_bar: BarConfig {
                stats: vec![Stat {
                    kind: StatKind::Resource,
                    name: Some("health".to_string()),
                }],
                ..BarConfig::default()
            },
            ..Presentation::default()
        };
        let app = App::new(engine(), false, presentation, saves(), false).unwrap();
        assert_eq!(resources(&app.bottom_status).len(), 1);
        assert_eq!(resources(&app.bottom_status)[0].name, "Health");

        let empty = Presentation {
            bottom_bar: BarConfig {
                stats: Vec::new(),
                ..BarConfig::default()
            },
            ..Presentation::default()
        };
        let app = App::new(engine(), false, empty, saves(), false).unwrap();
        assert!(app.bottom_status.entries.is_empty());
    }

    #[test]
    fn the_conditions_stat_follows_the_active_conditions() {
        let mut app = app();
        assert!(app
            .bottom_status
            .entries
            .iter()
            .all(|entry| !matches!(entry, StatEntry::Conditions(_))));
        app.update(Action::Pick(0)).unwrap();
        let conditions = app
            .bottom_status
            .entries
            .iter()
            .find_map(|entry| match entry {
                StatEntry::Conditions(conditions) => Some(conditions.clone()),
                _ => None,
            })
            .expect("the bruised condition shows");
        assert_eq!(conditions, vec!["Bruised".to_string()]);
    }

    #[test]
    fn a_cover_shows_first_and_confirm_or_a_click_leaves_it() {
        let mut app = App::new(engine(), true, presentation(), saves(), false).unwrap();
        assert_eq!(app.screen, Screen::Cover);
        app.update(Action::Down).unwrap();
        assert_eq!(app.screen, Screen::Cover);
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.screen, Screen::Page);

        let mut app = App::new(engine(), true, presentation(), saves(), false).unwrap();
        app.update(Action::Click(Position::new(3, 3))).unwrap();
        assert_eq!(app.screen, Screen::Page);
        assert_eq!(app.page.choices.len(), 2, "the click picks nothing yet");
    }

    #[test]
    fn an_ending_during_start_survives_the_cover() {
        let data = GameData::from_yaml("title: Têst", RULEBOOK).unwrap();
        let engine = Engine::new("The pass is closed.\n-> END\n", data).unwrap();
        let mut app = App::new(engine, true, presentation(), saves(), false).unwrap();
        assert_eq!(app.screen, Screen::Cover);
        assert!(app.page.choices.is_empty());
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.screen, Screen::End);
        assert!(!app.quit);
        app.update(Action::Confirm).unwrap();
        assert!(app.quit);
    }

    #[test]
    fn the_highlight_moves_and_clamps() {
        let mut app = app();
        app.update(Action::Up).unwrap();
        assert_eq!(app.selected, 0);
        app.update(Action::Down).unwrap();
        assert_eq!(app.selected, 1);
        app.update(Action::Down).unwrap();
        assert_eq!(app.selected, 1);
    }

    #[test]
    fn picking_advances_and_collects_records() {
        let mut app = app();
        app.update(Action::Pick(5)).unwrap();
        assert_eq!(app.page.choices.len(), 2, "out of range picks are ignored");
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(app.page.paragraphs[0][0].text, "Inside.");
        assert_eq!(
            app.page.records.len(),
            4,
            "one passive record and three notices"
        );
        assert!(
            matches!(
                &app.page.records[0],
                Record::Passive { check, ability }
                    if check.dice.is_none() && ability == "Might"
            ),
            "the passive keeps a compact record: {:?}",
            app.page.records[0]
        );
        for record in &app.page.records {
            assert!(
                !matches!(record, Record::Diagnostic(_)),
                "no diagnostic reaches the default page: {record:?}"
            );
        }
        assert_eq!(
            app.page.records[1],
            Record::Notice {
                notice: ReaderNotice {
                    kind: NoticeKind::Gain,
                    subject: NoticeSubject::Item,
                    text: "Added to inventory: Brass Key".to_string(),
                },
                detail: "item added: key".to_string(),
            }
        );
        assert_eq!(
            app.page.records[2],
            Record::Notice {
                notice: ReaderNotice {
                    kind: NoticeKind::Condition,
                    subject: NoticeSubject::Condition,
                    text: "Condition added: Bruised".to_string(),
                },
                detail: "condition added: bruised".to_string(),
            }
        );
        assert_eq!(
            app.page.records[3],
            Record::Notice {
                notice: ReaderNotice {
                    kind: NoticeKind::Loss,
                    subject: NoticeSubject::Resource,
                    text: "Health: 10 → 3".to_string(),
                },
                detail: "resource health: 10 -> 3".to_string(),
            }
        );
        assert_eq!(resources(&app.bottom_status)[0].value, 3);
        app.update(Action::Confirm).unwrap();
        assert_eq!(
            app.screen,
            Screen::Page,
            "the dice overlay closes over the dialog scene"
        );
        assert_eq!(app.page.mode, "dialog");
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.screen, Screen::Page);
        assert_eq!(app.page.mode, "image");
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.screen, Screen::End);
        assert!(!app.quit);
        app.update(Action::Confirm).unwrap();
        assert!(app.quit);
    }

    #[test]
    fn the_alt_tag_names_the_scene_picture() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.page.mode, "image");
        assert_eq!(app.page.alt.as_deref(), Some("the valley under fresh snow"));
    }

    #[test]
    fn a_check_opens_the_dice_overlay_until_it_is_closed() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(app.screen, Screen::Dice);
        assert_eq!(app.dice_queue.len(), 1);
        let check = app.dice_check().unwrap();
        assert_eq!(check.ability, "might");
        assert!(check.dice.is_some(), "only active checks queue an overlay");
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.screen, Screen::Page);
        assert!(app.dice_queue.is_empty());
        assert_eq!(
            app.page.records.len(),
            4,
            "the passive record and the three notices of the tagged scene"
        );
        assert!(
            matches!(
                &app.page.records[0],
                Record::Passive { check, .. } if check.dice.is_none()
            ),
            "the active check of a tagged scene shows as the overlay only: {:?}",
            app.page.records[0]
        );
    }

    #[test]
    fn an_untagged_active_check_shows_nothing_by_default() {
        let mut app = app();
        app.update(Action::Pick(1)).unwrap();
        assert_eq!(app.screen, Screen::End, "the leave choice ends the story");
        assert!(
            app.dice_queue.is_empty(),
            "a scene without the dice tag opens no overlay"
        );
        assert!(
            app.page.records.is_empty(),
            "an untagged active check draws no record by default: {:?}",
            app.page.records
        );
    }

    #[test]
    fn an_untagged_active_check_shows_its_calculation_in_debug() {
        let mut app = app_debug();
        app.update(Action::Pick(1)).unwrap();
        assert_eq!(app.screen, Screen::End);
        assert_eq!(
            app.page.records.len(),
            2,
            "the check and the story variable assignment draw as diagnostics"
        );
        assert!(
            app.page.records.iter().any(|record| matches!(
                record,
                Record::Diagnostic(DiagnosticRecord::Check(check)) if check.dice.is_some()
            )),
            "the active check calculation draws as a diagnostic: {:?}",
            app.page.records
        );
        assert!(
            app.page.records.iter().any(|record| matches!(
                record,
                Record::Diagnostic(DiagnosticRecord::Note(note))
                    if note.text.starts_with("text outcome:")
            )),
            "the story variable change draws as a diagnostic: {:?}",
            app.page.records
        );
    }

    #[test]
    fn a_tagged_check_opens_the_overlay_over_the_ending() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.page.mode, "image", "the app stands on the crossroads");
        app.update(Action::Down).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(
            app.screen,
            Screen::Dice,
            "the tagged scree check opens the overlay over the ending"
        );
        assert_eq!(app.dice_return, Screen::End);
        assert_eq!(app.dice_queue.len(), 1);
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.screen, Screen::End);
        assert!(
            app.page.records.is_empty(),
            "the tagged check leaves no record on the ending"
        );
    }

    #[test]
    fn any_action_closes_the_overlay_but_a_hover_does_not() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Hover(Position::new(1, 1))).unwrap();
        assert_eq!(app.screen, Screen::Dice);
        app.update(Action::Down).unwrap();
        assert_eq!(app.screen, Screen::Page);
    }

    #[test]
    fn the_cover_holds_the_dice_overlay_until_the_player_leaves_it() {
        let mut app = App::new(engine(), true, Presentation::default(), saves(), false).unwrap();
        app.dice_queue.push_back(dice_record());
        assert_eq!(app.screen, Screen::Cover, "the cover keeps its place");
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.screen, Screen::Dice);
        app.update(Action::Click(Position::new(3, 3))).unwrap();
        assert_eq!(app.screen, Screen::Page, "a click closes the overlay");
    }

    #[test]
    fn every_slot_saves_and_loads_the_same_scene() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.page.mode, "dialog");
        assert_eq!(app.menu_rows().len(), 6);

        for slot in 1..=3 {
            app.update(Action::Open(View::Menu)).unwrap();
            assert_eq!(app.screen, Screen::Menu);
            app.menu_selection = (slot - 1) * 2;
            assert_eq!(
                app.menu_label(app.menu_rows()[app.menu_selection]),
                format!("Save to slot {slot}")
            );
            app.update(Action::Confirm).unwrap();
            assert_eq!(
                app.menu_message,
                Some(format!("Saved slot {slot}.")),
                "the save reports its slot"
            );
            assert_eq!(
                app.menu_label(app.menu_rows()[app.menu_selection + 1]),
                format!("Load slot {slot}")
            );
            app.update(Action::Close).unwrap();
        }

        for slot in 1..=3 {
            app.update(Action::Open(View::Menu)).unwrap();
            app.menu_selection = (slot - 1) * 2 + 1;
            app.update(Action::Confirm).unwrap();
            assert_eq!(app.screen, Screen::Page);
            assert_eq!(app.page.mode, "dialog");
            assert_eq!(app.page.speaker.as_deref(), Some("keeper"));
            assert_eq!(app.page.choices.len(), 1);
        }
    }

    /// Open the menu and activate one row.
    fn activate_row(app: &mut App, row: usize) {
        app.update(Action::Open(View::Menu)).unwrap();
        app.menu_selection = row;
        app.update(Action::Confirm).unwrap();
    }

    /// Play to the ending, past the scene that names the valley map.
    fn play_past_the_map(app: &mut App) {
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(app.screen, Screen::End);
        assert_eq!(app.map_title(), "valley");
    }

    #[test]
    fn a_load_in_a_new_process_keeps_the_active_map() {
        let saves = saves();
        let open = || App::new(engine(), false, presentation(), saves.clone(), false).unwrap();
        let mut first = open();
        play_past_the_map(&mut first);
        activate_row(&mut first, 0);
        assert_eq!(first.menu_message.as_deref(), Some("Saved slot 1."));

        let mut second = open();
        assert_eq!(second.map_title(), "Map");
        activate_row(&mut second, 1);
        assert_eq!(second.screen, Screen::End);
        assert_eq!(second.map_title(), "valley");
    }

    #[test]
    fn a_load_drops_a_map_the_save_did_not_have() {
        let mut app = app();
        activate_row(&mut app, 0);
        app.update(Action::Close).unwrap();
        play_past_the_map(&mut app);
        activate_row(&mut app, 1);
        assert_eq!(app.screen, Screen::Page);
        assert_eq!(app.map_title(), "Map");
    }

    #[test]
    fn a_slot_with_a_bare_engine_snapshot_still_loads() {
        let mut app = app();
        let snapshot = app.engine.snapshot().unwrap();
        app.saves.write(1, &snapshot).unwrap();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        activate_row(&mut app, 1);
        assert_eq!(app.screen, Screen::Page);
        assert_eq!(app.page.mode, "prose");
        assert_eq!(app.page.choices.len(), 2);
    }

    #[test]
    fn an_empty_slot_reports_itself_and_keeps_the_menu_open() {
        let mut app = app();
        app.update(Action::Open(View::Menu)).unwrap();
        assert_eq!(app.menu_label(app.menu_rows()[1]), "Load slot 1 (empty)");
        app.menu_selection = 3;
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.screen, Screen::Menu);
        assert_eq!(app.menu_message.as_deref(), Some("Slot 2 is empty."));
        app.update(Action::Close).unwrap();
        assert_eq!(app.screen, Screen::Page);
    }

    #[test]
    fn a_menu_click_selects_a_row() {
        let mut app = app();
        app.update(Action::Open(View::Menu)).unwrap();
        app.menu_areas = vec![(0, Rect::new(0, 10, 20, 1)), (1, Rect::new(0, 11, 20, 1))];
        app.update(Action::Click(Position::new(5, 11))).unwrap();
        assert_eq!(app.menu_selection, 1);
        assert_eq!(
            app.menu_message.as_deref(),
            Some("Slot 1 is empty."),
            "a click activates the row"
        );
        app.update(Action::Close).unwrap();
        assert_eq!(app.screen, Screen::Page);
    }

    #[test]
    fn a_dialog_scene_names_the_speaker_and_carries_mood_and_side() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(app.page.mode, "dialog");
        assert_eq!(
            app.page.speaker.as_deref(),
            Some("keeper"),
            "an unknown character falls back to its id"
        );
        assert_eq!(app.page.mood.as_deref(), Some("calm"));
        assert_eq!(app.page.side, Side::Right);
        assert_eq!(
            app.page.style,
            TextStyle::Normal,
            "a mood without a configured variant reads as normal"
        );
        assert_eq!(
            app.page.portrait.as_deref(),
            Some("keeper"),
            "the speaker id is the portrait id"
        );
        assert_eq!(
            app.portrait_path("keeper"),
            None,
            "no portrait file configured"
        );
        app.update(Action::Confirm).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.page.mode, "image");
        assert_eq!(app.active_map.as_deref(), Some("valley"));
        assert_eq!(app.map_title(), "valley");
        assert_eq!(app.page.speaker, None);
        assert_eq!(app.page.choices.len(), 2);
    }

    #[test]
    fn a_configured_character_resolves_name_portrait_and_mood() {
        let presentation = Presentation {
            characters: [(
                "keeper".to_string(),
                CharacterConfig {
                    name: "The Keeper".to_string(),
                    portrait: Some("keeper.png".to_string()),
                    moods: [(
                        "calm".to_string(),
                        oink_ui::MoodConfig {
                            portrait: Some("keeper-calm.png".to_string()),
                            style: Some(TextStyle::Italic),
                        },
                    )]
                    .into(),
                },
            )]
            .into(),
            maps: [(
                "valley".to_string(),
                MapConfig {
                    label: "The Valley".to_string(),
                    image: None,
                    spots: BTreeMap::new(),
                },
            )]
            .into(),
            ..presentation()
        };
        let mut app = App::new(engine(), false, presentation, saves(), false).unwrap();
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(app.page.speaker.as_deref(), Some("The Keeper"));
        assert_eq!(app.page.portrait.as_deref(), Some("keeper"));
        assert_eq!(app.page.style, TextStyle::Italic);
        app.update(Action::Confirm).unwrap();
        assert_eq!(
            app.portrait_path("keeper"),
            Some("keeper-calm.png"),
            "the mood portrait wins over the base portrait"
        );
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.map_title(), "The Valley");
        assert_eq!(app.page.mood, None, "the next scene carries no mood tag");
        assert_eq!(
            app.portrait_path("keeper"),
            Some("keeper.png"),
            "without a mood tag the base portrait draws"
        );
    }

    #[test]
    fn a_mood_without_a_variant_falls_back_to_the_base_portrait() {
        let presentation = Presentation {
            characters: [(
                "keeper".to_string(),
                CharacterConfig {
                    name: "The Keeper".to_string(),
                    portrait: Some("keeper.png".to_string()),
                    moods: BTreeMap::new(),
                },
            )]
            .into(),
            ..presentation()
        };
        let mut app = App::new(engine(), false, presentation, saves(), false).unwrap();
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(app.page.mood.as_deref(), Some("calm"));
        assert_eq!(app.page.style, TextStyle::Normal);
        assert_eq!(app.portrait_path("keeper"), Some("keeper.png"));
    }

    #[test]
    fn clicks_and_hovers_use_the_drawn_areas() {
        let mut app = app();
        app.choice_areas = vec![Rect::new(0, 10, 40, 1), Rect::new(0, 11, 40, 2)];
        app.update(Action::Hover(Position::new(5, 12))).unwrap();
        assert_eq!(app.selected, 1);
        app.update(Action::Hover(Position::new(5, 3))).unwrap();
        assert_eq!(app.selected, 1);
        app.update(Action::Click(Position::new(5, 3))).unwrap();
        assert_eq!(
            app.page.choices.len(),
            2,
            "a click outside the choices does nothing"
        );
        app.update(Action::Click(Position::new(39, 11))).unwrap();
        assert_eq!(app.screen, Screen::End);
    }

    #[test]
    fn a_bar_button_click_opens_its_page() {
        let mut app = app();
        app.button_areas = vec![(View::Map, Rect::new(0, 15, 10, 1))];
        app.update(Action::Click(Position::new(5, 15))).unwrap();
        assert_eq!(app.screen, Screen::Panel(View::Map));
    }

    #[test]
    fn a_bar_button_click_opens_its_page_from_other_screens() {
        let mut panel = app();
        panel.update(Action::Open(View::Sheet)).unwrap();
        panel.button_areas = vec![(View::Map, Rect::new(0, 15, 10, 1))];
        panel.update(Action::Click(Position::new(5, 15))).unwrap();
        assert_eq!(panel.screen, Screen::Panel(View::Map));

        let mut menu = app();
        menu.update(Action::Open(View::Menu)).unwrap();
        menu.button_areas = vec![(View::Map, Rect::new(0, 15, 10, 1))];
        menu.update(Action::Click(Position::new(5, 15))).unwrap();
        assert_eq!(menu.screen, Screen::Panel(View::Map));

        let mut ended = app();
        ended.update(Action::Pick(1)).unwrap();
        assert_eq!(ended.screen, Screen::End);
        ended.button_areas = vec![(View::Map, Rect::new(0, 15, 10, 1))];
        ended.update(Action::Click(Position::new(5, 15))).unwrap();
        assert_eq!(ended.screen, Screen::Panel(View::Map));
    }

    #[test]
    fn scrolling_clamps_to_the_drawn_range() {
        let mut app = app();
        app.max_scroll = 10;
        app.viewport = 5;
        app.update(Action::ScrollDown(3)).unwrap();
        assert_eq!(app.scroll, 3);
        app.update(Action::PageDown).unwrap();
        assert_eq!(app.scroll, 7);
        app.update(Action::ScrollBottom).unwrap();
        assert_eq!(app.scroll, 10);
        app.update(Action::ScrollDown(3)).unwrap();
        assert_eq!(app.scroll, 10);
        app.update(Action::PageUp).unwrap();
        assert_eq!(app.scroll, 6);
        app.update(Action::ScrollTop).unwrap();
        assert_eq!(app.scroll, 0);
        app.update(Action::ScrollUp(1)).unwrap();
        assert_eq!(app.scroll, 0);
    }

    #[test]
    fn quit_works_on_every_screen() {
        let mut app = App::new(engine(), true, presentation(), saves(), false).unwrap();
        app.update(Action::Quit).unwrap();
        assert!(app.quit);
    }

    #[test]
    fn panels_open_close_and_return_to_their_screen() {
        let mut app = app();
        app.update(Action::Open(View::Sheet)).unwrap();
        assert_eq!(app.screen, Screen::Panel(View::Sheet));
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(
            app.screen,
            Screen::Panel(View::Sheet),
            "a panel ignores the page keys"
        );
        app.update(Action::Open(View::Log)).unwrap();
        assert_eq!(app.screen, Screen::Panel(View::Log));
        app.update(Action::Close).unwrap();
        assert_eq!(app.screen, Screen::Page, "the panel returns to the page");

        let mut app = App::new(engine(), true, presentation(), saves(), false).unwrap();
        app.update(Action::Open(View::Sheet)).unwrap();
        assert_eq!(
            app.screen,
            Screen::Cover,
            "the cover ignores the panel keys"
        );
    }

    #[test]
    fn the_map_page_opens_and_shows_the_legend_not_the_choices() {
        let mut app = app();
        app.update(Action::Open(View::Map)).unwrap();
        assert_eq!(app.screen, Screen::Panel(View::Map));
        assert_eq!(app.map_title(), "Map");
        app.sync_panel(View::Map, 40, 10);
        let lines: Vec<String> = app
            .panel_pager
            .lines()
            .iter()
            .map(|line| line.text())
            .collect();
        assert!(lines.contains(&"No map referenced yet.".to_string()));

        app.update(Action::Close).unwrap();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Open(View::Map)).unwrap();
        app.sync_panel(View::Map, 40, 10);
        let lines: Vec<String> = app
            .panel_pager
            .lines()
            .iter()
            .map(|line| line.text())
            .collect();
        assert!(
            lines.iter().all(|line| !line.contains("The bridge")),
            "the choices are not map spots: {lines:?}"
        );
        app.update(Action::Close).unwrap();
        assert_eq!(app.screen, Screen::Page);
    }

    #[test]
    fn the_menu_opens_over_the_page_and_back_returns() {
        let mut opened = app();
        opened.update(Action::Open(View::Menu)).unwrap();
        assert_eq!(opened.screen, Screen::Menu);
        assert_eq!(opened.menu_selection, 0);
        opened.update(Action::Close).unwrap();
        assert_eq!(opened.screen, Screen::Page, "Backspace returns to the page");

        let mut ended = app();
        ended.update(Action::Pick(1)).unwrap();
        assert_eq!(ended.screen, Screen::End);
        ended.update(Action::Open(View::Menu)).unwrap();
        assert_eq!(ended.screen, Screen::Menu);
        ended.update(Action::Close).unwrap();
        assert_eq!(ended.screen, Screen::End, "the menu returns to the ending");
    }

    #[test]
    fn the_ending_keeps_the_panels() {
        let mut app = app();
        app.update(Action::Pick(1)).unwrap();
        assert_eq!(app.screen, Screen::End);
        app.update(Action::Open(View::Sheet)).unwrap();
        assert_eq!(app.screen, Screen::Panel(View::Sheet));
        app.update(Action::Close).unwrap();
        assert_eq!(app.screen, Screen::End);
        app.update(Action::Confirm).unwrap();
        assert!(app.quit);
    }

    #[test]
    fn a_hover_over_a_record_reveals_its_detail_in_debug() {
        let mut app = app_debug();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.record_areas = vec![(0, Rect::new(0, 5, 40, 1)), (1, Rect::new(0, 6, 40, 1))];
        app.update(Action::Hover(Position::new(3, 5))).unwrap();
        assert_eq!(app.hovered, Some(0));
        let detail = app.hover_detail().expect("a detail for the passive record");
        assert!(detail.contains("might sense"), "{detail}");

        app.update(Action::Hover(Position::new(3, 6))).unwrap();
        assert_eq!(app.hovered, Some(1));
        assert_eq!(app.hover_detail().as_deref(), Some("item added: key"));

        app.update(Action::Hover(Position::new(3, 1))).unwrap();
        assert_eq!(app.hovered, None);
        assert!(app.hover_detail().is_none());
    }

    #[test]
    fn a_hover_shows_nothing_without_debug() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.record_areas = vec![(0, Rect::new(0, 5, 40, 1))];
        app.update(Action::Hover(Position::new(3, 5))).unwrap();
        assert_eq!(app.hovered, None);
        assert!(app.hover_detail().is_none());
    }

    #[test]
    fn the_log_records_the_notices_newest_first() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(app.log.len(), 3);
        let newest: Vec<&str> = app.log.entries().rev().collect();
        assert_eq!(newest[0], "Health: 10 → 3");
        assert_eq!(newest[2], "Added to inventory: Brass Key");
    }

    #[test]
    fn debug_mode_shows_environment_diagnostics_and_keeps_the_log_clean() {
        let mut loud = app_debug();
        loud.update(Action::Pick(0)).unwrap();
        let note = loud
            .page
            .records
            .iter()
            .find_map(|record| match record {
                Record::Diagnostic(DiagnosticRecord::Note(note)) => Some(note.clone()),
                _ => None,
            })
            .expect("the environment change draws as a diagnostic");
        assert_eq!(note.kind, NoticeKind::Note);
        assert_eq!(note.text, "Environment entered: Dark");
        assert!(
            loud.log
                .entries()
                .all(|entry| !entry.contains("Environment")),
            "the log holds reader notices only: {:?}",
            loud.log.entries().collect::<Vec<_>>()
        );

        // The default page holds no diagnostics, and the log stays clean.
        let mut quiet = app();
        quiet.update(Action::Pick(0)).unwrap();
        assert!(
            quiet
                .page
                .records
                .iter()
                .all(|record| !matches!(record, Record::Diagnostic(_))),
            "{:?}",
            quiet.page.records
        );
        assert!(quiet
            .log
            .entries()
            .all(|entry| !entry.contains("Environment")));
    }

    #[test]
    fn the_log_keeps_the_fixed_cap() {
        let mut app = app();
        assert_eq!(app.log.capacity(), LOG_ENTRIES);
        for number in 0..(LOG_ENTRIES + 5) {
            app.log.push(format!("entry {number}"));
        }
        assert_eq!(app.log.len(), LOG_ENTRIES);
        let oldest: Vec<&str> = app.log.entries().take(1).collect();
        assert_eq!(oldest[0], "entry 5", "the oldest entries drop first");
    }

    #[test]
    fn a_panel_pages_and_a_rebuild_keeps_the_position() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Open(View::Log)).unwrap();
        app.sync_panel(View::Log, 20, 1);
        let pages = app.panel_pager.pages();
        assert!(pages > 1, "{}", pages);
        app.update(Action::PageDown).unwrap();
        assert_eq!(app.panel_pager.page(), 1);
        app.update(Action::ScrollUp(3)).unwrap();
        assert_eq!(app.panel_pager.page(), 0, "the wheel pages the panel too");
        app.update(Action::PageDown).unwrap();
        assert_eq!(app.panel_pager.page(), 1);

        app.sync_panel(View::Log, 10, 1);
        assert!(
            app.panel_pager.pages() > pages,
            "a narrower column splits into more pages"
        );
        assert_eq!(
            app.panel_pager.page(),
            1,
            "the position survives the rebuild"
        );
    }

    #[test]
    fn the_sheet_panel_lists_the_character() {
        let mut app = app();
        app.update(Action::Open(View::Sheet)).unwrap();
        app.sync_panel(View::Sheet, 40, 10);
        let lines: Vec<String> = app
            .panel_pager
            .lines()
            .iter()
            .map(|line| line.text())
            .collect();
        assert!(lines.contains(&"Characteristics".to_string()));
        assert!(lines.contains(&"Body 5".to_string()));
        assert!(lines.contains(&"Might 1".to_string()));
    }

    #[test]
    fn the_inventory_panel_lists_the_stacks() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Open(View::Inventory)).unwrap();
        app.sync_panel(View::Inventory, 40, 10);
        let lines: Vec<String> = app
            .panel_pager
            .lines()
            .iter()
            .map(|line| line.text())
            .collect();
        assert!(
            lines.iter().any(|line| line.starts_with("Brass Key")),
            "{lines:?}"
        );
    }

    fn inventory() -> App {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Open(View::Inventory)).unwrap();
        app.sync_panel(View::Inventory, 40, 10);
        app
    }

    #[test]
    fn the_inventory_selects_one_item_at_a_time() {
        let mut app = inventory();
        assert_eq!(app.panel_items, ["key", "rope"]);
        assert_eq!(app.item_selection, 0);
        app.update(Action::Down).unwrap();
        assert_eq!(app.item_selection, 1);
        app.update(Action::Down).unwrap();
        assert_eq!(app.item_selection, 1, "the last item holds the highlight");
        app.update(Action::Up).unwrap();
        assert_eq!(app.item_selection, 0);
        app.update(Action::Up).unwrap();
        assert_eq!(app.item_selection, 0, "the first item holds the highlight");
    }

    #[test]
    fn enter_opens_an_item_and_back_returns_to_the_list() {
        let mut app = inventory();
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.screen, Screen::Item);
        assert_eq!(app.detail_title(), "Brass Key");
        app.update(Action::Close).unwrap();
        assert_eq!(app.screen, Screen::Panel(View::Inventory));
        assert_eq!(app.item_selection, 0, "the list keeps the item that opened");
    }

    #[test]
    fn the_item_detail_shows_the_description_and_weight() {
        let mut app = inventory();
        app.update(Action::Confirm).unwrap();
        app.sync_item(40, 10);
        let lines: Vec<String> = app
            .item_pager
            .lines()
            .iter()
            .map(|line| line.text())
            .collect();
        assert!(lines.contains(&"A small brass key.".to_string()));
        assert!(lines.contains(&"Weight 1".to_string()));
    }

    #[test]
    fn image_paths_come_from_the_image_layout_and_the_item() {
        let mut app = app();
        assert_eq!(app.image_path(), None, "the prose page has no picture");
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(
            app.image_path(),
            None,
            "a dialog scene draws a portrait, not the scene picture"
        );
        app.update(Action::Confirm).unwrap();
        assert_eq!(
            app.image_path(),
            Some("art/valley.png"),
            "the image layout draws the scene picture"
        );
        app.update(Action::Open(View::Inventory)).unwrap();
        app.sync_panel(View::Inventory, 40, 10);
        assert_eq!(
            app.image_path(),
            None,
            "the inventory list draws no picture"
        );
        app.update(Action::Confirm).unwrap();
        assert_eq!(
            app.image_path(),
            Some("art/key.png"),
            "an item picture comes from the rulebook"
        );
        app.update(Action::Close).unwrap();
        app.update(Action::Down).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.image_path(), None, "the rope has no picture");
    }

    const COMBAT_RULEBOOK: &str = r#"
characteristics:
  body: { name: Body, min: 1, max: 9, default: 5, bonus: { thresholds: [ { at: 1, bonus: 0 } ] } }
abilities:
  might: { name: Might, characteristic: body }
items:
  salve:
    name: Salve
    consumable: true
    effects:
      resources: { health: 5 }
  cleaver:
    name: Cleaver
    effects:
      damage: 2
resources:
  health: { name: Health, min: 0, max: 12 }
  focus: { name: Focus, min: 0, max: 2 }
spells:
  zap:
    name: Zap
    ability: might
    cost: { resource: focus, amount: 2 }
    check: { difficulty: 20 }
combat:
  hp_resource: health
  attack_ability: might
  player_defense: 20
  damage_per_degree: 1
enemies:
  orc:
    name: Orc
    hp: 6
    attack: { ability: might, level: 2 }
    defense: 20
    damage: 2
starting_character:
  abilities: { might: 1 }
  inventory: [salve, cleaver]
  resources: { health: 12, focus: 0 }
"#;

    const COMBAT_STORY: &str = r#"
EXTERNAL start_combat(enemy)
-> fight
=== fight ===
# mode: combat
An orc blocks the path.
~ start_combat("orc")
* [Fight]
    { combat_outcome() == "won":
        WON. -> END
    - else:
        { combat_outcome() == "lost":
            LOST. -> END
        - else:
            GONE. -> END
        }
    }
"#;

    fn combat_app_covered(has_cover: bool) -> App {
        let data = GameData::from_yaml("title: Test", COMBAT_RULEBOOK).unwrap();
        let mut engine = Engine::new(COMBAT_STORY, data).unwrap();
        engine.set_seed(7);
        App::new(engine, has_cover, Presentation::default(), saves(), false).unwrap()
    }

    fn combat_app() -> App {
        combat_app_covered(false)
    }

    #[test]
    fn the_combat_screen_opens_with_both_columns() {
        let app = combat_app();
        assert_eq!(app.screen, Screen::Combat);
        let view = app.combat.as_ref().expect("the fight is running");
        assert_eq!(view.player.name, "You");
        assert_eq!(view.player.hp, 12);
        assert_eq!(view.enemy.name, "Orc");
        assert_eq!(view.enemy.hp, 6);
        assert_eq!(view.enemy.hp_max, 6);
        assert_eq!(
            view.actions,
            vec![
                CombatAction::Attack,
                CombatAction::UseItem,
                CombatAction::Special
            ]
        );
        assert!(view
            .paragraphs
            .iter()
            .flatten()
            .any(|run| run.text.contains("An orc blocks the path.")));
    }

    #[test]
    fn a_cover_on_a_combat_opening_returns_to_the_fight() {
        let mut app = combat_app_covered(true);
        assert_eq!(app.screen, Screen::Cover);
        assert!(
            app.page.choices.is_empty(),
            "the fight has no page choices to infer from"
        );
        // The confirm returns to the fight, not to a false ending.
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.screen, Screen::Combat);
        assert!(!app.quit);
        // The fight is playable after the cover.
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(app.screen, Screen::Combat);
        let view = app.combat.as_ref().expect("the fight is running");
        assert!(!view.round.is_empty(), "one round has resolved");
    }

    #[test]
    fn an_attack_resolves_one_round_and_the_fight_goes_on() {
        let mut app = combat_app();
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(app.screen, Screen::Combat);
        let view = app.combat.as_ref().expect("the fight is running");
        assert!(
            view.round
                .iter()
                .any(|line| line.starts_with("You miss the Orc.")),
            "{:?}",
            view.round
        );
        // The orc defense is 20, so it never lands its answer either.
        assert_eq!(view.player.hp, 12);
    }

    #[test]
    fn the_item_pick_opens_applies_and_returns() {
        let mut app = combat_app();
        app.update(Action::Pick(1)).unwrap();
        assert_eq!(app.screen, Screen::CombatPick(PickKind::Item));
        let list = app.combat_pick.as_ref().expect("the pick list is open");
        // Only consumables are usable in combat, so the cleaver stays out.
        assert_eq!(list.entries.len(), 1);
        assert_eq!(list.entries[0].name, "Salve");

        app.update(Action::Confirm).unwrap();
        assert_eq!(app.screen, Screen::Combat, "the fight continues");
        assert!(app.combat_pick.is_none());
        assert!(
            !app.engine.character().has_item("salve"),
            "the salve was spent"
        );
    }

    #[test]
    fn a_failed_spell_pick_keeps_the_list_open() {
        let mut app = combat_app();
        // Zap costs 2 Focus and the sheet starts without any.
        app.update(Action::Pick(2)).unwrap();
        assert_eq!(app.screen, Screen::CombatPick(PickKind::Spell));
        app.update(Action::Confirm).unwrap();
        assert_eq!(
            app.screen,
            Screen::CombatPick(PickKind::Spell),
            "the list stays open after the failure"
        );
        assert!(
            app.combat_pick
                .as_ref()
                .is_some_and(|list| list.kind == PickKind::Spell),
            "the pick list survives"
        );
        assert!(app.notice.is_some(), "the notice explains the failure");

        app.update(Action::Close).unwrap();
        assert_eq!(app.screen, Screen::Combat);
        assert!(app.combat_pick.is_none());
    }

    #[test]
    fn backspace_leaves_the_pick_list_without_spending() {
        let mut app = combat_app();
        app.update(Action::Pick(1)).unwrap();
        assert_eq!(app.screen, Screen::CombatPick(PickKind::Item));
        app.update(Action::Close).unwrap();
        assert_eq!(app.screen, Screen::Combat);
        assert!(app.combat_pick.is_none());
        assert!(app.engine.character().has_item("salve"));
    }

    const BARE_RULEBOOK: &str = r#"
characteristics:
  body: { name: Body, min: 1, max: 9, default: 5, bonus: { thresholds: [ { at: 1, bonus: 0 } ] } }
abilities:
  might: { name: Might, characteristic: body }
items:
  cleaver:
    name: Cleaver
    effects:
      damage: 2
resources:
  health: { name: Health, min: 0, max: 12 }
combat:
  hp_resource: health
  attack_ability: might
  player_defense: 20
  damage_per_degree: 1
enemies:
  orc:
    name: Orc
    hp: 6
    attack: { ability: might, level: 2 }
    defense: 20
    damage: 2
starting_character:
  abilities: { might: 1 }
  inventory: [cleaver]
  resources: { health: 12 }
"#;

    const PICK_RULEBOOK: &str = r#"
characteristics:
  body: { name: Body, min: 1, max: 9, default: 5, bonus: { thresholds: [ { at: 1, bonus: 0 } ] } }
abilities:
  might: { name: Might, characteristic: body }
items:
  salve:
    name: Salve
    consumable: true
    effects:
      resources: { health: 5 }
  bread:
    name: Bread
    consumable: true
    effects:
      resources: { health: 2 }
resources:
  health: { name: Health, min: 0, max: 12 }
combat:
  hp_resource: health
  attack_ability: might
  player_defense: 20
  damage_per_degree: 1
enemies:
  orc:
    name: Orc
    hp: 6
    attack: { ability: might, level: 2 }
    defense: 20
    damage: 2
starting_character:
  abilities: { might: 1 }
  inventory: [salve, bread]
  resources: { health: 12 }
"#;

    /// A fight whose item pick list holds two consumables, for the pick
    /// screen tests.
    pub(crate) fn pick_app() -> App {
        let data = GameData::from_yaml("title: Test", PICK_RULEBOOK).unwrap();
        let mut engine = Engine::new(COMBAT_STORY, data).unwrap();
        engine.set_seed(7);
        let mut app = App::new(engine, false, Presentation::default(), saves(), false).unwrap();
        app.update(Action::Pick(1)).unwrap();
        assert_eq!(app.screen, Screen::CombatPick(PickKind::Item));
        app
    }

    #[test]
    fn out_of_range_number_picks_do_not_move_the_pick_selection() {
        let mut app = pick_app();
        // The list holds two entries. A number key beyond them changes
        // nothing, and the silent confirm that follows corrupts no
        // selection.
        app.update(Action::Pick(9)).unwrap();
        assert_eq!(
            app.pick_selection, 0,
            "the selection stays on the first row"
        );
        assert_eq!(
            app.screen,
            Screen::CombatPick(PickKind::Item),
            "nothing was picked"
        );
        // An in-range number still picks: the spent entry leaves the pack.
        let first = app.combat_pick.as_ref().expect("the list is open").entries[0]
            .id
            .clone();
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(app.screen, Screen::Combat, "the pick resolved");
        assert!(!app.engine.character().has_item(&first));
    }

    #[test]
    fn an_empty_pick_list_notices_and_stays_on_the_menu() {
        // The bare rulebook has no spells and no consumable, so both
        // pick lists are empty.
        let data = GameData::from_yaml("title: Test", BARE_RULEBOOK).unwrap();
        let mut engine = Engine::new(COMBAT_STORY, data).unwrap();
        engine.set_seed(7);
        let mut app = App::new(engine, false, Presentation::default(), saves(), false).unwrap();

        app.update(Action::Pick(1)).unwrap();
        assert_eq!(app.screen, Screen::Combat, "no pick screen opens");
        assert!(app.combat_pick.is_none());
        assert_eq!(app.notice.as_deref(), Some("Nothing to use."));

        app.update(Action::Pick(2)).unwrap();
        assert_eq!(app.screen, Screen::Combat, "no pick screen opens");
        assert!(app.combat_pick.is_none());
        assert_eq!(app.notice.as_deref(), Some("No spells."));

        // Nothing was spent underneath: no round has resolved yet.
        let view = app.combat.as_ref().expect("the fight is running");
        assert!(view.round.is_empty());

        // The fight is still playable from the menu.
        app.update(Action::Pick(0)).unwrap();
        assert_eq!(app.screen, Screen::Combat);
        let view = app.combat.as_ref().expect("the fight is running");
        assert!(!view.round.is_empty(), "one round has resolved");
    }

    #[test]
    fn down_moves_the_action_highlight() {
        let mut app = combat_app();
        assert_eq!(app.selected, 0);
        app.update(Action::Down).unwrap();
        assert_eq!(app.selected, 1);
        app.update(Action::Down).unwrap();
        assert_eq!(app.selected, 2);
        app.update(Action::Down).unwrap();
        assert_eq!(
            app.selected, 2,
            "the menu does not scroll past its last row"
        );
    }

    #[test]
    fn the_tab_key_goes_through_the_pages_and_a_new_page_answers() {
        let config = "title: T\nextensions: [{ id: count, script: c.rhai }, { id: bad, script: b.rhai }]\nui:\n  pages:\n    sheet: count\n    notes: { extension: count, title: Notes }\n    inventory: bad\n  top_bar: { buttons: [sheet, notes, inventory, menu] }\n  bottom_bar: { buttons: [] }\n";
        let count = r#"
fn init(hero) { #{ seen: 0 } }
fn view(state, hero) { column([text("Seen " + state.seen), button("More", "more")]) }
fn input(state, hero, action) { state.seen += 1; state }
"#;
        let data = GameData::from_yaml(config, "dice: { default: d, profiles: { d: { notation: 2d6, direction: over, degrees: margin, outcomes: [{ outcome: success }] } } }")
            .unwrap()
            .with_scripts(BTreeMap::from([
                ("c.rhai".to_string(), count.to_string()),
                (
                    "b.rhai".to_string(),
                    "fn view(s, h) { nothing() }".to_string(),
                ),
            ]));
        let engine = Engine::new("Hello.\n+ [On]\n    -> END\n", data).unwrap();
        let ui = oink_ui::UiConfig::from_config(config).unwrap();
        let presentation = Presentation {
            top_bar: ui.top_bar,
            bottom_bar: ui.bottom_bar,
            pages: ui.pages,
            ..Presentation::default()
        };
        let mut app = App::new(engine, false, presentation, saves(), false).unwrap();

        app.update(Action::NextPage).unwrap();
        assert_eq!(app.screen, Screen::Panel(View::Sheet));
        app.update(Action::NextPage).unwrap();
        assert_eq!(app.screen, Screen::Panel(View::New(0)));
        app.send_to_extension("more");
        assert_eq!(app.notice, None);
        let Screen::Panel(view) = app.screen else {
            panic!("the page closed")
        };
        assert_eq!(app.pages.title(view), "Notes");
        let map = app.page_map();
        let page = app.engine.extension_page("count", map.as_ref()).unwrap();
        assert_eq!(page.lines(), ["Seen 1"]);

        app.update(Action::NextPage).unwrap();
        assert_eq!(app.screen, Screen::Panel(View::Inventory));
        assert!(app.extension.is_none(), "the plain inventory stays");
        assert!(app.notice.as_deref().unwrap().contains("nothing"));
        app.update(Action::NextPage).unwrap();
        assert_eq!(app.screen, Screen::Panel(View::Sheet));
        app.update(Action::Close).unwrap();
        assert_eq!(app.screen, Screen::Page);
    }
}
