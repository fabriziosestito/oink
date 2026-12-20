//! The generated dice pictures: one grey shape per rolled die with the face
//! stamped in the middle.
//!
//! These are the fallback art of the check overlay. A die shows its real face
//! photo from `dice_faces`; this module draws the die only when that photo is
//! missing, or does not decode or fit.
//!
//! The runtime takes grey bytes and dithers nothing, so this module draws at
//! the size it is handed: a shape outline, a light fill, and a 3 by 5 digit
//! font scaled up. Paper is white, ink is black, and the fill is a mid grey so
//! the number stays the darkest thing on the tile.

use oink_core::oink_rulebook::model::Die;
use std::f32::consts::FRAC_1_SQRT_2;

/// How many pixels of black outline a shape has.
const OUTLINE: i32 = 3;
/// The grey of a die face.
const FILL: u8 = 200;

/// One die as a square picture of grey bytes, row major.
///
/// `face` is the rolled number, already clamped to the die's sides. The shape
/// follows the die: a circle for a coin, a square for a cube, a diamond for a
/// four, eight, or ten sided die, and a hexagon for a twelve or twenty sided
/// one. A percentile roll is a square like any other, because the number it
/// carries is the tens and the units together.
pub fn die_picture(face: u16, die: Die, size: u32) -> Vec<u8> {
    let size = size.max(32);
    let mut grey = vec![255u8; (size * size) as usize];
    let centre = size as f32 / 2.0;
    let radius = centre - 2.0;
    let shape = Shape::of(die);
    for y in 0..size {
        for x in 0..size {
            let depth = shape.depth(x as f32 + 0.5 - centre, y as f32 + 0.5 - centre, radius);
            if depth < 0.0 {
                continue;
            }
            let value = if depth <= OUTLINE as f32 { 0 } else { FILL };
            grey[(y * size + x) as usize] = value;
        }
    }
    draw_number(&mut grey, size, face);
    grey
}

/// The dice of one overlay page side by side, as one picture of grey bytes.
///
/// Each die is a `(width, height, grey, kept)` picture no larger than `cell`,
/// centred in a square cell, with a quarter cell of paper between cells. A die
/// that was not kept is faded to a third of its ink.
pub fn dice_strip(dice: &[(u32, u32, Vec<u8>, bool)], cell: u32) -> (u32, u32, Vec<u8>) {
    let gap = cell / 4;
    let count = u32::try_from(dice.len()).unwrap_or(u32::MAX).max(1);
    let width = cell * count + gap * (count - 1);
    let mut strip = vec![255u8; (width * cell) as usize];
    for (slot, (die_width, die_height, grey, kept)) in (0u32..).zip(dice) {
        let (die_width, die_height) = ((*die_width).min(cell), (*die_height).min(cell));
        let left = slot * (cell + gap) + (cell - die_width) / 2;
        let top = (cell - die_height) / 2;
        for y in 0..die_height {
            for x in 0..die_width {
                let Some(&value) = grey.get((y * die_width + x) as usize) else {
                    continue;
                };
                let value = if *kept {
                    value
                } else {
                    255 - (255 - value) / 3
                };
                strip[((top + y) * width + left + x) as usize] = value;
            }
        }
    }
    (width, cell, strip)
}

/// The outline of a die.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Shape {
    Circle,
    Square,
    Diamond,
    Hexagon,
}

impl Shape {
    const fn of(die: Die) -> Self {
        match die {
            Die::D2 => Self::Circle,
            Die::D6 | Die::Percentile => Self::Square,
            Die::D4 | Die::D8 | Die::D10 => Self::Diamond,
            Die::D12 | Die::D20 => Self::Hexagon,
        }
    }

    /// How far inside the outline a point sits, in pixels. Positive inside,
    /// zero on the line, negative outside.
    fn depth(self, dx: f32, dy: f32, radius: f32) -> f32 {
        // The half height of a regular flat topped hexagon of this radius.
        let half = radius * 0.866_025_4;
        match self {
            Self::Circle => radius - (dx * dx + dy * dy).sqrt(),
            Self::Square => (radius - dx.abs()).min(radius - dy.abs()),
            // The L1 distance is the diamond's depth times the square root of
            // two, which is how far one pixel of it moves the outline.
            Self::Diamond => (radius - (dx.abs() + dy.abs())) * FRAC_1_SQRT_2,
            Self::Hexagon => {
                let side = (half - (dx.abs() * 0.866_025_4 + dy.abs() * 0.5)) * 1.154_700_5;
                (radius - dx.abs()).min(half - dy.abs()).min(side)
            }
        }
    }
}

