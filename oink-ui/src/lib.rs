//! Shared reader layout for oink players.
//!
//! The crate draws through the `embedded-graphics` `DrawTarget` trait and has
//! no file, network, or terminal access. Device players supply the target,
//! the screen metrics, and the input events.
//!
//! The [`config`], [`content`], [`map`], and [`pages`] modules are always available.
//! They read the `ui` block of `config.yaml`, build the center page, and
//! mark the map picture without a renderer dependency, so the terminal
//! player can reuse the presentation settings. The drawing modules sit
//! behind the `render` feature.

pub mod config;
pub mod content;
pub mod map;
pub mod pages;
pub mod reader;

#[cfg(feature = "render")]
pub mod input;
#[cfg(feature = "render")]
pub mod layout;
#[cfg(feature = "render")]
pub mod metrics;
#[cfg(feature = "render")]
pub mod render;
#[cfg(feature = "render")]
pub mod theme;

pub use config::{
    BarConfig, CharacterConfig, MapConfig, MoodConfig, SpotConfig, Stat, StatKind, TextStyle,
    UiConfig, UiConfigError,
};
pub use content::{
    BarValue, Header, Line, Log, Pager, Panel, Scene, SheetGroup, Span, Tone, View, ITEMS_PER_PAGE,
    LOG_ENTRIES,
};
#[cfg(feature = "render")]
pub use input::{Action, BarButton, Effect, Focus, Key, UiState};
#[cfg(feature = "render")]
pub use layout::{DirtyZones, Zones};
pub use map::{page_map, LegendLine, LegendMark, MapSpot, MapView};
#[cfg(feature = "render")]
pub use metrics::{FontSize, Metrics};
pub use pages::{NewPage, PageIcon, PagesConfig};
pub use reader::{diagnostic, notice, outcome_word, passive_result, NoticeKind, ReaderNotice};
#[cfg(feature = "render")]
pub use render::{
    draw_empty, draw_page, draw_panel, draw_reader, page_size, HitAreas, PageSize, ReaderBar,
};
#[cfg(feature = "render")]
pub use theme::Theme;
