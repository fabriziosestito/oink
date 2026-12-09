//! oink for 3DS: gamebook bundles in book mode on the Nintendo 3DS.
//!
//! The player reads one `.oink` archive from its romfs (the demo, packed by
//! `make 3ds-demo`), builds the engine through `oink-bundle`, and plays the
//! story. The reading page shows the prose and the descriptions; the touch
//! page shows the story choices, the paging entries, and the picture entry.
//! The shoulder buttons cycle the views: the scene, then the menus (their
//! real panels arrive in M2).
//!
//! The console reads correctly held with the hinge on the right, like a book
//! with the spine on the right: the reading page (top screen) sits on the
//! right, the touch page on the left. The 3DS framebuffer is natively
//! portrait (240 wide, 400 tall on the top screen), and the LCD scans it
//! sideways for the standard landscape hold, so the framebuffer coordinates
//! ARE the book coordinates: no view rotation is applied, and the scenes
//! match the framebuffer sizes. Text drawn along the framebuffer x axis
//! reads horizontally in book view, along the short side as the layout
//! requires. The touch mapping follows the same hold: native tap
//! coordinates are 320x240, and book x = 240 - ty, book y = tx.
//!
//! Two debug stages of the M0 spike remain behind cargo features:
//! - `spike0`: services only, a ctru console on the top screen.
//! - `spike1`: citro2d frames with rectangles, no text.

#![allow(dead_code)] // temporary: the staged spike leaves items unused

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::CString;
use std::sync::mpsc;

use ctru::prelude::*;

mod c2d;
mod dice;
mod images;
mod saves;
mod story;
use c2d::*;
use story::Story;

extern "C" {
    // libctru: unlocks the 804 MHz CPU and the L2 cache on New models, and
    // does nothing on the old ones.
    fn osSetSpeedupEnable(enable: bool);
    // libctru: milliseconds since boot, the clock of the splash hold.
    fn osGetTime() -> u64;
}

/// The game the player has open: where the archive lives and the key of its
/// save directory.
#[derive(Clone)]
struct GameRef {
    path: String,
    save_key: String,
}

// The Gray4 paper of the other players, as 32-bit RGBA.
const PAPER: u32 = color32(0xEA, 0xE8, 0xE1, 0xFF);
const INK: u32 = color32(0x2E, 0x2B, 0x27, 0xFF);
const BODY: u32 = color32(0x4A, 0x46, 0x41, 0xFF);
const BAR: u32 = color32(0xB7, 0xB4, 0xAD, 0xFF);
const BUTTON: u32 = color32(0xD6, 0xD3, 0xCD, 0xFF);
const BUTTON_TAP: u32 = color32(0x8F, 0x8C, 0x85, 0xFF);

// The page metrics, in framebuffer (book) coordinates. The system font at
// scale 0.5 draws 15 px lines, so the prose area holds 22 lines under the
// bar.
const SCALE: f32 = 0.5;
const SCALE_TITLE: f32 = 0.6;
const SCALE_HINT: f32 = 0.4;
const LINE_H: f32 = 15.0;
const BAR_H: f32 = 28.0;
const PROSE_TOP: f32 = 40.0;
const PROSE_MAX_W: f32 = 216.0;
const LINES_PER_PAGE: usize = 22;

// The touch page rows: up to seven fit over the bottom bar.
const ROW_H: f32 = 40.0;
const ROW_X0: f32 = 16.0;
const ROW_X1: f32 = 224.0;
const CHOICES_PER_PAGE: usize = 4;

// The touch debounce. The resistive panel drops samples while the stylus
// stays down and bounces at the lift, and without this pair every dropout
// would read as a fresh press and fire the row twice.
/// The quiet frames that make a release real: a new press counts only
/// after them, so a dropped sample mid-press is noise, and the debounced
/// release closes the edge again for the same span.
const RELEASE_FRAMES: u32 = 2;
/// The frames the press edge stays closed after an action fires, while
/// the panel settles under the stylus that just landed.
const FIRE_COOLDOWN: u32 = 6;

/// The views the shoulder buttons cycle: the scene first, then the menus
/// and the library.
const VIEWS: [&str; 7] = [
    "Text",
    "Sheet",
    "Map",
    "Inventory",
    "Log",
    "Saves",
    "Library",
];

/// The touch entries, by action.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    PageForward,
    PageBack,
    Choose(usize),
    ShowImage,
    BackToText,
    MoreChoices,
    LessChoices,
    CloseMenu,
    Restart,
    OpenItem(usize),
    ItemBack,
    ShowItemImage,
    BackToItemDetail,
    MoreItems,
    LessItems,
    NextDice,
    OpenGame(usize),
    SaveSlot(usize),
    LoadSlot(usize),
}

/// The text helpers: one buffer for the drawn text, one scratch buffer for
/// the width measures, and the widths seen so far, keyed by string.
struct Rig {
    buf: C2D_TextBuf,
    measure: C2D_TextBuf,
    /// The width of every measured string, at scale 1. citro2d measures a
    /// string with one glyph-parse walk, the console CPU is slow, and
    /// prose repeats words heavily, so each unique string parses once per
    /// session: a scene wrap costs one walk per word never seen before,
    /// and the scenes after the first are almost all cache hits.
    /// citro2d multiplies the walk's result by the scale at the end
    /// (`C2D_TextGetDimensions`), so the cached value times the scale is
    /// the same number it returns.
    widths: RefCell<BTreeMap<String, f32>>,
    /// The advance of one space at scale 1, measured once. Negative until
    /// the first wrap.
    space: Cell<f32>,
}

