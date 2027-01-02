//! Extension pages as Cobalt screens.
//!
//! Cobalt cannot take a tap on a picture. A board therefore becomes one picture
//! with a number on each piece that the reader can use, and a key for each
//! number under it. A plain board of equal squares becomes a Cobalt grid, where
//! the squares themselves take the tap.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use kobo_image::{FitMode, Picture};
use kobo_sdk::{
    Chrome, DisplayMetrics, Glyph, LayoutIssueKind, PictureHandle, RowLead, Screen, ScreenBuilder,
    Surface, TilePicture, MAX_CELLS, MAX_COLUMNS,
};
use oink_core::extension::{Component, Entry, Piece};

use crate::pages::{self, Block};

/// The heights to try for a board, in tenths of a millimetre, tallest first.
const HEIGHTS: [i32; 8] = [900, 750, 620, 520, 440, 370, 310, 260];
const UNIT: i32 = 120;
const TITLE: i32 = 60;
const BADGE: i32 = 23;
const KEYPAD_COLUMNS: usize = 8;
const NAMED_COLUMNS: usize = 4;
const BUTTON_COLUMNS: usize = 3;

pub const PLAIN_PAGE: &str = "plain-page";

/// The most letters that a label shows beside its control. A longer one stands
/// above it as text, which can turn the page.
const LONGEST_LABEL: usize = 60;
/// Longer captions of a board get a part of their own, which can turn the page.
const LONGEST_CAPTION: usize = 300;
/// The labels and the pictures that the pieces of one page draw, because each one
/// takes time on a reader. A label beyond them stands below its board.
const MOST_DRAWN: usize = 150;
const MAX_CACHED_PIXELS: usize = 8 * 1024 * 1024;
/// How much a picture outside a board grows.
const LARGEST_PIXEL: f32 = 3.0;

/// The action of a control that does nothing.
const IDLE: &str = "idle";

const INK: u8 = 0;
const PAPER: u8 = 255;
const FAINT: u8 = 170;

pub fn action_name(action: &str) -> String {
    format!("part.{action}")
}

#[derive(Debug, Clone)]
pub enum Part {
    Heading(String),
    Block(Block),
    Dim(String),
    Bar {
        label: String,
        value: i32,
        max: i32,
    },
    Button {
        label: String,
        action: String,
    },
    Entry(Entry),
    Grid {
        columns: u8,
        cells: Vec<Square>,
    },
    Drawing(Placed),
    /// The way to the page that a failed script replaces.
    PlainPage,
}

#[derive(Debug, Clone, Default)]
pub struct Square {
    label: String,
    action: Option<String>,
    selected: bool,
}

/// A drawing at one height, with the keys that fit under it.
#[derive(Debug, Clone)]
pub struct Placed {
    drawing: Rc<Drawing>,
    height: i32,
    keys: Range<usize>,
    /// The labels without room stand in a part of their own.
    captioned: bool,
}

#[derive(Debug, Hash)]
struct Drawing {
    areas: Vec<Area>,
    keys: Vec<Key>,
    framed: bool,
}

#[derive(Debug, Hash)]
struct Area {
    title: String,
    columns: u16,
    rows: u16,
    pieces: Vec<Spot>,
}

#[derive(Debug, Hash)]
struct Spot {
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    label: String,
    image: Option<String>,
    selected: bool,
    dim: bool,
    number: Option<usize>,
    /// The label can stand in the piece.
    drawn: bool,
}

#[derive(Debug, Clone, Hash)]
struct Key {
    number: usize,
    label: String,
    action: String,
    selected: bool,
}

impl Key {
    /// A label such as `+` says nothing away from its piece.
    fn named(&self) -> bool {
        self.label.chars().any(char::is_alphanumeric)
    }
}

type Images = BTreeMap<String, Option<Rc<Picture>>>;
type Scaled = BTreeMap<(String, u32, u32), Option<Rc<Picture>>>;

/// The pictures and the text that boards draw, kept between taps.
#[derive(Default)]
pub struct Art {
    decoded: RefCell<Images>,
    scaled: RefCell<Scaled>,
    labels: RefCell<BTreeMap<(String, i32), Rc<Picture>>>,
}

impl Art {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Start again when the pictures of old labels fill too much memory.
    pub fn trim(&self) {
        let pixels = |picture: &Rc<Picture>| picture.grey().len();
        if self.labels.borrow().values().map(pixels).sum::<usize>() > MAX_CACHED_PIXELS {
            self.labels.borrow_mut().clear();
        }
        let scaled = self
            .scaled
            .borrow()
            .values()
            .flatten()
            .map(pixels)
            .sum::<usize>();
        if scaled > MAX_CACHED_PIXELS {
            self.scaled.borrow_mut().clear();
        }
    }

    fn decoded(&self, images: &BTreeMap<String, Vec<u8>>, name: &str) -> Option<Rc<Picture>> {
        self.decoded
            .borrow_mut()
            .entry(name.to_owned())
            .or_insert_with(|| {
                let bytes = images.get(name)?;
                kobo_image::decode(bytes).ok().map(Rc::new)
            })
            .clone()
    }

    fn scaled(
        &self,
        images: &BTreeMap<String, Vec<u8>>,
        name: &str,
        width: u32,
        height: u32,
    ) -> Option<Rc<Picture>> {
        let source = self.decoded(images, name)?;
        self.scaled
            .borrow_mut()
            .entry((name.to_owned(), width, height))
            .or_insert_with(|| {
                source
                    .prepare(width, height, FitMode::ContainEnlarging)
                    .ok()
                    .map(Rc::new)
            })
            .clone()
    }

