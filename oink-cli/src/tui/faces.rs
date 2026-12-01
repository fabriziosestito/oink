//! The embedded dice face art: one real photo per die face, shipped inside
//! the binary. The overlay draws the photo of the rolled face. A die kind
//! whose photos are not in the manifest yet, or a face outside it, falls
//! back to the generated half-block art. Transparent pixels sit on the
//! paper gray of the overlay, and a dropped die washes out toward the same
//! gray.

use image::{DynamicImage, Rgb, RgbImage};
use oink_core::oink_rulebook::{Die, RollKind};

/// The paper gray behind a die face: the overlay background. The same
/// value the generated art uses.
const PAPER: u8 = 235;
/// How strongly a dropped die washes toward the paper gray, like the
/// lighter gray the generated art stamps dropped dice in.
const DROPPED_FADE: f32 = 0.5;

/// One face photo from the asset folder, baked into the binary.
macro_rules! face {
    ($name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/dice/",
            $name,
            ".png"
        ))
    };
}

/// The embedded bytes of die `index` of a roll, when the photos ship.
///
/// A sum die maps face 1..=sides onto `d{N}_{face}.png`. A percentile pair
/// rolls two d10s: die 0 carries the tens (`d10_00` to `d10_90`), die 1 the
/// units (`d10_0` to `d10_9`). A kind or face missing from the manifest
/// returns `None`, and the overlay keeps its generated art until the photos
/// arrive. The d12 borrows the d20 faces until its own photos land.
pub fn bytes(kind: RollKind, die: Die, index: usize, face: u16) -> Option<&'static [u8]> {
    match (kind, die, index) {
        (RollKind::Sum, Die::D6, _) => d6(face),
        (RollKind::Sum, Die::D10, _) => d10_sum(face),
        (RollKind::Sum, Die::D12, _) => d20(face),
        (RollKind::Sum, Die::D20, _) => d20(face),
        (RollKind::Percentile, _, 0) => tens(face),
        (RollKind::Percentile, _, 1) => units(face),
        _ => None,
    }
}

fn d6(face: u16) -> Option<&'static [u8]> {
    match face {
        1 => Some(face!("d6_1")),
        2 => Some(face!("d6_2")),
        3 => Some(face!("d6_3")),
        4 => Some(face!("d6_4")),
        5 => Some(face!("d6_5")),
        6 => Some(face!("d6_6")),
        _ => None,
    }
}

fn d10_sum(face: u16) -> Option<&'static [u8]> {
    match face {
        1 => Some(face!("d10_1")),
        2 => Some(face!("d10_2")),
        3 => Some(face!("d10_3")),
        4 => Some(face!("d10_4")),
        5 => Some(face!("d10_5")),
        6 => Some(face!("d10_6")),
        7 => Some(face!("d10_7")),
        8 => Some(face!("d10_8")),
        9 => Some(face!("d10_9")),
        10 => Some(face!("d10_10")),
        _ => None,
    }
}

fn d20(face: u16) -> Option<&'static [u8]> {
    match face {
        1 => Some(face!("d20_1")),
        2 => Some(face!("d20_2")),
        3 => Some(face!("d20_3")),
        4 => Some(face!("d20_4")),
        5 => Some(face!("d20_5")),
        6 => Some(face!("d20_6")),
        7 => Some(face!("d20_7")),
        8 => Some(face!("d20_8")),
        9 => Some(face!("d20_9")),
        10 => Some(face!("d20_10")),
        11 => Some(face!("d20_11")),
        12 => Some(face!("d20_12")),
        13 => Some(face!("d20_13")),
        14 => Some(face!("d20_14")),
        15 => Some(face!("d20_15")),
        16 => Some(face!("d20_16")),
        17 => Some(face!("d20_17")),
        18 => Some(face!("d20_18")),
        19 => Some(face!("d20_19")),
        20 => Some(face!("d20_20")),
        _ => None,
    }
}

/// The tens die of a percentile pair: face 0..=9 as `00` to `90`.
fn tens(face: u16) -> Option<&'static [u8]> {
    match face {
        0 => Some(face!("d10_00")),
        1 => Some(face!("d10_10")),
        2 => Some(face!("d10_20")),
        3 => Some(face!("d10_30")),
        4 => Some(face!("d10_40")),
        5 => Some(face!("d10_50")),
        6 => Some(face!("d10_60")),
        7 => Some(face!("d10_70")),
        8 => Some(face!("d10_80")),
        9 => Some(face!("d10_90")),
        _ => None,
    }
}

/// The units die of a percentile pair: face 0..=9 as `0` to `9`.
fn units(face: u16) -> Option<&'static [u8]> {
    match face {
        0 => Some(face!("d10_0")),
        1 => Some(face!("d10_1")),
        2 => Some(face!("d10_2")),
        3 => Some(face!("d10_3")),
        4 => Some(face!("d10_4")),
        5 => Some(face!("d10_5")),
        6 => Some(face!("d10_6")),
        7 => Some(face!("d10_7")),
        8 => Some(face!("d10_8")),
        9 => Some(face!("d10_9")),
        _ => None,
    }
}