impl Rig {
    unsafe fn new() -> Self {
        Self {
            buf: C2D_TextBufNew(16384),
            measure: C2D_TextBufNew(512),
            widths: RefCell::new(BTreeMap::new()),
            space: Cell::new(-1.0),
        }
    }

    unsafe fn parse(&self, s: &str) -> C2D_Text {
        let c = CString::new(s).unwrap();
        let mut text: C2D_Text = std::mem::zeroed();
        C2D_TextFontParse(&mut text, std::ptr::null_mut(), self.buf, c.as_ptr());
        C2D_TextOptimize(&text);
        text
    }

    /// The width of one text at a scale, through the cache.
    unsafe fn width(&self, s: &str, scale: f32) -> f32 {
        if let Some(width) = self.widths.borrow().get(s) {
            return width * scale;
        }
        let width = self.measure(s);
        self.widths.borrow_mut().insert(s.to_owned(), width);
        width * scale
    }

    /// The width of one text at scale 1, straight from citro2d.
    unsafe fn measure(&self, s: &str) -> f32 {
        C2D_TextBufClear(self.measure);
        let c = CString::new(s).unwrap();
        let mut text: C2D_Text = std::mem::zeroed();
        C2D_TextFontParse(&mut text, std::ptr::null_mut(), self.measure, c.as_ptr());
        let mut width = 0.0;
        C2D_TextGetDimensions(&text, 1.0, 1.0, &mut width, std::ptr::null_mut());
        width
    }

    /// The advance of one space at scale 1. citro2d's parse drops leading
    /// whitespace glyphs, so a lone space measures zero. The probe
    /// measures "n n" against two "n" instead, once per session.
    unsafe fn space_advance(&self) -> f32 {
        if self.space.get() < 0.0 {
            let n = self.measure("n");
            let both = self.measure("n n");
            self.space.set((both - 2.0 * n).max(0.0));
        }
        self.space.get()
    }

    unsafe fn clear(&self) {
        C2D_TextBufClear(self.buf);
    }
}

/// Greedy word wrap at the real font metrics, over the cached widths: a
/// paragraph costs one cache lookup per word, and the widths accumulate,
/// so a scene re-wraps in the time its new words take to parse. Explicit
/// newlines stay, and a single word wider than the page goes on its own
/// line whole.
unsafe fn wrap(rig: &Rig, text: &str, scale: f32, max_w: f32) -> Vec<String> {
    let space = rig.space_advance() * scale;
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut line_w = 0.0f32;
        for word in paragraph.split_whitespace() {
            let word_w = rig.width(word, scale);
            if !line.is_empty() && line_w + space + word_w > max_w {
                lines.push(std::mem::take(&mut line));
                line_w = 0.0;
            }
            if line.is_empty() {
                line.push_str(word);
                line_w = word_w;
                if word_w > max_w {
                    lines.push(std::mem::take(&mut line));
                    line_w = 0.0;
                }
            } else {
                line.push(' ');
                line.push_str(word);
                line_w += space + word_w;
            }
        }
        lines.push(line);
    }
    lines
}

fn main() {
    let apt = Apt::new().unwrap();
    let mut hid = Hid::new().unwrap();
    let gfx = Gfx::new().unwrap();

    // Rust panics show through the error applet instead of a bare abort.
    ctru::set_panic_hook(true);

    #[cfg(feature = "spike0")]
    spike0(&apt, &mut hid, &gfx);
    #[cfg(all(feature = "spike1", not(feature = "spike0")))]
    spike1(&apt, &mut hid, &gfx);
    #[cfg(not(any(feature = "spike0", feature = "spike1")))]
    unsafe {
        play(&apt, &mut hid, &gfx);
    }
}

/// Stage 0: services and link only. No citro2d call anywhere.
#[cfg(feature = "spike0")]
fn spike0(apt: &Apt, hid: &mut Hid, gfx: &Gfx) {
    let _console = Console::new(gfx.top_screen.borrow_mut());
    println!("oink spike stage 0: services and link OK");
    println!("std, ctru, and the loader work if you read this.");
    println!("Press START to exit.");
    while apt.main_loop() {
        gfx.wait_for_vblank();
        hid.scan_input();
        if hid.keys_down().contains(KeyPad::START) {
            break;
        }
    }
}

/// Stage 1: the citro2d frame path with rectangles only, no text.
#[cfg(all(feature = "spike1", not(feature = "spike0")))]
fn spike1(apt: &Apt, hid: &mut Hid, gfx: &Gfx) {
    unsafe {
        assert!(C3D_Init(C3D_DEFAULT_CMDBUF_SIZE), "C3D_Init failed");
        assert!(C2D_Init(4096), "C2D_Init failed");
        C2D_Prepare();

        let top = C2D_CreateScreenTarget(GFX_TOP, GFX_LEFT);
        let bottom = C2D_CreateScreenTarget(GFX_BOTTOM, GFX_LEFT);
        assert!(!top.is_null() && !bottom.is_null(), "screen targets failed");

        while apt.main_loop() {
            hid.scan_input();
            let exit = hid.keys_down().contains(KeyPad::START);

            C3D_FrameBegin(C3D_FRAME_SYNCDRAW);
            C2D_TargetClear(top, PAPER);
            C2D_TargetClear(bottom, PAPER);

            scene_begin(top, 240, 400);
            C2D_ViewReset();
            rect_solid(0.0, 0.0, 0.5, 240.0, 28.0, BAR);
            rect_solid(16.0, 150.0, 0.5, 208.0, 100.0, BUTTON);

            scene_begin(bottom, 240, 320);
            C2D_ViewReset();
            rect_solid(0.0, 0.0, 0.5, 240.0, 28.0, BAR);

            C3D_FrameEnd(0);

            gfx.wait_for_vblank();
            if exit {
                break;
            }
        }
    }
}