    /// The ink of `text`, wrapped to `width`.
    ///
    /// Cobalt draws text only as a part of a screen, so this draws a small
    /// screen and cuts the text out of it.
    fn label(&self, metrics: DisplayMetrics, text: &str, width: i32) -> Rc<Picture> {
        let key = (text.to_owned(), width);
        if let Some(label) = self.labels.borrow().get(&key) {
            return Rc::clone(label);
        }
        let metrics = DisplayMetrics {
            width: width + 2 * metrics.screen_margin(),
            height: metrics.tenth_mm(400),
            ..metrics
        };
        let screen = ScreenBuilder::new("label")
            .reading(true)
            .text(text.to_owned())
            .build();
        let mut surface = Surface::new(
            usize::try_from(metrics.width).unwrap_or(1),
            usize::try_from(metrics.height).unwrap_or(1),
        );
        kobo_ui::render_with(
            &screen,
            &metrics,
            &Chrome::with_back(false),
            &mut surface,
            None,
        );
        let label = Rc::new(ink_of(&surface));
        self.labels.borrow_mut().insert(key, Rc::clone(&label));
        label
    }
}

fn ink_of(surface: &Surface) -> Picture {
    let (mut left, mut top, mut right, mut bottom) = (surface.width, surface.height, 0, 0);
    for (index, value) in surface.pixels.iter().enumerate() {
        if *value < 200 {
            let (x, y) = (index % surface.width, index / surface.width);
            left = left.min(x);
            right = right.max(x + 1);
            top = top.min(y);
            bottom = bottom.max(y + 1);
        }
    }
    if right <= left {
        (left, top, right, bottom) = (0, 0, 1, 1);
    }
    let mut grey = Vec::with_capacity((right - left) * (bottom - top));
    for y in top..bottom {
        grey.extend_from_slice(
            &surface.pixels[y * surface.width + left..y * surface.width + right],
        );
    }
    let side = |from: usize, to: usize| u32::try_from(to - from).unwrap_or(1);
    Picture::from_grey(side(left, right), side(top, bottom), grey)
        .expect("the ink is a part of the surface")
}

/// Read a page into parts, in reading order.
pub fn parts(
    page: &Component,
    images: &BTreeMap<String, Vec<u8>>,
    art: &Art,
    metrics: DisplayMetrics,
) -> Vec<Part> {
    let mut reader = Reader {
        images,
        art,
        parts: Vec::new(),
        metrics,
        numbers: 0,
        labels: 0,
        pictures: BTreeSet::new(),
    };
    reader.read(page);
    reader.parts
}

struct Reader<'a> {
    images: &'a BTreeMap<String, Vec<u8>>,
    art: &'a Art,
    parts: Vec<Part>,
    metrics: DisplayMetrics,
    numbers: usize,
    labels: usize,
    pictures: BTreeSet<(String, u16, u16)>,
}

impl Reader<'_> {
    fn read(&mut self, component: &Component) {
        match component {
            Component::Heading { text } if short(text) => {
                self.parts.push(Part::Heading(text.clone()));
            }
            Component::Heading { text } => self.long(text),
            Component::Text { text, .. } if text.trim().is_empty() => {}
            Component::Text { text, dim } => {
                for line in text.lines().filter(|line| !line.trim().is_empty()) {
                    self.parts.push(if *dim {
                        Part::Dim(line.to_owned())
                    } else {
                        Part::Block(Block::plain(line))
                    });
                }
            }
            Component::Bar { label, value, max } => {
                let label = self.label(label);
                self.parts.push(Part::Bar {
                    label,
                    value: *value,
                    max: *max,
                });
            }
            Component::Button { label, action } => {
                let label = self.label(label);
                self.parts.push(Part::Button {
                    label,
                    action: action.clone(),
                });
            }
            Component::List { entries } => {
                for entry in entries {
                    let label = self.label(&entry.label);
                    let detail = if entry.detail.chars().count() > 4 * LONGEST_LABEL {
                        self.long(&entry.detail);
                        String::new()
                    } else {
                        entry.detail.clone()
                    };
                    self.parts.push(Part::Entry(Entry {
                        label,
                        detail,
                        ..entry.clone()
                    }));
                }
            }
            Component::Picture { image, alt } => self.picture(image, alt),
            Component::Column { children } => children.iter().for_each(|child| self.read(child)),
            Component::Row { children } => {
                let boards: Option<Vec<_>> = children.iter().map(titled_board).collect();
                match boards {
                    Some(boards) if boards.len() > 1 => self.boards(&boards),
                    _ => children.iter().for_each(|child| self.read(child)),
                }
            }
            Component::Board {
                columns,
                rows,
                pieces,
            } => match squares(*columns, *rows, pieces, self.metrics) {
                Some((columns, cells)) => self.parts.push(Part::Grid { columns, cells }),
                None => self.boards(&[("", *columns, *rows, pieces)]),
            },
        }
    }

    fn long(&mut self, text: &str) {
        self.parts.push(Part::Block(Block::plain(text)));
    }

    /// The label for a control. A long one also becomes a text above it.
    fn label(&mut self, label: &str) -> String {
        if !short(label) {
            self.long(label);
        }
        shortened(label)
    }

    fn boards(&mut self, boards: &[TitledBoard<'_>]) {
        let mut keys = Vec::new();
        let mut areas: Vec<Area> = boards
            .iter()
            .map(|(title, columns, rows, pieces)| Area {
                title: (*title).to_owned(),
                columns: *columns,
                rows: *rows,
                pieces: pieces
                    .iter()
                    .map(|piece| Spot {
                        x: piece.x,
                        y: piece.y,
                        width: piece.width,
                        height: piece.height,
                        label: piece.label.clone(),
                        image: self.piece_picture(piece),
                        selected: piece.selected,
                        dim: piece.dim,
                        number: piece.action.as_ref().map(|action| {
                            self.numbers += 1;
                            keys.push(Key {
                                number: self.numbers,
                                label: piece.label.clone(),
                                action: action.clone(),
                                selected: piece.selected,
                            });
                            self.numbers
                        }),
                        drawn: {
                            self.labels += usize::from(!piece.label.is_empty());
                            self.labels <= MOST_DRAWN
                        },
                    })
                    .collect(),
            })
            .collect();
        number_named_first(&mut areas, &mut keys);
        self.draw(Drawing {
            areas,
            keys,
            framed: true,
        });
    }

    /// The picture of a piece, when it loads and the page can draw one more.
    fn piece_picture(&mut self, piece: &Piece) -> Option<String> {
        let name = piece.image.clone()?;
        self.art.decoded(self.images, &name)?;
        let picture = (name.clone(), piece.width, piece.height);
        if self.pictures.len() >= MOST_DRAWN && !self.pictures.contains(&picture) {
            return None;
        }
        self.pictures.insert(picture);
        Some(name)
    }

    fn picture(&mut self, image: &str, alt: &str) {
        let Some(source) = self.art.decoded(self.images, image) else {
            if !alt.is_empty() {
                self.parts
                    .push(Part::Block(Block::plain(format!("[ {alt} ]"))));
            }
            return;
        };
        let side = |pixels: u32| u16::try_from(pixels).unwrap_or(u16::MAX);
        let (columns, rows) = (side(source.width()), side(source.height()));
        self.draw(Drawing {
            areas: vec![Area {
                title: String::new(),
                columns,
                rows,
                pieces: vec![Spot {
                    x: 0,
                    y: 0,
                    width: columns,
                    height: rows,
                    label: String::new(),
                    image: Some(image.to_owned()),
                    selected: false,
                    dim: false,
                    number: None,
                    drawn: false,
                }],
            }],
            keys: Vec::new(),
            framed: false,
        });
    }

    fn draw(&mut self, drawing: Drawing) {
        let keys = 0..drawing.keys.len();
        self.parts.push(Part::Drawing(Placed {
            drawing: Rc::new(drawing),
            height: HEIGHTS[0],
            keys,
            captioned: false,
        }));
    }
}

