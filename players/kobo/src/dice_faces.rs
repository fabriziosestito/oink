//! The dice face photos the overlay shows: one real photo per face, shipped
//! inside the binary.
//!
//! The photos live in `players/assets/dice`, the folder the terminal player
//! reads too, so the repository holds one copy. `include_bytes!` embeds them
//! at build time: the reader needs no loose picture files, because the bytes
//! are part of the compiled player.
//!
//! A die kind, index, or face with no photo returns `None`, and the overlay
//! draws the generated art of `dice_art` instead.

use oink_core::oink_rulebook::{Die, RollKind};

/// One face photo from the shared folder, baked into the binary.
///
/// `CARGO_MANIFEST_DIR` is `players/kobo` here, where the folder is one level
/// up. The Cobalt build copies the same folder to `apps/assets/dice` beside
/// the copied app, which keeps this relative path the same.
macro_rules! face {
    ($name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../assets/dice/",
            $name,
            ".png"
        ))
    };
}

/// The embedded bytes of die `index` of a roll, when the photos ship.
///
/// A sum die maps face 1..=sides onto `d{N}_{face}.png`. A percentile pair
/// rolls two d10s: die 0 carries the tens (`d10_00` to `d10_90`), die 1 the
/// units (`d10_0` to `d10_9`). A kind, index, or face missing from the
/// manifest returns `None`, and the overlay keeps its generated art.
///
/// The selection is the terminal player's: the d2 borrows the d4 photos, the
/// d8 borrows the d10 photos, and the d12 borrows the d20 photos.
pub fn bytes(kind: RollKind, die: Die, index: usize, face: u16) -> Option<&'static [u8]> {
    match (kind, die, index) {
        (RollKind::Sum, Die::D2, _) => d4(face),
        (RollKind::Sum, Die::D4, _) => d4(face),
        (RollKind::Sum, Die::D6, _) => d6(face),
        (RollKind::Sum, Die::D8, _) => d10_sum(face),
        (RollKind::Sum, Die::D10, _) => d10_sum(face),
        (RollKind::Sum, Die::D12, _) => d20(face),
        (RollKind::Sum, Die::D20, _) => d20(face),
        (RollKind::Percentile, _, 0) => tens(face),
        (RollKind::Percentile, _, 1) => units(face),
        _ => None,
    }
}

