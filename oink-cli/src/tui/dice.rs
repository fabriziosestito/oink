//! Dice pictures for the check overlay: one picture per die kind, with the
//! rolled number stamped into the picture. The real face photos ship
//! embedded in the binary and draw through the terminal's graphics
//! protocol (`faces`); everything else draws as Unicode half blocks, one
//! art pixel per half cell, so every terminal, Alacritty included, shows
//! the same crisp pixel art without a graphics protocol. Dropped dice
//! stamp in a lighter gray, like the parentheses in the check line. A
//! graphics protocol keeps the photo's transparency and the terminal
//! blends it over its own background; the half blocks flatten the photo
//! onto the paper gray, and a dropped die washes out toward that gray.

use std::collections::HashMap;

use image::{DynamicImage, Rgb, RgbImage};
use oink_core::oink_rulebook::{DiceRoll, Die, RollKind};
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::Frame;

use super::faces;
use crate::picture::{Painter, Picture};

/// Cells one die picture takes, width.
pub const DIE_CELLS: u16 = 16;
/// Cells one die picture takes, height: two art pixels per cell.
pub const DIE_ROWS: u16 = 8;
/// The art canvas, in pixels: one pixel per half cell.
const SIZE: u32 = DIE_CELLS as u32;
const _: () = assert!(DIE_ROWS as u32 * 2 == SIZE);
/// The background gray of a die.
const PAPER: u8 = 235;
/// The outline and number gray of a kept die.
const INK: u8 = 40;
/// The outline and number gray of a dropped die.
const FADED: u8 = 150;

type Point = (i32, i32);

/// The corners of each die shape on the `SIZE` by `SIZE` canvas. The coin
/// is a circle and draws its own ring. Each edge is drawn with its mirror
/// across the vertical axis, so the shapes stay symmetric at this small
/// size; the vertices come in mirrored pairs.
fn outline(die: Die) -> Vec<Point> {
    match die {
        Die::D2 => Vec::new(),
        Die::D4 => vec![(7, 1), (1, 15), (14, 15)],
        Die::D6 => vec![(1, 1), (14, 1), (14, 14), (1, 14)],
        Die::D8 => vec![(7, 1), (15, 8), (7, 15), (0, 8)],
        Die::D10 | Die::Percentile => {
            vec![
                (7, 1),
                (12, 4),
                (15, 8),
                (12, 12),
                (7, 15),
                (3, 12),
                (0, 8),
                (3, 4),
            ]
        }
        Die::D12 => vec![(7, 1), (15, 5), (13, 15), (2, 15), (0, 5)],
        Die::D20 => vec![(7, 1), (15, 4), (15, 11), (7, 15), (0, 11), (0, 4)],
    }
}

/// Where the number stamps. The triangle keeps its number low, where the
/// shape is wide; every other shape has room at the middle.
fn number_anchor(die: Die) -> Point {
    match die {
        Die::D4 => (8, 11),
        _ => (8, 8),
    }
}

/// One die picture: the shape outline with `number` stamped in the middle.
/// A dropped die stamps in the lighter gray.
pub fn die_image(die: Die, number: &str, kept: bool) -> RgbImage {
    let ink = if kept { INK } else { FADED };
    let mut canvas = RgbImage::from_pixel(SIZE, SIZE, Rgb([PAPER, PAPER, PAPER]));
    if die == Die::D2 {
        ring(&mut canvas, ink);
    } else {
        let points = outline(die);
        let count = points.len();
        for index in 0..count {
            let from = points[index];
            let to = points[(index + 1) % count];
            // Only the left half of a symmetric shape is drawn: the right
            // half is its mirror, and drawing both would double the lines.
            if from.0 + to.0 < SIZE as i32 {
                line(&mut canvas, from, to, ink);
                line(&mut canvas, mirror(from), mirror(to), ink);
            }
        }
    }
    stamp(&mut canvas, number, number_anchor(die), ink);
    canvas
}

/// How one die of a roll draws: the real face photo through the painter,
/// or the generated half-block art where no photos ship.
pub enum DieArt<'a> {
    /// A real face photo, decoded once per face and drawn through the
    /// painter.
    Photo(&'a mut Picture),
    /// The generated half-block art, for dice whose photos are not in the
    /// manifest.
    Generated(&'a RgbImage),
}

/// The key of a photo in the cache. `slot` separates the two dice of a
/// percentile pair, which can roll the same face.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PhotoKey {
    die: Die,
    slot: u8,
    face: u16,
    kept: bool,
}

/// The dice pictures of a session: the real face photos through the
/// painter where the art ships, the generated half-block art everywhere
/// else, built once per face on first use and reused for every later roll.
pub struct DiceArt {
    painter: Painter,
    photos: HashMap<PhotoKey, Picture>,
    generated: HashMap<(Die, String, bool), RgbImage>,
}

