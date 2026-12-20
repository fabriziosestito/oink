//! Scene tags from Ink, parsed into engine events.
//!
//! Ink passes tags through as text. The engine reads the tags of the scene
//! contract in `docs/reference/ink-api.md`:
//!
//! - `# mode: <id>` selects the page layout of a scene.
//! - `# speaker: <id>` names the character that speaks in a dialog scene.
//! - `# mood: <id>` selects the portrait variant of the speaker.
//! - `# portrait: <id>` overrides the portrait of the scene.
//! - `# side: <left|right>` places the dialog portrait column.
//! - `# map: <id>` selects the active map of the fixed map page.
//! - `# at: <spot>` places the character at a spot of the maps.
//! - `# image: <file>` adds a picture to the scene, relative to the bundle.
//! - `# alt: <text>` names the picture, for a player that cannot draw it.
//! - `# dice: <id>` selects how a player shows the checks of the scene.
//!
//! Every other tag stays unknown to the engine. Each tag applies to the
//! whole scene, and the last tag of a kind wins.

/// The mode of a scene without a `mode` tag: the base reader layout.
pub const DEFAULT_MODE: &str = "prose";

/// The value of the last `<key>: <id>` tag, or `None` without one.
///
/// A tag counts when it reads `<key>: <id>` after optional spaces, with the
/// key in any case. Later tags win, so a scene that crosses knots takes the
/// value of the knot the reader stands in last. An empty id does not
/// overwrite a previous value. The id keeps its case.
fn value_from_tags(key: &str, tags: &[String]) -> Option<String> {
    let prefix = format!("{key}:");
    let mut value = None;
    for tag in tags {
        let tag = tag.trim_start();
        if !tag.to_lowercase().starts_with(&prefix) {
            continue;
        }
        let id = tag[prefix.len()..].trim();
        if !id.is_empty() {
            value = Some(id.to_string());
        }
    }
    value
}

/// The `mode` id of the last scene tag, or `None` without one.
pub fn mode_from_tags(tags: &[String]) -> Option<String> {
    value_from_tags("mode", tags)
}

/// The `speaker` id of the last scene tag, or `None` without one.
pub fn speaker_from_tags(tags: &[String]) -> Option<String> {
    value_from_tags("speaker", tags)
}

/// The `mood` id of the last scene tag, or `None` without one.
pub fn mood_from_tags(tags: &[String]) -> Option<String> {
    value_from_tags("mood", tags)
}

/// The `portrait` id of the last scene tag, or `None` without one.
pub fn portrait_from_tags(tags: &[String]) -> Option<String> {
    value_from_tags("portrait", tags)
}

/// The `side` value of the last scene tag, or `None` without one.
///
/// The value is `left` or `right`; the player defaults to `left`.
pub fn side_from_tags(tags: &[String]) -> Option<String> {
    value_from_tags("side", tags)
}

/// The `map` id of the last scene tag, or `None` without one.
pub fn map_from_tags(tags: &[String]) -> Option<String> {
    value_from_tags("map", tags)
}

/// The `at` spot id of the last scene tag, or `None` without one.
pub fn at_from_tags(tags: &[String]) -> Option<String> {
    value_from_tags("at", tags)
}

/// The picture file of the last scene tag, or `None` without one.
///
/// The file path is relative to the bundle directory.
pub fn image_from_tags(tags: &[String]) -> Option<String> {
    value_from_tags("image", tags)
}

/// The alt text of the last `alt` scene tag, or `None` without one.
///
/// A player that cannot draw the scene picture shows the alt text in its
/// place. The engine passes it through; the terminal player draws it as a
/// bracketed line where the picture would sit.
pub fn alt_from_tags(tags: &[String]) -> Option<String> {
    value_from_tags("alt", tags)
}

