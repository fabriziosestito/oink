//! oink-core: gamebook engine core.
//!
//! Story flow is driven by Ink (via `bladeink`), while the rulebook
//! (`oink-rulebook`) owns checks, modifiers, resources, and character state.

pub mod combat;
pub mod data;
pub mod engine;
pub mod extension;
mod external;
pub mod markup;
#[cfg(feature = "extensions")]
pub mod memory;
pub mod tags;

pub use combat::{CombatAction, CombatTrigger, Combatant, Fight};
pub use engine::{CheckRecord, Choice, Engine, EngineError, Event, MapMarks};
pub use extension::{Component, PageMap, PageSpot};
pub use oink_rulebook;
pub use oink_rulebook::StoryValue;
pub use tags::DEFAULT_MODE;