impl DiceArt {
    pub fn new(painter: Painter) -> Self {
        Self {
            painter,
            photos: HashMap::new(),
            generated: HashMap::new(),
        }
    }

    /// The picture of die `index` of `roll`, ready to draw. A photo face
    /// wins when the terminal draws pictures and the manifest ships the
    /// kind; the first die of a percentile pair carries its tens value, the
    /// second its digit.
    pub fn image(&mut self, roll: &DiceRoll, index: usize) -> Option<DieArt<'_>> {
        let face = *roll.dice.get(index)?;
        let kept = *roll.kept.get(index)?;
        if self.painter.graphics() {
            let slot = match roll.kind {
                RollKind::Percentile => u8::try_from(index).unwrap_or(u8::MAX),
                RollKind::Sum => 0,
            };
            let key = PhotoKey {
                die: roll.die,
                slot,
                face,
                kept,
            };
            if !self.photos.contains_key(&key) {
                let art = photo_image(
                    roll.kind,
                    roll.die,
                    index,
                    face,
                    kept,
                    self.painter.blends_alpha(),
                )
                .map(|picture| self.painter.view(picture));
                if let Some(picture) = art {
                    self.photos.insert(key, picture);
                }
            }
            if let Some(picture) = self.photos.get_mut(&key) {
                return Some(DieArt::Photo(picture));
            }
        }
        // The generated fallback: dice whose photos are not in the
        // manifest, or a terminal in text mode.
        let number = match roll.kind {
            RollKind::Percentile if index == 0 => format!("{:02}", u32::from(face) * 10),
            RollKind::Percentile => face.to_string(),
            RollKind::Sum => face.to_string(),
        };
        let key = (roll.die, number.clone(), kept);
        let entry = self
            .generated
            .entry(key)
            .or_insert_with(|| die_image(roll.die, &number, kept));
        Some(DieArt::Generated(entry))
    }
}

/// The composited photo of one face: transparency kept for the graphics
/// protocols that blend it over the terminal background, flattened onto
/// the paper gray for the half blocks. A broken file returns `None`, and
/// the overlay draws its generated art instead.
fn photo_image(
    kind: RollKind,
    die: Die,
    index: usize,
    face: u16,
    kept: bool,
    blends_alpha: bool,
) -> Option<DynamicImage> {
    faces::bytes(kind, die, index, face).and_then(|bytes| match blends_alpha {
        true => faces::transparent(bytes, kept),
        false => faces::picture(bytes, kept),
    })
}

/// The areas of the dice of `roll`, laid out in centered rows that fit
/// `area`. Area `index` belongs to die `index` of the roll.
pub fn dice_areas(roll: &DiceRoll, area: Rect) -> Vec<Rect> {
    let count = roll.dice.len() as u16;
    if count == 0 {
        return Vec::new();
    }
    let gap: u16 = 1;
    let per_row = (area.width / (DIE_CELLS + gap)).max(1);
    let rows = count.div_ceil(per_row);
    let mut areas = Vec::with_capacity(count as usize);
    for row in 0..rows {
        let first = row * per_row;
        let in_row = (count - first).min(per_row);
        let used = in_row * DIE_CELLS + in_row.saturating_sub(1) * gap;
        let x = area.x + area.width.saturating_sub(used) / 2;
        let y = area.y + row * (DIE_ROWS + gap);
        for column in 0..in_row {
            areas.push(Rect {
                x: x + column * (DIE_CELLS + gap),
                y,
                width: DIE_CELLS,
                height: DIE_ROWS,
            });
        }
    }
    areas
}

/// Paint one die picture into `area` as half blocks: each cell carries two
/// art pixels, the upper one as its foreground and the lower one as its
/// background. The picture is the size of the area, so no resampling takes
/// place and the art stays legible on every terminal.
pub fn paint(frame: &mut Frame, area: Rect, art: &RgbImage) {
    let width = area.width.min(art.width() as u16);
    let rows = area.height.min(art.height().div_ceil(2) as u16);
    for row in 0..rows {
        for column in 0..width {
            let x = u32::from(column);
            let y = u32::from(row) * 2;
            let upper = art.get_pixel(x, y).0;
            let lower = art.get_pixel(x, y + 1).0;
            if let Some(cell) = frame.buffer_mut().cell_mut((area.x + column, area.y + row)) {
                cell.set_symbol("▀")
                    .set_fg(Color::Rgb(upper[0], upper[1], upper[2]))
                    .set_bg(Color::Rgb(lower[0], lower[1], lower[2]));
            }
        }
    }
}

