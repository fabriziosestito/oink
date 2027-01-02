//! oink for 3DS: gamebook bundles in book mode on the Nintendo 3DS.
//!
//! The player boots into the game library, like the Kobo player: the
//! built-in game from the romfs first, then every `.oink` archive on the
//! SD card (`sdmc:/3ds/oink/`). A tap opens one, behind the splash, and
//! the story starts. SELECT returns to the library at any point.
//!
//! An archive builds the engine through `oink-bundle`. The reading page
//! shows the prose and the descriptions; the touch page shows the story
//! choices as a book list, the page-turn rows under them, and the view tabs
//! along its bottom edge. The shoulder buttons cycle the reading views too:
//! the scene, then the menus.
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

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::CString;
use std::sync::mpsc;

use ctru::prelude::*;

mod c2d;
mod dice;
mod extension;
mod images;
mod saves;
mod story;
use c2d::*;
use oink_ui::content::View;
use story::{Block, Look, Mark, Piece, Story};

extern "C" {
    // libctru: unlocks the 804 MHz CPU and the L2 cache on New models, and
    // does nothing on the old ones.
    fn osSetSpeedupEnable(enable: bool);
    // libctru: milliseconds since boot, the clock of the splash hold.
    fn osGetTime() -> u64;
}

/// Counts the memory, so a script of a game cannot take all of it.
#[global_allocator]
static MEMORY: oink_core::memory::Counted = oink_core::memory::Counted;

/// The stack of the main thread, which libctru reads. The scripts of a game can
/// need up to 4 MB.
#[no_mangle]
static __stacksize__: usize = 4 * 1024 * 1024;

/// The game the player has open: where the archive lives and the key of its
/// save directory.
#[derive(Clone)]
struct GameRef {
    path: String,
    save_key: String,
}

/// One title in the library: the row label, the archive path, and the key
/// of its save folder. The built-in game ships in the romfs and keys its
/// saves by the fingerprint of its story; a game from the card keys them
/// by the name of its archive.
#[derive(Clone)]
struct LibraryEntry {
    label: String,
    path: String,
    save_key: String,
}

/// The archive name inside the romfs. One build is one built-in game,
/// whatever the title: `make 3ds-demo` and `make 3ds-game` write this file.
const BUILTIN_PATH: &str = "romfs:/game.oink";
/// The folder of the game archives on the card.
const SD_ROOT: &str = "sdmc:/3ds/oink";
/// The splash hold at boot, in milliseconds: the logo covers the library
/// scan.
const BOOT_SPLASH_MS: u64 = 3000;
/// The splash hold when a game opens, in milliseconds. The archive reads
/// faster than this on the card, and a short hold keeps the logo from
/// flashing.
const LOAD_SPLASH_MS: u64 = 1000;

// The warm paper and ink of the desktop player's default Oink look.
const PAPER: u32 = color32(0xFD, 0xF9, 0xF0, 0xFF);
const INK: u32 = color32(0x24, 0x24, 0x26, 0xFF);
const BODY: u32 = color32(0x3B, 0x3B, 0x40, 0xFF);
/// The faint lines: the running title, the bar values, the rules, and the
/// choice numbers.
const MUTED_INK: u32 = color32(0x62, 0x62, 0x66, 0xFF);
/// The thin rules under the header and above the foot, and the dotted
/// separators of the touch list.
const RULE: u32 = color32(0xC9, 0xC4, 0xBA, 0xFF);
/// The light wash behind a roll outcome, a gain or a loss, and a touched
/// row or tab.
const WASH: u32 = color32(0xE9, 0xE5, 0xDE, 0xFF);

// The page metrics, in framebuffer (book) coordinates. The 15 pt serif
// bitmap font draws 15 px lines at scale 0.5, like the system font. The
// header is a thin band with the title and the top bar values, and the foot
// carries the bottom bar values and the page number, so the prose area holds
// 23 lines.
const SCALE: f32 = 0.5;
const SCALE_TITLE: f32 = 0.5;
const SCALE_HINT: f32 = 0.4;
/// The 12 pt bitmap face has a 24 px line at scale 1 where the logical
/// metrics count 30 px, so it draws at 1.25 times the logical hint scale.
const HINT_FACTOR: f32 = SCALE / SCALE_HINT;
const LINE_H: f32 = 15.0;
/// The height of the header band: the running title and the top bar values
/// sit inside it, with a thin rule at its foot.
const HEADER_H: f32 = 22.0;
/// The prose column of the right page: the spine shade sits at the left
/// edge, and the outer margin stays narrow.
const TEXT_X: f32 = 18.0;
const TEXT_RIGHT: f32 = 226.0;
const PROSE_MAX_W: f32 = 208.0;
const PROSE_TOP: f32 = 27.0;
/// The top of the foot line of the reading page: the bottom bar values and
/// the page number, under the last prose line.
const FOOT_Y: f32 = 380.0;
/// The room of the mark in front of a check, fight, or notice line.
const MARK_W: f32 = 17.0;
const LINES_PER_PAGE: usize = 23;
/// The fight card at the top of a combat scene: two fighter columns with the
/// swords mark between them, before the round lines.
const FIGHT_SLOTS: usize = 4;
const FIGHT_H: f32 = FIGHT_SLOTS as f32 * LINE_H;
const FIGHT_COL_W: f32 = 92.0;
/// The item thumbnail column of the inventory list: three lines tall, with
/// the item text wrapped beside it.
const THUMB_SLOTS: usize = 3;
const THUMB_W: f32 = 40.0;
const THUMB_GAP: f32 = 8.0;
const THUMB_H: f32 = THUMB_SLOTS as f32 * LINE_H;
const THUMB_TEXT_W: f32 = PROSE_MAX_W - THUMB_W - THUMB_GAP;
const THUMB_INDENT: f32 = THUMB_W + THUMB_GAP;
/// The map view: a centred ribbon above a framed map plate, with the legend
/// on the touch page.
const MAP_RIBBON_H: f32 = 24.0;
const MAP_RIBBON_SCALE: f32 = 0.62;
const MAP_FRAME_PAD: f32 = 9.0;
/// The dice card motion: each die tumbles in with a short stagger.
const DICE_ANIM_MS: u64 = 800;
const DICE_STAGGER_MS: u64 = 90;

// The touch page: the choices and page-turn rows as a book list, then a
// bottom bar with the view tabs. A row wraps its label to more lines,
// because a choice in Italian or in French runs longer than the same
// choice in English. The text keeps a 198 px column beside the spine
// shade.
const ROW_X0: f32 = 10.0;
const ROW_X1: f32 = 228.0;
const ROW_TEXT_X: f32 = 16.0;
const ROW_TEXT_W: f32 = 198.0;
const ROW_TOP: f32 = 10.0;
const ROW_BOTTOM: f32 = 276.0;
const ROW_PAD: f32 = 8.0;
/// The padding a row keeps on a full page. Below it, a label loses a line
/// instead, because an ellipsis hides more than a tight page does.
const ROW_PAD_MIN: f32 = 3.0;
const ROW_GAP: f32 = 6.0;
const ROW_MAX_LINES: usize = 3;
const CHOICES_PER_PAGE: usize = 4;
/// The bottom bar of the touch page: six full-width view tabs.
const STRIP_Y: f32 = 284.0;
const STRIP_H: f32 = 36.0;
/// The width of the spine shade on the hinge edge of each page.
const SPINE_W: f32 = 12.0;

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

/// The views. The scene is the reading page; 1 to 5 are the fixed panels;
/// the library is its own place, reached with SELECT and kept out of the
/// shoulder rotation.
const VIEW_SCENE: usize = 0;
const VIEW_SHEET: usize = 1;
const VIEW_MAP: usize = 2;
const VIEW_INVENTORY: usize = 3;
const VIEW_LOG: usize = 4;
const VIEW_SAVES: usize = 5;
const VIEW_LIBRARY: usize = 6;
/// The first of the pages that the game adds with its extensions.
const VIEW_NEW: usize = 7;

/// The views of the open story, in the order of the tabs and of the shoulder
/// buttons.
fn story_views(story: Option<&Story>) -> Vec<usize> {
    let new = (VIEW_NEW..).take_while(|view| {
        story.is_some_and(|story| !story.ui.pages.title(View::New(view - VIEW_NEW)).is_empty())
    });
    let mut views = vec![VIEW_SCENE, VIEW_SHEET, VIEW_MAP, VIEW_INVENTORY, VIEW_LOG];
    views.extend(new);
    views.push(VIEW_SAVES);
    views
}

/// The page of the `ui` block that a view shows, for the views that an
/// extension can draw.
fn page_of(view: usize) -> Option<View> {
    match view {
        VIEW_SHEET => Some(View::Sheet),
        VIEW_MAP => Some(View::Map),
        VIEW_INVENTORY => Some(View::Inventory),
        _ => Some(View::New(view.checked_sub(VIEW_NEW)?)),
    }
}

fn view_title(story: Option<&Story>, view: usize) -> String {
    match view {
        VIEW_SCENE => "Text",
        VIEW_LOG => "Log",
        VIEW_SAVES => "Saves",
        _ => match (story, page_of(view)) {
            (Some(story), Some(page)) => story.ui.pages.title(page),
            _ => "",
        },
    }
    .to_owned()
}

/// The label of a view tab, short enough for its narrow column.
fn tab_title(story: Option<&Story>, view: usize) -> String {
    if view == VIEW_INVENTORY {
        "Items".to_owned()
    } else {
        view_title(story, view)
    }
}

/// The touch entries, by action.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    PageForward,
    PageBack,
    ShowView(usize),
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
    CombatItem(usize),
    CombatSpell(usize),
    CombatMenuBack,
    OpenGame(usize),
    PreviousGames,
    NextGames,
    SaveSlot(usize),
    LoadSlot(usize),
    LoadAutosave,
    ToggleAnimation,
    /// An action of the extension page on show, by its index there.
    Extension(usize),
    MoreParts,
    LessParts,
}

impl Action {
    /// The choice-like rows that wear the underline of a book link.
    fn underlined(self) -> bool {
        matches!(
            self,
            Action::Choose(_)
                | Action::CombatItem(_)
                | Action::CombatSpell(_)
                | Action::OpenItem(_)
                | Action::OpenGame(_)
                | Action::ShowImage
                | Action::ShowItemImage
                | Action::BackToText
                | Action::BackToItemDetail
                | Action::ItemBack
                | Action::CloseMenu
                | Action::Restart
        )
    }
}

/// One view tab of the touch page's bottom bar.
#[derive(Clone)]
struct StripItem {
    x0: f32,
    x1: f32,
    /// The view the tab opens.
    tab: usize,
    /// `None` when the view is already shown.
    action: Option<Action>,
}

/// The pick list a fight action opens: the consumables behind "use item",
/// the spells behind "special". The touch page draws the list until a pick
/// or Back.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CombatMenu {
    Items,
    Spells,
}

/// One face of the player's typography.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Face {
    Body,
    Italic,
    Hint,
}

impl Face {
    fn index(self) -> usize {
        match self {
            Self::Body => 0,
            Self::Italic => 1,
            Self::Hint => 2,
        }
    }
}

/// The face of one run: emphasis picks the true italic; bold stays on the
/// body face and draws twice.
fn look_face(look: Look) -> Face {
    if look.emphasis.italic {
        Face::Italic
    } else {
        Face::Body
    }
}

/// True when the Literata bitmap faces include every character of `text`.
/// The ranges match the whitelist in `scripts/fonts.sh`; keep them in sync.
/// A string with any other character falls back to the console system font.
fn font_covers(text: &str) -> bool {
    text.chars().all(|ch| {
        matches!(
            ch as u32,
            32..=126
                | 160..=1327
                | 7680..=7935
                | 8208..=8250
                | 8364
                | 8482
                | 8592..=8595
                | 8722
                | 8800
                | 8804..=8805
        )
    })
}

/// The text helpers: one buffer for the drawn text, one scratch buffer for
/// the width measures, the bitmap fonts loaded from the romfs, and the
/// widths seen so far, keyed by face and string.
struct Rig {
    buf: C2D_TextBuf,
    measure: C2D_TextBuf,
    /// The 15 pt body and italic faces and the 12 pt hint face. All null when
    /// any romfs font is missing: the player then keeps the console system
    /// font, with a lean for italics, instead of mixing metrics.
    body: C2D_Font,
    italic: C2D_Font,
    hint: C2D_Font,
    /// The width of every measured string, at scale 1. citro2d measures a
    /// string with one glyph-parse walk, the console CPU is slow, and
    /// prose repeats words heavily, so each unique string parses once per
    /// session: a scene wrap costs one walk per word never seen before,
    /// and the scenes after the first are almost all cache hits.
    /// citro2d multiplies the walk's result by the scale at the end
    /// (`C2D_TextGetDimensions`), so the cached value times the scale is
    /// the same number it returns.
    widths: RefCell<BTreeMap<Face, BTreeMap<String, f32>>>,
    /// The advance of one space at scale 1, per face, measured once.
    /// Negative until the first wrap.
    spaces: [Cell<f32>; 3],
}

impl Rig {
    unsafe fn load_font(path: &str) -> C2D_Font {
        let c = CString::new(path).unwrap();
        C2D_FontLoad(c.as_ptr())
    }

