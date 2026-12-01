//! oink for Kobo: a Cobalt application that plays gamebook bundles.
//!
//! A bundle arrives as one `.oink` file on the application's shelf, or as the
//! demo built into this binary. The app decodes it, starts the engine, and
//! draws the scene. The runtime owns the panel, the input, and the files, so
//! nothing here opens a path or a socket.

mod dice_art;
mod pages;
mod story;
mod view;

use std::process::ExitCode;

use kobo_sdk::prelude::*;
use kobo_sdk::{
    action_id, BannerLevel, Context, DisplayMetrics, PictureHandle, ShelfDownload, ShelfProgress,
    StoreError, StoreResult, TilePicture,
};
use oink_bundle::Archive;

use story::Story;

/// The name the library shows for the built-in demo.
pub const DEMO_LABEL: &str = "The High Pass";
/// How many save slots the menu offers.
pub const SLOTS: usize = 3;
/// The demo bundle, packed by `make kobo-demo`.
const DEMO: &str = include_str!("../assets/high-pass.oink");
/// The shelf name that means "the demo".
const DEMO_SOURCE: &str = "demo";
/// The store key that remembers the last bundle opened.
const LAST: &str = "last.bundle";
/// The store key of the autosave.
const AUTO: &str = "save.auto";

/// The screen the application is showing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Library,
    Loading,
    Reading,
    Panel(Panel),
    /// The list of fixed pages.
    Panels,
    Menu,
    /// One item of the inventory, with its picture.
    Item(String),
    /// The dice of one check, as pictures.
    Dice,
}

/// The fixed pages, as the `ui` block of `config.yaml` names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Sheet,
    Map,
    Inventory,
    Log,
}

impl Panel {
    /// The panel a bar button name asks for.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "sheet" => Some(Self::Sheet),
            "map" => Some(Self::Map),
            "inventory" => Some(Self::Inventory),
            "log" => Some(Self::Log),
            _ => None,
        }
    }

    /// The title of the panel screen.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sheet => "Sheet",
            Self::Map => "Map",
            Self::Inventory => "Inventory",
            Self::Log => "Log",
        }
    }

    /// The action name that opens the panel.
    pub const fn button(self) -> &'static str {
        match self {
            Self::Sheet => "sheet",
            Self::Map => "map",
            Self::Inventory => "inventory",
            Self::Log => "log",
        }
    }
}

/// Everything the application knows.
pub struct App {
    pub view: View,
    /// Shelf entries: the file name and its size.
    pub library: Vec<(String, u32)>,
    pub library_page: usize,
    /// Download progress, as transferred and total bytes.
    pub progress: Option<(u32, u32)>,
    /// The bundle name being downloaded.
    pub downloading: String,
    pub story: Option<Story>,
    /// An autosave that arrived before its bundle finished loading.
    pub pending_save: Option<String>,
    pub notice: Option<(BannerLevel, String)>,
    pub menu_note: Option<String>,
    pub panel: Panel,
    pub panel_page: usize,
    /// Decoded scene pictures, by archive path.
    pub pictures: std::collections::BTreeMap<String, TilePicture>,
    /// The dice pictures of the check on show.
    pub dice_pictures: Vec<TilePicture>,
    /// Decoded item pictures, by item id.
    pub item_pictures: std::collections::BTreeMap<String, TilePicture>,
    /// The next picture handle to hand out.
    next_picture: u32,
    download: Option<ShelfDownload>,
    /// The bundle to fetch again when the reader taps Try again.
    retry: Option<String>,
    seed: Option<u64>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            view: View::Library,
            library: Vec::new(),
            library_page: 0,
            progress: None,
            downloading: String::new(),
            story: None,
            pending_save: None,
            notice: None,
            menu_note: None,
            panel: Panel::Sheet,
            panel_page: 0,
            pictures: std::collections::BTreeMap::new(),
            dice_pictures: Vec::new(),
            item_pictures: std::collections::BTreeMap::new(),
            next_picture: 1,
            download: None,
            retry: None,
            seed: None,
        }
    }
}

impl App {
    /// An application with fixed dice, for tests and scripted runs.
    pub fn with_seed(seed: u64) -> Self {
        Self {
            seed: Some(seed),
            ..Self::default()
        }
    }

    // ---- opening a bundle -------------------------------------------------

    fn open_demo(&mut self, context: &mut Context) {
        match Archive::decode(DEMO) {
            Ok(archive) => self.start_story(context, archive, DEMO_SOURCE),
            Err(error) => self.fail(context, format!("the demo does not decode: {error}")),
        }
    }

