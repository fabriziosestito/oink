//! The `ui` block of `config.yaml` for a game bundle.
//!
//! The block controls presentation only. The engine never reads it. It sets
//! the two fixed bars (top and bottom), the characters a dialog scene can
//! speak with, and the labels of the fixed map page. The page layouts
//! (`prose`, `dialog`, `image`) come from the story's `# mode:` tag, not from
//! this block. Every field has a default, so a bundle without the block keeps
//! the player defaults. Unknown fields in the block are rejected.

use oink_core::oink_rulebook::Rulebook;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;

/// The file name of the document that holds the `ui` block.
const CONFIG_FILE: &str = "config.yaml";

/// The presentation settings of one game bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiConfig {
    pub top_bar: BarConfig,
    pub bottom_bar: BarConfig,
    pub characters: BTreeMap<String, CharacterConfig>,
    pub maps: BTreeMap<String, MapConfig>,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            // The top bar shows values only; the bottom bar carries the
            // buttons of the fixed pages.
            top_bar: BarConfig {
                buttons: Vec::new(),
                ..BarConfig::default()
            },
            bottom_bar: BarConfig::default(),
            characters: BTreeMap::new(),
            maps: BTreeMap::new(),
        }
    }
}

/// One fixed bar: the values it shows, the buttons it carries, and whether
/// it is hidden. The bars are global; every page shows the same bars.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BarConfig {
    /// The values shown in the bar, in display order.
    pub stats: Vec<Stat>,
    /// The fixed-page buttons shown in the bar, in display order.
    #[serde(default = "default_buttons")]
    pub buttons: Vec<String>,
    /// `true` hides the bar on every page.
    pub hidden: bool,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            stats: Vec::new(),
            buttons: default_buttons(),
            hidden: false,
        }
    }
}

impl BarConfig {
    /// The button names a bar can list, in default display order.
    pub const BUTTONS: [&str; 5] = ["sheet", "map", "inventory", "log", "menu"];
}

/// The default button list: every fixed page.
fn default_buttons() -> Vec<String> {
    BarConfig::BUTTONS
        .iter()
        .map(|name| name.to_string())
        .collect()
}

/// One value shown in a bar.
///
/// `resource` and `characteristic` name a rulebook id and show its live
/// value. `level` and `conditions` take no name and show the character level
/// and the active conditions.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stat {
    /// The kind of value, from the `type` key.
    #[serde(rename = "type")]
    pub kind: StatKind,
    /// The rulebook id for a resource or characteristic; absent otherwise.
    #[serde(default)]
    pub name: Option<String>,
}

/// The kind of a bar value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatKind {
    Resource,
    Characteristic,
    Level,
    Conditions,
}

impl StatKind {
    /// The name of the kind as it appears in the `type` key.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Resource => "resource",
            Self::Characteristic => "characteristic",
            Self::Level => "level",
            Self::Conditions => "conditions",
        }
    }

    /// True when the kind names a rulebook id.
    pub const fn takes_name(self) -> bool {
        matches!(self, Self::Resource | Self::Characteristic)
    }
}

/// A character that a scene can speak with, keyed by the id the story uses
/// in the `# speaker: <id>` and `# portrait: <id>` tags.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterConfig {
    /// The display name of the character.
    pub name: String,
    /// The base portrait file, relative to the bundle directory. A player
    /// that draws pictures loads it when a scene shows the character.
    #[serde(default)]
    pub portrait: Option<String>,
    /// The portrait variants of the character, keyed by the id the story
    /// uses in the `# mood: <id>` tag.
    #[serde(default)]
    pub moods: BTreeMap<String, MoodConfig>,
}

/// One mood variant of a character: a portrait and a text style.
///
/// A missing portrait falls back to the base portrait of the character. A
/// missing style reads as `normal`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MoodConfig {
    pub portrait: Option<String>,
    pub style: Option<TextStyle>,
}