    unsafe fn new() -> Self {
        let body = Self::load_font("romfs:/fonts/literata-15.bcfnt");
        let italic = Self::load_font("romfs:/fonts/literata-15-italic.bcfnt");
        let hint = Self::load_font("romfs:/fonts/literata-12.bcfnt");
        let (body, italic, hint) = if body.is_null() || italic.is_null() || hint.is_null() {
            for font in [body, italic, hint] {
                if !font.is_null() {
                    C2D_FontFree(font);
                }
            }
            (
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } else {
            (body, italic, hint)
        };
        Self {
            buf: C2D_TextBufNew(16384),
            measure: C2D_TextBufNew(512),
            body,
            italic,
            hint,
            widths: RefCell::new(BTreeMap::new()),
            spaces: std::array::from_fn(|_| Cell::new(-1.0)),
        }
    }

    fn font(&self, face: Face, text: &str) -> C2D_Font {
        if !font_covers(text) {
            return std::ptr::null_mut();
        }
        match face {
            Face::Body => self.body,
            Face::Italic => self.italic,
            Face::Hint => self.hint,
        }
    }

    fn has_italic(&self, text: &str) -> bool {
        !self.font(Face::Italic, text).is_null()
    }

    /// True when `text` draws with the console system font instead of a
    /// romfs bitmap face, because the face is missing or does not cover it.
    fn uses_system_font(&self, face: Face, text: &str) -> bool {
        self.font(face, text).is_null()
    }

    /// The citro2d scale for a face and a string given the logical page
    /// scale. The 12 pt hint face draws at `HINT_FACTOR` times the logical
    /// hint scale, so its 24 px line becomes the same 12 px line the system
    /// font drew. A string on the system font keeps the logical scale.
    fn draw_scale(&self, face: Face, text: &str, scale: f32) -> f32 {
        if face == Face::Hint && !self.font(face, text).is_null() {
            scale * HINT_FACTOR
        } else {
            scale
        }
    }

    unsafe fn parse(&self, s: &str, face: Face) -> C2D_Text {
        let c = c_text(s);
        let mut text: C2D_Text = std::mem::zeroed();
        C2D_TextFontParse(&mut text, self.font(face, s), self.buf, c.as_ptr());
        C2D_TextOptimize(&text);
        text
    }

    /// The width of one text at a logical scale, through the cache.
    unsafe fn width(&self, face: Face, s: &str, scale: f32) -> f32 {
        let cached = self
            .widths
            .borrow()
            .get(&face)
            .and_then(|map| map.get(s).copied());
        let width = match cached {
            Some(width) => width,
            None => {
                let width = self.measure(s, face);
                self.widths
                    .borrow_mut()
                    .entry(face)
                    .or_default()
                    .insert(s.to_owned(), width);
                width
            }
        };
        width * self.draw_scale(face, s, scale)
    }

    /// The width of one text at scale 1, straight from citro2d.
    unsafe fn measure(&self, s: &str, face: Face) -> f32 {
        C2D_TextBufClear(self.measure);
        let c = c_text(s);
        let mut text: C2D_Text = std::mem::zeroed();
        C2D_TextFontParse(&mut text, self.font(face, s), self.measure, c.as_ptr());
        let mut width = 0.0;
        C2D_TextGetDimensions(&text, 1.0, 1.0, &mut width, std::ptr::null_mut());
        width
    }

    /// The advance of one space at scale 1. citro2d's parse drops leading
    /// whitespace glyphs, so a lone space measures zero. The probe
    /// measures "n n" against two "n" instead, once per face and session.
    unsafe fn space_advance(&self, face: Face) -> f32 {
        let space = &self.spaces[face.index()];
        if space.get() < 0.0 {
            let n = self.measure("n", face);
            let both = self.measure("n n", face);
            space.set((both - 2.0 * n).max(0.0));
        }
        space.get()
    }

    /// The width of one space at a logical scale.
    unsafe fn space_width(&self, face: Face, scale: f32) -> f32 {
        self.space_advance(face) * self.draw_scale(face, "n", scale)
    }

    unsafe fn clear(&self) {
        C2D_TextBufClear(self.buf);
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        unsafe {
            for font in [self.body, self.italic, self.hint] {
                if !font.is_null() {
                    C2D_FontFree(font);
                }
            }
        }
    }
}

/// A piece of one wrapped line with one look, at its offset from the
/// start of the line.
#[derive(Clone)]
struct Span {
    text: String,
    look: Look,
    x: f32,
}

/// A card or thumbnail that takes the place of some lines of the page.
#[derive(Clone)]
enum PageBlock {
    /// The fight card, on the first of its `FIGHT_SLOTS` lines.
    Fight,
    /// The item thumbnail beside the first lines of an inventory entry.
    Thumb { name: String },
    /// A picture of an extension page, centred over its lines.
    Picture { name: String },
    /// The bar under the first of its two lines.
    Bar { value: i32, max: i32 },
}

/// One line of the reading page. The first line of a check, fight, or
/// notice block carries its mark, and every line of such a block starts
/// after the mark.
#[derive(Clone)]
struct PageLine {
    spans: Vec<Span>,
    heading: bool,
    mark: Option<Mark>,
    indent: f32,
    block: Option<PageBlock>,
}

impl PageLine {
    /// True when the line has no text, mark, or block to draw.
    fn is_blank(&self) -> bool {
        self.spans.is_empty() && self.mark.is_none() && self.block.is_none()
    }

    /// A line without emphasis. An empty text is a blank line.
    fn plain(text: impl Into<String>, heading: bool) -> Self {
        let text = text.into();
        let mut spans = Vec::new();
        if !text.is_empty() {
            spans.push(Span {
                text,
                look: Look::default(),
                x: 0.0,
            });
        }
        Self {
            spans,
            heading,
            mark: None,
            indent: 0.0,
            block: None,
        }
    }

    /// A line with one look, for hints and empty values.
    fn styled(text: impl Into<String>, look: Look, heading: bool) -> Self {
        let text = text.into();
        let mut spans = Vec::new();
        if !text.is_empty() {
            spans.push(Span { text, look, x: 0.0 });
        }
        Self {
            spans,
            heading,
            mark: None,
            indent: 0.0,
            block: None,
        }
    }

