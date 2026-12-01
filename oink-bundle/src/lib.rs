//! Game bundles shared by every player.
//!
//! A bundle is one directory with `config.yaml`, `rulebook.yaml`, and
//! `story.ink` (or a precompiled `story.ink.json`), plus optional pictures.
//! This crate reads that directory ([`Bundle`], feature `fs`), builds the
//! engine from the parts ([`game`]), and packs everything into one
//! versioned JSON envelope, the `.oink` archive ([`Archive`]), for players
//! that receive bytes instead of paths.
//!
//! The bytes-only path never touches the filesystem: [`Archive::decode`]
//! and [`game::load_parts`] work on strings alone, so a device player can
//! feed them from a brokered download.

pub mod archive;
pub mod bundle;
pub mod game;

pub use archive::{Archive, ArchiveError};
pub use bundle::{Bundle, BundleError, Story};
pub use game::{load, load_parts, THE_END};
