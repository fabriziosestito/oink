//! oink for Kobo: a Cobalt application that plays gamebook bundles.
//!
//! A bundle arrives as one `.oink` file on the application's shelf, or as the
//! demo built into this binary. The app decodes it, starts the engine, and
//! draws the scene. The runtime owns the panel, the input, and the files, so
//! nothing here opens a path or a socket.

mod dice_art;
mod dice_faces;
mod extension;
mod pages;
mod story;
mod view;

use std::process::ExitCode;

use kobo_sdk::prelude::*;
use kobo_sdk::{
    action_id, BannerLevel, Context, PictureHandle, ShelfDownload, ShelfProgress, StoreError,
    StoreResult, TilePicture,
};
use oink_bundle::Archive;
use serde::{Deserialize, Serialize};

use story::Story;

/// The name the library shows for the built-in demo.
pub const DEMO_LABEL: &str = "The High Pass";
/// How many save slots the menu offers.
pub const SLOTS: usize = 3;
/// The demo bundle, packed by `make kobo-demo`.
const DEMO: &str = include_str!("../assets/high-pass.oink");
/// The shelf name that means "the demo".
const DEMO_SOURCE: &str = "demo";
/// The store key of the autosave.
const AUTO: &str = "save.auto";
/// The version of the save record this build writes and reads.
const SAVE_VERSION: u32 = 1;

/// One save: an engine snapshot and the bundle that wrote it.
///
/// A snapshot only restores into the story and rulebook that wrote it, so the
/// bundle source travels with it in the same store value. One record per key
/// means a save can never reach another bundle, even when the reader opens a
/// different one between the write and the read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveRecord {
    version: u32,
    source: String,
    /// The fingerprint of the story and rulebook that wrote the snapshot.
    fingerprint: u64,
    snapshot: String,
}

impl SaveRecord {
    /// A record of the current format.
    pub fn new(source: impl Into<String>, fingerprint: u64, snapshot: impl Into<String>) -> Self {
        Self {
            version: SAVE_VERSION,
            source: source.into(),
            fingerprint,
            snapshot: snapshot.into(),
        }
    }

    /// The record as one store value.
    pub fn encode(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|error| format!("the save does not write: {error}"))
    }

    /// Read a record back, with the format version checked.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes).map_err(|_| "the save is not text".to_owned())?;
        let record: Self = serde_json::from_str(text)
            .map_err(|error| format!("the save is not valid: {error}"))?;
        if record.version != SAVE_VERSION {
            return Err(format!(
                "the save has version {} and this player reads {SAVE_VERSION}",
                record.version
            ));
        }
        if record.source.is_empty() {
            return Err("the save names no bundle".to_owned());
        }
        Ok(record)
    }
}

/// The screen the application is showing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Library,
    Loading,
    Reading,
    Panel(Panel),
    /// A page that an extension draws, by its name in the `ui` block.
    Page(String),
    /// The list of fixed pages.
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
}

/// The largest height from `low` to `high` that `fits`, by halving, or
/// `None` when even `low` does not fit.
fn tallest_fitting(mut low: u16, mut high: u16, fits: impl Fn(u16) -> bool) -> Option<u16> {
    if !fits(low) {
        return None;
    }
    while high > low + 1 {
        let middle = (low + high) / 2;
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(low)
}

const MIN_MAP_MM: u16 = 20;

const MIN_MARK_RADIUS: f32 = 10.0;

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
    /// A save that arrived before its bundle finished loading.
    pub pending_save: Option<SaveRecord>,
    pub notice: Option<(BannerLevel, String)>,
    pub menu_note: Option<String>,
    pub panel: Panel,
    pub panel_page: usize,
    /// Decoded scene pictures, by archive path.
    pub pictures: std::collections::BTreeMap<String, TilePicture>,
    /// The dice pictures of the check on show.
    pub dice_pages: Vec<TilePicture>,
    /// The page of the dice overlay on show.
    pub dice_page: usize,
    /// Decoded item pictures, by item id.
    pub item_pictures: std::collections::BTreeMap<String, TilePicture>,
    /// The next picture handle to hand out.
    next_picture: u32,
    download: Option<ShelfDownload>,
    /// The bundle to fetch again when the reader taps Try again.
    retry: Option<String>,
    seed: Option<u64>,
    pub reading_cache: std::cell::RefCell<Option<view::ReadingCache>>,
    pub more_open: bool,
    pub map_picture: Option<MapPicture>,
    /// The extension page on show.
    pub sheet: Option<extension::Sheet>,
    pub art: extension::Art,
}