fn short(label: &str) -> bool {
    label.chars().count() <= LONGEST_LABEL
}

fn shortened(label: &str) -> String {
    if short(label) {
        return label.to_owned();
    }
    let start: String = label.chars().take(LONGEST_LABEL - 1).collect();
    format!("{}…", start.trim_end())
}

/// Give the lowest numbers to the named keys, so an item keeps its number when
/// the free places around it get one.
fn number_named_first(areas: &mut [Area], keys: &mut [Key]) {
    let Some(first) = keys.first().map(|key| key.number) else {
        return;
    };
    keys.sort_by_key(|key| !key.named());
    let order: BTreeMap<usize, usize> = (first..)
        .zip(keys.iter_mut())
        .map(|(number, key)| (std::mem::replace(&mut key.number, number), number))
        .collect();
    for piece in areas.iter_mut().flat_map(|area| &mut area.pieces) {
        piece.number = piece.number.map(|old| order[&old]);
    }
}

type TitledBoard<'a> = (&'a str, u16, u16, &'a [Piece]);

/// A board, or a column of a heading and a board.
fn titled_board(component: &Component) -> Option<TitledBoard<'_>> {
    match component {
        Component::Board {
            columns,
            rows,
            pieces,
        } => Some(("", *columns, *rows, pieces)),
        Component::Column { children } => match children.as_slice() {
            [board] => titled_board(board),
            [Component::Heading { text }, board @ Component::Board { .. }] => {
                let (_, columns, rows, pieces) = titled_board(board)?;
                Some((text, columns, rows, pieces))
            }
            _ => None,
        },
        _ => None,
    }
}

/// The board as a grid, when its pieces are equal squares without pictures, each
/// label fits in its square, and the reader can use at least half of them.
fn squares(
    columns: u16,
    rows: u16,
    pieces: &[Piece],
    metrics: DisplayMetrics,
) -> Option<(u8, Vec<Square>)> {
    let side = pieces.first()?.width;
    let used = pieces.iter().filter(|piece| piece.action.is_some()).count();
    let even = pieces.iter().all(|piece| {
        piece.width == side
            && piece.height == side
            && piece.x % side == 0
            && piece.y % side == 0
            && piece.image.is_none()
    });
    if !even
        || !columns.is_multiple_of(side)
        || !rows.is_multiple_of(side)
        || used * 2 < pieces.len()
    {
        return None;
    }
    let across = u8::try_from(columns / side)
        .ok()
        .filter(|across| *across <= MAX_COLUMNS)?;
    let room = metrics.content_width() / i32::from(across).max(1) - metrics.tenth_mm(20);
    let wide =
        |piece: &Piece| kobo_ui::measure_text(&piece.label, kobo_ui::FontSize::Body).0 > room;
    if pieces.iter().any(wide) {
        return None;
    }
    let mut cells = vec![Square::default(); usize::from(across) * usize::from(rows / side)];
    if cells.len() > MAX_CELLS {
        return None;
    }
    for piece in pieces {
        let index = usize::from(piece.y / side) * usize::from(across) + usize::from(piece.x / side);
        cells[index] = Square {
            label: piece.label.clone(),
            action: piece.action.clone(),
            selected: piece.selected,
        };
    }
    Some((across, cells))
}

/// Where a drawing of one height puts its areas, in pixels.
struct Plan {
    unit: f32,
    title: i32,
    width: u32,
    height: u32,
}

impl Placed {
    fn plan(&self, metrics: DisplayMetrics) -> Plan {
        let drawing = &self.drawing;
        let gaps = drawing.areas.len().saturating_sub(1);
        let columns = drawing
            .areas
            .iter()
            .map(|area| f32::from(area.columns))
            .sum::<f32>()
            + gaps as f32;
        let rows = drawing
            .areas
            .iter()
            .map(|area| area.rows)
            .max()
            .unwrap_or(1);
        let title = if drawing.areas.iter().all(|area| area.title.is_empty()) {
            0
        } else {
            metrics.tenth_mm(TITLE)
        };
        let room = (metrics.tenth_mm(self.height) - title).max(1);
        let mut unit =
            (metrics.content_width() as f32 / columns).min(room as f32 / f32::from(rows));
        if drawing.framed {
            unit = unit.min(metrics.tenth_mm(UNIT) as f32);
        } else {
            unit = unit.min(LARGEST_PIXEL);
        }
        let side = |units: f32| (units * unit).floor().max(1.0) as u32;
        Plan {
            unit,
            title,
            width: side(columns),
            height: side(f32::from(rows)) + u32::try_from(title).unwrap_or(0),
        }
    }

