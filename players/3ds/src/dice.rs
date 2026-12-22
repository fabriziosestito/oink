//! The dice overlay: the face photos of the rolled dice, loaded from the
//! tex3ds textures embedded in the romfs.
//!
//! The photos live in `players/assets/dice` and convert to `.t3x` textures
//! with tex3ds at build time (`make 3ds-dice`), so the upload path is the
//! known-good one of the toolchain. The mapping is the terminal player's:
//! the d2 borrows the d4 photos, the d8 borrows the d10 photos, and the d12
//! borrows the d20 photos; a percentile pair rolls two d10s, die 0 carries
//! the tens and die 1 the units.

#![allow(non_camel_case_types)]

use core::ffi::{c_int, c_void};
use std::collections::BTreeMap;

use oink_core::oink_rulebook::{Die, RollKind};

use crate::c2d::*;

/// One loaded face texture, with the sprite sheet that owns it.
pub struct Face {
    _sheet: C2D_SpriteSheet,
    pub image: C2D_Image,
}

impl Drop for Face {
    fn drop(&mut self) {
        unsafe { C2D_SpriteSheetFree(self._sheet) };
    }
}

extern "C" {
    fn C2D_SpriteSheetLoadFromMem(data: *const c_void, size: u32) -> C2D_SpriteSheet;
    fn C2D_SpriteSheetFree(sheet: C2D_SpriteSheet);
    fn C2D_SpriteSheetGetImage(sheet: C2D_SpriteSheet, index: c_int) -> C2D_Image;
}

#[repr(C)]
pub struct C2D_SpriteSheet_s {
    _private: [u8; 0],
}
pub type C2D_SpriteSheet = *mut C2D_SpriteSheet_s;

/// The textures of one romfs folder loaded so far, by file stem: the dice
/// faces, or the marks in front of the reader's lines.
pub struct Faces {
    folder: &'static str,
    loaded: BTreeMap<String, Face>,
}

impl Faces {
    pub fn new(folder: &'static str) -> Self {
        Self {
            folder,
            loaded: BTreeMap::new(),
        }
    }

    /// The texture by file stem, loading it from the romfs on the first
    /// request. `None` when the folder has no such texture or it does not
    /// load.
    pub fn get(&mut self, stem: &str) -> Option<&Face> {
        if !self.loaded.contains_key(stem) {
            let path = format!("romfs:/{}/{stem}.t3x", self.folder);
            let loaded = std::fs::read(&path)
                .ok()
                .and_then(|bytes| unsafe { load_t3x(&bytes) });
            self.loaded.insert(stem.to_owned(), loaded?);
        }
        self.loaded.get(stem)
    }
}

/// Imports one tex3ds texture and takes its first sprite.
unsafe fn load_t3x(bytes: &[u8]) -> Option<Face> {
    let sheet = C2D_SpriteSheetLoadFromMem(bytes.as_ptr() as *const c_void, bytes.len() as u32);
    if sheet.is_null() {
        return None;
    }
    let image = C2D_SpriteSheetGetImage(sheet, 0);
    if image.subtex.is_null() {
        C2D_SpriteSheetFree(sheet);
        return None;
    }
    Some(Face {
        _sheet: sheet,
        image,
    })
}

/// The tiles of one roll on the 240 px reading page: one row up to five dice,
/// two rows for the larger pools, centered above the total.
pub struct Grid {
    pub tile: f32,
    count: usize,
    columns: usize,
}

impl Grid {
    const GAP: f32 = 8.0;
    const WIDTH: f32 = 224.0;
    const CENTER_Y: f32 = 142.0;

    pub fn new(count: usize) -> Self {
        let columns = if count > 5 { count.div_ceil(2) } else { count }.max(1);
        let gaps = Self::GAP * (columns - 1) as f32;
        Self {
            tile: ((Self::WIDTH - gaps) / columns as f32).min(64.0),
            count,
            columns,
        }
    }

    /// The top-left corner of the tile of one die.
    pub fn position(&self, index: usize) -> (f32, f32) {
        let step = self.tile + Self::GAP;
        let (row, column) = (index / self.columns, index % self.columns);
        let in_row = (self.count - row * self.columns).min(self.columns) as f32;
        let rows = self.count.div_ceil(self.columns) as f32;
        (
            (240.0 - (in_row * step - Self::GAP)) / 2.0 + column as f32 * step,
            Self::CENTER_Y - (rows * step - Self::GAP) / 2.0 + row as f32 * step,
        )
    }
}

/// The file stem of the photo for die `index` of a roll, when the photos
/// ship. A kind, index, or face missing from the manifest returns `None`.
pub fn face_stem(kind: RollKind, die: Die, index: usize, face: u16) -> Option<String> {
    match (kind, die, index) {
        (RollKind::Sum, Die::D2, _) => sum_stem("d4", face, 4),
        (RollKind::Sum, Die::D4, _) => sum_stem("d4", face, 4),
        (RollKind::Sum, Die::D6, _) => sum_stem("d6", face, 6),
        (RollKind::Sum, Die::D8, _) => sum_stem("d10", face, 10),
        (RollKind::Sum, Die::D10, _) => sum_stem("d10", face, 10),
        (RollKind::Sum, Die::D12, _) => sum_stem("d20", face, 20),
        (RollKind::Sum, Die::D20, _) => sum_stem("d20", face, 20),
        (RollKind::Percentile, _, 0) => tens_stem(face),
        (RollKind::Percentile, _, 1) => units_stem(face),
        _ => None,
    }
}

/// The stem of a sum die photo: `{prefix}_{face}`.
fn sum_stem(prefix: &str, face: u16, sides: u16) -> Option<String> {
    if face >= 1 && face <= sides {
        Some(format!("{prefix}_{face}"))
    } else {
        None
    }
}

/// The stem of the tens die of a percentile pair: face 0..=9 as `00` to `90`.
fn tens_stem(face: u16) -> Option<String> {
    if face <= 9 {
        Some(format!("d10_{face}0"))
    } else {
        None
    }
}

/// The stem of the units die of a percentile pair: face 0..=9 as `0` to `9`.
fn units_stem(face: u16) -> Option<String> {
    if face <= 9 {
        Some(format!("d10_{face}"))
    } else {
        None
    }
}
