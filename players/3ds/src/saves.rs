//! The save slots on the SD card.
//!
//! The saves live in `sdmc:/3ds/oink/saves/demo/`: three numbered slots plus
//! the autosave, one JSON file each. The file carries the engine snapshot
//! and a short label (the first line of the saved scene) so the panel can
//! show what each slot holds without loading it.

use std::fs;

/// The numbered save slots, next to the autosave.
pub const SLOTS: usize = 3;
/// The directory of the demo's saves, under the SD card root.
const SAVE_DIR: &str = "sdmc:/3ds/oink/saves/demo";

/// The path of one numbered save slot on the SD card.
pub fn slot_path(slot: usize) -> String {
    format!("{SAVE_DIR}/slot-{slot}.json")
}

/// The path of the autosave on the SD card.
pub fn autosave_path() -> String {
    format!("{SAVE_DIR}/auto.json")
}

/// One save file: the engine snapshot with the display label.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct SaveState {
    pub engine: String,
    pub active_map: Option<String>,
    pub label: String,
}

/// What the panel shows about one save file: its label, or nothing when the
/// slot is empty.
pub fn slot_info(path: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let state: SaveState = serde_json::from_str(&text).ok()?;
    Some(state.label)
}

/// Writes one save file, creating the directory on the first save.
pub fn write(path: &str, state: &SaveState) -> Result<(), String> {
    fs::create_dir_all(SAVE_DIR)
        .map_err(|error| format!("the save directory does not open: {error}"))?;
    let text =
        serde_json::to_string(state).map_err(|error| format!("the game does not save: {error}"))?;
    fs::write(path, text).map_err(|error| format!("the game does not save: {error}"))
}