pub struct MapPicture {
    pub key: oink_ui::map::MapView,
    pub picture: TilePicture,
    pub mm: u16,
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
            dice_pages: Vec::new(),
            dice_page: 0,
            item_pictures: std::collections::BTreeMap::new(),
            next_picture: 1,
            download: None,
            retry: None,
            seed: None,
            reading_cache: std::cell::RefCell::new(None),
            more_open: false,
            map_picture: None,
            sheet: None,
            art: extension::Art::default(),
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
        // The pictures of the bundle being replaced belong to the runtime
        // until it is told to release them. Dropping the cache without that
        // call leaks every handle and uploads each picture again.
        self.release_pictures(context);
        match Story::open(archive, source, self.seed) {
            Ok(mut story) => {
                if let Some(save) = self.pending_save.take() {
                    // A save only restores into the bundle that wrote it. A
                    // save that will not restore is not a reason to refuse
                    // the story: the reader gets a notice and the opening
                    // scene.
                    if save.source == story.source && save.fingerprint == story.fingerprint {
                        if let Err(error) = story.restore(&save.snapshot) {
                            self.notice = Some((BannerLevel::Error, error));
                        }
                    } else if save.source != story.source {
                        self.notice = Some((
                            BannerLevel::Error,
                            format!(
                                "the save belongs to {} and this bundle is {}",
                                save.source, story.source
                            ),
                        ));
                    } else {
                        self.notice = Some((
                            BannerLevel::Error,
                            "the save belongs to another version of this bundle".to_owned(),
                        ));
                    }
                }
                let dice = story.dice_check().is_some();
                self.story = Some(story);
                self.view = View::Reading;
                self.retry = None;
                self.progress = None;
                // Remember this bundle and the scene it opened on as one
                // record, so a restart never picks up another bundle's save.
                self.autosave(context);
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
        self.dice_page = 0;
        self.prepare_dice(context);
        self.view = View::Dice;
        self.show(context);
    }

    /// Cobalt draws a rule around every picture in a tile grid, and only a
    /// picture block can go without one, so each page of dice is one picture.
    fn prepare_dice(&mut self, context: &mut Context) {
        if !self.dice_pages.is_empty() {
            return;
        }
        let Some(check) = self.story.as_ref().and_then(|story| story.dice_check()) else {
            return;
        };
        let Some(roll) = &check.dice else { return };
        let size = u32::try_from(context.metrics().tenth_mm(250).max(32)).unwrap_or(200);
        let dice: Vec<dice_art::RolledDie> = roll
            .dice
            .iter()
            .zip(roll.kept.iter())
            .enumerate()
            .map(|(index, (face, kept))| {
                let photo = dice_faces::bytes(roll.kind, roll.die, index, *face)
                    .and_then(|bytes| kobo_image::decode(bytes).ok())
                    .and_then(|picture| {
                        picture
                            .prepare(size, size, kobo_image::FitMode::Contain)
                            .ok()
                            .map(|fitted| (fitted.width(), fitted.height(), fitted.into_grey()))
                    });
                let (width, height, grey) = photo
                    .unwrap_or_else(|| (size, size, dice_art::die_picture(*face, roll.die, size)));
                dice_art::RolledDie {
                    width,
                    height,
                    grey,
                    kept: *kept,
                }
            })
            .collect();
        for page in dice.chunks(view::DICE_PER_PAGE) {
            let (width, height, grey) = dice_art::dice_strip(page, size);
            let handle = PictureHandle(self.next_picture);
            self.next_picture = self.next_picture.saturating_add(1);
            if let Some(picture) = context.put_picture(handle, width, height, grey) {
                self.dice_pages.push(picture);
            }
        }
    }

    /// Drop the dice pictures of the check just left.
    fn drop_dice_pages(&mut self, context: &mut Context) {
        for picture in self.dice_pages.drain(..) {
            context.drop_picture(picture.handle);
        }
    }

    /// Release every picture this application handed to the runtime.
    ///
    /// Called before another bundle opens, so the handles of the pictures the
    /// old bundle uploaded are not lost with the caches that held them.
    fn release_pictures(&mut self, context: &mut Context) {
        for (_, picture) in std::mem::take(&mut self.pictures) {
            context.drop_picture(picture.handle);
        }
        for (_, picture) in std::mem::take(&mut self.item_pictures) {
            context.drop_picture(picture.handle);
        }
        self.drop_dice_pages(context);
        if let Some(map) = self.map_picture.take() {
            context.drop_picture(map.picture.handle);
        }
        self.drop_sheet(context);
        self.art.clear();
    }

    fn drop_sheet(&mut self, context: &mut Context) {
        if let Some(mut sheet) = self.sheet.take() {
            for picture in sheet.take_pictures().into_values() {
                context.drop_picture(picture.handle);
            }
        }
    }

    /// Lay out the extension page of the current view, and hand over the
    /// pictures of the part on show. A picture that did not change stays.
    pub fn prepare_extension(&mut self, context: &mut Context) {
        let metrics = context.metrics();
        let Some(mut sheet) = self.lay_out_extension(metrics) else {
            self.drop_sheet(context);
            return;
        };
        let last = sheet.pages.len().saturating_sub(1);
        let page = match (&self.view, &mut self.story) {
            (View::Reading, Some(story)) => &mut story.page,
            _ => &mut self.panel_page,
        };
        *page = (*page).min(last);
        let page = *page;
        let mut old = self
            .sheet
            .take()
            .map(|mut sheet| sheet.take_pictures())
            .unwrap_or_default();
        for drawing in sheet.drawings(page) {
            let key = drawing.key();
            if sheet.picture(&drawing).is_some() {
                continue;
            }
            let picture = old.remove(&key).or_else(|| {
                let images = &self.story.as_ref()?.images;
                let (width, height, grey) = drawing.paint(metrics, images, &self.art);
                let handle = PictureHandle(self.next_picture);
                self.next_picture = self.next_picture.saturating_add(1);
                context.put_picture(handle, width, height, grey)
            });
            if let Some(picture) = picture {
                sheet.keep_picture(key, picture);
            }
        }
        for picture in old.into_values() {
            context.drop_picture(picture.handle);
        }
        self.sheet = Some(sheet);
    }

    fn send_to_extension(&mut self, context: &mut Context, action: &str) {
        let Some(story) = &mut self.story else { return };
        let sent = match &self.view {
            View::Page(name) => story.extension_input(name, action),
            _ => story.play_extension(action),
        };
        self.notice = sent.err().map(|error| (BannerLevel::Error, error));
        if story.dice_check().is_some() {
            self.open_dice(context);
            return;
        }
        self.show(context);
    }

    pub fn prepare_map(&mut self, context: &mut Context) {
        let Some(story) = &self.story else { return };
        let Some(map) = story.map_view() else { return };
        if self
            .map_picture
            .as_ref()
            .is_some_and(|cached| cached.key == map)
        {
            return;
        }
        if let Some(old) = self.map_picture.take() {
            context.drop_picture(old.picture.handle);
        }
        let Some(bytes) = map.image.as_ref().and_then(|name| story.images.get(name)) else {
            return;
        };
        let Ok(source) = kobo_image::decode(bytes) else {
            return;
        };
        let metrics = context.metrics();
        let ceiling = u32::try_from(metrics.content_width()).unwrap_or(1).max(1);
        let tall_at = |mm: u16| {
            u32::try_from(metrics.tenth_mm(i32::from(mm) * 10))
                .unwrap_or(1)
                .max(1)
        };
        let fits = |mm: u16| {
            let tall = tall_at(mm);
            let wide = source.width().saturating_mul(tall) / source.height().max(1);
            let (wide, tall) = if wide > ceiling {
                (
                    ceiling,
                    source.height().saturating_mul(ceiling) / source.width().max(1),
                )
            } else {
                (wide, tall)
            };
            let stand_in = TilePicture::new(PictureHandle(0), wide.max(1), tall.max(1));
            view::map_builder(&map, Some((stand_in, mm)))
                .build()
                .validate(&metrics)
                .is_empty()
        };
        let screen_mm = u16::try_from(metrics.height * 254 / metrics.pixels_per_inch / 10)
            .unwrap_or(MIN_MAP_MM);
        let Some(low) = tallest_fitting(MIN_MAP_MM, screen_mm, fits) else {
            return;
        };
        let Ok(fitted) =
            source.prepare(ceiling, tall_at(low), kobo_image::FitMode::ContainEnlarging)
        else {
            return;
        };
        let (width, height) = (fitted.width(), fitted.height());
        let mm =
            u16::try_from((i64::from(height) * 254 / i64::from(metrics.pixels_per_inch) + 9) / 10)
                .unwrap_or(low)
                .min(low);
        let mut grey = fitted.into_grey();
        oink_ui::map::draw_marks(width, height, MIN_MARK_RADIUS, &map, |x, y, value| {
            grey[(y * width + x) as usize] = value;
        });
        let handle = PictureHandle(self.next_picture);
        self.next_picture = self.next_picture.saturating_add(1);
        if let Some(picture) = context.put_picture(handle, width, height, grey) {
            self.map_picture = Some(MapPicture {
                key: map,
                picture,
                mm,
            });
        }
    }

    /// Leave the shown check, and close the overlay when none is left.
    fn next_dice(&mut self, context: &mut Context) {
        let more = self
            .story
            .as_mut()
            .map(|story| story.next_dice())
            .unwrap_or(false);
        self.drop_dice_pages(context);
        if more {
            self.dice_page = 0;
            self.prepare_dice(context);
            self.show(context);
        } else {
            self.view = View::Reading;
            self.show(context);
        }
    }

    fn turn(&mut self, context: &mut Context, forward: bool) {
        let pages = self
            .story
            .as_ref()
            .map_or(1, |story| self.pages_of(context, story));
        if let Some(story) = &mut self.story {
            story.turn(forward, pages);
        }
        self.show(context);
    }

    /// The page count of the current screen.
    fn pages_of(&self, context: &Context, story: &Story) -> usize {
        if story.ended() {
            return view::ending_pages(context.metrics(), story).len().max(1);
        }
        if let Some(sheet) = &self.sheet {
            return sheet.pages.len().max(1);
        }
        if let View::Panel(panel) = self.view {
            if panel == Panel::Inventory {
                return view::inventory_pages(context, story).len().max(1);
            }
            let blocks = view::panel_blocks(story, panel);
            return pages::paginate(context.metrics(), &blocks, true, 0, 0)
                .len()
                .max(1);
        }
        view::reading_pages(self, context, story).len().max(1)
    }

    /// Open one item of the inventory.
    fn open_item(&mut self, context: &mut Context, id: &str) {
        self.notice = None;
        self.view = View::Item(id.to_owned());
        self.show(context);
    }

    /// Open a page by its name in the `ui` block.
    fn open_page(&mut self, context: &mut Context, name: &str) {
        let Some(story) = &mut self.story else { return };
        if story.ui.pages.extension(name).is_some() {
            story.page_notes.clear();
            self.notice = None;
            self.panel_page = 0;
            self.view = View::Page(name.to_owned());
            self.show(context);
        } else if let Some(panel) = Panel::from_name(name) {
            self.open_panel(context, panel);
        }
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
            View::Panel(_) | View::Page(_) | View::Menu => {
                self.notice = None;
                self.view = View::Reading;
                self.show(context);
            }
            View::Loading => {
                // A download the reader left is not wanted any more. Its next
                // shelf answer must not open the bundle and write an autosave
                // over the selection the reader makes instead.
                self.download = None;
                self.pending_save = None;
                self.retry = None;
                self.progress = None;
                self.view = View::Library;
                context.shelf().list();
                self.show(context);
            }
        }
    }