    fn open_shelf(&mut self, context: &mut Context, name: &str) {
        let mut download = ShelfDownload::new(name);
        download.start(context);
        self.download = Some(download);
        self.downloading = name.to_owned();
        self.progress = None;
        self.notice = None;
        self.view = View::Loading;
        self.show(context);
    }

    fn start_story(&mut self, context: &mut Context, archive: Archive, source: &str) {
        self.pictures.clear();
        self.item_pictures.clear();
        self.dice_pictures.clear();
        match Story::open(archive, source, self.seed) {
            Ok(mut story) => {
                if let Some(save) = self.pending_save.take() {
                    // A save that will not restore is not a reason to refuse
                    // the story: the reader gets a notice and the opening
                    // scene.
                    if let Err(error) = story.restore(&save) {
                        self.notice = Some((BannerLevel::Error, error));
                    }
                }
                let dice = story.dice_check().is_some();
                self.story = Some(story);
                self.view = View::Reading;
                self.retry = None;
                self.progress = None;
                context.store().save(LAST, source.to_owned());
                if dice {
                    self.open_dice(context);
                    return;
                }
            }
            Err(error) => self.fail(context, error),
        }
        self.show(context);
    }

    fn fail(&mut self, context: &mut Context, message: String) {
        self.notice = Some((BannerLevel::Error, message));
        self.view = View::Library;
        self.show(context);
    }

    // ---- moving around ----------------------------------------------------

    /// Decode and hand over the picture the scene names, once.
    ///
    /// A picture costs a decode, a scale, and a transfer, so it is decoded
    /// when the scene first asks for it and kept for the scenes that repeat
    /// it. The handle lives until another bundle opens.
    pub fn prepare_picture(&mut self, context: &mut Context) {
        if let View::Item(id) = &self.view {
            let id = id.clone();
            self.prepare_item_picture(context, &id);
            return;
        }
        if !matches!(self.view, View::Reading) {
            return;
        }
        let Some(story) = &self.story else { return };
        let Some(name) = story.page_picture() else {
            return;
        };
        if self.pictures.contains_key(name) {
            return;
        }
        let Some(bytes) = story.images.get(name) else {
            return;
        };
        let metrics = context.metrics();
        let width = u32::try_from(metrics.readable_width().max(1)).unwrap_or(1);
        let height = u32::try_from(metrics.tenth_mm(view::IMAGE_TENTHS_MM).max(1)).unwrap_or(1);
        let prepared = kobo_image::decode(bytes).and_then(|picture| {
            picture
                .prepare(width, height, kobo_image::FitMode::Contain)
                .map(|fitted| (fitted.width(), fitted.height(), fitted.into_grey()))
        });
        match prepared {
            Ok((width, height, grey)) => {
                let handle = PictureHandle(self.next_picture);
                self.next_picture = self.next_picture.saturating_add(1);
                if let Some(tile) = context.put_picture(handle, width, height, grey) {
                    self.pictures.insert(name.to_owned(), tile);
                } else {
                    self.notice = Some((
                        BannerLevel::Error,
                        format!("the picture {name} is too large to show"),
                    ));
                }
            }
            Err(error) => {
                self.notice = Some((
                    BannerLevel::Error,
                    format!("the picture {name} does not decode: {error}"),
                ));
            }
        }
    }

    /// The picture that stands above the prose, when one is ready.
    pub fn picture(&self) -> Option<&TilePicture> {
        let story = self.story.as_ref()?;
        let name = story.page_picture()?;
        self.pictures.get(name)
    }

    /// Decode and hand over the picture of the item on its own page.
    fn prepare_item_picture(&mut self, context: &mut Context, id: &str) {
        if self.item_pictures.contains_key(id) {
            return;
        }
        let Some(story) = &self.story else { return };
        let Some(item) = story.item_detail(id) else {
            return;
        };
        let Some(name) = item.image else { return };
        let Some(bytes) = story.images.get(&name) else {
            return;
        };
        let metrics = context.metrics();
        let width = u32::try_from(metrics.readable_width().max(1)).unwrap_or(1);
        let height = u32::try_from(metrics.tenth_mm(view::ITEM_TENTHS_MM).max(1)).unwrap_or(1);
        let prepared = kobo_image::decode(bytes).and_then(|picture| {
            picture
                .prepare(width, height, kobo_image::FitMode::Contain)
                .map(|fitted| (fitted.width(), fitted.height(), fitted.into_grey()))
        });
        match prepared {
            Ok((width, height, grey)) => {
                let handle = PictureHandle(self.next_picture);
                self.next_picture = self.next_picture.saturating_add(1);
                if let Some(tile) = context.put_picture(handle, width, height, grey) {
                    self.item_pictures.insert(id.to_owned(), tile);
                }
            }
            Err(error) => {
                self.notice = Some((
                    BannerLevel::Error,
                    format!("the picture {name} does not decode: {error}"),
                ));
            }
        }
    }

