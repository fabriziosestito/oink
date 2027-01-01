//! Engine setup shared by every player.

use std::collections::BTreeMap;
use std::error::Error;

use oink_core::data::GameData;
use oink_core::Engine;

use crate::bundle::{Bundle, Story};

/// The house line under every ending.
pub const THE_END: &str = "~ La tua vita e la tua missione terminano qui ~";

/// Parse the bundle parts, print their warnings to stderr, and build the
/// engine. This is the bytes-only entry point: no filesystem access.
pub fn load_parts(
    config: &str,
    rulebook: &str,
    story: &Story,
    scripts: &BTreeMap<String, String>,
    seed: Option<u64>,
) -> Result<Engine, Box<dyn Error>> {
    let data = GameData::from_yaml(config, rulebook)?.with_scripts(scripts.clone());
    for warning in &data.warnings {
        eprintln!("warning: {warning}");
    }
    let mut engine = match story {
        Story::Ink(source) => Engine::new(source, data)?,
        Story::Json(json) => Engine::from_json(json, data)?,
    };
    if let Some(seed) = seed {
        engine.set_seed(seed);
    }
    Ok(engine)
}

/// Parse the bundle, print its warnings to stderr, and build the engine.
pub fn load(bundle: &Bundle, seed: Option<u64>) -> Result<Engine, Box<dyn Error>> {
    load_parts(
        &bundle.config,
        &bundle.rulebook,
        &bundle.story,
        &bundle.scripts,
        seed,
    )
}