/// The text style a mood applies to the prose, interpreted by the player.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    #[default]
    Normal,
    Bold,
    Italic,
    Dim,
}

/// A map of the fixed map page, keyed by the id the story uses in the
/// `# map: <id>` tag.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapConfig {
    /// The display name of the map, drawn on the map page.
    pub label: String,
}

/// The `config.yaml` document, without the fields the engine owns.
#[derive(Debug, Default, Deserialize)]
struct RawConfig {
    #[serde(default)]
    ui: Option<RawUi>,
}

/// A bar as written. `buttons` is `None` when the key is absent, so the
/// positional default applies: the top bar gets no buttons and the bottom
/// bar gets all of them.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawBar {
    stats: Vec<Stat>,
    buttons: Option<Vec<String>>,
    hidden: bool,
}

impl RawBar {
    fn into_bar(self, all_buttons: bool) -> BarConfig {
        BarConfig {
            stats: self.stats,
            buttons: self.buttons.unwrap_or_else(|| {
                if all_buttons {
                    default_buttons()
                } else {
                    Vec::new()
                }
            }),
            hidden: self.hidden,
        }
    }
}

/// The `ui` block as written, before the positional button defaults.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawUi {
    top_bar: Option<RawBar>,
    bottom_bar: Option<RawBar>,
    characters: BTreeMap<String, CharacterConfig>,
    maps: BTreeMap<String, MapConfig>,
}

impl RawUi {
    fn resolve(self) -> UiConfig {
        let default = UiConfig::default();
        UiConfig {
            top_bar: self
                .top_bar
                .map(|bar| bar.into_bar(false))
                .unwrap_or(default.top_bar),
            bottom_bar: self
                .bottom_bar
                .map(|bar| bar.into_bar(true))
                .unwrap_or(default.bottom_bar),
            characters: self.characters,
            maps: self.maps,
        }
    }
}

impl UiConfig {
    /// Parse the `ui` block of `config.yaml`. Structural errors fail here.
    /// Rulebook references fail in [`UiConfig::validate`], because this
    /// function has no rulebook. A missing or empty block means every
    /// default.
    pub fn from_config(yaml: &str) -> Result<Self, UiConfigError> {
        let raw: RawConfig = serde_yaml::from_str::<Option<RawConfig>>(yaml)?.unwrap_or_default();
        let config = raw.ui.map(RawUi::resolve).unwrap_or_default();
        config.validate_structure()?;
        Ok(config)
    }