    fn choose(&mut self, context: &mut Context, index: usize) {
        let Some(story) = &mut self.story else { return };
        match story.choose(index) {
            Ok(()) => {
                self.notice = None;
                if story.dice_check().is_some() {
                    self.open_dice(context);
                    return;
                }
            }
            Err(error) => self.notice = Some((BannerLevel::Error, error)),
        }
        self.show(context);
    }

    // ---- the dice overlay -------------------------------------------------

    /// Show the dice of the first check the scene queued.
    fn open_dice(&mut self, context: &mut Context) {
        self.prepare_dice(context);
        self.view = View::Dice;
        self.show(context);
    }

    /// Hand over one picture per rolled die.
    fn prepare_dice(&mut self, context: &mut Context) {
        if !self.dice_pictures.is_empty() {
            return;
        }
        let Some(check) = self.story.as_ref().and_then(|story| story.dice_check()) else {
            return;
        };
        let Some(roll) = &check.dice else { return };
        let size = u32::try_from(context.metrics().tenth_mm(250).max(32)).unwrap_or(200);
        for face in &roll.dice {
            let grey = dice_art::die_picture(*face, roll.die, size);
            let handle = PictureHandle(self.next_picture);
            self.next_picture = self.next_picture.saturating_add(1);
            if let Some(tile) = context.put_picture(handle, size, size, grey) {
                self.dice_pictures.push(tile);
            }
        }
    }

    /// Drop the dice pictures of the check just left.
    fn drop_dice_pictures(&mut self, context: &mut Context) {
        for picture in self.dice_pictures.drain(..) {
            context.drop_picture(picture.handle);
        }
    }

    /// Leave the shown check, and close the overlay when none is left.
    fn next_dice(&mut self, context: &mut Context) {
        let more = self
            .story
            .as_mut()
            .map(|story| story.next_dice())
            .unwrap_or(false);
        self.drop_dice_pictures(context);
        if more {
            self.prepare_dice(context);
            self.show(context);
        } else {
            self.view = View::Reading;
            self.show(context);
        }
    }

    fn turn(&mut self, context: &mut Context, forward: bool) {
        let metrics = context.metrics();
        let pages = self
            .story
            .as_ref()
            .map_or(1, |story| self.pages_of(metrics, story));
        if let Some(story) = &mut self.story {
            story.turn(forward, pages);
        }
        self.show(context);
    }

    /// The page count of the current reading screen.
    fn pages_of(&self, metrics: DisplayMetrics, story: &Story) -> usize {
        if let View::Panel(panel) = self.view {
            let blocks = view::panel_blocks(story, panel);
            return pages::paginate(metrics, &blocks, true, 0, 0).len().max(1);
        }
        view::reading_pages(self, metrics, story).len().max(1)
    }

    /// Open one item of the inventory.
    fn open_item(&mut self, context: &mut Context, id: &str) {
        self.notice = None;
        self.view = View::Item(id.to_owned());
        self.show(context);
    }

    fn open_panel(&mut self, context: &mut Context, panel: Panel) {
        self.panel = panel;
        self.panel_page = 0;
        self.view = View::Panel(panel);
        self.show(context);
    }

    fn back(&mut self, context: &mut Context) {
        match self.view {
            View::Library => context.exit(),
            View::Reading => {
                self.notice = None;
                self.view = View::Library;
                context.shelf().list();
                self.show(context);
            }
            View::Dice => {
                // The overlay is skipped: the check is still in the log.
                self.next_dice(context);
            }
            View::Item(_) => {
                self.notice = None;
                self.view = View::Panel(Panel::Inventory);
                self.show(context);
            }
            View::Panel(_) | View::Panels | View::Menu => {
                self.notice = None;
                self.view = if matches!(self.view, View::Panels) {
                    View::Reading
                } else {
                    View::Panels
                };
                self.show(context);
            }
            View::Loading => {
                self.view = View::Library;
                self.show(context);
            }
        }
    }

    // ---- save and load ----------------------------------------------------

    fn save_slot(&mut self, context: &mut Context, slot: usize) {
        let Some(story) = &self.story else { return };
        match story.snapshot() {
            Ok(text) => context.store().save(slot_key(slot), text),
            Err(error) => {
                self.notice = Some((BannerLevel::Error, error));
                self.show(context);
            }
        }
    }