/// The face picture for the overlay, composited on the paper gray. A
/// dropped die washes out toward the paper, like the lighter gray the
/// generated art stamps dropped dice in. A broken file returns `None`, and
/// the overlay draws its generated art instead.
pub fn picture(bytes: &[u8], kept: bool) -> Option<DynamicImage> {
    let source = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = source.dimensions();
    let mut flat = RgbImage::new(width, height);
    for (x, y, pixel) in source.enumerate_pixels() {
        let [r, g, b, a] = pixel.0;
        let alpha = f32::from(a) / 255.0;
        let mixed = mix([PAPER; 3], [r, g, b], alpha);
        let out = if kept {
            mixed
        } else {
            mix(mixed, [PAPER; 3], DROPPED_FADE)
        };
        flat.put_pixel(x, y, Rgb(out));
    }
    Some(DynamicImage::ImageRgb8(flat))
}

/// A blend of two colors: `weight 0` keeps `from`, `weight 1` takes `to`.
fn mix(from: [u8; 3], to: [u8; 3], weight: f32) -> [u8; 3] {
    let channel = |from: u8, to: u8| {
        (f32::from(from) + (f32::from(to) - f32::from(from)) * weight).round() as u8
    };
    [
        channel(from[0], to[0]),
        channel(from[1], to[1]),
        channel(from[2], to[2]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_face_of_a_die_with_photos_is_there() {
        for face in 1..=6 {
            bytes(RollKind::Sum, Die::D6, 0, face).expect("d6 face");
        }
        for face in 1..=10 {
            bytes(RollKind::Sum, Die::D10, 0, face).expect("d10 face");
        }
        // The d12 borrows the d20 faces for now.
        for face in 1..=12 {
            bytes(RollKind::Sum, Die::D12, 0, face).expect("d12 face");
        }
        for face in 1..=20 {
            bytes(RollKind::Sum, Die::D20, 0, face).expect("d20 face");
        }
        for face in 0..=9 {
            bytes(RollKind::Percentile, Die::Percentile, 0, face).expect("percentile tens face");
            bytes(RollKind::Percentile, Die::Percentile, 1, face).expect("percentile units face");
        }
    }

    #[test]
    fn every_photo_decodes() {
        for face in 1..=6 {
            image::load_from_memory(d6(face).unwrap()).expect("d6 decodes");
        }
        for face in 1..=10 {
            image::load_from_memory(d10_sum(face).unwrap()).expect("d10 decodes");
        }
        // The d12 maps onto the d20 files, already covered below.
        for face in 1..=20 {
            image::load_from_memory(d20(face).unwrap()).expect("d20 decodes");
        }
        for face in 0..=9 {
            image::load_from_memory(tens(face).unwrap()).expect("tens decodes");
            image::load_from_memory(units(face).unwrap()).expect("units decodes");
        }
    }

    #[test]
    fn dice_without_photos_stay_without_them() {
        for die in [Die::D2, Die::D4, Die::D8] {
            for face in 1..=die.sides() {
                assert!(bytes(RollKind::Sum, die, 0, face).is_none(), "{die:?}");
            }
        }
        assert!(bytes(RollKind::Sum, Die::D6, 0, 0).is_none());
        assert!(bytes(RollKind::Sum, Die::D6, 0, 7).is_none());
        assert!(bytes(RollKind::Sum, Die::D20, 0, 21).is_none());
        assert!(
            bytes(RollKind::Percentile, Die::Percentile, 2, 3).is_none(),
            "a third percentile die has no photos"
        );
    }

    #[test]
    fn the_paper_mix_blends_to_the_weight() {
        assert_eq!(mix([0, 0, 0], [255, 255, 255], 0.5), [128; 3]);
        assert_eq!(mix([10, 10, 10], [10, 10, 10], 0.9), [10; 3]);
        assert_eq!(mix([40, 40, 40], [235, 235, 235], 1.0), [235; 3]);
        assert_eq!(mix([40, 40, 40], [235, 235, 235], 0.0), [40; 3]);
    }

    #[test]
    fn a_photo_composites_on_the_paper() {
        let kept = picture(face!("d6_3"), true).unwrap().into_rgb8();
        assert!(kept.pixels().all(|p| p.0[0] <= 255));
        // A straight photo crop leaves the corner transparent, so the
        // composited corner shows the paper gray alone.
        assert_eq!(kept.get_pixel(0, 0).0, [PAPER; 3], "corners sit on paper");
    }

    #[test]
    fn a_dropped_die_washes_out_toward_the_paper() {
        let kept = picture(face!("d6_3"), true).unwrap().into_rgb8();
        let dropped = picture(face!("d6_3"), false).unwrap().into_rgb8();
        let sum = |image: &RgbImage| {
            image
                .pixels()
                .map(|p| u64::from(p.0[0]) + u64::from(p.0[1]) + u64::from(p.0[2]))
                .sum::<u64>()
        };
        assert!(
            sum(&dropped) > sum(&kept),
            "the dropped die is lighter than the kept one"
        );
    }
}