    /// A line that only marks a picture or card drawn over its slots.
    fn block(block: PageBlock) -> Self {
        Self {
            spans: Vec::new(),
            heading: false,
            mark: None,
            indent: 0.0,
            block: Some(block),
        }
    }
}

/// Greedy word wrap at the real font metrics, over the cached widths: a
/// paragraph costs one cache lookup per word, and the widths accumulate,
/// so a scene re-wraps in the time its new words take to parse. Explicit
/// newlines stay, and a single word wider than the page goes on its own
/// line whole. A word can hold more than one look, as in `**bo**ld`.
unsafe fn wrap_pieces(rig: &Rig, pieces: &[Piece], scale: f32, max_w: f32) -> Vec<Vec<Span>> {
    wrap_pieces_with(rig, pieces, scale, |_| max_w)
}

/// Adds one block of the scene: its mark, then its wrapped text.
unsafe fn push_story_block(rig: &Rig, lines: &mut Vec<PageLine>, block: &Block) {
    let indent = if block.mark.is_some() { MARK_W } else { 0.0 };
    let wrapped = wrap_pieces(rig, &block.pieces, SCALE, PROSE_MAX_W - indent);
    for (n, spans) in wrapped.into_iter().enumerate() {
        lines.push(PageLine {
            spans,
            heading: false,
            mark: block.mark.filter(|_| n == 0),
            indent,
            block: None,
        });
    }
}

/// `wrap_pieces` with the width taken per line: the inventory list narrows
/// the first lines beside the thumbnail, then returns to the full column.
unsafe fn wrap_pieces_with(
    rig: &Rig,
    pieces: &[Piece],
    scale: f32,
    max_w: impl Fn(usize) -> f32,
) -> Vec<Vec<Span>> {
    let space = rig.space_width(Face::Body, scale);
    let mut lines: Vec<Vec<Span>> = Vec::new();
    let mut line: Vec<Span> = Vec::new();
    let mut line_w = 0.0f32;
    let mut word: Vec<(String, Look)> = Vec::new();
    let chars = pieces
        .iter()
        .flat_map(|piece| piece.text.chars().map(|ch| (ch, piece.look)));
    // The last newline closes the last word and the last line.
    for (ch, look) in chars.chain([('\n', Look::default())]) {
        if !ch.is_whitespace() {
            match word.last_mut() {
                Some((text, last)) if *last == look => text.push(ch),
                _ => word.push((ch.to_string(), look)),
            }
            continue;
        }
        if !word.is_empty() {
            let word_w: f32 = word
                .iter()
                .map(|(text, look)| rig.width(look_face(*look), text, scale))
                .sum();
            let width = max_w(lines.len());
            if !line.is_empty() && line_w + space + word_w > width {
                lines.push(std::mem::take(&mut line));
                line_w = 0.0;
            }
            if !line.is_empty() {
                line_w += space;
            }
            for (index, (text, look)) in word.drain(..).enumerate() {
                let x = line_w;
                line_w += rig.width(look_face(look), &text, scale);
                let face = look_face(look);
                match line.last_mut() {
                    Some(span)
                        if span.look == look
                            && !rig.uses_system_font(face, &span.text)
                            && !rig.uses_system_font(face, &text) =>
                    {
                        if index == 0 {
                            span.text.push(' ');
                        }
                        span.text.push_str(&text);
                    }
                    _ => line.push(Span { text, look, x }),
                }
            }
        }
        if ch == '\n' {
            lines.push(std::mem::take(&mut line));
            line_w = 0.0;
        }
    }
    lines
}

/// `wrap_pieces` for a text without emphasis.
unsafe fn wrap(rig: &Rig, text: &str, scale: f32, max_w: f32) -> Vec<String> {
    let piece = Piece {
        text: text.to_owned(),
        look: Look::default(),
    };
    wrap_pieces(rig, &[piece], scale, max_w)
        .into_iter()
        .map(|line| {
            line.into_iter()
                .map(|span| span.text)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

/// Draws one span with its top-left corner at x, y. Italic uses the true
/// italic face, or the system font with a lean when the romfs fonts are
/// missing; bold draws twice with a small offset because there is no bold
/// face.
unsafe fn draw_span(rig: &Rig, span: &Span, x: f32, y: f32, color: u32) {
    let face = look_face(span.look);
    let text = rig.parse(&span.text, face);
    let scale = rig.draw_scale(face, &span.text, SCALE);
    let passes: &[f32] = if span.look.emphasis.bold {
        &[0.0, 0.6]
    } else {
        &[0.0]
    };
    C2D_ViewTranslate(x, y + LINE_H);
    if span.look.emphasis.italic && !rig.has_italic(&span.text) {
        C2D_ViewShear(-0.2, 0.0);
    }
    for offset in passes {
        C2D_DrawText(
            &text,
            C2D_WITH_COLOR,
            *offset,
            -LINE_H,
            0.6,
            scale,
            scale,
            color,
        );
    }
    C2D_ViewReset();
}

/// Draws a single line in the italic face, for the running title. The
/// fallback system font leans with a shear pivoting at the foot of the line,
/// the same as `draw_span`.
unsafe fn draw_italic(rig: &Rig, text: &str, x: f32, y: f32, scale: f32, color: u32) {
    let face = Face::Italic;
    let parsed = rig.parse(text, face);
    let draw_scale = rig.draw_scale(face, text, scale);
    let line_h = LINE_H * scale / SCALE;
    C2D_ViewTranslate(x, y + line_h);
    if !rig.has_italic(text) {
        C2D_ViewShear(-0.2, 0.0);
    }
    C2D_DrawText(
        &parsed,
        C2D_WITH_COLOR,
        0.0,
        -line_h,
        0.6,
        draw_scale,
        draw_scale,
        color,
    );
    C2D_ViewReset();
}

/// Paints the page texture over the screen, stretched to the screen size,
/// when the romfs carries it. Without it the flat paper clear stays.
unsafe fn draw_paper(paper: Option<&images::Image>, width: f32, height: f32) {
    if let Some(image) = paper {
        let w = image.subtex.width as f32;
        let h = image.subtex.height as f32;
        draw_image_at(
            C2D_Image {
                tex: image.tex,
                subtex: &image.subtex,
            },
            0.0,
            0.0,
            0.4,
            width / w,
            height / h,
        );
    }
}

/// The spine shade on the hinge edge of a page: the gutter darkens toward
/// the spine, a soft band of `SPINE_W` pixels. `left` is the reading page,
/// whose spine is at its left edge; the touch page keeps it on the right.
unsafe fn draw_spine(left: bool, height: f32) {
    let steps = SPINE_W as usize;
    for i in 0..steps {
        let alpha = ((1.0 - i as f32 / steps as f32) * 72.0) as u8;
        let x = if left {
            i as f32
        } else {
            240.0 - 1.0 - i as f32
        };
        rect_solid(x, 0.0, 0.45, 1.0, height, color32(0x2B, 0x22, 0x18, alpha));
    }
}

/// A dotted rule across the touch list, like the desktop theme's dotted
/// list separators.
unsafe fn dotted_line(x0: f32, x1: f32, y: f32, color: u32) {
    let mut x = x0;
    while x < x1 {
        rect_solid(x, y, 0.52, 2.0, 1.0, color);
        x += 5.0;
    }
}

/// The lines of one touch row: the label wrapped to the row width at the
/// row scale, at most `max_lines` lines. A word wider than the box breaks
/// by character, and a label that still needs more lines loses its tail to
/// an ellipsis, so no row draws outside its box.
unsafe fn row_lines(rig: &Rig, label: &str, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for line in wrap(rig, label, SCALE, ROW_TEXT_W) {
        if rig.width(Face::Body, &line, SCALE) <= ROW_TEXT_W {
            lines.push(line);
            continue;
        }
        // One word wider than the column: cut it at the character that
        // crosses the edge.
        let mut chunk = String::new();
        for ch in line.chars() {
            let mut candidate = chunk.clone();
            candidate.push(ch);
            if !chunk.is_empty() && rig.width(Face::Body, &candidate, SCALE) > ROW_TEXT_W {
                lines.push(std::mem::take(&mut chunk));
            }
            chunk.push(ch);
        }
        if !chunk.is_empty() {
            lines.push(chunk);
        }
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            while !last.is_empty() && rig.width(Face::Body, &format!("{last}…"), SCALE) > ROW_TEXT_W
            {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
}

/// The box of one touch row: its wrapped lines and the rectangle that
/// holds them, in book coordinates.
struct RowBox {
    lines: Vec<String>,
    y: f32,
    h: f32,
}

/// Lays the touch rows out under the bar. Each row wraps its label to
/// `ROW_MAX_LINES` lines at most. When the rows do not fit the touch page
/// the gap shrinks first, then the padding of the rows, and only then the
/// line count drops. One line per row is the last resort.
unsafe fn layout_rows(rig: &Rig, rows: &[(String, Action)]) -> Vec<RowBox> {
    let avail = ROW_BOTTOM - ROW_TOP;
    let mut gap = ROW_GAP;
    let mut pad = ROW_PAD;
    let mut max_lines = ROW_MAX_LINES;
    loop {
        let lines: Vec<Vec<String>> = rows
            .iter()
            .map(|(label, _)| row_lines(rig, label, max_lines))
            .collect();
        let heights: Vec<f32> = lines
            .iter()
            .map(|lines| lines.len() as f32 * LINE_H + pad * 2.0)
            .collect();
        let total = heights.iter().sum::<f32>() + gap * rows.len().saturating_sub(1) as f32;
        if total <= avail {
            let mut y = ROW_TOP;
            let mut boxes = Vec::with_capacity(rows.len());
            for (lines, h) in lines.into_iter().zip(heights) {
                boxes.push(RowBox { lines, y, h });
                y += h + gap;
            }
            return boxes;
        }
        if gap > 2.0 {
            gap = (gap - 2.0).max(2.0);
        } else if pad > ROW_PAD_MIN {
            pad -= 1.0;
        } else if max_lines > 1 {
            // One line fewer, with the full gap and padding back.
            max_lines -= 1;
            gap = ROW_GAP;
            pad = ROW_PAD;
        } else {
            // More rows than the page holds even at one line: pack them
            // tight, so the bottom rows stay tappable.
            let step = avail / rows.len().max(1) as f32;
            return rows
                .iter()
                .enumerate()
                .map(|(i, (label, _))| RowBox {
                    lines: row_lines(rig, label, 1),
                    y: ROW_TOP + step * i as f32,
                    h: (step - 1.0).max(LINE_H),
                })
                .collect();
        }
    }
}

/// Fits a one-line label into `max_w`: the scale drops by steps, no lower
/// than `min_scale`, and a label still too wide loses its tail to an
/// ellipsis. The label and the scale it draws at come back together.
unsafe fn fit_text(
    rig: &Rig,
    face: Face,
    text: &str,
    scale: f32,
    min_scale: f32,
    max_w: f32,
) -> (String, f32) {
    let mut fitted = scale;
    while fitted > min_scale && rig.width(face, text, fitted) > max_w {
        fitted = (fitted - 0.05).max(min_scale);
    }
    if rig.width(face, text, fitted) <= max_w {
        return (text.to_owned(), fitted);
    }
    let mut short = String::new();
    for ch in text.chars() {
        let mut candidate = short.clone();
        candidate.push(ch);
        candidate.push('…');
        if rig.width(face, &candidate, fitted) > max_w {
            break;
        }
        short.push(ch);
    }
    short.push('…');
    (short, fitted)
}

/// Adds a picture or card of `slots` lines. When the block would cross a
/// page boundary, blank lines fill the rest of the page first, so the picture
/// or card always draws whole.
fn push_block(lines: &mut Vec<PageLine>, slots: usize, first: PageLine) {
    let used = lines.len() % LINES_PER_PAGE;
    if used > 0 && used + slots > LINES_PER_PAGE {
        for _ in used..LINES_PER_PAGE {
            lines.push(PageLine::plain("", false));
        }
    }
    lines.push(first);
    for _ in 1..slots {
        lines.push(PageLine::plain("", false));
    }
}

/// True when the decode thread is working on `name`.
fn picture_loading(pending: &Option<(String, mpsc::Receiver<Decoded>)>, name: &str) -> bool {
    pending.as_ref().is_some_and(|(queued, _)| queued == name)
}

/// True when the decode of `name` is running, or waits behind the one
/// decode the thread handles at a time. The next starts on the redraw that
/// records the previous result.
fn picture_waiting(
    pending: &Option<(String, mpsc::Receiver<Decoded>)>,
    picture_cache: &images::Cache,
    story: Option<&Story>,
    name: &str,
) -> bool {
    picture_loading(pending, name)
        || (pending.is_some()
            && !picture_cache.tried(name)
            && story.is_some_and(|story| story.images.contains_key(name)))
}

/// Makes the picture of `name` available when the game carries it: imports
/// the converted texture from the game's art folder, or starts the PNG
/// decode thread for a picture inside the archive. The caller draws the
/// cached image, or a placeholder while the thread runs. Only one PNG
/// decodes at a time; a picture that waits starts on a later redraw.
unsafe fn ensure_picture(
    name: &str,
    story: Option<&Story>,
    picture_cache: &mut images::Cache,
    pending: &mut Option<(String, mpsc::Receiver<Decoded>)>,
) {
    if !picture_cache.tried(name) {
        if let Some(path) = story.and_then(|story| story.art_path(name)) {
            if let Some(image) = images::load_t3x_art(&path) {
                picture_cache.insert(name, Some(image));
            }
        }
    }
    if !picture_cache.tried(name) && pending.is_none() {
        if let Some(bytes) = story.and_then(|story| story.images.get(name)).cloned() {
            let (sender, receiver) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = sender.send(unsafe { images::decode_rgba(&bytes) });
            });
            *pending = Some((name.to_owned(), receiver));
        }
    }
}

/// Marks the cache name of a picture that is made for one box size. No file
/// name has it.
const SMALL: char = '\n';
/// The small pictures to keep before the ones out of sight go.
const MAX_SMALL: usize = 64;

/// The cache name of a picture at the size of its box.
fn small_name(name: &str, (w, h): (u32, u32)) -> String {
    format!("{name}{SMALL}{w}x{h}")
}

/// `ensure_picture` for the small pictures of a board. A converted texture
/// loads whole, and a PNG shrinks to its box on the decode thread.
unsafe fn ensure_small_picture(
    name: &str,
    size: (u32, u32),
    story: Option<&Story>,
    picture_cache: &mut images::Cache,
    pending: &mut Option<(String, mpsc::Receiver<Decoded>)>,
) {
    if story.is_some_and(|story| story.art_path(name).is_some()) {
        ensure_picture(name, story, picture_cache, pending);
        return;
    }
    let small = small_name(name, size);
    if picture_cache.tried(&small) || pending.is_some() {
        return;
    }
    if let Some(bytes) = story.and_then(|story| story.images.get(name)).cloned() {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let decoded = unsafe { images::decode_rgba(&bytes) };
            let _ = sender.send(decoded.map(|(pixels, w, h)| images::shrink(&pixels, w, h, size)));
        });
        *pending = Some((small, receiver));
    }
}

/// Draws the item thumbnail of the inventory list in its column, or a washed
/// box while the decode runs.
unsafe fn draw_thumb(image: Option<&images::Image>, loading: bool, y: f32) {
    if let Some(image) = image {
        let w = image.subtex.width as f32;
        let h = image.subtex.height as f32;
        let scale = (THUMB_W / w).min(THUMB_H / h).min(1.0);
        let x = TEXT_X + (THUMB_W - w * scale) / 2.0;
        let top = y + (THUMB_H - h * scale) / 2.0;
        draw_image_at(
            C2D_Image {
                tex: image.tex,
                subtex: &image.subtex,
            },
            x,
            top,
            0.55,
            scale,
            scale,
        );
    } else if loading {
        rect_solid(TEXT_X, y, 0.5, THUMB_W, THUMB_H, WASH);
    }
}

/// Draws a picture at the largest size that fits a box, in its middle.
unsafe fn draw_picture_in(
    image: &images::Image,
    (x, y): (f32, f32),
    (box_w, box_h): (f32, f32),
    z: f32,
) {
    let w = image.subtex.width as f32;
    let h = image.subtex.height as f32;
    let scale = (box_w / w).min(box_h / h).min(1.0);
    draw_image_at(
        C2D_Image {
            tex: image.tex,
            subtex: &image.subtex,
        },
        x + (box_w - w * scale) / 2.0,
        y + (box_h - h * scale) / 2.0,
        z,
        scale,
        scale,
    );
}

/// The bar of an extension page, across the reading column.
unsafe fn draw_bar(value: i32, max: i32, y: f32) {
    rect_solid(TEXT_X, y, 0.55, PROSE_MAX_W, 8.0, INK);
    rect_solid(TEXT_X + 1.0, y + 1.0, 0.56, PROSE_MAX_W - 2.0, 6.0, PAPER);
    let filled = if max > 0 {
        (value as f32 / max as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    rect_solid(
        TEXT_X + 2.0,
        y + 2.0,
        0.57,
        (PROSE_MAX_W - 4.0) * filled,
        4.0,
        INK,
    );
}

/// The paper card and double rule of the Saves dialog on the reading page.
/// The lines start at PROSE_TOP; the card leaves one line of room above and
/// below them.
unsafe fn draw_dialog_frame(lines_on_page: usize) {
    if lines_on_page == 0 {
        return;
    }
    let x = TEXT_X - 6.0;
    let y = PROSE_TOP - 3.0;
    let w = PROSE_MAX_W + 12.0;
    let h = (lines_on_page as f32 * LINE_H + 8.0).min(FOOT_Y - y - 6.0);
    rect_solid(x, y, 0.5, w, h, PAPER);
    // The dark outline, then the faint inner rule, like the desktop dialog.
    for (left, top, width, height) in [
        (x, y, w, 1.2),
        (x, y + h - 1.2, w, 1.2),
        (x, y, 1.2, h),
        (x + w - 1.2, y, 1.2, h),
    ] {
        rect_solid(left, top, 0.52, width, height, INK);
    }
    let (ix, iy, iw, ih) = (x + 4.0, y + 4.0, w - 8.0, h - 8.0);
    for (left, top, width, height) in [
        (ix, iy, iw, 1.0),
        (ix, iy + ih - 1.0, iw, 1.0),
        (ix, iy, 1.0, ih),
        (ix + iw - 1.0, iy, 1.0, ih),
    ] {
        rect_solid(left, top, 0.53, width, height, RULE);
    }
}

/// The map ribbon: the map label centred above the framed plate, in the
/// serif face at a larger scale like the desktop theme's ribbon.
unsafe fn draw_map_ribbon(rig: &Rig, label: &str, y: f32) {
    let (text, scale) = fit_text(
        rig,
        Face::Body,
        label,
        MAP_RIBBON_SCALE,
        SCALE_HINT,
        PROSE_MAX_W - 16.0,
    );
    let w = rig.width(Face::Body, &text, scale);
    let parsed = rig.parse(&text, Face::Body);
    let draw_scale = rig.draw_scale(Face::Body, &text, scale);
    C2D_DrawText(
        &parsed,
        C2D_WITH_COLOR,
        120.0 - w / 2.0,
        y + (MAP_RIBBON_H - 30.0 * scale) / 2.0,
        0.6,
        draw_scale,
        draw_scale,
        INK,
    );
}

/// The double rule and corner bosses around the map plate, after the
/// desktop theme's book frame.
unsafe fn draw_map_frame(x: f32, y: f32, w: f32, h: f32) {
    for (left, top, width, height) in [
        (x, y, w, 1.2),
        (x, y + h - 1.2, w, 1.2),
        (x, y, 1.2, h),
        (x + w - 1.2, y, 1.2, h),
    ] {
        rect_solid(left, top, 0.52, width, height, INK);
    }
    let (ix, iy, iw, ih) = (x + 4.0, y + 4.0, w - 8.0, h - 8.0);
    for (left, top, width, height) in [
        (ix, iy, iw, 1.0),
        (ix, iy + ih - 1.0, iw, 1.0),
        (ix, iy, 1.0, ih),
        (ix + iw - 1.0, iy, 1.0, ih),
    ] {
        rect_solid(left, top, 0.53, width, height, RULE);
    }
    for (cx, cy) in [
        (x + 5.0, y + 5.0),
        (x + w - 5.0, y + 5.0),
        (x + 5.0, y + h - 5.0),
        (x + w - 5.0, y + h - 5.0),
    ] {
        circle_solid(cx, cy, 0.54, 3.0, INK);
        circle_solid(cx, cy, 0.55, 1.2, PAPER);
    }
}

/// Draws the fight card over its lines: the player on the left and the enemy
/// on the right, each with a washed name when close to defeat, a life bar,
/// and the hit points and attack line; the swords mark separates them.
unsafe fn draw_fight_card(
    rig: &Rig,
    marks: &mut dice::Faces,
    combat: &oink_ui::content::CombatScene,
    y: f32,
) {
    rect_solid(TEXT_X, y, 0.55, PROSE_MAX_W, 1.0, RULE);
    rect_solid(TEXT_X, y + FIGHT_H - 1.0, 0.55, PROSE_MAX_W, 1.0, RULE);
    if let Some(face) = marks.get("swords") {
        let image = face.image;
        let w = (*image.subtex).width as f32;
        let h = (*image.subtex).height as f32;
        draw_image_at(
            image,
            120.0 - w / 2.0,
            y + (FIGHT_H - h) / 2.0,
            0.6,
            1.0,
            1.0,
        );
    }
    for (fighter, right) in [(&combat.player, false), (&combat.enemy, true)] {
        let col_x = if right {
            TEXT_RIGHT - FIGHT_COL_W
        } else {
            TEXT_X
        };
        let low = fighter.hp_max > 0 && fighter.hp * 4 <= fighter.hp_max;
        let (name, name_scale) = fit_text(
            rig,
            Face::Body,
            &fighter.name,
            SCALE,
            SCALE_HINT,
            FIGHT_COL_W,
        );
        let name_w = rig.width(Face::Body, &name, name_scale);
        let name_x = if right { TEXT_RIGHT - name_w } else { col_x };
        if low {
            rect_solid(
                name_x - 2.0,
                y + 7.0,
                0.55,
                name_w + 4.0,
                LINE_H - 1.0,
                WASH,
            );
        }
        let parsed = rig.parse(&name, Face::Body);
        let draw_scale = rig.draw_scale(Face::Body, &name, name_scale);
        for offset in [0.0, 0.6] {
            C2D_DrawText(
                &parsed,
                C2D_WITH_COLOR,
                name_x + offset,
                y + 7.0,
                0.6,
                draw_scale,
                draw_scale,
                INK,
            );
        }
        // The life bar: a dark outline, then the HP fraction from the left
        // for the player and from the right for the enemy.
        let bar_y = y + 26.0;
        rect_solid(col_x, bar_y, 0.55, FIGHT_COL_W, 8.0, INK);
        rect_solid(
            col_x + 1.0,
            bar_y + 1.0,
            0.56,
            FIGHT_COL_W - 2.0,
            6.0,
            PAPER,
        );
        let fraction = if fighter.hp_max > 0 {
            (fighter.hp as f32 / fighter.hp_max as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fill_w = (FIGHT_COL_W - 4.0).max(0.0) * fraction;
        if fill_w > 0.0 {
            let fill_x = if right {
                col_x + FIGHT_COL_W - 2.0 - fill_w
            } else {
                col_x + 2.0
            };
            rect_solid(fill_x, bar_y + 2.0, 0.57, fill_w, 4.0, INK);
        }
        let stats = format!("{} / {} · {}", fighter.hp, fighter.hp_max, fighter.attack);
        let (stats, stats_scale) = fit_text(rig, Face::Hint, &stats, SCALE_HINT, 0.3, FIGHT_COL_W);
        let stats_w = rig.width(Face::Hint, &stats, stats_scale);
        let stats_x = if right { TEXT_RIGHT - stats_w } else { TEXT_X };
        let stats_text = rig.parse(&stats, Face::Hint);
        let stats_draw = rig.draw_scale(Face::Hint, &stats, stats_scale);
        C2D_DrawText(
            &stats_text,
            C2D_WITH_COLOR,
            stats_x,
            y + 39.0,
            0.6,
            stats_draw,
            stats_draw,
            MUTED_INK,
        );
    }
}

fn main() {
    let apt = Apt::new().unwrap();
    let mut hid = Hid::new().unwrap();
    let gfx = Gfx::new().unwrap();

    // Rust panics show through the error applet instead of a bare abort.
    ctru::set_panic_hook(true);

    unsafe {
        play(&apt, &mut hid, &gfx);
    }
}

/// The decoded pixels of one PNG, reported by the decode thread.
type Decoded = Result<(Vec<u8>, u32, u32), String>;

/// The text for citro2d. A game can carry a zero character, which would end it.
fn c_text(text: &str) -> CString {
    let bytes = text.bytes().filter(|byte| *byte != 0).collect::<Vec<_>>();
    CString::new(bytes).unwrap_or_default()
}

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
    let caption = rig.parse("powered by oink", Face::Body);
    let caption_scale = rig.draw_scale(Face::Body, "powered by oink", SCALE);
    C2D_DrawText(
        &caption,
        C2D_WITH_COLOR | C2D_ALIGN_CENTER,
        120.0,
        330.0,
        0.6,
        caption_scale,
        caption_scale,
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
    // The paper grain of the pages, converted from the desktop theme by
    // `make 3ds-paper`. Kept alive for the whole session, like the logo and
    // the dice faces: the GPU reads the pixels after the frame ends.
    let paper_tex = images::load_t3x_art("romfs:/page.t3x");

    // The splash goes up before the library scan, and the scan happens
    // behind it: the LCD keeps the frame until the first page replaces
    // it. The logo lives for the whole session, like the dice faces and
    // the scene art: the GPU reads its pixels after the frame ends.
    let splash_logo = images::load_t3x_art("romfs:/logo.t3x");
    splash(&rig, top, bottom, splash_logo.as_ref());
    let splash_start = osGetTime();

    // The built-in game of the romfs, read for its title and its save key
    // only: the story opens on the tap, not at boot. One build is one
    // built-in game, so the archive keeps its fixed name.
    let (builtin, mut library_notice) = match builtin_entry() {
        Ok(entry) => (entry, None),
        Err(error) => (
            LibraryEntry {
                label: String::from("Built-in game"),
                path: String::from(BUILTIN_PATH),
                save_key: String::new(),
            },
            Some(error),
        ),
    };
    let mut library = scan_library(&builtin);
    let mut library_page = 0usize;
    while osGetTime().saturating_sub(splash_start) < BOOT_SPLASH_MS {
        gfx.wait_for_vblank();
    }

    // The state: no story until a tap opens one, and the library is the
    // place the player starts from. `scene_image` swaps the reading page
    // between the prose and the scene picture.
    let mut story: Option<Story> = None;
    let mut current: Option<GameRef> = None;
    let mut view = VIEW_LIBRARY;
    let mut scene_image = false;
    let mut page = 0usize;
    let mut pages;
    let mut choice_page = 0usize;
    let mut item_page = 0usize;
    // The first line of every inventory entry on the reading page of the
    // list. The list and the reading page follow each other through it.
    let mut inventory_starts: Vec<usize> = Vec::new();
    let mut selected_item: Option<String> = None;
    let mut item_image = false;
    // The fight pick list the touch page shows, and the last action that
    // failed, shown under the prose. Both clear on the next scene.
    let mut combat_menu: Option<CombatMenu> = None;
    let mut scene_error: Option<String> = None;
    let mut picture_cache = images::Cache::new();
    let mut dice_faces = dice::Faces::new("dice");
    let mut marks = dice::Faces::new("marks");
    // The picture decoding on its own thread: one name at a time, with the
    // channel reporting the decoded pixels back to the loop.
    let mut pending: Option<(String, mpsc::Receiver<Decoded>)> = None;
    // The wrapped scene, cached until the story changes: the shoulder
    // cycling returns to the scene without re-wrapping the prose.
    let mut scene_lines: Option<Vec<PageLine>> = None;
    // The last save or load failure, shown in the saves panel.
    let mut saves_error: Option<String> = None;
    // The settings of the Saves dialog and the dice card motion they drive.
    let mut dice_motion = saves::Settings::load().dice_animation;
    let mut dice_start: u64 = 0;
    let mut dice_was_shown = false;
    let mut dice_was_animating = false;
    let mut current_lines: Vec<PageLine> = Vec::new();
    // The extension page on show, the part of it on the touch page, and
    // whether the last one failed: a failed standard page shows the error
    // and the plain page.
    let mut extension_page: Option<extension::Page>;
    let mut extension_failed;
    let mut extension_screen = 0usize;
    let mut was_touching = false;
    // The frames since the last touch sample, and the cooldown that
    // closes the press edge. The resistive panel drops stray samples
    // while the stylus stays down and bounces at the lift: the quiet
    // count turns both into noise, so one tap fires one action.
    let mut quiet_frames: u32 = RELEASE_FRAMES;
    let mut touch_cooldown = 0u32;
    let mut dirty = true;

    // Wraps the lines of the current view and counts the pages. The library
    // lists the titles of its touch page; the scene shows the prose blocks;
    // a menu shows its panel. Runs after every story change and every view
    // switch.
    macro_rules! relayout {
        () => {
            current_lines.clear();
            inventory_starts.clear();
            extension_page = None;
            extension_failed = false;
            let drawn = story.as_ref().and_then(|story| {
                let name = story.ui.pages.name(page_of(view)?);
                Some((story, story.extension_page(name)?))
            });
            match drawn {
                Some((story, Ok(page))) => {
                    let laid_out = extension::Page::new(&rig, page, Vec::new(), &|name| {
                        story.has_picture(name)
                    });
                    current_lines.clone_from(&laid_out.lines);
                    for block in &story.page_notes {
                        current_lines.push(PageLine::plain("", false));
                        push_story_block(&rig, &mut current_lines, block);
                    }
                    if let Some(error) = scene_error.as_ref() {
                        current_lines.push(PageLine::plain("", false));
                        for line in wrap(&rig, &format!("Error: {error}"), SCALE, PROSE_MAX_W) {
                            current_lines.push(PageLine::plain(line, false));
                        }
                    }
                    extension_page = Some(laid_out);
                }
                Some((_, Err(error))) => {
                    extension_failed = true;
                    for line in wrap(&rig, &format!("Error: {error}"), SCALE, PROSE_MAX_W) {
                        current_lines.push(PageLine::plain(line, false));
                    }
                    current_lines.push(PageLine::plain("", false));
                }
                None => {}
            }
            if extension_page.is_some() {
                // The extension draws the whole page.
            } else if view == VIEW_LIBRARY {
                // The library page lists the titles of this touch page, so
                // the reading page and the rows never disagree.
                current_lines.push(PageLine::plain("Bundles", true));
                let start = library_page * CHOICES_PER_PAGE;
                for (i, entry) in library
                    .iter()
                    .skip(start)
                    .take(CHOICES_PER_PAGE)
                    .enumerate()
                {
                    let mark = if current
                        .as_ref()
                        .is_some_and(|game| game.save_key == entry.save_key)
                    {
                        "* "
                    } else {
                        "  "
                    };
                    let label = format!("{mark}{}. {}", start + i + 1, entry.label);
                    for line in wrap(&rig, &label, SCALE, PROSE_MAX_W) {
                        current_lines.push(PageLine::plain(line, true));
                    }
                }
                if library.len() > CHOICES_PER_PAGE {
                    current_lines.push(PageLine::plain(
                        format!("{} titles in all", library.len()),
                        false,
                    ));
                }
                if let Some(notice) = library_notice.as_ref() {
                    current_lines.push(PageLine::plain("", false));
                    for line in wrap(&rig, &format!("Error: {notice}"), SCALE, PROSE_MAX_W) {
                        current_lines.push(PageLine::plain(line, false));
                    }
                }
                current_lines.push(PageLine::plain("", false));
                current_lines.push(PageLine::plain(
                    if story.is_some() {
                        "Tap a title to play. SELECT returns to the game."
                    } else {
                        "Tap a title to play."
                    },
                    false,
                ));
            } else if view == VIEW_SCENE {
                if let Some(cached) = scene_lines.as_ref() {
                    current_lines.clone_from(cached);
                } else {
                    if let Some(story) = story.as_ref() {
                        for (i, block) in story.blocks.iter().enumerate() {
                            if i > 0 {
                                current_lines.push(PageLine::plain("", false));
                            }
                            if block.mark == Some(Mark::Swords) && story.combat().is_some() {
                                push_block(
                                    &mut current_lines,
                                    FIGHT_SLOTS,
                                    PageLine::block(PageBlock::Fight),
                                );
                                continue;
                            }
                            push_story_block(&rig, &mut current_lines, block);
                        }
                    } else {
                        current_lines.push(PageLine::plain("Choose a game in the library.", true));
                        current_lines.push(PageLine::plain("", false));
                        current_lines.push(PageLine::plain("Press SELECT to open it.", false));
                    }
                    let page = story
                        .as_ref()
                        .and_then(|story| Some((story, story.scene.extension.clone()?)));
                    if let Some((story, page)) = page {
                        let before = std::mem::take(&mut current_lines);
                        let laid_out = extension::Page::new(&rig, page, before, &|name| {
                            story.has_picture(name)
                        });
                        current_lines.clone_from(&laid_out.lines);
                        extension_page = Some(laid_out);
                    }
                    if let Some(error) = scene_error.as_ref() {
                        current_lines.push(PageLine::plain("", false));
                        for line in wrap(&rig, &format!("Error: {error}"), SCALE, PROSE_MAX_W) {
                            current_lines.push(PageLine::plain(line, false));
                        }
                    }
                    if extension_page.is_none() {
                        scene_lines = Some(current_lines.clone());
                    }
                }
            } else if view == VIEW_SAVES {
                // The Saves dialog: bookmarks, then the settings, inside the
                // frame the render draws around these lines.
                current_lines.push(PageLine::plain("", false));
                current_lines.push(PageLine::plain("Bookmarks", true));
                if let Some(error) = saves_error.as_ref() {
                    for line in wrap(&rig, &format!("Error: {error}"), SCALE, PROSE_MAX_W) {
                        current_lines.push(PageLine::plain(line, false));
                    }
                    current_lines.push(PageLine::plain("", false));
                }
                if let Some(current) = current.as_ref() {
                    for slot in 0..saves::SLOTS {
                        let label = saves::slot_info(&saves::slot_path(&current.save_key, slot));
                        match label {
                            Some(label) => {
                                let text = format!("Slot {}  {label}", slot + 1);
                                let (text, _) =
                                    fit_text(&rig, Face::Body, &text, SCALE, SCALE, PROSE_MAX_W);
                                current_lines.push(PageLine::plain(text, false));
                            }
                            None => {
                                let text = format!("Slot {}  empty", slot + 1);
                                current_lines.push(PageLine::styled(text, story::HINT, false));
                            }
                        }
                    }
                    current_lines.push(PageLine::plain("", false));
                    let auto = saves::slot_info(&saves::autosave_path(&current.save_key))
                        .unwrap_or_else(|| String::from("empty"));
                    let (auto, _) = fit_text(
                        &rig,
                        Face::Body,
                        &format!("Autosave: {auto}"),
                        SCALE,
                        SCALE,
                        PROSE_MAX_W,
                    );
                    current_lines.push(PageLine::plain(auto, false));
                } else {
                    current_lines.push(PageLine::plain("No game is open.", false));
                }
                current_lines.push(PageLine::plain("", false));
                for line in wrap(
                    &rig,
                    "oink also saves by itself after every choice.",
                    SCALE,
                    PROSE_MAX_W,
                ) {
                    current_lines.push(PageLine::styled(line, story::HINT, false));
                }
                current_lines.push(PageLine::plain("", false));
                current_lines.push(PageLine::plain("Settings", true));
                let motion = format!("Dice animation: {}", if dice_motion { "On" } else { "Off" });
                current_lines.push(PageLine::plain(motion, false));
                current_lines.push(PageLine::plain("", false));
            } else if let Some(story) = story.as_ref() {
                if view == VIEW_INVENTORY {
                    match &selected_item {
                        // The item page: the name, description, weight, tags,
                        // and count from the rulebook and the character.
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
                            for (text, heading) in lines {
                                for wrapped in wrap(&rig, &text, SCALE, PROSE_MAX_W) {
                                    current_lines.push(PageLine::plain(wrapped, heading));
                                }
                            }
                        }
                        // The inventory list: each entry shows its name,
                        // description, and weight, with the thumbnail on
                        // the left and the first lines wrapped beside it,
                        // like the desktop item rows.
                        None => {
                            let entries = story.inventory_entries();
                            if entries.is_empty() {
                                for line in story.inventory_lines() {
                                    for wrapped in wrap(&rig, &line.text, SCALE, PROSE_MAX_W) {
                                        current_lines.push(PageLine::plain(wrapped, line.heading));
                                    }
                                }
                            } else {
                                for (index, entry) in entries.iter().enumerate() {
                                    if index > 0 {
                                        current_lines.push(PageLine::plain("", false));
                                    }
                                    let mut name = entry.name.clone();
                                    if entry.count > 1 {
                                        name.push_str(&format!(" x{}", entry.count));
                                    }
                                    let mut pieces = vec![Piece {
                                        text: name,
                                        look: story::BOLD,
                                    }];
                                    if let Some(description) = entry
                                        .description
                                        .as_deref()
                                        .map(str::trim)
                                        .filter(|text| !text.is_empty())
                                    {
                                        pieces.push(Piece {
                                            text: format!("\n{description}"),
                                            look: Look::default(),
                                        });
                                    }
                                    if entry.weight > 0 {
                                        pieces.push(Piece {
                                            text: format!("\nWeight: {}", entry.weight),
                                            look: story::MUTED,
                                        });
                                    }
                                    let image = entry.image.as_deref();
                                    if image.is_some() {
                                        let used = current_lines.len() % LINES_PER_PAGE;
                                        if used > 0 && used + THUMB_SLOTS > LINES_PER_PAGE {
                                            for _ in used..LINES_PER_PAGE {
                                                current_lines.push(PageLine::plain("", false));
                                            }
                                        }
                                    }
                                    let start = current_lines.len();
                                    inventory_starts.push(start);
                                    let wrapped = match image {
                                        Some(_) => wrap_pieces_with(&rig, &pieces, SCALE, |line| {
                                            if line < THUMB_SLOTS {
                                                THUMB_TEXT_W
                                            } else {
                                                PROSE_MAX_W
                                            }
                                        }),
                                        None => wrap_pieces(&rig, &pieces, SCALE, PROSE_MAX_W),
                                    };
                                    for (n, spans) in wrapped.into_iter().enumerate() {
                                        let beside = image.is_some() && n < THUMB_SLOTS;
                                        current_lines.push(PageLine {
                                            spans,
                                            heading: false,
                                            mark: None,
                                            indent: if beside { THUMB_INDENT } else { 0.0 },
                                            block: image.filter(|_| n == 0).map(|name| {
                                                PageBlock::Thumb {
                                                    name: name.to_owned(),
                                                }
                                            }),
                                        });
                                    }
                                    if image.is_some() {
                                        let produced = current_lines.len() - start;
                                        for _ in produced..THUMB_SLOTS {
                                            current_lines.push(PageLine::plain("", false));
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    let panel: Vec<(String, bool)> = match view {
                        VIEW_SHEET => story
                            .sheet_lines()
                            .into_iter()
                            .map(|line| (line.text, line.heading))
                            .collect(),
                        VIEW_MAP => story
                            .map_lines()
                            .into_iter()
                            .map(|line| (line.text, line.heading))
                            .collect(),
                        VIEW_LOG => story
                            .log_lines()
                            .into_iter()
                            .map(|line| (line.text, line.heading))
                            .collect(),
                        _ => Vec::new(),
                    };
                    for (text, heading) in panel {
                        for wrapped in wrap(&rig, &text, SCALE, PROSE_MAX_W) {
                            current_lines.push(PageLine::plain(wrapped, heading));
                        }
                    }
                }
            }
            pages = current_lines.len().div_ceil(LINES_PER_PAGE).max(1);
            page = page.min(pages - 1);
            extension_screen = extension_page
                .as_ref()
                .map_or(0, |page| extension_screen.min(page.last_screen()));
        };
    }
    relayout!();

    while apt.main_loop() {
        hid.scan_input();
        let keys = hid.keys_down();
        if keys.contains(KeyPad::START) {
            break;
        }

        // The shoulder buttons cycle the reading views. The library stays
        // out of the rotation: SELECT opens it. hidKeysDown is the press
        // edge, so one press steps once. ZL and ZR join on New models.
        let views = story_views(story.as_ref());
        let cycle = if keys.contains(KeyPad::R) || keys.contains(KeyPad::ZR) {
            1
        } else if keys.contains(KeyPad::L) || keys.contains(KeyPad::ZL) {
            views.len() - 1
        } else {
            0
        };
        if cycle != 0 && view != VIEW_LIBRARY {
            let at = views.iter().position(|shown| *shown == view).unwrap_or(0);
            view = views[(at + cycle) % views.len()];
            extension_screen = 0;
            if let Some(story) = story.as_mut() {
                story.page_notes.clear();
            }
            if view != VIEW_SCENE {
                scene_image = false;
            }
            if view != VIEW_INVENTORY {
                selected_item = None;
                item_image = false;
            }
            // A view opens on its first page, and the inventory list on
            // its first items.
            item_page = 0;
            combat_menu = None;
            scene_error = None;
            page = 0;
            dirty = true;
            relayout!();
        }

        // SELECT opens the library, and inside the library it returns to
        // the open game. The boot starts here with no story open: one
        // build carries one game, and the player chooses it.
        if keys.contains(KeyPad::SELECT) {
            if view == VIEW_LIBRARY {
                if story.is_some() {
                    view = VIEW_SCENE;
                    combat_menu = None;
                    scene_error = None;
                    page = 0;
                    dirty = true;
                    relayout!();
                }
            } else {
                library = scan_library(&builtin);
                library_page = 0;
                library_notice = None;
                combat_menu = None;
                scene_error = None;
                page = 0;
                view = VIEW_LIBRARY;
                dirty = true;
                relayout!();
            }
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
                let image = result
                    .and_then(|(pixels, w, h)| unsafe {
                        images::upload_rgba(&pixels, w, h, name.contains(SMALL))
                    })
                    .ok();
                picture_cache.insert(&name, image);
            }
            dirty = true;
        }

        // The dice card motion: while the overlay shows and animation is on,
        // the loop redraws every vblank until the dice settle, then once more
        // for the settled card. The motion starts when the overlay appears,
        // after the action handling below.
        let dice_present = view == VIEW_SCENE
            && story
                .as_ref()
                .is_some_and(|story| story.dice_check().is_some());
        let dice_animating = if dice_present && dice_motion {
            let count = story
                .as_ref()
                .and_then(|story| story.dice_check())
                .and_then(|check| check.dice.as_ref())
                .map_or(0, |roll| roll.dice.len());
            let anim_ms = DICE_ANIM_MS + count.saturating_sub(1) as u64 * DICE_STAGGER_MS;
            osGetTime().saturating_sub(dice_start) < anim_ms
        } else {
            false
        };
        if dice_animating || dice_was_animating {
            dirty = true;
        }
        dice_was_animating = dice_animating;

        // One iteration per state change: the loop idles at the vblank
        // until something happens, like on e-ink, and the rows below (with
        // their SD reads) run only when the state actually changed.
        if !dirty {
            gfx.wait_for_vblank();
            continue;
        }
        dirty = false;

        // The dice overlay owns the touch while it shows: one Continue
        // per check.
        let mut dice_shown = view == VIEW_SCENE
            && story
                .as_ref()
                .is_some_and(|story| story.dice_check().is_some());

        // True while the reading page shows a picture or the dice overlay:
        // the page-turn entries stay away then, like the old strip arrows.
        macro_rules! pages_blocked {
            () => {{
                let map_picture = view == VIEW_MAP
                    && extension_page.is_none()
                    && !extension_failed
                    && story
                        .as_ref()
                        .is_some_and(|story| story.map_picture().is_some());
                dice_shown
                    || (view == VIEW_SCENE && scene_image)
                    || (view == VIEW_INVENTORY && item_image)
                    || map_picture
            }};
        }
        // The labelled page-turn rows of the touch list. The library turns
        // its title list; every other view turns the reading page. They sit
        // under the choices or entries of the view.
        macro_rules! page_rows {
            () => {{
                let mut page_rows: Vec<(String, Action)> = Vec::new();
                if !pages_blocked!() {
                    if view == VIEW_LIBRARY {
                        if (library_page + 1) * CHOICES_PER_PAGE < library.len() {
                            page_rows.push(("Next page →".to_owned(), Action::NextGames));
                        }
                        if library_page > 0 {
                            page_rows.push(("← Previous page".to_owned(), Action::PreviousGames));
                        }
                    } else if story.is_some() {
                        if page + 1 < pages {
                            page_rows.push(("Next page →".to_owned(), Action::PageForward));
                        }
                        if page > 0 {
                            page_rows.push(("← Previous page".to_owned(), Action::PageBack));
                        }
                    }
                }
                page_rows
            }};
        }

        // The rows of the touch page for the state being shown, with their
        // actions. An ended story offers a restart; a menu offers only the
        // close entry. Built as a macro so an action can rebuild them after
        // it mutates the state.
        macro_rules! build_rows {
            () => {{
                let mut rows: Vec<(String, Action)> = Vec::new();
                match view {
                    _ if extension_page.is_some() => {}
                    // The fight pick list: the consumables of "use item",
                    // or the spells of "special". A list with nothing in it
                    // still offers Back, so the tap never looks lost.
                    VIEW_SCENE if combat_menu.is_some() => {
                        let mut picks: Vec<String> = Vec::new();
                        if let Some(story) = story.as_ref().filter(|story| story.in_combat()) {
                            picks = match combat_menu {
                                Some(CombatMenu::Items) => story.combat_items(),
                                Some(CombatMenu::Spells) => story.combat_spells(),
                                None => Vec::new(),
                            }
                            .into_iter()
                            .map(|(_, name)| name)
                            .collect();
                        }
                        if picks.is_empty() {
                            rows.push((
                                match combat_menu {
                                    Some(CombatMenu::Items) => "Nothing to use",
                                    _ => "Nothing to cast",
                                }
                                .to_owned(),
                                Action::CombatMenuBack,
                            ));
                        } else {
                            let start = choice_page * CHOICES_PER_PAGE;
                            let label = match combat_menu {
                                Some(CombatMenu::Items) => "Use",
                                _ => "Cast",
                            };
                            for (i, name) in
                                picks.iter().skip(start).take(CHOICES_PER_PAGE).enumerate()
                            {
                                let index = start + i;
                                let action = match combat_menu {
                                    Some(CombatMenu::Items) => Action::CombatItem(index),
                                    _ => Action::CombatSpell(index),
                                };
                                rows.push((format!("{label} {name}"), action));
                            }
                            if start + CHOICES_PER_PAGE < picks.len() {
                                rows.push(("More →".to_owned(), Action::MoreChoices));
                            }
                            if choice_page > 0 {
                                rows.push(("← Previous".to_owned(), Action::LessChoices));
                            }
                        }
                        rows.push(("Back".to_owned(), Action::CombatMenuBack));
                    }
                    VIEW_SCENE => {
                        let choices = story
                            .as_ref()
                            .map(|story| story.choice_texts())
                            .unwrap_or_default();
                        let last_page = page + 1 >= pages;
                        if last_page {
                            if story.as_ref().is_some_and(|story| story.ended()) {
                                rows.push(("Restart".to_owned(), Action::Restart));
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
                            }
                            if choice_page > 0 {
                                rows.push(("← Previous choices".to_owned(), Action::LessChoices));
                            }
                            if story
                                .as_ref()
                                .is_some_and(|story| story.page_picture().is_some())
                            {
                                rows.push(("Show picture".to_owned(), Action::ShowImage));
                            }
                        }
                    }
                    VIEW_INVENTORY => {
                        if let Some(id) = &selected_item {
                            // The item page: back, plus the picture entry when the
                            // item carries one.
                            if item_image {
                                rows.push(("Back to details".to_owned(), Action::BackToItemDetail));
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
                            }
                            if item_page > 0 {
                                rows.push(("← Previous items".to_owned(), Action::LessItems));
                            }
                        }
                    }
                    // The saves panel: three slots to save into, and the slots that
                    // already hold a save to load from.
                    VIEW_SAVES if story.is_some() => {
                        if let Some(current) = current.as_ref() {
                            for slot in 0..saves::SLOTS {
                                rows.push((
                                    format!("Save to slot {}", slot + 1),
                                    Action::SaveSlot(slot),
                                ));
                            }
                            if saves::slot_info(&saves::autosave_path(&current.save_key)).is_some()
                            {
                                rows.push(("Load autosave".to_owned(), Action::LoadAutosave));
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
                        rows.push((
                            format!("Dice animation: {}", if dice_motion { "On" } else { "Off" }),
                            Action::ToggleAnimation,
                        ));
                    }
                    // The library: the titles of this touch page and a way
                    // back to the open game. The page rows turn the titles.
                    VIEW_LIBRARY => {
                        if story.is_some() {
                            rows.push(("Back to game".to_owned(), Action::CloseMenu));
                        }
                        let start = library_page * CHOICES_PER_PAGE;
                        for (i, entry) in library
                            .iter()
                            .skip(start)
                            .take(CHOICES_PER_PAGE)
                            .enumerate()
                        {
                            rows.push((
                                format!("{}. {}", start + i + 1, entry.label),
                                Action::OpenGame(start + i),
                            ));
                        }
                    }
                    // The other menus have no rows of their own: the strip
                    // tabs drive them, and the descriptions show on the
                    // reading page.
                    _ => {}
                }
                if extension_page.is_none() {
                    rows.extend(page_rows!());
                }
                if dice_shown {
                    rows.clear();
                    rows.push(("Continue".to_owned(), Action::NextDice));
                } else if view == VIEW_SCENE && scene_image {
                    rows.clear();
                    rows.push(("Back to text".to_owned(), Action::BackToText));
                }
                rows
            }};
        }
        // The bottom bar of the touch page: the view tabs when a story is
        // open, across the full width.
        macro_rules! build_strip {
            () => {{
                let mut items = Vec::new();
                if story.is_some() {
                    let tabs = story_views(story.as_ref());
                    let tab_w = 240.0 / tabs.len() as f32;
                    for (index, tab) in tabs.into_iter().enumerate() {
                        let x0 = tab_w * index as f32;
                        items.push(StripItem {
                            x0,
                            x1: x0 + tab_w,
                            tab,
                            action: (view != tab).then_some(Action::ShowView(tab)),
                        });
                    }
                }
                items
            }};
        }
        let mut rows = build_rows!();
        let mut strip_items = build_strip!();

        // The tap: the row or bottom-bar entry hit by the stylus at the
        // press edge, and the action it runs. The boxes come from the same
        // layout the render uses, so a wrapped row and its tap agree.
        let tap_boxes = layout_rows(&rig, &rows);
        let hit_row = |bx: f32, by: f32, row: usize| {
            tap_boxes.get(row).is_some_and(|row_box| {
                (ROW_X0..=ROW_X1).contains(&bx)
                    && (row_box.y..=(row_box.y + row_box.h)).contains(&by)
            })
        };
        let mut tapped: Option<Action> = None;
        if touch_started {
            for (row, (_, action)) in rows.iter().enumerate() {
                if touch.is_some_and(|(bx, by)| hit_row(bx, by, row)) {
                    tapped = Some(*action);
                }
            }
            if let Some(page) = extension_page.as_ref().filter(|_| !dice_shown) {
                tapped = tapped.or(touch.and_then(|at| page.hit(extension_screen, at)));
            }
            for item in &strip_items {
                if let Some(action) = item.action {
                    if touch
                        .is_some_and(|(bx, by)| (item.x0..=item.x1).contains(&bx) && by >= STRIP_Y)
                    {
                        tapped = Some(action);
                    }
                }
            }
            // One action per press: close the edge while the panel
            // settles under the stylus that just landed.
            if tapped.is_some() {
                touch_cooldown = FIRE_COOLDOWN;
            }
        }
        // The result of loading a save: the scene it lands in on success,
        // and the reason in the Saves panel on failure.
        macro_rules! apply_restore {
            ($outcome:expr) => {
                match $outcome {
                    Ok(()) => {
                        saves_error = None;
                        view = VIEW_SCENE;
                        scene_image = false;
                        selected_item = None;
                        item_image = false;
                        combat_menu = None;
                        scene_error = None;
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
            };
        }
        // The autosave on every scene change, best effort.
        macro_rules! autosave {
            () => {
                if let (Some(story), Some(current)) = (story.as_ref(), current.as_ref()) {
                    if let Ok(engine) = story.engine.snapshot() {
                        let state = saves::SaveState {
                            engine,
                            active_map: story.active_map.clone(),
                            label: scene_label(story),
                        };
                        let _ = saves::write(&saves::autosave_path(&current.save_key), &state);
                    }
                }
            };
        }
        // The outcome of a choice, a fight pick, or a save load: the page,
        // the rows, the pick list, and the autosave agree on the new scene
        // after it, and a failure shows under the prose instead of
        // vanishing.
        macro_rules! advance {
            ($outcome:expr) => {
                match $outcome {
                    Ok(()) => {
                        combat_menu = None;
                        scene_error = None;
                        choice_page = 0;
                        scene_image = false;
                        selected_item = None;
                        item_image = false;
                        item_page = 0;
                        page = 0;
                        extension_screen = 0;
                        scene_lines = None;
                        dirty = true;
                        autosave!();
                        relayout!();
                    }
                    Err(error) => {
                        scene_error = Some(error);
                        scene_lines = None;
                        // The reason closes the page, where the error line
                        // lands: the relayout clamps this to the last page.
                        page = usize::MAX;
                        dirty = true;
                        relayout!();
                    }
                }
            };
        }
        // The inventory list and its reading page show the same items: a
        // turn of the page moves the list to the item the page opens on,
        // and a turn of the list opens the page where its first item
        // starts.
        macro_rules! follow_page {
            () => {
                if view == VIEW_INVENTORY && selected_item.is_none() && !inventory_starts.is_empty()
                {
                    let mut first_line = page * LINES_PER_PAGE;
                    while first_line < current_lines.len() && current_lines[first_line].is_blank() {
                        first_line += 1;
                    }
                    let first = inventory_starts
                        .iter()
                        .rposition(|&start| start <= first_line)
                        .unwrap_or(0);
                    item_page = first / CHOICES_PER_PAGE;
                }
            };
        }
        macro_rules! follow_list {
            () => {
                if view == VIEW_INVENTORY && selected_item.is_none() && !inventory_starts.is_empty()
                {
                    let first = (item_page * CHOICES_PER_PAGE).min(inventory_starts.len() - 1);
                    page = inventory_starts[first] / LINES_PER_PAGE;
                }
            };
        }
        match tapped {
            Some(Action::PageForward) => {
                page = (page + 1).min(pages - 1);
                follow_page!();
                dirty = true;
            }
            Some(Action::PageBack) => {
                page = page.saturating_sub(1);
                follow_page!();
                dirty = true;
            }
            Some(Action::ShowView(target)) => {
                if story.is_some() && view != target {
                    view = target;
                    extension_screen = 0;
                    if let Some(story) = story.as_mut() {
                        story.page_notes.clear();
                    }
                    if view != VIEW_SCENE {
                        scene_image = false;
                    }
                    if view != VIEW_INVENTORY {
                        selected_item = None;
                        item_image = false;
                    }
                    // A view opens on its first page, and the inventory
                    // list on its first items.
                    item_page = 0;
                    combat_menu = None;
                    scene_error = None;
                    page = 0;
                    dirty = true;
                    relayout!();
                }
            }
            Some(Action::Choose(index)) => {
                // "use item" and "special" pick a target before a round
                // resolves, so they open their list instead of choosing.
                let action = story.as_ref().and_then(|story| story.combat_action(index));
                match action {
                    Some(oink_core::CombatAction::UseItem) => {
                        combat_menu = Some(CombatMenu::Items);
                        scene_error = None;
                        choice_page = 0;
                        dirty = true;
                        relayout!();
                    }
                    Some(oink_core::CombatAction::Special) => {
                        combat_menu = Some(CombatMenu::Spells);
                        scene_error = None;
                        choice_page = 0;
                        dirty = true;
                        relayout!();
                    }
                    _ => {
                        let outcome = match story.as_mut() {
                            Some(story) => story.choose(index),
                            None => Err(String::from("no game is open")),
                        };
                        advance!(outcome);
                    }
                }
            }
            Some(Action::CombatItem(index)) => {
                let outcome = match story.as_mut() {
                    Some(story) => {
                        let picks = story.combat_items();
                        match picks.get(index) {
                            Some((id, _)) => {
                                let id = id.clone();
                                story.combat_use_item(&id)
                            }
                            None => Err(String::from("that item is not in the list")),
                        }
                    }
                    None => Err(String::from("no game is open")),
                };
                advance!(outcome);
            }
            Some(Action::CombatSpell(index)) => {
                let outcome = match story.as_mut() {
                    Some(story) => {
                        let picks = story.combat_spells();
                        match picks.get(index) {
                            Some((id, _)) => {
                                let id = id.clone();
                                story.combat_cast_spell(&id)
                            }
                            None => Err(String::from("that spell is not in the list")),
                        }
                    }
                    None => Err(String::from("no game is open")),
                };
                advance!(outcome);
            }
            Some(Action::CombatMenuBack) => {
                combat_menu = None;
                choice_page = 0;
                dirty = true;
                relayout!();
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
                relayout!();
                follow_list!();
                dirty = true;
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
                follow_list!();
                dirty = true;
            }
            Some(Action::LessItems) => {
                item_page = item_page.saturating_sub(1);
                follow_list!();
                dirty = true;
            }
            Some(Action::NextDice) => {
                if let Some(story) = story.as_mut() {
                    if story.next_dice() {
                        // A following check replays the card motion.
                        dice_start = osGetTime();
                    }
                }
                dirty = true;
            }
            Some(Action::OpenGame(index)) => {
                if let Some(entry) = library.get(index).cloned() {
                    let game = GameRef {
                        path: entry.path,
                        save_key: entry.save_key,
                    };
                    // The splash covers the load and holds for a moment, so
                    // a fast game does not flash the logo.
                    let opened = load_game(&rig, gfx, top, bottom, splash_logo.as_ref(), &game);
                    match opened {
                        Ok((opened_story, resolved)) => {
                            story = Some(opened_story);
                            current = Some(resolved);
                            library_notice = None;
                            saves_error = None;
                            view = VIEW_SCENE;
                            scene_image = false;
                            selected_item = None;
                            item_image = false;
                            combat_menu = None;
                            scene_error = None;
                            page = 0;
                            choice_page = 0;
                            item_page = 0;
                            library_page = 0;
                            scene_lines = None;
                            // Two games can name a picture the same way: the
                            // textures of the old one must not answer for the
                            // new one, and an in-flight decode must not land
                            // in its place.
                            picture_cache = images::Cache::new();
                            pending = None;
                            dirty = true;
                            relayout!();
                        }
                        Err(error) => {
                            // The library stays, with the reason on the page:
                            // a game that fails does not replace the one that
                            // is open.
                            library_notice = Some(error);
                            view = VIEW_LIBRARY;
                            dirty = true;
                            relayout!();
                        }
                    }
                }
            }
            Some(Action::NextGames) => {
                let last = library.len().saturating_sub(1) / CHOICES_PER_PAGE;
                library_page = (library_page + 1).min(last);
                page = 0;
                dirty = true;
                relayout!();
            }
            Some(Action::PreviousGames) => {
                library_page = library_page.saturating_sub(1);
                page = 0;
                dirty = true;
                relayout!();
            }
            Some(Action::SaveSlot(slot)) => {
                if let (Some(story), Some(current)) = (story.as_ref(), current.as_ref()) {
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
                if let Some(current) = current.as_ref() {
                    let path = saves::slot_path(&current.save_key, slot);
                    let outcome = restore_save(&mut story, &path);
                    apply_restore!(outcome);
                }
            }
            Some(Action::LoadAutosave) => {
                if let Some(current) = current.as_ref() {
                    let path = saves::autosave_path(&current.save_key);
                    let outcome = restore_save(&mut story, &path);
                    apply_restore!(outcome);
                }
            }
            Some(Action::ToggleAnimation) => {
                dice_motion = !dice_motion;
                let settings = saves::Settings {
                    dice_animation: dice_motion,
                };
                saves_error = settings.write().err();
                dirty = true;
                relayout!();
            }
            Some(Action::MoreParts) => {
                extension_screen += 1;
                dirty = true;
            }
            Some(Action::LessParts) => {
                extension_screen = extension_screen.saturating_sub(1);
                dirty = true;
            }
            Some(Action::Extension(index)) => {
                let action = extension_page
                    .as_ref()
                    .and_then(|page| page.action(index))
                    .map(str::to_owned);
                if let (Some(action), Some(story)) = (action, story.as_mut()) {
                    let outcome = match page_of(view) {
                        Some(shown) => {
                            let name = story.ui.pages.name(shown).to_owned();
                            story.extension_input(&name, &action)
                        }
                        None => story.play_extension(&action),
                    };
                    let stays = view != VIEW_SCENE || story.scene.extension.is_some();
                    if outcome.is_ok() && stays {
                        // The reader stays at the same place of the page.
                        scene_error = None;
                        scene_lines = None;
                        dirty = true;
                        autosave!();
                        relayout!();
                    } else {
                        advance!(outcome);
                    }
                }
            }
            Some(Action::CloseMenu) => {
                view = VIEW_SCENE;
                scene_image = false;
                page = 0;
                dirty = true;
                relayout!();
            }
            Some(Action::Restart) => {
                if let Some(game) = current.clone() {
                    let reopened = load_game(&rig, gfx, top, bottom, splash_logo.as_ref(), &game);
                    match reopened {
                        Ok((opened_story, resolved)) => {
                            story = Some(opened_story);
                            current = Some(resolved);
                            library_notice = None;
                            saves_error = None;
                            scene_lines = None;
                            view = VIEW_SCENE;
                            scene_image = false;
                            page = 0;
                            choice_page = 0;
                            item_page = 0;
                            selected_item = None;
                            item_image = false;
                            combat_menu = None;
                            scene_error = None;
                            picture_cache = images::Cache::new();
                            pending = None;
                            dirty = true;
                            relayout!();
                        }
                        Err(error) => {
                            library_notice = Some(error);
                            view = VIEW_LIBRARY;
                            dirty = true;
                            relayout!();
                        }
                    }
                }
            }
            None => {}
        }

        // The action may have opened a game, loaded a save, or resolved a
        // check, so the dice overlay follows the scene shown now: a check
        // that appears starts its motion before the render below.
        let dice_present = view == VIEW_SCENE
            && story
                .as_ref()
                .is_some_and(|story| story.dice_check().is_some());
        if dice_present && !dice_was_shown {
            dice_start = osGetTime();
        }
        dice_was_shown = dice_present;

        // An action changed the state: rebuild the rows the render shows.
        if dirty {
            dice_shown = dice_present;
            rows = build_rows!();
            strip_items = build_strip!();
            dirty = false;
        }

        // One render: the reading page and the touch page, with the text
        // parsed fresh into a cleared buffer.
        rig.clear();
        let mut page_label: Option<String> = None;
        C3D_FrameBegin(C3D_FRAME_SYNCDRAW);
        C2D_TargetClear(top, PAPER);
        C2D_TargetClear(bottom, PAPER);

        scene_begin(top, 240, 400);
        C2D_ViewReset();
        draw_paper(paper_tex.as_ref(), 240.0, 400.0);
        draw_spine(true, 400.0);
        let map_view = if view == VIEW_MAP && extension_page.is_none() && !extension_failed {
            story.as_ref().and_then(Story::map_view)
        } else {
            None
        };
        let map_picture = story
            .as_ref()
            .filter(|_| map_view.is_some())
            .and_then(Story::map_picture);
        let title_source = if view == VIEW_LIBRARY {
            String::from("Library")
        } else if let Some(check) = story.as_ref().filter(|_| dice_shown).and_then(|story| {
            story
                .dice_check()
                .map(|check| story.ability_name(&check.ability))
        }) {
            check
        } else if map_view.is_some() {
            story
                .as_ref()
                .map_or_else(|| String::from("Map"), |story| story.title.clone())
        } else if view != VIEW_SCENE {
            view_title(story.as_ref(), view)
        } else {
            match story.as_ref() {
                Some(story) => story.title.clone(),
                None => String::from("oink"),
            }
        };
        // A long title shrinks a little, and one still too wide loses its
        // tail, so it never draws past the header.
        // The reading page shows the values of the game's bars: the top bar
        // at the right of the running title, the bottom bar in a thin line at
        // the foot of the page.
        let (top_values, bottom_values) = match story.as_ref().filter(|_| view == VIEW_SCENE) {
            Some(story) => (
                values_texts(&story.top_values()),
                values_texts(&story.bottom_values()),
            ),
            None => (Vec::new(), Vec::new()),
        };
        let top_values_w = values_width(&rig, Face::Hint, &top_values, SCALE_HINT);
        if !top_values.is_empty() {
            draw_values(
                &rig,
                Face::Hint,
                &top_values,
                TEXT_RIGHT - top_values_w,
                (HEADER_H - 30.0 * SCALE_HINT) / 2.0,
                SCALE_HINT,
                MUTED_INK,
            );
        }
        let title_max_w = if top_values.is_empty() {
            PROSE_MAX_W
        } else {
            PROSE_MAX_W - top_values_w - 10.0
        };
        let (title_text, title_scale) = fit_text(
            &rig,
            Face::Italic,
            &title_source,
            SCALE_TITLE,
            SCALE_HINT,
            title_max_w,
        );
        draw_italic(
            &rig,
            &title_text,
            TEXT_X,
            (HEADER_H - 30.0 * title_scale) / 2.0,
            title_scale,
            MUTED_INK,
        );
        rect_solid(TEXT_X, HEADER_H, 0.5, PROSE_MAX_W, 1.0, RULE);

        if dice_shown {
            // The dice overlay: one photo per rolled die, with the total and
            // the outcome under them.
            let check = story.as_ref().and_then(|story| story.dice_check());
            let roll = check.and_then(|check| check.dice.as_ref());
            if let Some(roll) = roll {
                let grid = dice::Grid::new(roll.dice.len());
                let tile = grid.tile;
                let count = roll.dice.len();
                let anim_ms = DICE_ANIM_MS + count.saturating_sub(1) as u64 * DICE_STAGGER_MS;
                let elapsed = osGetTime().saturating_sub(dice_start);
                let settled = !dice_motion || elapsed >= anim_ms;
                for (index, face) in roll.dice.iter().enumerate() {
                    let (x, top) = grid.position(index);
                    if let Some(stem) = dice::face_stem(roll.kind, roll.die, index, *face) {
                        if let Some(face_image) = dice_faces.get(&stem) {
                            let image = face_image.image;
                            let w = (*image.subtex).width as f32;
                            let h = (*image.subtex).height as f32;
                            // Each die tumbles in from the upper left, with a
                            // short stagger, then settles in its tile.
                            let t = if dice_motion {
                                (elapsed.saturating_sub(index as u64 * DICE_STAGGER_MS) as f32
                                    / DICE_ANIM_MS as f32)
                                    .clamp(0.0, 1.0)
                            } else {
                                1.0
                            };
                            let eased = 1.0 - (1.0 - t).powi(3);
                            let motion = 1.0 - eased;
                            let scale = (tile / w).min(tile / h) * (1.0 + 0.5 * motion);
                            let angle = -4.2 * motion;
                            let centre_x = x + tile / 2.0 - 46.0 * motion;
                            let centre_y = top + tile / 2.0 - 34.0 * motion;
                            draw_image_rotated(image, centre_x, centre_y, 0.6, scale, scale, angle);
                        }
                    }
                }
                if settled {
                    // The faces and the total, with a dropped die named so.
                    let faces: Vec<String> = roll
                        .dice
                        .iter()
                        .zip(roll.kept.iter())
                        .map(|(face, kept)| {
                            if *kept {
                                face.to_string()
                            } else {
                                format!("{face} dropped")
                            }
                        })
                        .collect();
                    let parts = [faces.join(" + "), format!("total {}", roll.total)];
                    let w = values_width(&rig, Face::Body, &parts, SCALE);
                    draw_values(
                        &rig,
                        Face::Body,
                        &parts,
                        120.0 - w / 2.0,
                        222.0,
                        SCALE,
                        BODY,
                    );
                }
            }
            if !dice_motion
                || osGetTime().saturating_sub(dice_start)
                    >= DICE_ANIM_MS
                        + roll.map_or(0, |roll| roll.dice.len().saturating_sub(1) as u64)
                            * DICE_STAGGER_MS
            {
                if let Some(check) = check {
                    // The score against the target, then the outcome washed,
                    // as the check lines of the page show it.
                    let lead = Span {
                        text: format!("{} against {}:", check.score, check.target),
                        look: Look::default(),
                        x: 0.0,
                    };
                    let outcome = Span {
                        text: oink_ui::reader::outcome_word(&check.outcome),
                        look: story::outcome_look(&check.outcome),
                        x: 0.0,
                    };
                    let lead_w = rig.width(Face::Body, &lead.text, SCALE)
                        + rig.space_width(Face::Body, SCALE);
                    let outcome_w = rig.width(look_face(outcome.look), &outcome.text, SCALE);
                    let x = 120.0 - (lead_w + outcome_w) / 2.0;
                    let y = 246.0;
                    rect_solid(
                        x + lead_w - 2.0,
                        y,
                        0.55,
                        outcome_w + 4.0,
                        LINE_H - 1.0,
                        WASH,
                    );
                    draw_span(&rig, &lead, x, y, BODY);
                    draw_span(&rig, &outcome, x + lead_w, y, INK);
                }
            }
        } else if (view == VIEW_SCENE && scene_image)
            || (view == VIEW_INVENTORY && item_image)
            || map_picture.is_some()
        {
            // The scene or item picture, fitted into the page. The demo's
            // art ships as tex3ds textures in the romfs (converted at
            // build time by `make 3ds-art`), so the first tap imports one
            // whole and draws it in the same frame. The games from the SD
            // card have no such file: their PNGs decode on a thread, and
            // the placeholder covers the wait and a missing or
            // undecodable picture.
            let name: Option<String> = if view == VIEW_MAP {
                map_picture.clone()
            } else if view == VIEW_SCENE {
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
                // The converted texture of the game, at its own root: the
                // romfs for the built-in game, the game folder on the card
                // otherwise.
                ensure_picture(name, story.as_ref(), &mut picture_cache, &mut pending);
                if let Some(image) = picture_cache.peek(name) {
                    let w = image.subtex.width as f32;
                    let h = image.subtex.height as f32;
                    if let Some(map) = &map_view {
                        // The map ribbon sits under the header, then the
                        // framed plate fills the room above the foot line.
                        draw_map_ribbon(&rig, &map.label, PROSE_TOP);
                    }
                    // The picture sits under the header, in the prose area:
                    // it starts at PROSE_TOP and keeps the bottom margin, so
                    // it never covers the header or the foot. The map plate
                    // leaves room for its ribbon and the frame around it.
                    let (x, y, scale) = if map_view.is_some() {
                        let top = PROSE_TOP + MAP_RIBBON_H;
                        let room = FOOT_Y - 8.0 - top;
                        let inner_w = PROSE_MAX_W - 2.0 * MAP_FRAME_PAD;
                        let inner_h = room - 2.0 * MAP_FRAME_PAD;
                        let scale = (inner_w / w).min(inner_h / h).min(1.0);
                        let x = TEXT_X + (PROSE_MAX_W - w * scale) / 2.0;
                        let y = top + MAP_FRAME_PAD + (inner_h - h * scale) / 2.0;
                        (x, y, scale)
                    } else {
                        let room = 344.0;
                        let scale = (PROSE_MAX_W / w).min(room / h).min(1.0);
                        let x = (240.0 - w * scale) / 2.0;
                        let y = PROSE_TOP + (room - h * scale) / 2.0;
                        (x, y, scale)
                    };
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
                    if let Some(map) = &map_view {
                        let (pw, ph) = (w * scale, h * scale);
                        draw_map_frame(
                            x - MAP_FRAME_PAD,
                            y - MAP_FRAME_PAD,
                            pw + 2.0 * MAP_FRAME_PAD,
                            ph + 2.0 * MAP_FRAME_PAD,
                        );
                        let marks = oink_ui::map::markers(pw, ph, MIN_MARK_RADIUS, map);
                        for (index, marker) in marks.iter().enumerate() {
                            let (cx, cy) = marker.centre;
                            draw_marker(marker, x + cx, y + cy, index);
                        }
                    }
                    drawn = true;
                }
            }
            if !drawn {
                rect_solid(TEXT_X, PROSE_TOP, 0.5, PROSE_MAX_W, 344.0, WASH);
                let loading = name.as_deref().is_some_and(|name| {
                    picture_waiting(&pending, &picture_cache, story.as_ref(), name)
                });
                let caption_text = if loading {
                    "Loading picture…"
                } else {
                    "No picture"
                };
                let caption = rig.parse(caption_text, Face::Body);
                let caption_scale = rig.draw_scale(Face::Body, caption_text, SCALE);
                C2D_DrawText(
                    &caption,
                    C2D_WITH_COLOR | C2D_ALIGN_CENTER,
                    120.0,
                    PROSE_TOP + 165.0,
                    0.6,
                    caption_scale,
                    caption_scale,
                    INK,
                );
            }
        } else {
            let first = page * LINES_PER_PAGE;
            let lines_on_page = current_lines
                .iter()
                .skip(first)
                .take(LINES_PER_PAGE)
                .count();
            if view == VIEW_SAVES {
                draw_dialog_frame(lines_on_page);
            }
            for (i, line) in current_lines
                .iter()
                .skip(first)
                .take(LINES_PER_PAGE)
                .enumerate()
            {
                let y = PROSE_TOP + LINE_H * i as f32;
                if let Some(block) = &line.block {
                    match block {
                        PageBlock::Fight => {
                            if let Some(combat) = story.as_ref().and_then(Story::combat) {
                                draw_fight_card(&rig, &mut marks, combat, y);
                            }
                        }
                        PageBlock::Thumb { name } => {
                            ensure_picture(name, story.as_ref(), &mut picture_cache, &mut pending);
                            let image = picture_cache.peek(name);
                            let loading =
                                picture_waiting(&pending, &picture_cache, story.as_ref(), name);
                            draw_thumb(image, loading, y);
                        }
                        PageBlock::Picture { name } => {
                            ensure_picture(name, story.as_ref(), &mut picture_cache, &mut pending);
                            if let Some(image) = picture_cache.peek(name) {
                                let size = (PROSE_MAX_W, extension::PICTURE_SLOTS as f32 * LINE_H);
                                draw_picture_in(image, (TEXT_X, y), size, 0.55);
                            }
                        }
                        PageBlock::Bar { value, max } => draw_bar(*value, *max, y + LINE_H + 2.0),
                    }
                }
                if let Some(mark) = line.mark.and_then(|mark| marks.get(mark.stem())) {
                    draw_image_at(mark.image, TEXT_X, y + 1.0, 0.6, 1.0, 1.0);
                }
                for span in &line.spans {
                    let x = TEXT_X + line.indent + span.x;
                    if span.look.washed {
                        let w = rig.width(look_face(span.look), &span.text, SCALE);
                        rect_solid(x - 2.0, y, 0.55, w + 4.0, LINE_H - 1.0, WASH);
                    }
                    let color = if line.heading || span.look.emphasis.bold {
                        INK
                    } else if span.look.muted {
                        MUTED_INK
                    } else {
                        BODY
                    };
                    draw_span(&rig, span, x, y, color);
                }
            }
            if pages > 1 {
                page_label = Some(format!("{} / {}", page + 1, pages));
            }
        }

        // The foot line: the bottom bar values on the left, the page number
        // of a long text on the right. Values too wide for the room shrink.
        let page_w = page_label
            .as_ref()
            .map_or(0.0, |label| rig.width(Face::Hint, label, SCALE_HINT) + 10.0);
        if let Some(label) = &page_label {
            let text = rig.parse(label, Face::Hint);
            let page_scale = rig.draw_scale(Face::Hint, label, SCALE_HINT);
            C2D_DrawText(
                &text,
                C2D_WITH_COLOR,
                TEXT_RIGHT - rig.width(Face::Hint, label, SCALE_HINT),
                FOOT_Y,
                0.6,
                page_scale,
                page_scale,
                MUTED_INK,
            );
        }
        if !bottom_values.is_empty() {
            rect_solid(TEXT_X, FOOT_Y - 5.0, 0.5, PROSE_MAX_W, 1.0, RULE);
            let room = PROSE_MAX_W - page_w;
            let full = values_width(&rig, Face::Hint, &bottom_values, SCALE_HINT);
            let scale = if full > room {
                SCALE_HINT * room / full
            } else {
                SCALE_HINT
            };
            draw_values(
                &rig,
                Face::Hint,
                &bottom_values,
                TEXT_X,
                FOOT_Y,
                scale,
                MUTED_INK,
            );
        }

        scene_begin(bottom, 240, 320);
        C2D_ViewReset();
        draw_paper(paper_tex.as_ref(), 240.0, 320.0);
        draw_spine(false, 320.0);
        if let Some(page) = extension_page.as_ref().filter(|_| !dice_shown) {
            // The last frame is complete here, so the GPU reads none of them.
            let shown = page.pictures(extension_screen);
            picture_cache.trim(SMALL, MAX_SMALL, &|| {
                let names = shown.iter().map(|(name, size)| small_name(name, *size));
                names.collect()
            });
            for (name, size) in shown {
                ensure_small_picture(name, size, story.as_ref(), &mut picture_cache, &mut pending);
            }
            page.draw(&rig, extension_screen, touch, &picture_cache);
        }
        let row_boxes = layout_rows(&rig, &rows);
        for (index, row_box) in row_boxes.iter().enumerate() {
            let action = rows.get(index).map(|(_, action)| *action);
            let underline = action.is_some_and(Action::underlined);
            let hit = touch.is_some_and(|(bx, by)| {
                (ROW_X0..=ROW_X1).contains(&bx)
                    && (row_box.y..=(row_box.y + row_box.h)).contains(&by)
            });
            if hit {
                rect_solid(ROW_X0, row_box.y, 0.5, ROW_X1 - ROW_X0, row_box.h, WASH);
            }
            let text_h = row_box.lines.len() as f32 * LINE_H;
            let mut y = row_box.y + (row_box.h - text_h) / 2.0;
            for line in &row_box.lines {
                if underline {
                    let w = rig.width(Face::Body, line, SCALE);
                    rect_solid(ROW_TEXT_X, y + LINE_H - 1.0, 0.55, w, 1.0, RULE);
                }
                let row_scale = rig.draw_scale(Face::Body, line, SCALE);
                let text = rig.parse(line, Face::Body);
                C2D_DrawText(
                    &text,
                    C2D_WITH_COLOR,
                    ROW_TEXT_X,
                    y,
                    0.6,
                    row_scale,
                    row_scale,
                    INK,
                );
                y += LINE_H;
            }
            if let Some(next) = row_boxes.get(index + 1) {
                dotted_line(ROW_X0, ROW_X1, (row_box.y + row_box.h + next.y) / 2.0, RULE);
            }
        }
        if let Some(map) = map_view.as_ref().filter(|_| map_picture.is_some()) {
            draw_legend(&rig, &map.legend(), ROW_TOP + 4.0);
        }
        rect_solid(TEXT_X, STRIP_Y, 0.5, PROSE_MAX_W, 1.0, RULE);
        let tab_scale = strip_items
            .iter()
            .map(|item| {
                let title = tab_title(story.as_ref(), item.tab);
                let room = item.x1 - item.x0 - 4.0;
                fit_text(&rig, Face::Hint, &title, SCALE_HINT, 0.3, room).1
            })
            .fold(SCALE_HINT, f32::min);
        for item in &strip_items {
            let hit =
                touch.is_some_and(|(bx, by)| (item.x0..=item.x1).contains(&bx) && by >= STRIP_Y);
            if hit && item.action.is_some() {
                rect_solid(
                    item.x0 + 2.0,
                    STRIP_Y + 1.0,
                    0.5,
                    item.x1 - item.x0 - 4.0,
                    STRIP_H - 2.0,
                    WASH,
                );
            }
            let active = view == item.tab && view != VIEW_LIBRARY;
            let color = if active { INK } else { MUTED_INK };
            let (label, scale) = fit_text(
                &rig,
                Face::Hint,
                &tab_title(story.as_ref(), item.tab),
                tab_scale,
                tab_scale,
                item.x1 - item.x0 - 4.0,
            );
            let w = rig.width(Face::Hint, &label, scale);
            let text = rig.parse(&label, Face::Hint);
            let label_scale = rig.draw_scale(Face::Hint, &label, scale);
            C2D_DrawText(
                &text,
                C2D_WITH_COLOR,
                (item.x0 + item.x1) / 2.0 - w / 2.0,
                STRIP_Y + (STRIP_H - 30.0 * scale) / 2.0,
                0.6,
                label_scale,
                label_scale,
                color,
            );
            if active {
                let mark_w = (item.x1 - item.x0 - 12.0).max(8.0);
                rect_solid(
                    (item.x0 + item.x1) / 2.0 - mark_w / 2.0,
                    STRIP_Y + 26.0,
                    0.55,
                    mark_w,
                    2.0,
                    INK,
                );
            }
        }

        // SYNCDRAW blocks inside FrameBegin until the vblank, so the drawn
        // frame already paces itself there. A second wait after FrameEnd
        // would spend two vblanks on every answer; the idle path above
        // keeps the loop ticking when nothing draws.
        C3D_FrameEnd(0);
    }
}

/// The smallest marker radius on the map picture, in pixels: a smaller disc
/// would not hold its number.
const MIN_MARK_RADIUS: f32 = 12.5;
/// The marker radius in the map legend.
const LEGEND_MARK_RADIUS: f32 = 9.0;
const LEGEND_LINE_H: f32 = 24.0;
const WHITE: u32 = color32(0xFF, 0xFF, 0xFF, 0xFF);
const BLACK: u32 = color32(0x00, 0x00, 0x00, 0xFF);

/// The legend of a map, one line per marker from `top` down: a small copy
/// of the marker on the picture, then its text.
unsafe fn draw_legend(rig: &Rig, legend: &[oink_ui::map::LegendLine], top: f32) {
    let mut line_y = top;
    for (index, line) in legend.iter().enumerate() {
        if line_y + LEGEND_LINE_H > ROW_BOTTOM {
            break;
        }
        let kind = match line.mark {
            oink_ui::map::LegendMark::Here => Some(oink_ui::map::MarkerKind::Here),
            oink_ui::map::LegendMark::Number(number) => {
                Some(oink_ui::map::MarkerKind::Number(number))
            }
            oink_ui::map::LegendMark::Unnamed => None,
        };
        if let Some(kind) = kind {
            let radius = LEGEND_MARK_RADIUS;
            let marker = oink_ui::map::Marker {
                kind,
                centre: (0.0, 0.0),
                radius,
                ring: if kind == oink_ui::map::MarkerKind::Here {
                    radius * 0.2
                } else {
                    1.2
                },
            };
            draw_marker(
                &marker,
                12.0 + radius + 3.0,
                line_y + LEGEND_LINE_H / 2.0,
                index,
            );
        }
        let (text, scale) = fit_text(
            rig,
            Face::Body,
            &line.text,
            SCALE,
            SCALE_HINT,
            PROSE_MAX_W - 30.0,
        );
        let parsed = rig.parse(&text, Face::Body);
        let text_scale = rig.draw_scale(Face::Body, &text, scale);
        C2D_DrawText(
            &parsed,
            C2D_WITH_COLOR,
            42.0,
            line_y + (LEGEND_LINE_H - 30.0 * scale) / 2.0,
            0.6,
            text_scale,
            text_scale,
            INK,
        );
        line_y += LEGEND_LINE_H;
    }
}

/// One map marker around `x`, `y`, as the shared map model shapes it: a
/// white halo, then the bullseye of the reader's place or a numbered disc.
/// Overlapping circles need rising depths, so each marker of the page takes
/// its own `index`.
unsafe fn draw_marker(marker: &oink_ui::map::Marker, x: f32, y: f32, index: usize) {
    let z = 0.62 + index as f32 * 0.02;
    let radius = marker.radius;
    circle_solid(x, y, z, radius + oink_ui::map::HALO, WHITE);
    circle_solid(x, y, z + 0.004, radius, BLACK);
    match marker.kind {
        oink_ui::map::MarkerKind::Here => {
            circle_solid(x, y, z + 0.008, radius * 0.8, WHITE);
            circle_solid(x, y, z + 0.012, radius * 0.55, BLACK);
        }
        oink_ui::map::MarkerKind::Number(number) => {
            let inner = radius - marker.ring;
            circle_solid(x, y, z + 0.008, inner, WHITE);
            for (left, top, side) in oink_ui::map::number_squares((x, y), inner, number) {
                let side = side as f32;
                rect_solid(left as f32, top as f32, z + 0.012, side, side, BLACK);
            }
        }
    }
}

/// The values of one bar, in configuration order.
fn values_texts(values: &[oink_ui::content::BarValue]) -> Vec<String> {
    values
        .iter()
        .map(oink_ui::content::BarValue::text)
        .collect()
}

/// The gap between two bar values, with a dot drawn in its middle. The
/// console font draws the middle dot glyph only some of the time, so the
/// dot is a shape.
const VALUE_GAP: f32 = 13.0;

unsafe fn values_width(rig: &Rig, face: Face, values: &[String], scale: f32) -> f32 {
    let texts: f32 = values
        .iter()
        .map(|value| rig.width(face, value, scale))
        .sum();
    texts + VALUE_GAP * values.len().saturating_sub(1) as f32
}

/// Draws the values of one bar from `x`, `y`, with a dot between two values.
unsafe fn draw_values(
    rig: &Rig,
    face: Face,
    values: &[String],
    x: f32,
    y: f32,
    scale: f32,
    color: u32,
) {
    let mut x = x;
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            circle_solid(
                x + VALUE_GAP / 2.0,
                y + 30.0 * scale * 0.42,
                0.6,
                1.1,
                color,
            );
            x += VALUE_GAP;
        }
        let draw_scale = rig.draw_scale(face, value, scale);
        let text = rig.parse(value, face);
        C2D_DrawText(
            &text,
            C2D_WITH_COLOR,
            x,
            y,
            0.6,
            draw_scale,
            draw_scale,
            color,
        );
        x += rig.width(face, value, scale);
    }
}

/// The label of a save: the first line of the scene, trimmed short.
fn scene_label(story: &Story) -> String {
    let text = story.first_words().unwrap_or_else(|| story.title.clone());
    let text = text.trim();
    if text.chars().count() > 40 {
        let mut out: String = text.chars().take(40).collect();
        out.push('…');
        out
    } else {
        text.to_owned()
    }
}

/// Loads one save file into the open story.
fn restore_save(story: &mut Option<Story>, path: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("the save does not read: {error}"))?;
    match story.as_mut() {
        Some(story) => story.restore(&text),
        None => Err(String::from("no story is open")),
    }
}

/// Opens the archive of the current game. The seed stays free, like on the
/// other players.
unsafe fn open_game(game: &GameRef) -> Result<(Story, GameRef), String> {
    let archive_text = std::fs::read_to_string(&game.path)
        .map_err(|error| format!("the archive does not read: {error}"))?;
    let archive = oink_bundle::Archive::decode(&archive_text)
        .map_err(|error| format!("the archive does not decode: {error}"))?;
    let builtin = game.path.starts_with("romfs:");
    // The built-in game keys its saves by the fingerprint of its story, so
    // two builds never share slots; a game from the card keeps the name of
    // its archive, which is also the folder of its converted art.
    let save_key = if builtin {
        format!("{:016x}", archive.fingerprint())
    } else {
        game.save_key.clone()
    };
    let art_root = if builtin {
        String::from("romfs:")
    } else {
        format!("{SD_ROOT}/{save_key}")
    };
    let story = Story::open(archive, &art_root, None)?;
    Ok((
        story,
        GameRef {
            path: game.path.clone(),
            save_key,
        },
    ))
}

/// Shows the splash, opens the game behind it, and holds the logo for a
/// moment before the scene replaces it. The caller owns the logo: the GPU
/// reads its pixels after the splash frame ends.
unsafe fn load_game(
    rig: &Rig,
    gfx: &Gfx,
    top: C3D_RenderTarget,
    bottom: C3D_RenderTarget,
    logo: Option<&images::Image>,
    game: &GameRef,
) -> Result<(Story, GameRef), String> {
    splash(rig, top, bottom, logo);
    let start = osGetTime();
    let opened = open_game(game);
    while osGetTime().saturating_sub(start) < LOAD_SPLASH_MS {
        gfx.wait_for_vblank();
    }
    opened
}

/// The identity of the built-in game, read without opening the story: its
/// title for the library row, and the fingerprint that keys its saves.
fn builtin_entry() -> Result<LibraryEntry, String> {
    let text = std::fs::read_to_string(BUILTIN_PATH)
        .map_err(|error| format!("the built-in archive does not read: {error}"))?;
    let archive = oink_bundle::Archive::decode(&text)
        .map_err(|error| format!("the built-in archive does not decode: {error}"))?;
    let label = if archive.title.trim().is_empty() {
        String::from("Built-in game")
    } else {
        archive.title.clone()
    };
    Ok(LibraryEntry {
        label,
        path: String::from(BUILTIN_PATH),
        save_key: format!("{:016x}", archive.fingerprint()),
    })
}

/// The titles of the library: the built-in game first, then every archive
/// on the card, by file name. The names are the labels, because reading
/// each archive at boot would parse the whole story for a title.
fn scan_library(builtin: &LibraryEntry) -> Vec<LibraryEntry> {
    let mut entries = vec![builtin.clone()];
    if let Ok(dir) = std::fs::read_dir(SD_ROOT) {
        let mut names: Vec<String> = dir
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.ends_with(".oink") && !name.starts_with('.'))
            .collect();
        names.sort();
        for name in names {
            let stem = name.trim_end_matches(".oink").to_owned();
            entries.push(LibraryEntry {
                label: stem.clone(),
                path: format!("{SD_ROOT}/{name}"),
                save_key: stem,
            });
        }
    }
    entries
}