    fn autosave(&mut self, context: &mut Context) {
        let Some(story) = &self.story else { return };
        if let Ok(text) = story.snapshot() {
            context.store().save(AUTO, text);
        }
        context.store().save(LAST, story.source.clone());
    }

    fn restore_slot(&mut self, context: &mut Context, slot: usize) {
        context.store().load(slot_key(slot));
    }
}

/// The store key of a save slot.
fn slot_key(slot: usize) -> String {
    format!("save.{slot}")
}

/// The index of the entry an `open.N` or `choice.N`-style action names.
fn index_in(action: ActionId, prefix: &str, count: usize) -> Option<usize> {
    (0..count).find(|index| action == action_id(&format!("{prefix}{index}")))
}

/// The save slot a `save.N` or `load.N` action names. Slots are numbered
/// from one on the screen, and the action carries the same number.
fn slot_in(action: ActionId, prefix: &str) -> Option<usize> {
    (1..=SLOTS).find(|slot| action == action_id(&format!("{prefix}{slot}")))
}

impl KoboApp for App {
    fn on_start(&mut self, context: &mut Context) {
        // The library comes from the shelf, and the last bundle from the
        // store. Both answers arrive as events, so the first screen is drawn
        // before either is known.
        context.shelf().list();
        context.store().load(LAST);
        self.show(context);
    }

    fn on_action(&mut self, context: &mut Context, action: ActionId) {
        if action == ActionId::BACK {
            self.back(context);
            return;
        }
        if action == action_id("refresh") {
            self.notice = None;
            context.shelf().list();
            self.show(context);
            return;
        }
        if action == action_id("retry") {
            if let Some(name) = self.retry.clone() {
                self.open_shelf(context, &name);
            }
            return;
        }
        if action == action_id("open-demo") {
            self.open_demo(context);
            return;
        }
        if let Some(index) = index_in(action, "open.", self.library.len()) {
            let name = self.library[index].0.clone();
            self.open_shelf(context, &name);
            return;
        }
        let choices = self
            .story
            .as_ref()
            .map_or(0, |story| story.choice_texts().len());
        if let Some(index) = index_in(action, "choice.", choices) {
            self.choose(context, index);
            return;
        }
        if action == action_id("page-next") {
            self.turn(context, true);
            return;
        }
        if action == action_id("page-back") {
            self.turn(context, false);
            return;
        }
        if action == action_id("panel-next") {
            self.panel_page += 1;
            self.show(context);
            return;
        }
        if action == action_id("panel-back") {
            self.panel_page = self.panel_page.saturating_sub(1);
            self.show(context);
            return;
        }
        if action == action_id("library-next") {
            self.library_page += 1;
            self.show(context);
            return;
        }
        if action == action_id("library-back") {
            self.library_page = self.library_page.saturating_sub(1);
            self.show(context);
            return;
        }
        if action == action_id("dice-next") {
            self.next_dice(context);
            return;
        }
        let ids = self
            .story
            .as_ref()
            .map(|story| story.item_ids())
            .unwrap_or_default();
        if let Some(id) = ids
            .iter()
            .find(|id| action == action_id(&format!("item.{id}")))
        {
            let id = id.clone();
            self.open_item(context, &id);
            return;
        }
        if action == action_id("panels") {
            self.view = View::Panels;
            self.show(context);
            return;
        }
        if action == action_id("menu") {
            self.menu_note = None;
            self.view = View::Menu;
            self.show(context);
            return;
        }
        if action == action_id("to-reading") {
            self.view = View::Reading;
            self.show(context);
            return;
        }
        if action == action_id("to-library") {
            self.notice = None;
            self.view = View::Library;
            context.shelf().list();
            self.show(context);
            return;
        }
        for name in ["sheet", "map", "inventory", "log"] {
            if action == action_id(&format!("panel.{name}")) {
                if let Some(panel) = view::panel_action(name) {
                    self.open_panel(context, panel);
                }
                return;
            }
        }
        if let Some(slot) = slot_in(action, "save.") {
            self.save_slot(context, slot);
            return;
        }
        if let Some(slot) = slot_in(action, "load.") {
            self.restore_slot(context, slot);
        }
    }

    fn on_store(&mut self, context: &mut Context, result: StoreResult) {
        match result {
            StoreResult::Shelf(entries) => {
                self.library = entries
                    .into_iter()
                    .filter(|(name, _)| !name.starts_with('.'))
                    .collect();
                self.library.sort_by(|left, right| left.0.cmp(&right.0));
                self.library_page = self.library_page.min(self.library.len());
                self.show(context);
            }
            StoreResult::Denied(error) => {
                self.notice = Some((BannerLevel::Error, format!("the shelf: {error}")));
                self.show(context);
            }
            _ => {}
        }
    }