    pub fn key(&self) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.drawing.hash(&mut hasher);
        self.height.hash(&mut hasher);
        hasher.finish()
    }

    /// The height to ask Cobalt for, in whole millimetres, so that it does not
    /// scale the picture.
    fn millimetres(&self, metrics: DisplayMetrics) -> u16 {
        let height = i64::from(self.plan(metrics).height);
        let density = i64::from(metrics.pixels_per_inch.max(1));
        u16::try_from((height * 254 / density + 10) / 10).unwrap_or(u16::MAX)
    }

    /// The labels that have no room in their piece and no key.
    fn captions(&self, metrics: DisplayMetrics, art: &Art) -> Vec<&str> {
        if self.captioned {
            return Vec::new();
        }
        let unit = self.plan(metrics).unit;
        let pieces = self.drawing.areas.iter().flat_map(|area| &area.pieces);
        pieces
            .filter(|piece| {
                piece.number.is_none()
                    && piece.image.is_none()
                    && !piece.label.is_empty()
                    && piece.ink(metrics, art, unit).is_none()
            })
            .map(|piece| piece.label.as_str())
            .collect()
    }

    pub fn paint(
        &self,
        metrics: DisplayMetrics,
        images: &BTreeMap<String, Vec<u8>>,
        art: &Art,
    ) -> (u32, u32, Vec<u8>) {
        let plan = self.plan(metrics);
        let mut canvas = Canvas::new(plan.width, plan.height);
        let mut left = 0.0;
        let mut badges = Vec::new();
        for area in &self.drawing.areas {
            if !area.title.is_empty() {
                let width = (f32::from(area.columns) * plan.unit) as i32;
                canvas.stamp(&art.label(metrics, &area.title, width), left as i32, 0);
            }
            for piece in &area.pieces {
                let frame = Frame::of(piece, plan.unit, left, plan.title);
                piece.paint(
                    &mut canvas,
                    frame,
                    (metrics, images, art),
                    &self.drawing,
                    plan.unit,
                );
                if let Some(number) = piece.number {
                    badges.push((number, piece.badge(metrics, frame)));
                }
            }
            left += (f32::from(area.columns) + 1.0) * plan.unit;
        }
        for (number, (x, y, radius)) in badges {
            canvas.badge(x, y, radius, number);
        }
        (plan.width, plan.height, canvas.grey)
    }
}

/// The rectangle of a piece on the canvas.
#[derive(Clone, Copy)]
struct Frame {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Frame {
    fn of(piece: &Spot, unit: f32, left: f32, top: i32) -> Self {
        let edge = |units: u16| f32::from(units) * unit;
        let (x, y) = ((left + edge(piece.x)) as i32, edge(piece.y) as i32);
        Self {
            x,
            y: y + top,
            width: (left + edge(piece.x + piece.width)) as i32 - x,
            height: edge(piece.y + piece.height) as i32 - y,
        }
    }

    fn inset(self, by: i32) -> Self {
        Self {
            x: self.x + by,
            y: self.y + by,
            width: (self.width - 2 * by).max(1),
            height: (self.height - 2 * by).max(1),
        }
    }
}

const PADDING: i32 = 8;

impl Spot {
    fn small(&self, metrics: DisplayMetrics, frame: Frame) -> bool {
        frame.width.min(frame.height) < metrics.tenth_mm(BADGE) * 4
    }

    fn badge(&self, metrics: DisplayMetrics, frame: Frame) -> (i32, i32, i32) {
        let radius = metrics
            .tenth_mm(BADGE)
            .min(frame.width.min(frame.height) * 2 / 5);
        if self.image.is_none() && self.small(metrics, frame) {
            return (
                frame.x + frame.width / 2,
                frame.y + frame.height / 2,
                radius,
            );
        }
        (frame.x + radius + 4, frame.y + radius + 4, radius)
    }

    /// The label, when it fits in the piece.
    fn ink(&self, metrics: DisplayMetrics, art: &Art, unit: f32) -> Option<Rc<Picture>> {
        let frame = Frame::of(self, unit, 0.0, 0).inset(PADDING);
        if !self.drawn
            || self.label.trim().is_empty()
            || (self.number.is_some() && self.small(metrics, frame))
        {
            return None;
        }
        // Draw only a label that has a chance, because drawing takes time.
        let (width, height) = kobo_ui::measure_text(&self.label, kobo_ui::FontSize::Body);
        if i64::from(width) * i64::from(height) / 2
            > i64::from(frame.width) * i64::from(frame.height)
        {
            return None;
        }
        let ink = art.label(metrics, &self.label, frame.width);
        let fits = |pixels: u32, room: i32| i32::try_from(pixels).is_ok_and(|size| size <= room);
        (fits(ink.width(), frame.width) && fits(ink.height(), frame.height)).then_some(ink)
    }