/// The ring of the coin.
fn ring(canvas: &mut RgbImage, ink: u8) {
    let radius = 6.5f32;
    for y in 0..SIZE as i32 {
        for x in 0..SIZE as i32 {
            let dx = x as f32 + 0.5 - SIZE as f32 / 2.0;
            let dy = y as f32 + 0.5 - SIZE as f32 / 2.0;
            let distance = (dx * dx + dy * dy).sqrt();
            if (radius - 0.5..=radius + 0.5).contains(&distance) {
                plot(canvas, x, y, ink);
            }
        }
    }
}

/// The same point mirrored across the vertical axis of the canvas.
fn mirror((x, y): Point) -> Point {
    (SIZE as i32 - 1 - x, y)
}

/// One edge of a shape, as a one-pixel line.
fn line(canvas: &mut RgbImage, from: Point, to: Point, ink: u8) {
    let (x0, y0) = from;
    let (x1, y1) = to;
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let step_x = if x0 < x1 { 1 } else { -1 };
    let step_y = if y0 < y1 { 1 } else { -1 };
    let mut error = dx + dy;
    let (mut x, mut y) = (x0, y0);
    loop {
        plot(canvas, x, y, ink);
        if x == x1 && y == y1 {
            break;
        }
        let twice = 2 * error;
        if twice >= dy {
            error += dy;
            x += step_x;
        }
        if twice <= dx {
            error += dx;
            y += step_y;
        }
    }
}

fn plot(canvas: &mut RgbImage, x: i32, y: i32, ink: u8) {
    if (0..SIZE as i32).contains(&x) && (0..SIZE as i32).contains(&y) {
        canvas.put_pixel(x as u32, y as u32, Rgb([ink, ink, ink]));
    }
}