/// The `dice` id of the last scene tag, or `None` without one.
///
/// The id names how a player shows the checks of the scene. The engine
/// passes it through; the player knows the ids. The terminal player reads
/// `overlay` as: show the dice of the scene's active checks.
pub fn dice_from_tags(tags: &[String]) -> Option<String> {
    value_from_tags("dice", tags)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn the_mode_tag_gives_the_id() {
        assert_eq!(
            mode_from_tags(&tags(&["mode: prose"])),
            Some("prose".to_string())
        );
        assert_eq!(
            mode_from_tags(&tags(&["mode: dialog"])),
            Some("dialog".to_string())
        );
    }

    #[test]
    fn spaces_around_the_tag_and_id_do_not_matter() {
        assert_eq!(
            mode_from_tags(&tags(&["  mode:   map  "])),
            Some("map".to_string())
        );
    }

    #[test]
    fn the_uppercase_key_is_accepted() {
        assert_eq!(
            mode_from_tags(&tags(&["MODE: dialog"])),
            Some("dialog".to_string())
        );
    }

    #[test]
    fn other_tags_are_not_modes() {
        assert_eq!(
            mode_from_tags(&tags(&["speaker: guard", "mood: angry"])),
            None
        );
    }

    #[test]
    fn every_contract_tag_gives_its_value() {
        let tags = tags(&[
            "mode: dialog",
            "speaker: keeper",
            "mood: calm",
            "portrait: keeper",
            "side: right",
            "map: ravine",
            "at: cairn",
            "image: art/shrine.png",
            "dice: overlay",
        ]);
        assert_eq!(mode_from_tags(&tags), Some("dialog".to_string()));
        assert_eq!(speaker_from_tags(&tags), Some("keeper".to_string()));
        assert_eq!(mood_from_tags(&tags), Some("calm".to_string()));
        assert_eq!(portrait_from_tags(&tags), Some("keeper".to_string()));
        assert_eq!(side_from_tags(&tags), Some("right".to_string()));
        assert_eq!(map_from_tags(&tags), Some("ravine".to_string()));
        assert_eq!(at_from_tags(&tags), Some("cairn".to_string()));
        assert_eq!(image_from_tags(&tags), Some("art/shrine.png".to_string()));
        assert_eq!(dice_from_tags(&tags), Some("overlay".to_string()));
    }

    #[test]
    fn a_scene_without_the_dice_tag_shows_no_dice_id() {
        assert_eq!(dice_from_tags(&tags(&["mode: prose"])), None);
        assert_eq!(dice_from_tags(&tags(&["dice:"])), None);
    }

    #[test]
    fn the_side_tag_gives_left_or_right() {
        assert_eq!(
            side_from_tags(&tags(&["side: left"])),
            Some("left".to_string())
        );
        assert_eq!(
            side_from_tags(&tags(&["side: right"])),
            Some("right".to_string())
        );
        assert_eq!(
            side_from_tags(&tags(&["SIDE: right"])),
            Some("right".to_string())
        );
        assert_eq!(side_from_tags(&tags(&["side:"])), None);
        assert_eq!(side_from_tags(&[]), None);
        assert_eq!(
            side_from_tags(&tags(&["side: left", "side: right"])),
            Some("right".to_string()),
            "the last side tag wins"
        );
    }

    #[test]
    fn the_alt_tag_is_not_an_at_tag() {
        assert_eq!(at_from_tags(&tags(&["alt: at the cairn"])), None);
    }

    #[test]
    fn the_image_tag_keeps_its_path() {
        assert_eq!(
            image_from_tags(&tags(&["image: art/the-ravine.png", "mode: map"])),
            Some("art/the-ravine.png".to_string())
        );
        assert_eq!(image_from_tags(&tags(&["image:"])), None);
    }

    #[test]
    fn the_alt_tag_keeps_its_text() {
        assert_eq!(
            alt_from_tags(&tags(&[
                "image: art/the-ravine.png",
                "alt: the ravine under fresh snow"
            ])),
            Some("the ravine under fresh snow".to_string())
        );
        assert_eq!(alt_from_tags(&tags(&["alt:"])), None);
        assert_eq!(alt_from_tags(&tags(&["image: art/the-ravine.png"])), None);
        assert_eq!(
            alt_from_tags(&tags(&["alt: dusk", "alt: night"])),
            Some("night".to_string()),
            "the last alt tag wins"
        );
    }

    #[test]
    fn the_same_rules_hold_for_every_tag() {
        let tags = tags(&["  SPEAKER:   keeper  ", "speaker:", "MOOD: calm"]);
        assert_eq!(speaker_from_tags(&tags), Some("keeper".to_string()));
        assert_eq!(mood_from_tags(&tags), Some("calm".to_string()));
        assert_eq!(map_from_tags(&tags), None);
        assert_eq!(portrait_from_tags(&tags), None);
    }

    #[test]
    fn the_last_mode_tag_wins() {
        assert_eq!(
            mode_from_tags(&tags(&["mode: prose", "mode: dialog"])),
            Some("dialog".to_string())
        );
    }

    #[test]
    fn an_empty_id_does_not_overwrite() {
        assert_eq!(
            mode_from_tags(&tags(&["mode: prose", "mode:"])),
            Some("prose".to_string())
        );
        assert_eq!(mode_from_tags(&tags(&["mode:"])), None);
    }

    #[test]
    fn no_tags_gives_no_mode() {
        assert_eq!(mode_from_tags(&[]), None);
    }
}