    fn paint(
        &self,
        canvas: &mut Canvas,
        frame: Frame,
        (metrics, images, art): (DisplayMetrics, &BTreeMap<String, Vec<u8>>, &Art),
        drawing: &Drawing,
        unit: f32,
    ) {
        let (border, tone) = match (drawing.framed, self.selected, self.dim) {
            (false, ..) => (0, PAPER),
            (_, true, _) => (7, INK),
            (_, _, true) => (2, FAINT),
            _ => (3, INK),
        };
        let edge = if drawing.framed {
            frame.inset(2)
        } else {
            frame
        };
        canvas.fill(edge, tone);
        canvas.fill(edge.inset(border), PAPER);
        let inside = if drawing.framed {
            frame.inset(PADDING)
        } else {
            frame
        };
        let side = |pixels: i32| u32::try_from(pixels).unwrap_or(1);
        let content = match &self.image {
            Some(name) => art.scaled(images, name, side(inside.width), side(inside.height)),
            None => self.ink(metrics, art, unit),
        };
        if let Some(content) = content {
            let centred = |room: i32, size: u32| (room - i32::try_from(size).unwrap_or(room)) / 2;
            canvas.stamp(
                &content,
                inside.x + centred(inside.width, content.width()),
                inside.y + centred(inside.height, content.height()),
            );
        }
    }
}

struct Canvas {
    width: i32,
    height: i32,
    grey: Vec<u8>,
}

impl Canvas {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width: i32::try_from(width).unwrap_or(1),
            height: i32::try_from(height).unwrap_or(1),
            grey: vec![PAPER; width as usize * height as usize],
        }
    }

    fn set(&mut self, x: i32, y: i32, value: u8) {
        if (0..self.width).contains(&x) && (0..self.height).contains(&y) {
            self.grey[(y * self.width + x) as usize] = value;
        }
    }

    fn fill(&mut self, frame: Frame, value: u8) {
        for y in frame.y..frame.y + frame.height {
            for x in frame.x..frame.x + frame.width {
                self.set(x, y, value);
            }
        }
    }

    fn stamp(&mut self, picture: &Picture, left: i32, top: i32) {
        let width = picture.width().max(1) as usize;
        for (y, row) in (top..).zip(picture.grey().chunks(width)) {
            for (x, value) in (left..).zip(row) {
                self.set(x, y, *value);
            }
        }
    }

    fn badge(&mut self, x: i32, y: i32, radius: i32, number: usize) {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dy * dy <= radius * radius {
                    self.set(x + dx, y + dy, INK);
                }
            }
        }
        let squares =
            oink_ui::map::number_squares((x as f32, y as f32), radius as f32 * 0.9, number);
        for (left, top, side) in squares {
            let at = |value: i64| i32::try_from(value).unwrap_or(-1);
            let side = i32::try_from(side).unwrap_or(1);
            let digit = Frame {
                x: at(left),
                y: at(top),
                width: side,
                height: side,
            };
            self.fill(digit, PAPER);
        }
    }
}

/// Add the parts of one page to a screen. `picture` gives the picture of a
/// drawing of the given size.
pub fn add_parts(
    mut builder: ScreenBuilder,
    parts: &[Part],
    metrics: DisplayMetrics,
    art: &Art,
    picture: &dyn Fn(&Placed, u32, u32) -> Option<TilePicture>,
) -> ScreenBuilder {
    let mut index = 0;
    while let Some(part) = parts.get(index) {
        index += 1;
        builder = match part {
            Part::Heading(text) => builder.section(text.clone()),
            Part::Block(block) => {
                builder.rich_text(&block.text, block.spans.clone(), Block::presentation())
            }
            Part::Dim(text) => builder.secondary(text.clone()),
            Part::Bar { label, value, max } => builder
                .text(format!("{label} {value}/{max}"))
                .progress(percent(*value, *max)),
            Part::Button { .. } => {
                let run = run(&parts[index - 1..], |part| match part {
                    Part::Button { label, action } => Some((label, action)),
                    _ => None,
                });
                index += run.len() - 1;
                let across = across(run.iter().map(|(label, _)| label.as_str()), metrics);
                run.chunks(across.min(BUTTON_COLUMNS))
                    .fold(builder, |builder, chunk| {
                        let named = chunk
                            .iter()
                            .map(|(label, action)| (action_name(action), (*label).clone()));
                        builder.buttons(named)
                    })
            }
            Part::Entry(_) => {
                let run = run(&parts[index - 1..], |part| match part {
                    Part::Entry(entry) => Some(entry),
                    _ => None,
                });
                index += run.len() - 1;
                builder.rows(run.into_iter().map(row))
            }
            Part::PlainPage => builder.button(PLAIN_PAGE, "Show the plain page"),
            Part::Grid { columns, cells } => builder.grid_with_selection(
                *columns,
                true,
                cells.iter().map(|cell| {
                    let action = cell.action.as_deref().map(action_name);
                    (
                        action.unwrap_or_else(|| IDLE.to_owned()),
                        cell.label.clone(),
                        cell.selected,
                    )
                }),
            ),
            Part::Drawing(placed) => {
                let plan = placed.plan(metrics);
                if let Some(picture) = picture(placed, plan.width, plan.height) {
                    builder = builder.unframed_picture(picture, placed.millimetres(metrics));
                }
                let captions = placed.captions(metrics, art);
                if !captions.is_empty() {
                    builder = builder.secondary(captions.join("  ·  "));
                }
                add_keys(builder, &placed.drawing.keys[placed.keys.clone()], metrics)
            }
        };
    }
    builder
}

/// The parts of one kind at the start of `parts`.
fn run<'a, T>(parts: &'a [Part], of_kind: impl Fn(&'a Part) -> Option<T>) -> Vec<T> {
    parts.iter().map_while(of_kind).collect()
}

/// How many controls with these labels fit side by side.
fn across<'a>(labels: impl Iterator<Item = &'a str>, metrics: DisplayMetrics) -> usize {
    let widest = labels
        .map(|label| kobo_ui::measure_text(label, kobo_ui::FontSize::Body).0)
        .max()
        .unwrap_or(0)
        + metrics.tenth_mm(60);
    usize::try_from(metrics.content_width() / widest)
        .unwrap_or(1)
        .max(1)
}

fn percent(value: i32, max: i32) -> u8 {
    let share = i64::from(value.max(0)) * 100 / i64::from(max.max(1));
    u8::try_from(share.min(100)).unwrap_or(100)
}

fn row(entry: &Entry) -> (String, String, String, RowLead) {
    let action = entry.action.as_deref().map(action_name);
    let glyph = if entry.selected {
        Glyph::Check
    } else if action.is_some() {
        Glyph::Circle
    } else {
        Glyph::Note
    };
    (
        action.unwrap_or_else(|| IDLE.to_owned()),
        entry.label.clone(),
        entry.detail.clone(),
        RowLead::Icon(glyph),
    )
}

fn add_keys(mut builder: ScreenBuilder, keys: &[Key], metrics: DisplayMetrics) -> ScreenBuilder {
    let (named, plain): (Vec<&Key>, Vec<&Key>) = keys.iter().partition(|key| key.named());
    let labels: Vec<String> = named.iter().map(|key| key_label(key)).collect();
    let across = across(labels.iter().map(String::as_str), metrics);
    let groups = [(across.min(NAMED_COLUMNS), named), (KEYPAD_COLUMNS, plain)];
    for (columns, keys) in groups {
        if !keys.is_empty() {
            builder = builder.grid_with_selection(
                u8::try_from(columns).unwrap_or(1),
                false,
                keys.iter()
                    .map(|key| (action_name(&key.action), key_label(key), key.selected)),
            );
        }
    }
    builder
}