/// The decoded pixels of one PNG, reported by the decode thread.
type Decoded = Result<(Vec<u8>, u32, u32), String>;

/// The splash: the mascot with "powered by oink" on the reading page, and
/// a blank touch page. Drawn once, before the story loads: the LCD keeps
/// the frame until the first page replaces it, so the load happens behind
/// the logo. The logo comes from the romfs (`make 3ds-logo`) and the
/// CALLER owns it: citro2d bakes the quad into the command buffer here,
/// but the GPU reads the texture pixels only when it runs the frame,
/// after `C3D_FrameEnd` — so the Image must outlive this function, or its
/// drop frees the texture under the pending draw.
unsafe fn splash(
    rig: &Rig,
    top: C3D_RenderTarget,
    bottom: C3D_RenderTarget,
    logo: Option<&images::Image>,
) {
    C3D_FrameBegin(C3D_FRAME_SYNCDRAW);
    C2D_TargetClear(top, PAPER);
    C2D_TargetClear(bottom, PAPER);
    scene_begin(top, 240, 400);
    C2D_ViewReset();
    if let Some(image) = logo {
        let w = image.subtex.width as f32;
        let h = image.subtex.height as f32;
        let scale = (216.0 / w).min(280.0 / h).min(1.0);
        draw_image_at(
            C2D_Image {
                tex: image.tex,
                subtex: &image.subtex,
            },
            (240.0 - w * scale) / 2.0,
            (400.0 - h * scale) / 2.0 - 20.0,
            0.6,
            scale,
            scale,
        );
    }
    let caption = rig.parse("powered by oink");
    C2D_DrawText(
        &caption,
        C2D_WITH_COLOR | C2D_ALIGN_CENTER,
        120.0,
        330.0,
        0.6,
        SCALE,
        SCALE,
        INK,
    );
    C3D_FrameEnd(0);
}