    /// Check the rulebook references and the structural rules again.
    pub fn validate(&self, rulebook: &Rulebook) -> Result<(), UiConfigError> {
        self.validate_structure()?;
        for bar in [&self.top_bar, &self.bottom_bar] {
            for stat in &bar.stats {
                let Some(id) = &stat.name else {
                    continue;
                };
                match stat.kind {
                    StatKind::Resource if !rulebook.resources.contains_key(id) => {
                        return Err(UiConfigError::UnknownResource(id.clone()));
                    }
                    StatKind::Characteristic if !rulebook.characteristics.contains_key(id) => {
                        return Err(UiConfigError::UnknownCharacteristic(id.clone()));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn validate_structure(&self) -> Result<(), UiConfigError> {
        for bar in [&self.top_bar, &self.bottom_bar] {
            self.check_buttons(&bar.buttons)?;
            for stat in &bar.stats {
                match (stat.kind.takes_name(), &stat.name) {
                    (true, None) => {
                        return Err(UiConfigError::StatNameRequired(stat.kind.as_str()));
                    }
                    (false, Some(_)) => {
                        return Err(UiConfigError::StatNameForbidden(stat.kind.as_str()));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn check_buttons(&self, buttons: &[String]) -> Result<(), UiConfigError> {
        for (index, name) in buttons.iter().enumerate() {
            if !BarConfig::BUTTONS.contains(&name.as_str()) {
                return Err(UiConfigError::UnknownButton(name.clone()));
            }
            if buttons[..index].contains(name) {
                return Err(UiConfigError::DuplicateButton(name.clone()));
            }
        }
        Ok(())
    }
}

/// A problem in the `ui` block of `config.yaml`.
#[derive(Debug)]
pub enum UiConfigError {
    Yaml(serde_yaml::Error),
    UnknownButton(String),
    DuplicateButton(String),
    UnknownResource(String),
    UnknownCharacteristic(String),
    /// A resource or characteristic stat without a name.
    StatNameRequired(&'static str),
    /// A level or conditions stat with a name.
    StatNameForbidden(&'static str),
}

impl fmt::Display for UiConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Yaml(error) => write!(f, "invalid {CONFIG_FILE}: {error}"),
            Self::UnknownButton(name) => write!(
                f,
                "{CONFIG_FILE} `ui` bar buttons name unknown button `{name}`"
            ),
            Self::DuplicateButton(name) => {
                write!(f, "{CONFIG_FILE} `ui` bar buttons list `{name}` twice")
            }
            Self::UnknownResource(id) => {
                write!(f, "{CONFIG_FILE} `ui` names unknown resource `{id}`")
            }
            Self::UnknownCharacteristic(id) => {
                write!(f, "{CONFIG_FILE} `ui` names unknown characteristic `{id}`")
            }
            Self::StatNameRequired(kind) => {
                write!(f, "{CONFIG_FILE} `ui` stat `{kind}` needs a name")
            }
            Self::StatNameForbidden(kind) => {
                write!(f, "{CONFIG_FILE} `ui` stat `{kind}` takes no name")
            }
        }
    }
}

impl std::error::Error for UiConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Yaml(error) => Some(error),
            _ => None,
        }
    }
}

impl From<serde_yaml::Error> for UiConfigError {
    fn from(error: serde_yaml::Error) -> Self {
        Self::Yaml(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULEBOOK: &str = r#"
characteristics:
  physique:
    name: Physique
    min: 1
    max: 14
    bonus:
      thresholds:
        - { at: 1, bonus: 0 }
resources:
  health: { name: Health, min: 0, max: 10 }
  focus: { name: Focus, min: 0, max: 5 }
"#;

    fn rulebook() -> Rulebook {
        Rulebook::load(RULEBOOK).expect("rulebook loads").rulebook
    }

    #[test]
    fn a_full_block_parses() {
        let yaml = r#"
ui:
  top_bar:
    stats:
      - { type: resource, name: focus }
      - { type: characteristic, name: physique }
    buttons: []
    hidden: false
  bottom_bar:
    stats:
      - { type: level }
      - { type: conditions }
    buttons: [sheet, map, inventory, log, menu]
    hidden: false
  characters:
    keeper:
      name: The Shrine-Keeper
      portrait: portraits/keeper.png
      moods:
        calm: { portrait: portraits/keeper-calm.png, style: italic }
        angry: { portrait: portraits/keeper-angry.png, style: bold }
    oka:
      name: Oka
  maps:
    ravine:
      label: The Ravine
"#;
        let config = UiConfig::from_config(yaml).expect("config parses");
        assert_eq!(config.top_bar.stats.len(), 2);
        assert_eq!(config.top_bar.stats[0].kind, StatKind::Resource);
        assert_eq!(config.top_bar.stats[0].name.as_deref(), Some("focus"));
        assert_eq!(config.top_bar.stats[1].kind, StatKind::Characteristic);
        assert!(config.top_bar.buttons.is_empty());
        assert!(!config.top_bar.hidden);
        assert_eq!(config.bottom_bar.stats[0].kind, StatKind::Level);
        assert_eq!(config.bottom_bar.stats[0].name, None);
        assert_eq!(config.bottom_bar.stats[1].kind, StatKind::Conditions);
        assert_eq!(
            config.bottom_bar.buttons,
            vec!["sheet", "map", "inventory", "log", "menu"]
        );
        let keeper = &config.characters["keeper"];
        assert_eq!(keeper.name, "The Shrine-Keeper");
        assert_eq!(keeper.portrait.as_deref(), Some("portraits/keeper.png"));
        assert_eq!(
            keeper.moods["calm"].portrait.as_deref(),
            Some("portraits/keeper-calm.png")
        );
        assert_eq!(keeper.moods["calm"].style, Some(TextStyle::Italic));
        assert_eq!(keeper.moods["angry"].style, Some(TextStyle::Bold));
        assert_eq!(config.characters["oka"].name, "Oka");
        assert!(config.characters["oka"].moods.is_empty());
        assert_eq!(config.maps["ravine"].label, "The Ravine");
        config.validate(&rulebook()).expect("references resolve");
    }

    #[test]
    fn the_block_sits_beside_the_title() {
        let yaml = "title: The High Pass\nui:\n  bottom_bar:\n    hidden: true\n";
        let config = UiConfig::from_config(yaml).expect("config parses");
        assert!(config.bottom_bar.hidden);
        assert_eq!(config.top_bar, UiConfig::default().top_bar);
    }

    #[test]
    fn a_missing_block_uses_the_defaults() {
        let config = UiConfig::from_config("title: The High Pass\n").expect("config parses");
        assert_eq!(config, UiConfig::default());
        assert!(config.top_bar.buttons.is_empty());
        assert_eq!(config.bottom_bar.buttons, default_buttons());
        assert!(config.top_bar.stats.is_empty());
        assert!(!config.bottom_bar.hidden);
    }

    #[test]
    fn an_empty_document_uses_the_defaults() {
        assert_eq!(
            UiConfig::from_config("").expect("config parses"),
            UiConfig::default()
        );
    }

    #[test]
    fn a_bar_keeps_the_default_buttons_when_only_hidden_is_set() {
        let config =
            UiConfig::from_config("ui:\n  bottom_bar:\n    hidden: true\n").expect("config parses");
        assert_eq!(config.bottom_bar.buttons, default_buttons());
        assert!(config.bottom_bar.hidden);
    }

    #[test]
    fn the_top_bar_has_no_buttons_unless_it_lists_them() {
        let config =
            UiConfig::from_config("ui:\n  top_bar:\n    stats:\n      - { type: level }\n")
                .expect("config parses");
        assert!(
            config.top_bar.buttons.is_empty(),
            "a top bar starts without buttons"
        );

        let config = UiConfig::from_config("ui:\n  top_bar:\n    buttons: [sheet]\n")
            .expect("config parses");
        assert_eq!(config.top_bar.buttons, vec!["sheet"]);
    }

    #[test]
    fn unknown_fields_are_rejected() {
        for yaml in [
            "ui:\n  surprise: true\n",
            "ui:\n  top_bar:\n    nope: 1\n",
            "ui:\n  characters:\n    keeper:\n      nope: 1\n",
            "ui:\n  characters:\n    keeper:\n      name: K\n      moods:\n        calm:\n          nope: 1\n",
            "ui:\n  maps:\n    ravine:\n      nope: 1\n",
            "ui:\n  top_bar:\n    stats:\n      - { type: level, nope: 1 }\n",
        ] {
            let error = UiConfig::from_config(yaml).unwrap_err();
            assert!(error.to_string().contains("unknown field"), "{error}");
        }
    }

    #[test]
    fn the_old_blocks_are_rejected() {
        for block in ["reader", "layout", "pages", "status", "theme"] {
            let yaml = format!("ui:\n  {block}: {{}}\n");
            let error = UiConfig::from_config(&yaml).unwrap_err();
            assert!(error.to_string().contains("unknown field"), "{error}");
        }
    }

    #[test]
    fn a_character_needs_a_name_and_a_map_needs_a_label() {
        let error = UiConfig::from_config("ui:\n  characters:\n    keeper: {}\n").unwrap_err();
        assert!(error.to_string().contains("name"), "{error}");

        let error = UiConfig::from_config("ui:\n  maps:\n    ravine: {}\n").unwrap_err();
        assert!(error.to_string().contains("label"), "{error}");
    }

    #[test]
    fn a_mood_style_must_be_known() {
        let error = UiConfig::from_config(
            "ui:\n  characters:\n    keeper:\n      name: K\n      moods:\n        calm:\n          style: loud\n",
        )
        .unwrap_err();
        assert!(error.to_string().contains("loud"), "{error}");
    }

    #[test]
    fn a_mood_defaults_to_no_portrait_and_normal_style() {
        let config = UiConfig::from_config(
            "ui:\n  characters:\n    keeper:\n      name: K\n      moods:\n        calm: {}\n",
        )
        .expect("config parses");
        let mood = &config.characters["keeper"].moods["calm"];
        assert_eq!(mood.portrait, None);
        assert_eq!(mood.style, None);
        assert_eq!(TextStyle::default(), TextStyle::Normal);
    }

    #[test]
    fn resource_and_characteristic_stats_need_a_name() {
        for kind in ["resource", "characteristic"] {
            let yaml = format!("ui:\n  top_bar:\n    stats:\n      - {{ type: {kind} }}\n");
            let error = UiConfig::from_config(&yaml).unwrap_err();
            assert!(error.to_string().contains("needs a name"), "{error}");
            assert!(error.to_string().contains(kind), "{error}");
        }
    }

    #[test]
    fn level_and_conditions_stats_take_no_name() {
        for kind in ["level", "conditions"] {
            let yaml =
                format!("ui:\n  top_bar:\n    stats:\n      - {{ type: {kind}, name: x }}\n");
            let error = UiConfig::from_config(&yaml).unwrap_err();
            assert!(error.to_string().contains("takes no name"), "{error}");
            assert!(error.to_string().contains(kind), "{error}");
        }
    }

    #[test]
    fn an_unknown_stat_type_is_rejected() {
        let error = UiConfig::from_config("ui:\n  top_bar:\n    stats:\n      - { type: mana }\n")
            .unwrap_err();
        assert!(error.to_string().contains("mana"), "{error}");
    }

    #[test]
    fn rulebook_references_are_checked() {
        let yaml = "ui:\n  top_bar:\n    stats:\n      - { type: resource, name: missing }\n";
        let config = UiConfig::from_config(yaml).expect("config parses");
        let error = config.validate(&rulebook()).unwrap_err();
        assert!(error.to_string().contains("missing"), "{error}");

        let yaml =
            "ui:\n  bottom_bar:\n    stats:\n      - { type: characteristic, name: missing }\n";
        let config = UiConfig::from_config(yaml).expect("config parses");
        let error = config.validate(&rulebook()).unwrap_err();
        assert!(error.to_string().contains("missing"), "{error}");
    }

    #[test]
    fn unknown_and_duplicate_buttons_are_rejected() {
        let yaml = "ui:\n  bottom_bar:\n    buttons: [nope]\n";
        let error = UiConfig::from_config(yaml).unwrap_err();
        assert!(
            error.to_string().contains("unknown button `nope`"),
            "{error}"
        );

        let yaml = "ui:\n  bottom_bar:\n    buttons: [log, log]\n";
        let error = UiConfig::from_config(yaml).unwrap_err();
        assert!(error.to_string().contains("`log` twice"), "{error}");

        let yaml = "ui:\n  top_bar:\n    buttons: [map, map]\n";
        let error = UiConfig::from_config(yaml).unwrap_err();
        assert!(error.to_string().contains("`map` twice"), "{error}");
    }

    #[test]
    fn the_map_button_is_known() {
        let config = UiConfig::from_config("ui:\n  bottom_bar:\n    buttons: [map]\n")
            .expect("config parses");
        assert_eq!(config.bottom_bar.buttons, vec!["map"]);
        config.validate(&rulebook()).expect("references resolve");
    }
}