fn key_label(key: &Key) -> String {
    if key.named() {
        let words = key.label.chars().filter(|letter| !letter.is_control());
        let words: String = words.take(LONGEST_LABEL / 2).collect();
        let more = if words.len() < key.label.len() {
            "…"
        } else {
            ""
        };
        format!("{} {words}{more}", key.number)
    } else {
        key.number.to_string()
    }
}

/// True when the whole screen is visible. The other issues are about the words
/// that the game chose.
pub fn fits(screen: &Screen, metrics: DisplayMetrics) -> bool {
    !screen.validate(&metrics).iter().any(|issue| {
        matches!(
            issue.kind,
            LayoutIssueKind::ContentOverflow { .. }
                | LayoutIssueKind::Clipped
                | LayoutIssueKind::InteractiveOffscreen
                | LayoutIssueKind::TouchTargetTooSmall { .. }
                | LayoutIssueKind::TextOverflow
                | LayoutIssueKind::CollectionTruncated { .. }
        )
    })
}

/// Move the long captions of a board into a text below it.
pub fn spread_captions(parts: Vec<Part>, metrics: DisplayMetrics, art: &Art) -> Vec<Part> {
    let mut spread = Vec::new();
    for part in parts {
        let Part::Drawing(placed) = part else {
            spread.push(part);
            continue;
        };
        let at = |height| {
            let placed = Placed {
                height,
                ..placed.clone()
            };
            placed.captions(metrics, art).join("  ·  ")
        };
        let captioned = at(HEIGHTS[0]).chars().count() > LONGEST_CAPTION;
        let captions = if captioned {
            at(HEIGHTS[HEIGHTS.len() - 1])
        } else {
            String::new()
        };
        spread.push(Part::Drawing(Placed {
            captioned,
            ..placed
        }));
        if captioned {
            spread.push(Part::Dim(captions));
        }
    }
    spread
}