/// A 3x5 bitmap font for the digits 0 to 9. Bit 2 of each row is the
/// leftmost pixel. The font is small enough for two digits to fit inside
/// the pointed shapes.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// `number` as bitmap digits, centered on `at`. Digits sit one pixel
/// apart, so two digits take seven pixels.
fn stamp(canvas: &mut RgbImage, number: &str, at: Point, ink: u8) {
    let glyphs: Vec<[u8; 5]> = number
        .chars()
        .map(|c| DIGITS[c.to_digit(10).expect("dice numbers are digits") as usize])
        .collect();
    let count = glyphs.len() as i32;
    let width = count * 3 + (count - 1);
    let left = at.0 - width / 2;
    let top = at.1 - 2;
    for (index, glyph) in glyphs.iter().enumerate() {
        let glyph_x = left + index as i32 * 4;
        for (row, bits) in glyph.iter().enumerate() {
            for column in 0..3 {
                if bits & (1 << (2 - column)) != 0 {
                    plot(canvas, glyph_x + column, top + row as i32, ink);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::{Images, Painter};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn roll(die: Die, dice: Vec<u16>, kept: Vec<bool>) -> DiceRoll {
        DiceRoll {
            kind: RollKind::Sum,
            die,
            dice,
            kept,
            total: 0,
        }
    }

    fn count(image: &RgbImage, gray: u8) -> u32 {
        image.pixels().filter(|p| p.0[0] == gray).count() as u32
    }

    #[test]
    fn every_die_draws_its_shape_on_paper() {
        for die in [
            Die::D2,
            Die::D4,
            Die::D6,
            Die::D8,
            Die::D10,
            Die::D12,
            Die::D20,
            Die::Percentile,
        ] {
            let image = die_image(die, "1", true);
            assert_eq!(image.width(), SIZE, "{die:?}");
            assert_eq!(image.height(), SIZE, "{die:?}");
            assert!(count(&image, INK) > 20, "{die:?} draws its outline");
            assert_eq!(
                image.get_pixel(0, 0).0[0],
                PAPER,
                "{die:?} keeps paper corners"
            );
        }
    }

    #[test]
    fn dropped_dice_draw_in_the_lighter_gray() {
        let kept = die_image(Die::D6, "3", true);
        assert!(count(&kept, INK) > 20);
        assert_eq!(count(&kept, FADED), 0);

        let dropped = die_image(Die::D6, "3", false);
        assert!(count(&dropped, FADED) > 20);
        assert_eq!(
            count(&dropped, INK),
            0,
            "nothing stays dark on a dropped die"
        );
    }

    #[test]
    fn the_number_stamps_near_the_center() {
        for number in ["1", "7", "20", "00"] {
            let image = die_image(Die::D6, number, true);
            let stamped = image
                .enumerate_pixels()
                .any(|(x, y, p)| p.0[0] == INK && (6..10).contains(&x) && (4..12).contains(&y));
            assert!(stamped, "{number} stamps inside the shape");
        }

        // The triangle keeps its number low, where the shape is wide.
        let triangle = die_image(Die::D4, "8", true);
        let stamped = triangle
            .enumerate_pixels()
            .any(|(_, y, p)| p.0[0] == INK && y > 8);
        assert!(stamped, "the d4 number sits below the middle");
    }

    #[test]
    fn dice_areas_center_rows_that_wrap() {
        let rolled = roll(Die::D6, vec![1; 5], vec![true; 5]);
        let areas = dice_areas(&rolled, Rect::new(0, 0, 40, 40));
        assert_eq!(areas.len(), 5, "one area per die");
        assert_eq!(areas[0].width, DIE_CELLS);
        assert_eq!(areas[0].height, DIE_ROWS);
        assert_eq!(
            areas[2].y,
            DIE_ROWS + 1,
            "the second row starts after a gap"
        );
        assert_eq!(areas[4].x, 12, "the single die of the last row centers");
    }

    #[test]
    fn two_digit_numbers_keep_a_gap_to_the_outline() {
        // Two digits take seven pixels, so the pointed shapes keep a paper
        // pixel between the leftmost digit and the outline.
        let hexagon = die_image(Die::D20, "20", true);
        assert_eq!(
            hexagon.get_pixel(4, 8).0[0],
            PAPER,
            "a paper gap stays between the d20 wall and its number"
        );
        let kite = die_image(Die::Percentile, "30", true);
        assert_eq!(
            kite.get_pixel(4, 6).0[0],
            PAPER,
            "a paper gap stays between the d% wall and its tens value"
        );
        assert_eq!(hexagon.get_pixel(5, 6).0[0], INK, "the number is drawn");
    }

    #[test]
    fn a_die_paints_two_art_pixels_per_cell() {
        let mut terminal = Terminal::new(TestBackend::new(DIE_CELLS, DIE_ROWS)).unwrap();
        let art = die_image(Die::D6, "4", true);
        terminal
            .draw(|frame| paint(frame, frame.area(), &art))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let cell = buffer.cell((5, 0)).unwrap();
        assert_eq!(cell.symbol(), "▀", "every cell holds a half block");
        assert_eq!(cell.fg, Color::Rgb(PAPER, PAPER, PAPER), "paper is upper");
        assert_eq!(cell.bg, Color::Rgb(INK, INK, INK), "the wall is lower");

        let middle = buffer.cell((7, 4)).unwrap();
        assert_ne!(
            middle.fg, middle.bg,
            "the number or a wall differs from the paper"
        );
    }

    #[test]
    fn percentile_dice_show_two_different_photos() {
        let mut art = DiceArt::new(Painter::halfblocks());
        let rolled = DiceRoll {
            kind: RollKind::Percentile,
            die: Die::Percentile,
            dice: vec![3, 3],
            kept: vec![true, true],
            total: 33,
        };
        assert!(matches!(art.image(&rolled, 0), Some(DieArt::Photo(_))));
        assert!(matches!(art.image(&rolled, 1), Some(DieArt::Photo(_))));
        assert_eq!(
            art.photos.len(),
            2,
            "tens 30 and units 3 are different pictures"
        );
        assert!(art.image(&rolled, 2).is_none(), "no third die exists");
    }

    #[test]
    fn a_dropped_die_uses_its_own_photo() {
        let mut art = DiceArt::new(Painter::halfblocks());
        let rolled = roll(Die::D6, vec![3, 3], vec![true, false]);
        assert!(matches!(art.image(&rolled, 0), Some(DieArt::Photo(_))));
        assert!(matches!(art.image(&rolled, 1), Some(DieArt::Photo(_))));
        assert_eq!(art.photos.len(), 2, "kept and dropped do not share a photo");
    }

    #[test]
    fn dice_without_photos_fall_back_to_the_generated_art() {
        let mut art = DiceArt::new(Painter::halfblocks());
        let rolled = roll(Die::D4, vec![4], vec![true]);
        assert!(matches!(art.image(&rolled, 0), Some(DieArt::Generated(_))));
        assert!(art.photos.is_empty(), "no photo was cached");
    }

    #[test]
    fn text_mode_keeps_the_generated_art() {
        let mut art = DiceArt::new(Painter::probe(Images::Text));
        let rolled = roll(Die::D6, vec![3], vec![true]);
        assert!(matches!(art.image(&rolled, 0), Some(DieArt::Generated(_))));
        assert!(art.photos.is_empty(), "text mode requests no photo");
    }

    #[test]
    fn a_graphics_protocol_keeps_the_photo_transparent_and_the_half_blocks_flatten_it() {
        let kept = photo_image(RollKind::Sum, Die::D6, 0, 3, true, true)
            .unwrap()
            .into_rgba8();
        assert_eq!(
            kept.get_pixel(0, 0).0[3],
            0,
            "corners stay transparent on a graphics protocol"
        );

        let flat = photo_image(RollKind::Sum, Die::D6, 0, 3, true, false)
            .unwrap()
            .into_rgb8();
        assert_eq!(
            flat.get_pixel(0, 0).0,
            [PAPER; 3],
            "the half blocks flatten the photo onto the paper"
        );
    }
}