/// The 3 by 5 digits, one bit per pixel, most significant bit on the left.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// Stamp `face` in the middle of the picture, in black.
fn draw_number(grey: &mut [u8], size: u32, face: u16) {
    let text = face.to_string();
    let digits = text.len() as u32;
    let (scale, width, height) = number_box(size, digits);
    let gap = scale;
    let left = (size.saturating_sub(width)) / 2;
    let top = (size.saturating_sub(height)) / 2;
    for (index, character) in text.chars().enumerate() {
        let Some(digit) = character.to_digit(10) else {
            continue;
        };
        let pattern = DIGITS[digit as usize];
        let origin = left + (index as u32) * (3 * scale + gap);
        for (row, bits) in pattern.iter().enumerate() {
            for column in 0..3u32 {
                if bits & (0b100 >> column) == 0 {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let x = origin + column * scale + dx;
                        let y = top + (row as u32) * scale + dy;
                        if x < size && y < size {
                            grey[(y * size + x) as usize] = 0;
                        }
                    }
                }
            }
        }
    }
}

/// The scale of a number of `digits` digits on a tile of `size`, and the
/// width and height that number takes.
///
/// The scale must keep the whole number inside the tile: a percentile roll
/// can read `100`, and a scale chosen only from the tile height put the third
/// digit past the right edge and drew `10`.
fn number_box(size: u32, digits: u32) -> (u32, u32, u32) {
    // Three columns per digit, one gap of the same scale between digits, and
    // five rows of glyph.
    let columns = digits.saturating_mul(3) + digits.saturating_sub(1);
    let by_width = size / columns.max(1);
    let by_height = size / 5;
    let scale = by_width.min(by_height).max(2);
    let width = digits * 3 * scale + digits.saturating_sub(1) * scale;
    let height = 5 * scale;
    (scale, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn darkest(grey: &[u8]) -> u8 {
        grey.iter().copied().min().unwrap_or(255)
    }

    #[test]
    fn a_strip_sets_dice_side_by_side_and_fades_a_dropped_one() {
        let black = |size: u32| (size, size, vec![0u8; (size * size) as usize]);
        let (w, h, a) = black(8);
        let (_, _, b) = black(8);
        let (width, height, strip) = dice_strip(&[(w, h, a, true), (w, h, b, false)], 8);
        assert_eq!((width, height), (8 + 2 + 8, 8));
        assert_eq!(strip[0], 0, "a kept die keeps its ink");
        assert_eq!(strip[8], 255, "paper between the dice");
        assert_eq!(strip[10], 170, "a dropped die is faded");
    }

    #[test]
    fn a_die_picture_is_the_size_asked_for() {
        let grey = die_picture(4, Die::D6, 96);
        assert_eq!(grey.len(), 96 * 96);
        assert_eq!(darkest(&grey), 0, "there is ink on it");
        assert!(grey.contains(&255), "paper stays white");
        assert!(grey.contains(&FILL), "the face is filled");
    }

    #[test]
    fn a_small_request_is_lifted_to_a_visible_size() {
        let grey = die_picture(1, Die::D2, 8);
        assert_eq!(grey.len(), 32 * 32);
    }

    #[test]
    fn every_die_kind_draws() {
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
            let grey = die_picture(die.sides(), die, 64);
            assert_eq!(grey.len(), 64 * 64, "{die:?}");
            assert!(grey.contains(&0), "{die:?} has ink");
        }
    }

    #[test]
    fn twenty_is_two_digits() {
        let grey = die_picture(20, Die::D20, 96);
        assert!(grey.contains(&0));
        let one = die_picture(1, Die::D20, 96);
        let ink = |picture: &[u8]| picture.iter().filter(|pixel| **pixel == 0).count();
        assert!(ink(&grey) > ink(&one), "two digits use more ink than one");
    }

    #[test]
    fn a_percentile_hundred_fits_the_tile() {
        // A third digit made the old scale put the last column past the edge.
        for size in [32, 64, 96] {
            let (scale, width, height) = number_box(size, 3);
            assert!(scale >= 2, "size {size} keeps a readable scale");
            assert!(width <= size, "size {size}: {width} wide");
            assert!(height <= size, "size {size}: {height} tall");
            let left = (size - width) / 2;
            assert!(left + width <= size);
        }
        let grey = die_picture(100, Die::Percentile, 64);
        assert_eq!(grey.len(), 64 * 64);
        assert!(grey.contains(&0), "the number is drawn");
    }
}