/// The largest count below `end` that `fits`, but at least one.
fn most(end: usize, fits: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (1, end.max(2));
    while high - low > 1 {
        let middle = low.midpoint(high);
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// Divide the parts into pages that fit. `fits` measures one page, and its
/// second argument says whether there are others.
pub fn paginate(
    parts: Vec<Part>,
    metrics: DisplayMetrics,
    fits: &dyn Fn(&[Part], bool) -> bool,
) -> Vec<Vec<Part>> {
    let drawn = parts.iter().any(|part| matches!(part, Part::Drawing(_)));
    let sized =
        |height| -> Vec<Part> { parts.iter().map(|part| at_height(part, height)).collect() };
    if let Some(height) = tallest(drawn, |height| fits(&sized(height), false)) {
        return vec![sized(height)];
    }
    let mut pages = Vec::new();
    let mut page: Vec<Part> = Vec::new();
    let mut waiting: VecDeque<Part> = parts.into();
    while let Some(part) = waiting.pop_front() {
        if let Some(part) = added(&page, &part, fits) {
            page.push(part);
        } else if page.is_empty() {
            let (first, rest) = divided(part, metrics, fits);
            pages.push(vec![first]);
            rest.into_iter()
                .rev()
                .for_each(|part| waiting.push_front(part));
        } else {
            waiting.push_front(part);
            // A heading stays with what it introduces.
            if page.len() > 1 && matches!(page.last(), Some(Part::Heading(_))) {
                waiting.extend(page.pop());
                waiting.rotate_right(1);
            }
            pages.push(std::mem::take(&mut page));
        }
    }
    if !page.is_empty() {
        pages.push(page);
    }
    pages
}

/// The tallest height that fits. Only a drawing has more than one.
fn tallest(drawn: bool, fits: impl Fn(i32) -> bool) -> Option<i32> {
    if fits(HEIGHTS[0]) {
        return Some(HEIGHTS[0]);
    }
    let last = HEIGHTS.len() - 1;
    if !drawn || !fits(HEIGHTS[last]) {
        return None;
    }
    let (mut high, mut low) = (0, last);
    while low - high > 1 {
        let middle = usize::midpoint(low, high);
        if fits(HEIGHTS[middle]) {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(HEIGHTS[low])
}

fn at_height(part: &Part, height: i32) -> Part {
    match part {
        Part::Drawing(placed) => Part::Drawing(Placed {
            height,
            ..placed.clone()
        }),
        other => other.clone(),
    }
}

/// The part at the tallest size that still fits under `page`.
fn added(page: &[Part], part: &Part, fits: &dyn Fn(&[Part], bool) -> bool) -> Option<Part> {
    let height = tallest(matches!(part, Part::Drawing(_)), |height| {
        let mut page = page.to_vec();
        page.push(at_height(part, height));
        fits(&page, true)
    })?;
    Some(at_height(part, height))
}

/// A part that is too long for a page of its own, as one that fits and the rest.
fn divided(
    part: Part,
    metrics: DisplayMetrics,
    fits: &dyn Fn(&[Part], bool) -> bool,
) -> (Part, Vec<Part>) {
    match part {
        Part::Block(block) => {
            let mut pieces = pages::paginate(metrics, std::slice::from_ref(&block), true, 0, 0)
                .into_iter()
                .flatten()
                .map(Part::Block);
            let first = pieces.next().unwrap_or(Part::Block(block));
            (first, pieces.collect())
        }
        Part::Dim(text) => {
            let (first, rest) = divided(Part::Block(Block::plain(text)), metrics, fits);
            let dim = |part| match part {
                Part::Block(block) => Part::Dim(block.text),
                other => other,
            };
            (dim(first), rest.into_iter().map(dim).collect())
        }
        Part::Grid { columns, cells } => {
            let across = usize::from(columns);
            let with = |cells: &[Square]| Part::Grid {
                columns,
                cells: cells.to_vec(),
            };
            let rows = most(cells.len().div_ceil(across), |rows| {
                fits(&[with(&cells[..rows * across])], true)
            });
            let split = (rows * across).min(cells.len());
            let (first, rest) = cells.split_at(split);
            let rest = if rest.is_empty() {
                Vec::new()
            } else {
                vec![with(rest)]
            };
            (with(first), rest)
        }
        Part::Drawing(placed) => {
            let Range { start, end } = placed.keys;
            let one = |height, captioned| {
                Part::Drawing(Placed {
                    height,
                    captioned,
                    keys: start..(start + 1).min(end),
                    ..placed.clone()
                })
            };
            // A key matters more than a caption that leaves no room for it.
            let (height, captioned) = HEIGHTS[HEIGHTS.len() / 2..]
                .iter()
                .map(|height| (*height, placed.captioned))
                .find(|(height, captioned)| fits(&[one(*height, *captioned)], true))
                .unwrap_or((HEIGHTS[HEIGHTS.len() / 2], true));
            let with = |keys: Range<usize>| {
                Part::Drawing(Placed {
                    height,
                    captioned,
                    keys,
                    ..placed.clone()
                })
            };
            let split = if start == end {
                end
            } else {
                start + most(end - start, |keys| fits(&[with(start..start + keys)], true))
            };
            let rest = if split < end {
                vec![with(split..end)]
            } else {
                Vec::new()
            };
            (with(start..split), rest)
        }
        other => (other, Vec::new()),
    }
}

/// The page on show, with the pictures that Cobalt holds for it.
pub struct Sheet {
    pub pages: Vec<Vec<Part>>,
    pub actions: Vec<String>,
    /// What the pages were laid out from, so turning a page measures nothing.
    pub source: u64,
    pictures: BTreeMap<u64, TilePicture>,
}

impl Sheet {
    pub fn new(pages: Vec<Vec<Part>>, actions: Vec<String>, source: u64) -> Self {
        Self {
            pages,
            actions,
            source,
            pictures: BTreeMap::new(),
        }
    }

    pub fn picture(&self, placed: &Placed) -> Option<TilePicture> {
        self.pictures.get(&placed.key()).copied()
    }

    pub fn take_pictures(&mut self) -> BTreeMap<u64, TilePicture> {
        std::mem::take(&mut self.pictures)
    }

    pub fn keep_picture(&mut self, key: u64, picture: TilePicture) {
        self.pictures.insert(key, picture);
    }

    pub fn drawings(&self, page: usize) -> Vec<Placed> {
        let parts = self.pages.get(page).map_or(&[][..], Vec::as_slice);
        parts
            .iter()
            .filter_map(|part| match part {
                Part::Drawing(placed) => Some(placed.clone()),
                _ => None,
            })
            .collect()
    }
}

/// A picture of the right size for measuring.
pub fn stand_in(_: &Placed, width: u32, height: u32) -> Option<TilePicture> {
    Some(TilePicture::new(PictureHandle(0), width, height))
}

pub fn source_of(parts: &impl std::fmt::Debug) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    format!("{parts:?}").hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kobo_sdk::CLARA_BW_METRICS;

    fn piece(x: u16, y: u16, label: &str) -> Piece {
        Piece {
            x,
            y,
            width: 1,
            height: 1,
            label: label.to_owned(),
            image: None,
            action: Some(format!("go:{x}:{y}")),
            selected: false,
            dim: false,
        }
    }

    fn board(side: u16, label: &str) -> Component {
        Component::Board {
            columns: side,
            rows: side,
            pieces: (0..side * side)
                .map(|index| piece(index % side, index / side, label))
                .collect(),
        }
    }

    fn read(page: &Component) -> Vec<Part> {
        parts(page, &BTreeMap::new(), &Art::default(), CLARA_BW_METRICS)
    }

    fn screen(parts: &[Part]) -> Screen {
        let builder = ScreenBuilder::new("test").top_bar("Test").reading(true);
        let art = Art::default();
        add_parts(builder, parts, CLARA_BW_METRICS, &art, &stand_in)
            .page_turns("back", "next")
            .page_position(1, 2)
            .build()
    }

    fn pages_of(page: &Component) -> Vec<Vec<Part>> {
        let parts = spread_captions(read(page), CLARA_BW_METRICS, &Art::default());
        paginate(parts, CLARA_BW_METRICS, &|parts, _| {
            fits(&screen(parts), CLARA_BW_METRICS)
        })
    }

    #[test]
    fn a_board_of_equal_squares_takes_the_taps_itself() {
        let parts = read(&board(9, ""));
        assert!(
            matches!(parts.as_slice(), [Part::Grid { columns: 9, cells }] if cells.len() == 81)
        );
        assert!(fits(&screen(&parts), CLARA_BW_METRICS));
    }

    #[test]
    fn a_board_too_large_for_a_grid_has_every_key_on_some_page() {
        let pages = pages_of(&board(13, "+"));
        let mut keys = Vec::new();
        for page in &pages {
            assert!(fits(&screen(page), CLARA_BW_METRICS));
            for part in page {
                let Part::Drawing(placed) = part else {
                    panic!("only boards: {part:?}")
                };
                keys.extend(
                    placed.drawing.keys[placed.keys.clone()]
                        .iter()
                        .map(|key| key.number),
                );
            }
        }
        assert_eq!(keys, (1..=169).collect::<Vec<_>>());
    }

    #[test]
    fn a_tall_grid_and_long_labels_reach_every_page() {
        let tall = Component::Board {
            columns: 3,
            rows: 24,
            pieces: (0..72).map(|n| piece(n % 3, n / 3, "x")).collect(),
        };
        let pages = pages_of(&tall);
        let squares: usize = pages
            .iter()
            .flatten()
            .map(|part| match part {
                Part::Grid { cells, .. } => cells.len(),
                other => panic!("only squares: {other:?}"),
            })
            .sum();
        assert_eq!(squares, 72);
        assert!(pages
            .iter()
            .all(|page| fits(&screen(page), CLARA_BW_METRICS)));

        let long = "word ".repeat(900);
        let mut pieces: Vec<Piece> = (0..20).map(|n| piece(n % 5, n / 5, "Card")).collect();
        pieces[7].label.clone_from(&long);
        pieces[7].width = 2;
        let entry = Entry {
            label: long.clone(),
            detail: long.clone(),
            action: Some("go".into()),
            selected: false,
        };
        let bar = Component::Bar {
            label: long.clone(),
            value: 1,
            max: 2,
        };
        for page in [
            Component::Board {
                columns: 6,
                rows: 4,
                pieces,
            },
            Component::Text {
                text: long.clone(),
                dim: true,
            },
            Component::Heading { text: long.clone() },
            Component::List {
                entries: vec![entry],
            },
            Component::Button {
                label: long,
                action: "go".into(),
            },
            bar,
        ] {
            for page in pages_of(&page) {
                assert!(fits(&screen(&page), CLARA_BW_METRICS), "{page:?}");
            }
        }
    }

    #[test]
    fn many_captions_leave_every_key_in_reach() {
        let mut pieces: Vec<Piece> = (0..576)
            .map(|n| Piece {
                action: None,
                ..piece(n % 24, n / 24, "a label without room")
            })
            .collect();
        pieces[40].action = Some("go".into());
        pieces[500].action = Some("go".into());
        let pages = pages_of(&Component::Board {
            columns: 24,
            rows: 24,
            pieces,
        });
        let mut keys = 0;
        for page in &pages {
            assert!(fits(&screen(page), CLARA_BW_METRICS));
            for part in page {
                if let Part::Drawing(placed) = part {
                    keys += placed.keys.len();
                }
            }
        }
        assert_eq!(keys, 2);
    }

    #[test]
    fn short_labels_in_their_cells_do_not_repeat_below() {
        let pieces = (0..81)
            .map(|n| Piece {
                action: None,
                ..piece(n % 9, n / 9, &n.to_string())
            })
            .collect();
        let pages = pages_of(&Component::Board {
            columns: 9,
            rows: 9,
            pieces,
        });
        assert!(
            matches!(pages.as_slice(), [page] if page.len() == 1),
            "{pages:?}"
        );
    }

    #[test]
    fn squares_with_wide_labels_become_one_numbered_board() {
        for (side, label) in [(6, "old red key"), (8, "Room 12")] {
            let pages = pages_of(&board(side, label));
            let boards = pages.iter().flatten();
            assert!(boards.clone().all(|part| matches!(part, Part::Drawing(_))));
            let keys: usize = boards
                .map(|part| match part {
                    Part::Drawing(placed) => placed.keys.len(),
                    _ => 0,
                })
                .sum();
            assert_eq!(keys, usize::from(side * side));
        }
        assert!(matches!(
            read(&board(8, "12")).as_slice(),
            [Part::Grid { .. }]
        ));
    }

    #[test]
    fn a_numbered_board_looks_the_same_at_each_view() {
        let pieces = (0..100)
            .map(|n| Piece {
                action: None,
                ..piece(n % 10, n / 10, &(n + 1).to_string())
            })
            .collect();
        let board = Component::Board {
            columns: 10,
            rows: 10,
            pieces,
        };
        let art = Art::default();
        let mut views = Vec::new();
        for _ in 0..2 {
            art.trim();
            let parts = parts(&board, &BTreeMap::new(), &art, CLARA_BW_METRICS);
            let [Part::Drawing(placed)] = &spread_captions(parts, CLARA_BW_METRICS, &art)[..]
            else {
                panic!("one drawing without captions")
            };
            assert!(placed.captions(CLARA_BW_METRICS, &art).len() <= 1);
            views.push(placed.paint(CLARA_BW_METRICS, &BTreeMap::new(), &art));
        }
        assert!(views[0] == views[1]);
    }

    #[test]
    fn a_board_with_many_named_keys_is_laid_out_fast() {
        let board = Component::Board {
            columns: 24,
            rows: 24,
            pieces: (0..576)
                .map(|n| piece(n % 24, n / 24, &format!("Card {n}")))
                .collect(),
        };
        let start = std::time::Instant::now();
        let pages = pages_of(&board);
        assert!(pages.len() > 2);
        eprintln!("{} pages in {:?}", pages.len(), start.elapsed());
    }

    #[test]
    fn a_long_page_is_divided_and_a_heading_stays_with_its_part() {
        let text = |text: String| Component::Text { text, dim: false };
        let page = Component::Column {
            children: (0..12)
                .flat_map(|index| {
                    [
                        Component::Heading {
                            text: format!("Part {index}"),
                        },
                        text("word ".repeat(60)),
                    ]
                })
                .chain([text("long ".repeat(900))])
                .collect(),
        };
        let pages = pages_of(&page);
        assert!(pages.len() > 2);
        let mut words = 0;
        for page in &pages {
            assert!(fits(&screen(page), CLARA_BW_METRICS));
            assert!(!matches!(page.last(), Some(Part::Heading(_))));
            for part in page {
                if let Part::Block(block) = part {
                    words += block.text.split_whitespace().count();
                }
            }
        }
        assert_eq!(words, 12 * 60 + 900);
    }

    #[test]
    fn named_pieces_get_the_first_numbers() {
        let mut pieces = vec![piece(0, 0, "+"), piece(1, 0, "Rod")];
        pieces[1].width = 2;
        let page = Component::Board {
            columns: 3,
            rows: 1,
            pieces,
        };
        let parts = read(&page);
        let [Part::Drawing(placed)] = parts.as_slice() else {
            panic!("one drawing: {parts:?}")
        };
        let numbers: Vec<_> = placed.drawing.areas[0]
            .pieces
            .iter()
            .map(|piece| piece.number)
            .collect();
        assert_eq!(numbers, [Some(2), Some(1)]);
    }

    #[test]
    fn a_label_without_room_moves_under_the_board() {
        let mut long = piece(0, 0, "A label that is much too long for its piece");
        long.action = None;
        let page = Component::Board {
            columns: 12,
            rows: 2,
            pieces: vec![long],
        };
        let [Part::Drawing(placed)] = &read(&page)[..] else {
            panic!("one drawing")
        };
        assert_eq!(placed.captions(CLARA_BW_METRICS, &Art::default()).len(), 1);
    }
}