    fn on_shelf(&mut self, context: &mut Context, name: &str, result: StoreResult) {
        let Some(mut download) = self.download.take() else {
            return;
        };
        if download.name() != name {
            self.download = Some(download);
            return;
        }
        match download.advance(context, &result) {
            ShelfProgress::Done => {
                let bytes = download.take();
                self.download = None;
                self.progress = None;
                let text = match String::from_utf8(bytes) {
                    Ok(text) => text,
                    Err(_) => {
                        self.retry = Some(name.to_owned());
                        self.fail(context, format!("{name} is not a text bundle"));
                        return;
                    }
                };
                match Archive::decode(&text) {
                    Ok(archive) => self.start_story(context, archive, name),
                    Err(error) => {
                        self.retry = Some(name.to_owned());
                        self.fail(context, format!("{name}: {error}"));
                    }
                }
            }
            ShelfProgress::Moving { done, total } => {
                self.progress = Some((done, total));
                self.download = Some(download);
                self.show(context);
            }
            ShelfProgress::Failed(error) => {
                self.download = None;
                self.retry = Some(name.to_owned());
                self.fail(
                    context,
                    format!("reading {name} stopped: {}", describe(&error)),
                );
            }
            ShelfProgress::Elsewhere => {
                self.download = Some(download);
            }
        }
    }

    fn on_load(&mut self, context: &mut Context, key: &str, result: StoreResult) {
        let StoreResult::Loaded { value, .. } = result else {
            if let StoreResult::Denied(error) = result {
                self.notice = Some((BannerLevel::Error, format!("{key}: {error}")));
                self.show(context);
            }
            return;
        };
        let Some(bytes) = value else {
            if key.starts_with("save.") && key != AUTO {
                self.menu_note = None;
                self.notice = Some((BannerLevel::Info, "That slot is empty.".to_owned()));
                self.view = View::Menu;
                self.show(context);
            }
            return;
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        match key {
            LAST => {
                // Know whether there is an autosave before the bundle is
                // ready, so a slow shelf read does not lose it.
                context.store().load(AUTO);
                if text == DEMO_SOURCE {
                    self.open_demo(context);
                } else {
                    self.open_shelf(context, &text);
                }
            }
            AUTO => {
                if self.story.is_some() {
                    if let Some(story) = &mut self.story {
                        if let Err(error) = story.restore(&text) {
                            self.notice = Some((BannerLevel::Error, error));
                        }
                    }
                    self.view = View::Reading;
                    self.show(context);
                } else {
                    self.pending_save = Some(text);
                }
            }
            slot if slot.starts_with("save.") => match &mut self.story {
                Some(story) => {
                    match story.restore(&text) {
                        Ok(()) => {
                            self.notice = None;
                            self.menu_note = None;
                            self.view = View::Reading;
                        }
                        Err(error) => self.notice = Some((BannerLevel::Error, error)),
                    }
                    self.show(context);
                }
                None => {
                    self.pending_save = Some(text);
                    self.open_demo(context);
                }
            },
            _ => {}
        }
    }

    fn on_save(&mut self, context: &mut Context, key: &str, result: StoreResult) {
        match result {
            StoreResult::Saved { .. } => {
                if let Some(slot) = key.strip_prefix("save.").and_then(|slot| {
                    if slot == "auto" {
                        None
                    } else {
                        slot.parse::<usize>().ok()
                    }
                }) {
                    self.menu_note = Some(format!("Saved to slot {slot}."));
                    if self.view == View::Menu {
                        self.show(context);
                    }
                }
            }
            StoreResult::Denied(error) if key.starts_with("save.") => {
                self.notice = Some((
                    BannerLevel::Error,
                    format!("the save was refused: {}", describe(&error)),
                ));
                self.show(context);
            }
            _ => {}
        }
    }

    fn on_background(&mut self, context: &mut Context) {
        self.autosave(context);
    }

    fn on_suspend(&mut self, context: &mut Context) {
        self.autosave(context);
    }

    fn on_foreground(&mut self, context: &mut Context) {
        self.show(context);
    }
}

/// A store error as a sentence the reader can act on.
fn describe(error: &StoreError) -> String {
    error.to_string()
}

fn main() -> ExitCode {
    match kobo_sdk::run("oink", App::default()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("oink: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