fn d4(face: u16) -> Option<&'static [u8]> {
    match face {
        1 => Some(face!("d4_1")),
        2 => Some(face!("d4_2")),
        3 => Some(face!("d4_3")),
        4 => Some(face!("d4_4")),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The decoder the player uses must read each photo and give one grey
    /// byte per pixel of its own size.
    fn decode(bytes: &[u8], what: String) -> kobo_image::Picture {
        let picture = kobo_image::decode(bytes)
            .unwrap_or_else(|error| panic!("{what} does not decode: {error}"));
        assert!(
            picture.width() > 0 && picture.height() > 0,
            "{what} has an area"
        );
        assert_eq!(
            picture.grey().len(),
            (u64::from(picture.width()) * u64::from(picture.height())) as usize,
            "{what} carries one grey byte per pixel"
        );
        picture
    }

    #[test]
    fn every_embedded_face_decodes() {
        let sum_dice = [
            (Die::D2, 2),
            (Die::D4, 4),
            (Die::D6, 6),
            (Die::D8, 8),
            (Die::D10, 10),
            (Die::D12, 12),
            (Die::D20, 20),
        ];
        for (die, sides) in sum_dice {
            for face in 1..=sides {
                let bytes = bytes(RollKind::Sum, die, 0, face)
                    .unwrap_or_else(|| panic!("{die:?} has no photo for face {face}"));
                decode(bytes, format!("{die:?} face {face}"));
            }
        }
        for index in [0usize, 1] {
            for face in 0..=9 {
                let bytes = bytes(RollKind::Percentile, Die::Percentile, index, face)
                    .unwrap_or_else(|| {
                        panic!("percentile die {index} has no photo for face {face}")
                    });
                decode(bytes, format!("percentile die {index} face {face}"));
            }
        }
    }

    #[test]
    fn face_bytes_match_the_roll() {
        // The d2, d8, and d12 borrow the photos of a larger die.
        assert!(
            bytes(RollKind::Sum, Die::D2, 0, 2) == Some(face!("d4_2")),
            "the d2 shows the d4 art"
        );
        assert!(
            bytes(RollKind::Sum, Die::D8, 0, 7) == Some(face!("d10_7")),
            "the d8 shows the d10 art"
        );
        assert!(
            bytes(RollKind::Sum, Die::D12, 0, 12) == Some(face!("d20_12")),
            "the d12 shows the d20 art"
        );

        // A percentile pair reads the tens from die 0 and the units from
        // die 1, so the same face number means two different photos.
        assert!(
            bytes(RollKind::Percentile, Die::Percentile, 0, 4) == Some(face!("d10_40")),
            "die 0 shows the tens"
        );
        assert!(
            bytes(RollKind::Percentile, Die::Percentile, 1, 7) == Some(face!("d10_7")),
            "die 1 shows the units"
        );

        // Every face selects the file its number names, so a transposed pair
        // of arms cannot pass. Each assertion names one file.
        for (die, sides) in [
            (Die::D4, 4u16),
            (Die::D6, 6),
            (Die::D10, 10),
            (Die::D20, 20),
        ] {
            for face in 1..=sides {
                let file = sum_file(die, face);
                assert!(
                    bytes(RollKind::Sum, die, 0, face) == Some(photo(&file)),
                    "{die:?} face {face} must select {file}.png"
                );
            }
        }
        for face in 0..=9 {
            let tens = tens_file(face);
            assert!(
                bytes(RollKind::Percentile, Die::Percentile, 0, face) == Some(photo(&tens)),
                "the tens die must show {tens}.png"
            );
            let units = units_file(face);
            assert!(
                bytes(RollKind::Percentile, Die::Percentile, 1, face) == Some(photo(&units)),
                "the units die must show {units}.png"
            );
        }
    }

    /// The file a sum roll of `face` on `die` must select.
    fn sum_file(die: Die, face: u16) -> String {
        let prefix = match die {
            Die::D4 => "d4",
            Die::D6 => "d6",
            Die::D10 => "d10",
            Die::D20 => "d20",
            _ => panic!("{die:?} has no photos of its own"),
        };
        format!("{prefix}_{face}")
    }

    /// The file the tens die shows for `face`.
    fn tens_file(face: u16) -> String {
        format!("d10_{face}0")
    }

    /// The file the units die shows for `face`.
    fn units_file(face: u16) -> String {
        format!("d10_{face}")
    }

    /// The photo whose file stem is `name`.
    fn photo(name: &str) -> &'static [u8] {
        match name {
            "d4_1" => face!("d4_1"),
            "d4_2" => face!("d4_2"),
            "d4_3" => face!("d4_3"),
            "d4_4" => face!("d4_4"),
            "d6_1" => face!("d6_1"),
            "d6_2" => face!("d6_2"),
            "d6_3" => face!("d6_3"),
            "d6_4" => face!("d6_4"),
            "d6_5" => face!("d6_5"),
            "d6_6" => face!("d6_6"),
            "d10_0" => face!("d10_0"),
            "d10_1" => face!("d10_1"),
            "d10_2" => face!("d10_2"),
            "d10_3" => face!("d10_3"),
            "d10_4" => face!("d10_4"),
            "d10_5" => face!("d10_5"),
            "d10_6" => face!("d10_6"),
            "d10_7" => face!("d10_7"),
            "d10_8" => face!("d10_8"),
            "d10_9" => face!("d10_9"),
            "d10_00" => face!("d10_00"),
            "d10_10" => face!("d10_10"),
            "d10_20" => face!("d10_20"),
            "d10_30" => face!("d10_30"),
            "d10_40" => face!("d10_40"),
            "d10_50" => face!("d10_50"),
            "d10_60" => face!("d10_60"),
            "d10_70" => face!("d10_70"),
            "d10_80" => face!("d10_80"),
            "d10_90" => face!("d10_90"),
            "d20_1" => face!("d20_1"),
            "d20_2" => face!("d20_2"),
            "d20_3" => face!("d20_3"),
            "d20_4" => face!("d20_4"),
            "d20_5" => face!("d20_5"),
            "d20_6" => face!("d20_6"),
            "d20_7" => face!("d20_7"),
            "d20_8" => face!("d20_8"),
            "d20_9" => face!("d20_9"),
            "d20_10" => face!("d20_10"),
            "d20_11" => face!("d20_11"),
            "d20_12" => face!("d20_12"),
            "d20_13" => face!("d20_13"),
            "d20_14" => face!("d20_14"),
            "d20_15" => face!("d20_15"),
            "d20_16" => face!("d20_16"),
            "d20_17" => face!("d20_17"),
            "d20_18" => face!("d20_18"),
            "d20_19" => face!("d20_19"),
            "d20_20" => face!("d20_20"),
            _ => panic!("no photo named {name}"),
        }
    }

    #[test]
    fn faces_outside_the_manifest_stay_without_photos() {
        assert!(bytes(RollKind::Sum, Die::D6, 0, 0).is_none());
        assert!(bytes(RollKind::Sum, Die::D6, 0, 7).is_none());
        assert!(bytes(RollKind::Sum, Die::D20, 0, 21).is_none());
        assert!(
            bytes(RollKind::Percentile, Die::Percentile, 2, 3).is_none(),
            "a third percentile die has no photos"
        );
    }
}