/// The player. The loop renders only when the state changes: one render per
/// interaction, like on e-ink.
unsafe fn play(apt: &Apt, hid: &mut Hid, gfx: &Gfx) {
    // The 804 MHz speedup runs before anything heavy: it does nothing on
    // the old models and roughly doubles the pace of the load on the new
    // ones.
    osSetSpeedupEnable(true);
    assert!(C3D_Init(C3D_DEFAULT_CMDBUF_SIZE), "C3D_Init failed");
    assert!(C2D_Init(4096), "C2D_Init failed");
    C2D_Prepare();

    let top = C2D_CreateScreenTarget(GFX_TOP, GFX_LEFT);
    let bottom = C2D_CreateScreenTarget(GFX_BOTTOM, GFX_LEFT);
    assert!(!top.is_null() && !bottom.is_null(), "screen targets failed");

    let _romfs = ctru::services::romfs::RomFS::new().expect("the romfs does not mount");
    let rig = Rig::new();

    // The splash goes up before the load, and the load happens behind it:
    // the LCD keeps the frame until the first page of the story replaces
    // it. The clock starts here, so the three seconds cover the load
    // itself. The logo lives for the whole session, like the dice faces
    // and the scene art: the GPU reads its pixels after the frame ends.
    let splash_logo = images::load_t3x_art("romfs:/logo.t3x");
    splash(&rig, top, bottom, splash_logo.as_ref());
    let splash_start = osGetTime();

    // The state: one open story, or the error that stopped it. `view` is 0
    // for the scene and 1 to 6 for the menus and the library; `scene_image`
    // swaps the reading page between the prose and the scene picture.
    let opened = open_demo(&GameRef {
        path: String::from("romfs:/high-pass.oink"),
        save_key: String::from("demo"),
    });
    while osGetTime().saturating_sub(splash_start) < 3000 {
        gfx.wait_for_vblank();
    }
    let mut load_error: Option<String> = opened.as_ref().err().cloned();
    let mut story: Option<Story> = opened.ok();
    let mut current = GameRef {
        path: String::from("romfs:/high-pass.oink"),
        save_key: String::from("demo"),
    };
    let mut view = 0usize;
    let mut scene_image = false;
    let mut page = 0usize;
    let mut pages;
    let mut choice_page = 0usize;
    let mut item_page = 0usize;
    let mut selected_item: Option<String> = None;
    let mut item_image = false;
    let mut picture_cache = images::Cache::new();
    let mut dice_faces = dice::Faces::new();
    // The picture decoding on its own thread: one name at a time, with the
    // channel reporting the decoded pixels back to the loop.
    let mut pending: Option<(String, mpsc::Receiver<Decoded>)> = None;
    // The library entries, rebuilt when the library view lays out: the
    // display name, the archive path, and the save key.
    let mut library: Vec<(String, String, String)> = Vec::new();
    // The wrapped scene, cached until the story changes: the shoulder
    // cycling returns to the scene without re-wrapping the prose.
    let mut scene_lines: Option<Vec<(String, bool)>> = None;
    // The last save or load failure, shown in the saves panel.
    let mut saves_error: Option<String> = None;
    let mut current_lines: Vec<(String, bool)> = Vec::new();
    let mut was_touching = false;
    // The frames since the last touch sample, and the cooldown that
    // closes the press edge. The resistive panel drops stray samples
    // while the stylus stays down and bounces at the lift: the quiet
    // count turns both into noise, so one tap fires one action.
    let mut quiet_frames: u32 = RELEASE_FRAMES;
    let mut touch_cooldown = 0u32;
    let mut dirty = true;

    // Wraps the lines of the current view and counts the pages. The scene
    // view shows the prose blocks, or the load error; a menu view shows its
    // panel. Runs after every story change and every view switch.
    macro_rules! relayout {
        () => {
            current_lines.clear();
            if view == 0 {
                if let Some(cached) = scene_lines.as_ref() {
                    current_lines.clone_from(cached);
                } else {
                    if let Some(story) = story.as_ref() {
                        for (i, block) in story.blocks.iter().enumerate() {
                            if i > 0 {
                                current_lines.push((String::new(), false));
                            }
                            for line in wrap(&rig, block, SCALE, PROSE_MAX_W) {
                                current_lines.push((line, false));
                            }
                        }
                    } else if let Some(error) = load_error.as_ref() {
                        for line in wrap(&rig, error, SCALE, PROSE_MAX_W) {
                            current_lines.push((line, false));
                        }
                    }
                    scene_lines = Some(current_lines.clone());
                }
            } else if let Some(story) = story.as_ref() {
                let panel: Vec<(String, bool)> = match view {
                    1 => story
                        .sheet_lines()
                        .into_iter()
                        .map(|line| (line.text, line.heading))
                        .collect(),
                    2 => story
                        .map_lines()
                        .into_iter()
                        .map(|line| (line.text, line.heading))
                        .collect(),
                    4 => story
                        .log_lines()
                        .into_iter()
                        .map(|line| (line.text, line.heading))
                        .collect(),
                    // The saves panel: what each slot and the autosave hold,
                    // and the last save or load error, so a failure on the
                    // card never hides behind a silent row.
                    5 => {
                        let mut lines = Vec::new();
                        if let Some(error) = saves_error.as_ref() {
                            lines.push((format!("Error: {error}"), true));
                            lines.push((String::new(), false));
                        }
                        for slot in 0..saves::SLOTS {
                            let label =
                                saves::slot_info(&saves::slot_path(&current.save_key, slot))
                                    .unwrap_or_else(|| String::from("empty"));
                            lines.push((format!("Slot {}: {}", slot + 1, label), true));
                        }
                        let auto = saves::slot_info(&saves::autosave_path(&current.save_key))
                            .unwrap_or_else(|| String::from("empty"));
                        lines.push((String::new(), false));
                        lines.push((format!("Autosave: {auto}"), true));
                        lines
                    }
                    // The library: the demo plus the game archives on the
                    // SD card, with the open game marked.
                    6 => {
                        library.clear();
                        let demo_label = story.title.clone();
                        library.push((
                            demo_label,
                            String::from("romfs:/high-pass.oink"),
                            String::from("demo"),
                        ));
                        if let Ok(entries) = std::fs::read_dir("sdmc:/3ds/oink") {
                            let mut names: Vec<String> = entries
                                .flatten()
                                .filter_map(|entry| entry.file_name().into_string().ok())
                                .filter(|name| name.ends_with(".oink"))
                                .collect();
                            names.sort();
                            for name in names {
                                let stem = name.trim_end_matches(".oink").to_owned();
                                library.push((
                                    stem.clone(),
                                    format!("sdmc:/3ds/oink/{name}"),
                                    stem,
                                ));
                            }
                        }
                        for (label, _, key) in &library {
                            let mark = if *key == current.save_key { "* " } else { "  " };
                            current_lines.push((format!("{mark}{label}"), true));
                        }
                        if library.len() <= 1 {
                            current_lines.push((String::from("Nessun archivio su SD."), false));
                        }
                        Vec::new()
                    }
                    _ => match &selected_item {
                        // The item page: name, description, weight, tags,
                        // and count, from the rulebook and the character.
                        Some(id) => {
                            let mut lines: Vec<(String, bool)> = Vec::new();
                            if let Some(detail) = story.item_detail(id) {
                                lines.push((detail.name.clone(), true));
                                lines.push((String::new(), false));
                                if let Some(text) = &detail.description {
                                    lines.push((text.clone(), false));
                                    lines.push((String::new(), false));
                                }
                                lines.push((format!("Weight: {}", detail.weight), false));
                                if !detail.tags.is_empty() {
                                    lines.push((format!("Tag: {}", detail.tags.join(", ")), false));
                                }
                                if detail.consumable {
                                    lines.push(("Consumable".to_owned(), false));
                                }
                                if detail.count > 1 {
                                    lines.push((format!("Count: x{}", detail.count), false));
                                }
                            }
                            lines
                        }
                        None => story
                            .inventory_lines()
                            .into_iter()
                            .map(|line| (line.text, line.heading))
                            .collect(),
                    },
                };
                for (text, heading) in panel {
                    for wrapped in wrap(&rig, &text, SCALE, PROSE_MAX_W) {
                        current_lines.push((wrapped, heading));
                    }
                }
            }
            pages = current_lines.len().div_ceil(LINES_PER_PAGE).max(1);
            page = page.min(pages - 1);
        };
    }
    relayout!();

    while apt.main_loop() {
        hid.scan_input();
        let keys = hid.keys_down();
        if keys.contains(KeyPad::START) {
            break;
        }

        // The shoulder buttons cycle the views. hidKeysDown is the press
        // edge, so one press steps once. ZL and ZR join on New models.
        let cycle = if keys.contains(KeyPad::R) || keys.contains(KeyPad::ZR) {
            1usize
        } else if keys.contains(KeyPad::L) || keys.contains(KeyPad::ZL) {
            4usize
        } else {
            0usize
        };
        if cycle != 0 {
            view = (view + cycle) % VIEWS.len();
            if view != 0 {
                scene_image = false;
            }
            if view != 3 {
                selected_item = None;
                item_image = false;
                item_page = 0;
            }
            page = 0;
            dirty = true;
            relayout!();
        }

        // Native tap coordinates are 320x240, with (0, 0) meaning no touch.
        // In the hinge-right hold, native +x points down the page and native
        // +y points left, so book x = 240 - ty, book y = tx.
        let (tx, ty) = hid.touch_position();
        let touch: Option<(f32, f32)> = if tx == 0 && ty == 0 {
            None
        } else {
            Some((240.0 - ty as f32, tx as f32))
        };
        // The tap fires on the press edge only: a held stylus must not
        // repeat the action at 60 Hz, and after a choice the rebuilt rows
        // would put another choice under the same finger. The resistive
        // panel also drops stray samples while the stylus stays down and
        // bounces at the lift, and a dropped sample must not read as a
        // new press: a press counts only after the panel stayed quiet for
        // RELEASE_FRAMES, and the debounced release closes the edge for
        // the same span, so the page neither refires nor redraws on the
        // noise.
        let touching = touch.is_some();
        let touch_started =
            touching && !was_touching && touch_cooldown == 0 && quiet_frames >= RELEASE_FRAMES;
        if touching {
            quiet_frames = 0;
            if !was_touching {
                was_touching = true;
                dirty = true; // the row highlight draws at the press
            }
        } else {
            quiet_frames = quiet_frames.saturating_add(1);
            if was_touching && quiet_frames >= RELEASE_FRAMES {
                was_touching = false;
                touch_cooldown = touch_cooldown.max(RELEASE_FRAMES);
                dirty = true; // ...and clears at the debounced release
            }
        }
        if touch_cooldown > 0 {
            touch_cooldown = touch_cooldown.saturating_sub(1);
        }

        // The decode thread reports back: upload the picture and show it.
        let mut finished: Option<Decoded> = None;
        if let Some((_, receiver)) = pending.as_ref() {
            match receiver.try_recv() {
                Ok(result) => finished = Some(result),
                Err(mpsc::TryRecvError::Disconnected) => {
                    finished = Some(Err(String::from("the decode thread died")))
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(result) = finished {
            if let Some((name, _)) = pending.take() {
                if let Ok((pixels, w, h)) = result {
                    if let Ok(image) = unsafe { images::upload_rgba(&pixels, w, h) } {
                        picture_cache.insert(&name, image);
                    }
                }
            }
            dirty = true;
        }

        // One iteration per state change: the loop idles at the vblank
        // until something happens, like on e-ink, and the rows below (with
        // their SD reads) run only when the state actually changed.
        if !dirty {
            gfx.wait_for_vblank();
            continue;
        }
        dirty = false;

        // The dice overlay owns the touch while it shows: one Continua
        // per check.
        let dice_shown = view == 0
            && story
                .as_ref()
                .is_some_and(|story| story.dice_check().is_some());

        // The rows of the touch page for the state being shown, with their
        // actions. An ended story offers a restart; a menu offers only the
        // close entry. Built as a macro so an action can rebuild them after
        // it mutates the state.
        macro_rules! build_rows {
            () => {{
                let mut rows: Vec<(String, Action)> = Vec::new();
                match view {
                    0 if story.as_ref().is_some_and(|story| story.ended()) => {
                        rows.push(("Restart".to_owned(), Action::Restart));
                    }
                    0 => {
                        let choices = story
                            .as_ref()
                            .map(|story| story.choice_texts())
                            .unwrap_or_default();
                        let last_page = page + 1 >= pages;
                        if last_page {
                            if page > 0 {
                                rows.push(("← Previous page".to_owned(), Action::PageBack));
                            }
                            let start = choice_page * CHOICES_PER_PAGE;
                            for (i, choice) in choices
                                .iter()
                                .skip(start)
                                .take(CHOICES_PER_PAGE)
                                .enumerate()
                            {
                                rows.push((
                                    format!("{}. {}", start + i + 1, choice),
                                    Action::Choose(start + i),
                                ));
                            }
                            if start + CHOICES_PER_PAGE < choices.len() {
                                rows.push(("More choices →".to_owned(), Action::MoreChoices));
                            } else if choice_page > 0 {
                                rows.push(("← Previous choices".to_owned(), Action::LessChoices));
                            }
                            if story
                                .as_ref()
                                .is_some_and(|story| story.page_picture().is_some())
                            {
                                rows.push(("Show picture".to_owned(), Action::ShowImage));
                            }
                        } else {
                            rows.push(("Next page →".to_owned(), Action::PageForward));
                            if page > 0 {
                                rows.push(("← Previous page".to_owned(), Action::PageBack));
                            }
                        }
                    }
                    3 => {
                        if let Some(id) = &selected_item {
                            // The item page: back, plus the picture entry when the
                            // item carries one.
                            if item_image {
                                rows.push(("Back to details".to_owned(), Action::BackToItemDetail));
                            } else {
                                if page > 0 {
                                    rows.push(("← Previous page".to_owned(), Action::PageBack));
                                }
                                if page + 1 < pages {
                                    rows.push(("Next page →".to_owned(), Action::PageForward));
                                }
                            }
                            if !item_image
                                && story
                                    .as_ref()
                                    .and_then(|story| story.item_detail(id))
                                    .is_some_and(|detail| detail.image.is_some())
                            {
                                rows.push(("Show picture".to_owned(), Action::ShowItemImage));
                            }
                            rows.push(("Back to inventory".to_owned(), Action::ItemBack));
                        } else if let Some(story) = story.as_ref() {
                            // The list: the item names, chunked, each one opens its
                            // page.
                            if page > 0 {
                                rows.push(("← Previous page".to_owned(), Action::PageBack));
                            }
                            if page + 1 < pages {
                                rows.push(("Next page →".to_owned(), Action::PageForward));
                            }
                            let ids = story.item_ids();
                            let start = item_page * CHOICES_PER_PAGE;
                            for (i, id) in ids.iter().skip(start).take(CHOICES_PER_PAGE).enumerate()
                            {
                                let name = story
                                    .item_detail(id)
                                    .map(|detail| detail.name)
                                    .unwrap_or_else(|| id.clone());
                                rows.push((name, Action::OpenItem(start + i)));
                            }
                            if start + CHOICES_PER_PAGE < ids.len() {
                                rows.push(("More items →".to_owned(), Action::MoreItems));
                            } else if item_page > 0 {
                                rows.push(("← Previous items".to_owned(), Action::LessItems));
                            }
                        }
                    }
                    // The saves panel: three slots to save into, and the slots that
                    // already hold a save to load from.
                    5 if story.is_some() => {
                        for slot in 0..saves::SLOTS {
                            rows.push((
                                format!("Save to slot {}", slot + 1),
                                Action::SaveSlot(slot),
                            ));
                        }
                        for slot in 0..saves::SLOTS {
                            if saves::slot_info(&saves::slot_path(&current.save_key, slot))
                                .is_some()
                            {
                                rows.push((
                                    format!("Load from slot {}", slot + 1),
                                    Action::LoadSlot(slot),
                                ));
                            }
                        }
                    }
                    // The other menus take no touch interaction: the shoulder
                    // buttons cycle the views, and the descriptions show on the
                    // reading page.
                    _ => {}
                }
                if dice_shown {
                    rows.clear();
                    rows.push(("Continue".to_owned(), Action::NextDice));
                } else if view == 0 && scene_image {
                    rows.clear();
                    rows.push(("Back to text".to_owned(), Action::BackToText));
                }
                rows
            }};
        }
        let mut rows = build_rows!();

        // The tap: the row hit by the stylus at the press edge, and the
        // action it runs. A held stylus does not repeat: after a choice the
        // rebuilt rows would put another choice under the same finger.
        let hit_row = |bx: f32, by: f32, row: usize| {
            let y = 30.0 + ROW_H * row as f32;
            (ROW_X0..=ROW_X1).contains(&bx) && (y..=(y + 32.0)).contains(&by)
        };
        let mut tapped: Option<Action> = None;
        if touch_started {
            for (row, (_, action)) in rows.iter().enumerate() {
                if touch.is_some_and(|(bx, by)| hit_row(bx, by, row)) {
                    tapped = Some(*action);
                }
            }
            // One action per press: close the edge while the panel
            // settles under the stylus that just landed.
            if tapped.is_some() {
                touch_cooldown = FIRE_COOLDOWN;
            }
        }
        match tapped {
            Some(Action::PageForward) => {
                page = (page + 1).min(pages - 1);
                dirty = true;
            }
            Some(Action::PageBack) => {
                page = page.saturating_sub(1);
                dirty = true;
            }
            Some(Action::Choose(index)) => {
                let mut advanced = false;
                if let Some(story) = story.as_mut() {
                    if story.choose(index).is_ok() {
                        choice_page = 0;
                        scene_image = false;
                        selected_item = None;
                        item_image = false;
                        item_page = 0;
                        page = 0;
                        scene_lines = None;
                        dirty = true;
                        relayout!();
                        advanced = true;
                    }
                }
                if advanced {
                    // The autosave on every scene change, best effort.
                    if let Some(story) = story.as_ref() {
                        if let Ok(engine) = story.engine.snapshot() {
                            let state = saves::SaveState {
                                engine,
                                active_map: story.active_map.clone(),
                                label: scene_label(story),
                            };
                            let _ = saves::write(&saves::autosave_path(&current.save_key), &state);
                        }
                    }
                }
            }
            Some(Action::ShowImage) => {
                scene_image = true;
                dirty = true;
            }
            Some(Action::BackToText) => {
                scene_image = false;
                dirty = true;
            }
            Some(Action::MoreChoices) => {
                choice_page += 1;
                dirty = true;
            }
            Some(Action::LessChoices) => {
                choice_page = choice_page.saturating_sub(1);
                dirty = true;
            }
            Some(Action::OpenItem(index)) => {
                if let Some(story) = story.as_ref() {
                    let ids = story.item_ids();
                    if let Some(id) = ids.get(index) {
                        selected_item = Some(id.clone());
                        item_image = false;
                        page = 0;
                        dirty = true;
                        relayout!();
                    }
                }
            }
            Some(Action::ItemBack) => {
                selected_item = None;
                item_image = false;
                page = 0;
                dirty = true;
                relayout!();
            }
            Some(Action::ShowItemImage) => {
                item_image = true;
                dirty = true;
            }
            Some(Action::BackToItemDetail) => {
                item_image = false;
                dirty = true;
            }
            Some(Action::MoreItems) => {
                item_page += 1;
                dirty = true;
            }
            Some(Action::LessItems) => {
                item_page = item_page.saturating_sub(1);
                dirty = true;
            }
            Some(Action::NextDice) => {
                if let Some(story) = story.as_mut() {
                    story.next_dice();
                }
                dirty = true;
            }
            Some(Action::OpenGame(index)) => {
                if let Some((_, path, save_key)) = library.get(index).cloned() {
                    let game = GameRef { path, save_key };
                    let opened = open_demo(&game);
                    load_error = opened.as_ref().err().cloned();
                    story = opened.ok();
                    current = game;
                    view = 0;
                    scene_image = false;
                    selected_item = None;
                    item_image = false;
                    page = 0;
                    choice_page = 0;
                    item_page = 0;
                    scene_lines = None;
                    dirty = true;
                    relayout!();
                }
            }
            Some(Action::SaveSlot(slot)) => {
                if let Some(story) = story.as_ref() {
                    // The envelope takes the RAW engine snapshot: wrapping it
                    // again would put the wrong JSON in the engine field, and
                    // the restore would find no version.
                    match story.engine.snapshot() {
                        Ok(engine) => {
                            let state = saves::SaveState {
                                engine,
                                active_map: story.active_map.clone(),
                                label: scene_label(story),
                            };
                            match saves::write(&saves::slot_path(&current.save_key, slot), &state) {
                                Ok(()) => {
                                    saves_error = None;
                                    dirty = true;
                                    relayout!();
                                }
                                Err(error) => {
                                    saves_error = Some(error);
                                    dirty = true;
                                    relayout!();
                                }
                            }
                        }
                        Err(error) => {
                            saves_error = Some(error.to_string());
                            dirty = true;
                            relayout!();
                        }
                    }
                }
            }
            Some(Action::LoadSlot(slot)) => {
                let path = saves::slot_path(&current.save_key, slot);
                let outcome = std::fs::read_to_string(&path)
                    .map_err(|error| format!("the save does not read: {error}"))
                    .and_then(|text| match story.as_mut() {
                        Some(story) => story.restore(&text),
                        None => Err(String::from("no story is open")),
                    });
                match outcome {
                    Ok(()) => {
                        saves_error = None;
                        view = 0;
                        scene_image = false;
                        selected_item = None;
                        item_image = false;
                        page = 0;
                        choice_page = 0;
                        item_page = 0;
                        scene_lines = None;
                        dirty = true;
                        relayout!();
                    }
                    Err(error) => {
                        saves_error = Some(error);
                        dirty = true;
                        relayout!();
                    }
                }
            }
            Some(Action::CloseMenu) => {
                view = 0;
                dirty = true;
            }
            Some(Action::Restart) => {
                let reopen = open_demo(&current);
                load_error = reopen.as_ref().err().cloned();
                story = reopen.ok();
                scene_lines = None;
                view = 0;
                scene_image = false;
                page = 0;
                choice_page = 0;
                item_page = 0;
                selected_item = None;
                item_image = false;
                dirty = true;
                relayout!();
            }
            None => {}
        }

        // An action changed the state: rebuild the rows the render shows.
        if dirty {
            rows = build_rows!();
            dirty = false;
        }

        // One render: the reading page and the touch page, with the text
        // parsed fresh into a cleared buffer.
        rig.clear();
        C3D_FrameBegin(C3D_FRAME_SYNCDRAW);
        C2D_TargetClear(top, PAPER);
        C2D_TargetClear(bottom, PAPER);

        scene_begin(top, 240, 400);
        C2D_ViewReset();
        rect_solid(0.0, 0.0, 0.5, 240.0, BAR_H, BAR);
        let title_text = if view != 0 {
            VIEWS[view].to_owned()
        } else {
            match story.as_ref() {
                Some(story) => story.title.clone(),
                None => String::from("oink"),
            }
        };
        let title = rig.parse(&title_text);
        C2D_DrawText(
            &title,
            C2D_WITH_COLOR,
            10.0,
            4.0,
            0.6,
            SCALE_TITLE,
            SCALE_TITLE,
            INK,
        );

        if dice_shown {
            // The dice overlay: one photo per rolled die in a centered row,
            // with the total and the outcome under it.
            let check = story.as_ref().and_then(|story| story.dice_check());
            let roll = check.and_then(|check| check.dice.as_ref());
            if let Some(roll) = roll {
                let tile = 64.0f32;
                let gap = 8.0f32;
                let count = roll.dice.len() as f32;
                let mut x = (240.0 - (count * tile + (count - 1.0) * gap)) / 2.0;
                for (index, face) in roll.dice.iter().enumerate() {
                    if let Some(stem) = dice::face_stem(roll.kind, roll.die, index, *face) {
                        if let Some(face_image) = dice_faces.get(&stem) {
                            let w = (*face_image.image.subtex).width as f32;
                            let h = (*face_image.image.subtex).height as f32;
                            let scale = (tile / w).min(tile / h);
                            let y = 110.0 + (tile - h * scale) / 2.0;
                            draw_image_at(face_image.image, x, y, 0.6, scale, scale);
                        }
                    }
                    x += tile + gap;
                }
                let total = rig.parse(&format!("Totale: {}", roll.total));
                C2D_DrawText(
                    &total,
                    C2D_WITH_COLOR | C2D_ALIGN_CENTER,
                    120.0,
                    220.0,
                    0.6,
                    SCALE_TITLE,
                    SCALE_TITLE,
                    INK,
                );
            }
            if let Some(check) = check {
                let outcome = rig.parse(&oink_ui::reader::outcome_word(&check.outcome));
                C2D_DrawText(
                    &outcome,
                    C2D_WITH_COLOR | C2D_ALIGN_CENTER,
                    120.0,
                    250.0,
                    0.6,
                    SCALE,
                    SCALE,
                    INK,
                );
            }
        } else if (view == 0 && scene_image) || (view == 3 && item_image) {
            // The scene or item picture, fitted into the page. The demo's
            // art ships as tex3ds textures in the romfs (converted at
            // build time by `make 3ds-art`), so the first tap imports one
            // whole and draws it in the same frame. The games from the SD
            // card have no such file: their PNGs decode on a thread, and
            // the placeholder covers the wait and a missing or
            // undecodable picture.
            let name: Option<String> = if view == 0 {
                story
                    .as_ref()
                    .and_then(|story| story.page_picture().map(str::to_owned))
            } else {
                selected_item
                    .as_ref()
                    .and_then(|id| story.as_ref().and_then(|story| story.item_detail(id)))
                    .and_then(|detail| detail.image)
            };
            let mut drawn = false;
            if let Some(name) = &name {
                if picture_cache.peek(name).is_none() {
                    if let Some(image) = images::load_t3x_art(&format!("romfs:/art/{name}.t3x")) {
                        picture_cache.insert(name, image);
                    }
                }
                if let Some(image) = picture_cache.peek(name) {
                    let w = image.subtex.width as f32;
                    let h = image.subtex.height as f32;
                    // The picture sits under the title bar, in the prose
                    // area: it starts at PROSE_TOP and keeps the bottom
                    // margin, so it never covers the bar.
                    let scale = (216.0 / w).min(330.0 / h).min(1.0);
                    let x = (240.0 - w * scale) / 2.0;
                    let y = 40.0 + (330.0 - h * scale) / 2.0;
                    draw_image_at(
                        C2D_Image {
                            tex: image.tex,
                            subtex: &image.subtex,
                        },
                        x,
                        y,
                        0.6,
                        scale,
                        scale,
                    );
                    drawn = true;
                } else {
                    let queued = pending.as_ref().is_some_and(|(q, _)| q == name);
                    if !queued {
                        if let Some(bytes) = story
                            .as_ref()
                            .and_then(|story| story.images.get(name))
                            .cloned()
                        {
                            let (sender, receiver) = mpsc::channel();
                            std::thread::spawn(move || {
                                let _ = sender.send(unsafe { images::decode_rgba(&bytes) });
                            });
                            pending = Some((name.clone(), receiver));
                        }
                    }
                }
            }
            if !drawn {
                rect_solid(12.0, 12.0, 0.5, 216.0, 320.0, BUTTON);
                let loading = pending
                    .as_ref()
                    .is_some_and(|(queued, _)| name.as_deref() == Some(queued.as_str()));
                let caption = rig.parse(if loading {
                    "Loading picture…"
                } else {
                    "No picture"
                });
                C2D_DrawText(
                    &caption,
                    C2D_WITH_COLOR | C2D_ALIGN_CENTER,
                    120.0,
                    160.0,
                    0.6,
                    SCALE,
                    SCALE,
                    INK,
                );
            }
        } else {
            let first = page * LINES_PER_PAGE;
            for (i, (line, heading)) in current_lines
                .iter()
                .skip(first)
                .take(LINES_PER_PAGE)
                .enumerate()
            {
                if line.is_empty() {
                    continue;
                }
                let text = rig.parse(line);
                let color = if *heading { INK } else { BODY };
                C2D_DrawText(
                    &text,
                    C2D_WITH_COLOR,
                    12.0,
                    PROSE_TOP + LINE_H * i as f32,
                    0.6,
                    SCALE,
                    SCALE,
                    color,
                );
            }
            if pages > 1 {
                let indicator = rig.parse(&format!("page {} of {}", page + 1, pages));
                C2D_DrawText(
                    &indicator,
                    C2D_WITH_COLOR,
                    12.0,
                    380.0,
                    0.6,
                    SCALE_HINT,
                    SCALE_HINT,
                    INK,
                );
            }
        }

        scene_begin(bottom, 240, 320);
        C2D_ViewReset();
        for (row, (label, _)) in rows.iter().enumerate() {
            let y = 30.0 + ROW_H * row as f32;
            let hit = touch.is_some_and(|(bx, by)| hit_row(bx, by, row));
            let fill = if hit { BUTTON_TAP } else { BUTTON };
            rect_solid(ROW_X0, y, 0.5, ROW_X1 - ROW_X0, 32.0, fill);
            let text = rig.parse(label);
            C2D_DrawText(
                &text,
                C2D_WITH_COLOR | C2D_ALIGN_CENTER,
                120.0,
                y + 7.0,
                0.6,
                SCALE,
                SCALE,
                INK,
            );
        }
        rect_solid(0.0, 308.0, 0.5, 240.0, 12.0, BAR);

        // SYNCDRAW blocks inside FrameBegin until the vblank, so the drawn
        // frame already paces itself there. A second wait after FrameEnd
        // would spend two vblanks on every answer; the idle path above
        // keeps the loop ticking when nothing draws.
        C3D_FrameEnd(0);
    }
}

/// The label of a save: the first line of the scene, trimmed short.
fn scene_label(story: &Story) -> String {
    let text = story
        .blocks
        .first()
        .map(String::as_str)
        .unwrap_or(story.title.as_str());
    let text = text.trim();
    if text.chars().count() > 40 {
        let mut out: String = text.chars().take(40).collect();
        out.push('…');
        out
    } else {
        text.to_owned()
    }
}

/// Opens the archive of the current game. The seed stays free, like on the
/// other players.
unsafe fn open_demo(game: &GameRef) -> Result<Story, String> {
    let archive_text = std::fs::read_to_string(&game.path)
        .map_err(|error| format!("the archive does not read: {error}"))?;
    let archive = oink_bundle::Archive::decode(&archive_text)
        .map_err(|error| format!("the archive does not decode: {error}"))?;
    Story::open(archive, None)
}