    // ---- save and load ----------------------------------------------------

    fn save_slot(&mut self, context: &mut Context, slot: usize) {
        let Some(story) = &self.story else { return };
        let record = match story.snapshot() {
            Ok(snapshot) => SaveRecord::new(story.source.clone(), story.fingerprint, snapshot),
            Err(error) => {
                self.notice = Some((BannerLevel::Error, error));
                self.show(context);
                return;
            }
        };
        match record.encode() {
            Ok(text) => context.store().save(slot_key(slot), text),
            Err(error) => {
                self.notice = Some((BannerLevel::Error, error));
                self.show(context);
            }
        }
    }

    fn autosave(&mut self, context: &mut Context) {
        let Some(story) = &self.story else { return };
        let Ok(snapshot) = story.snapshot() else {
            return;
        };
        let record = SaveRecord::new(story.source.clone(), story.fingerprint, snapshot);
        if let Ok(text) = record.encode() {
            context.store().save(AUTO, text);
        }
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
        // The library comes from the shelf, and the autosave names the last
        // bundle. Both answers arrive as events, so the first screen is drawn
        // before either is known.
        context.shelf().list();
        context.store().load(AUTO);
        story::load_mark_font();
        self.show(context);
    }

    fn on_action(&mut self, context: &mut Context, action: ActionId) {
        let more_was_open = std::mem::take(&mut self.more_open);
        if action == action_id("more") {
            self.more_open = !more_was_open;
            self.show(context);
            return;
        }
        if action == ActionId::BACK && more_was_open {
            self.show(context);
            return;
        }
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
            // A bundle the reader picks replaces any save still waiting for
            // its own bundle.
            self.pending_save = None;
            self.open_demo(context);
            return;
        }
        if let Some(index) = index_in(action, "open.", self.library.len()) {
            let name = self.library[index].0.clone();
            self.pending_save = None;
            self.open_shelf(context, &name);
            return;
        }
        let part = self.sheet.as_ref().and_then(|sheet| {
            let name = |offered: &&String| action == action_id(&extension::action_name(offered));
            sheet.actions.iter().find(name).cloned()
        });
        if let Some(part) = part {
            self.send_to_extension(context, &part);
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
        if action == action_id("dice-page-next") {
            self.dice_page += 1;
            self.show(context);
            return;
        }
        if action == action_id("dice-page-back") {
            self.dice_page = self.dice_page.saturating_sub(1);
            self.show(context);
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
        let names = self.story.as_ref().map(Story::page_names);
        for name in names.unwrap_or_default() {
            if action == action_id(&format!("panel.{name}")) {
                self.open_page(context, &name);
                return;
            }
        }
        if action == action_id(extension::PLAIN_PAGE) {
            if let View::Page(name) = &self.view {
                if let Some(panel) = Panel::from_name(name) {
                    self.open_panel(context, panel);
                }
            }
            return;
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
        match key {
            AUTO => match SaveRecord::decode(&bytes) {
                Ok(record) => {
                    // The record names its bundle, so the snapshot and the
                    // story it restores always belong together.
                    self.pending_save = Some(record.clone());
                    if record.source == DEMO_SOURCE {
                        self.open_demo(context);
                    } else {
                        self.open_shelf(context, &record.source);
                    }
                }
                Err(error) => {
                    self.notice = Some((
                        BannerLevel::Error,
                        format!("the autosave does not load: {error}"),
                    ));
                    self.show(context);
                }
            },
            slot if slot.starts_with("save.") => match SaveRecord::decode(&bytes) {
                Ok(record) => match &mut self.story {
                    Some(story) if story.source == record.source => {
                        if record.fingerprint != story.fingerprint {
                            self.notice = Some((
                                BannerLevel::Error,
                                "the save belongs to another version of this bundle".to_owned(),
                            ));
                        } else {
                            match story.restore(&record.snapshot) {
                                Ok(()) => {
                                    self.notice = None;
                                    self.menu_note = None;
                                    self.view = View::Reading;
                                }
                                Err(error) => self.notice = Some((BannerLevel::Error, error)),
                            }
                        }
                        self.show(context);
                    }
                    // The slot belongs to another bundle: open that bundle
                    // and let the matching source restore the snapshot.
                    _ => {
                        self.pending_save = Some(record.clone());
                        if record.source == DEMO_SOURCE {
                            self.open_demo(context);
                        } else {
                            self.open_shelf(context, &record.source);
                        }
                    }
                },
                Err(error) => {
                    self.notice =
                        Some((BannerLevel::Error, format!("{key} does not load: {error}")));
                    self.view = View::Menu;
                    self.show(context);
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

/// Counts the memory, so a script of a game cannot take all of it.
#[global_allocator]
static MEMORY: oink_core::memory::Counted = oink_core::memory::Counted;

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
