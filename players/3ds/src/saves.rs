//! The save slots on the SD card.
//!
//! The saves live in `sdmc:/3ds/oink/saves/<game>/`: three numbered slots
//! plus the autosave, one JSON file each. The game key comes from the
//! library (the archive file stem, or the story fingerprint for the built-in one). The file
//! carries the engine snapshot and a short label (the first line of the
//! saved scene) so the panel can show what each slot holds without loading
//! it.

use std::fs;

/// The numbered save slots, next to the autosave.
pub const SLOTS: usize = 3;

/// The save directory of one game, keyed by the library's save key.
pub fn dir_for(game: &str) -> String {
    format!("sdmc:/3ds/oink/saves/{game}")
}

/// The path of one numbered save slot on the SD card.
pub fn slot_path(game: &str, slot: usize) -> String {
    format!("{}/slot-{slot}.json", dir_for(game))
}

/// The path of the autosave on the SD card.
pub fn autosave_path(game: &str) -> String {
    format!("{}/auto.json", dir_for(game))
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

/// Writes one save file, creating the directory on the first save. The text
/// goes to a temporary file first, so a power loss during the write keeps the
/// old save.
pub fn write(path: &str, state: &SaveState) -> Result<(), String> {
    fs::create_dir_all(dir_of(path))
        .map_err(|error| format!("the save directory does not open: {error}"))?;
    let text =
        serde_json::to_string(state).map_err(|error| format!("the game does not save: {error}"))?;
    let temporary = format!("{path}.tmp");
    fs::write(&temporary, text)
        .and_then(|()| fs::rename(&temporary, path))
        .map_err(|error| format!("the game does not save: {error}"))
}

/// The directory part of a save path, for `create_dir_all`.
fn dir_of(path: &str) -> String {
    match path.rfind('/') {
        Some(index) => path[..index].to_owned(),
        None => String::from("sdmc:/"),
    }
}
