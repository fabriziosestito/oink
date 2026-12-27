//! The reader output policy, shared by the players.
//!
//! The engine records every check and every state change. This module
//! decides what the reading page and the session log show the reader, and
//! what stays a developer diagnostic. The wording and the display names
//! live here, so the full-screen player, the transcript, and the Kobo
//! player agree on one policy.

use oink_core::oink_rulebook::{Rulebook, StateChange};
use oink_core::CheckRecord;

/// The tone of a reader notice. The renderer maps it to a color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    /// The character gained something.
    Gain,
    /// The character lost something.
    Loss,
    /// A condition changed.
    Condition,
    /// An internal rules detail: an environment or a tag change.
    Note,
}

/// What a notice is about, so a player can mark it with its own symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeSubject {
    Item,
    Perk,
    Ability,
    Condition,
    Resource,
    /// An internal rules detail: an environment, a tag, or a raw change.
    Rules,
}

/// One line about a state change, with display names in place of ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderNotice {
    pub kind: NoticeKind,
    pub subject: NoticeSubject,
    pub text: String,
}

/// The notice a reader sees for `change`, or `None` when the change is an
/// internal rules detail: an environment entry or a character tag.
///
/// The wording is short and neutral. The engine only knows that the sheet
/// changed, so a notice never says how the change happened.
pub fn notice(change: &StateChange, rulebook: &Rulebook) -> Option<ReaderNotice> {
    let (kind, subject, text) = match change {
        StateChange::ItemAdded(id) => (
            NoticeKind::Gain,
            NoticeSubject::Item,
            format!("Added to inventory: {}", item(rulebook, id)),
        ),
        StateChange::ItemRemoved(id) => (
            NoticeKind::Loss,
            NoticeSubject::Item,
            format!("Removed from inventory: {}", item(rulebook, id)),
        ),
        StateChange::PerkAdded(id) => (
            NoticeKind::Gain,
            NoticeSubject::Perk,
            format!("Perk gained: {}", perk(rulebook, id)),
        ),
        StateChange::PerkRemoved(id) => (
            NoticeKind::Loss,
            NoticeSubject::Perk,
            format!("Perk lost: {}", perk(rulebook, id)),
        ),
        StateChange::AbilityGranted(id) => (
            NoticeKind::Gain,
            NoticeSubject::Ability,
            format!("Ability gained: {}", ability(rulebook, id)),
        ),
        StateChange::ConditionAdded(id) => (
            NoticeKind::Condition,
            NoticeSubject::Condition,
            format!("Condition added: {}", condition(rulebook, id)),
        ),
        StateChange::ConditionRefreshed(id) => (
            NoticeKind::Condition,
            NoticeSubject::Condition,
            format!("Condition refreshed: {}", condition(rulebook, id)),
        ),
        StateChange::ConditionRemoved(id) => (
            NoticeKind::Condition,
            NoticeSubject::Condition,
            format!("Condition removed: {}", condition(rulebook, id)),
        ),
        StateChange::ResourceChanged { id, from, to } => (
            if to >= from {
                NoticeKind::Gain
            } else {
                NoticeKind::Loss
            },
            NoticeSubject::Resource,
            format!("{}: {from} → {to}", resource(rulebook, id)),
        ),
        // Environments, tags, and story variables are internal rules details.
        // The story prose describes the fictional event; a diagnostic line
        // must not replace it.
        StateChange::EnvironmentEntered(_)
        | StateChange::EnvironmentCleared(_)
        | StateChange::TagAdded(_)
        | StateChange::TagRemoved(_)
        | StateChange::VariableChanged { .. } => return None,
    };
    Some(ReaderNotice {
        kind,
        subject,
        text,
    })
}

/// The diagnostic line for an internal change, shown in debug mode only.
///
/// A change that carries a reader notice never reaches this function in
/// practice; the raw developer text is the fallback for one that does.
pub fn diagnostic(change: &StateChange, rulebook: &Rulebook) -> ReaderNotice {
    let (kind, text) = match change {
        StateChange::EnvironmentEntered(id) => (
            NoticeKind::Note,
            format!("Environment entered: {}", environment(rulebook, id)),
        ),
        StateChange::EnvironmentCleared(id) => (
            NoticeKind::Note,
            format!("Environment cleared: {}", environment(rulebook, id)),
        ),
        StateChange::TagAdded(id) => (
            NoticeKind::Note,
            format!("Tag added: {}", tag(rulebook, id)),
        ),
        StateChange::TagRemoved(id) => (
            NoticeKind::Note,
            format!("Tag removed: {}", tag(rulebook, id)),
        ),
        other => (NoticeKind::Note, other.to_string()),
    };
    ReaderNotice {
        kind,
        subject: NoticeSubject::Rules,
        text,
    }
}

/// The compact line a reader sees for a passive check:
/// `Logic check: passed (6 vs 5)`.
///
/// The left number is the passive score, the right one the difficulty. The
/// modifier sources, the passive constant, the margin, and the degree count
/// stay out of the line; they are diagnostics.
pub fn passive_result(check: &CheckRecord, rulebook: &Rulebook) -> String {
    let ability = rulebook
        .abilities
        .get(&check.ability)
        .map(|definition| definition.name.as_str())
        .unwrap_or(&check.ability);
    format!(
        "{ability} check: {} ({} vs {})",
        outcome_word(&check.outcome),
        check.score,
        check.difficulty
    )
}

/// The reader word for a check outcome: `passed` or `failed` in place of
/// the raw outcome id.
pub fn outcome_word(outcome: &str) -> String {
    match outcome {
        "pass" => "passed".to_string(),
        "fail" => "failed".to_string(),
        other => other.replace('_', " "),
    }
}

fn item(rulebook: &Rulebook, id: &str) -> String {
    named(&rulebook.items, id, |definition| &definition.name)
}

fn perk(rulebook: &Rulebook, id: &str) -> String {
    named(&rulebook.perks, id, |definition| &definition.name)
}

fn condition(rulebook: &Rulebook, id: &str) -> String {
    named(&rulebook.conditions, id, |definition| &definition.name)
}

fn ability(rulebook: &Rulebook, id: &str) -> String {
    named(&rulebook.abilities, id, |definition| &definition.name)
}

fn resource(rulebook: &Rulebook, id: &str) -> String {
    named(&rulebook.resources, id, |definition| &definition.name)
}

fn environment(rulebook: &Rulebook, id: &str) -> String {
    named(&rulebook.environments, id, |definition| &definition.name)
}

fn tag(rulebook: &Rulebook, id: &str) -> String {
    named(&rulebook.tags, id, |definition| &definition.name)
}

fn named<T>(
    map: &std::collections::BTreeMap<String, T>,
    id: &str,
    name: fn(&T) -> &String,
) -> String {
    map.get(id)
        .map(|definition| name(definition).clone())
        .unwrap_or_else(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use oink_core::oink_rulebook::Rulebook;

    const RULEBOOK: &str = r#"
characteristics:
  intellect: { name: Intellect, min: 1, max: 14, default: 5 }
abilities:
  logic: { name: Logic, characteristic: intellect }
perks:
  eagle_eyes: { name: Eagle Eyes }
conditions:
  exhausted: { name: Exhausted, duration: 2 }
environments:
  dark: { name: Dark, tags: [dark] }
tags:
  thief: { name: Thief }
items:
  climbing_rope: { name: Climbing Rope, weight: 2 }
resources:
  focus: { name: Focus, min: 0, max: 5 }
"#;

    fn rulebook() -> Rulebook {
        Rulebook::load(RULEBOOK).expect("rulebook loads").rulebook
    }

    fn passive(outcome: &str) -> CheckRecord {
        CheckRecord {
            ability: "logic".to_string(),
            difficulty: 5,
            outcome: outcome.to_string(),
            pool: "standard".to_string(),
            score: 6,
            target: 5,
            margin: 1,
            degrees: 0,
            dice: None,
            breakdown: Default::default(),
        }
    }

    #[test]
    fn a_passive_result_uses_the_display_name_and_passed_or_failed() {
        assert_eq!(
            passive_result(&passive("pass"), &rulebook()),
            "Logic check: passed (6 vs 5)"
        );
        assert_eq!(
            passive_result(&passive("fail"), &rulebook()),
            "Logic check: failed (6 vs 5)"
        );
    }

    #[test]
    fn an_unknown_ability_falls_back_to_its_id() {
        let mut check = passive("pass");
        check.ability = "wits".to_string();
        assert_eq!(
            passive_result(&check, &rulebook()),
            "wits check: passed (6 vs 5)"
        );
    }

    #[test]
    fn item_notices_name_the_item() {
        let rulebook = rulebook();
        assert_eq!(
            notice(&StateChange::ItemAdded("climbing_rope".into()), &rulebook)
                .expect("an item notice")
                .text,
            "Added to inventory: Climbing Rope"
        );
        assert_eq!(
            notice(&StateChange::ItemRemoved("lantern".into()), &rulebook)
                .expect("an item notice")
                .text,
            "Removed from inventory: lantern"
        );
    }

    #[test]
    fn perk_and_ability_notices_use_gained_and_lost() {
        let rulebook = rulebook();
        assert_eq!(
            notice(&StateChange::PerkAdded("eagle_eyes".into()), &rulebook)
                .expect("a perk notice")
                .text,
            "Perk gained: Eagle Eyes"
        );
        assert_eq!(
            notice(&StateChange::PerkRemoved("eagle_eyes".into()), &rulebook)
                .expect("a perk notice")
                .text,
            "Perk lost: Eagle Eyes"
        );
        assert_eq!(
            notice(&StateChange::AbilityGranted("logic".into()), &rulebook)
                .expect("an ability notice")
                .text,
            "Ability gained: Logic"
        );
    }

    #[test]
    fn condition_and_resource_notices_read_like_the_examples() {
        let rulebook = rulebook();
        assert_eq!(
            notice(&StateChange::ConditionAdded("exhausted".into()), &rulebook)
                .expect("a condition notice")
                .text,
            "Condition added: Exhausted"
        );
        assert_eq!(
            notice(
                &StateChange::ResourceChanged {
                    id: "focus".into(),
                    from: 8,
                    to: 5,
                },
                &rulebook
            )
            .expect("a resource notice")
            .text,
            "Focus: 8 → 5"
        );
        let loss = notice(
            &StateChange::ResourceChanged {
                id: "focus".into(),
                from: 3,
                to: 5,
            },
            &rulebook,
        )
        .expect("a resource notice");
        assert_eq!(loss.text, "Focus: 3 → 5");
        assert_eq!(loss.kind, NoticeKind::Gain);
    }

    #[test]
    fn environments_and_tags_get_no_reader_notice() {
        let rulebook = rulebook();
        for change in [
            StateChange::EnvironmentEntered("dark".into()),
            StateChange::EnvironmentCleared("dark".into()),
            StateChange::TagAdded("thief".into()),
            StateChange::TagRemoved("thief".into()),
        ] {
            assert!(notice(&change, &rulebook).is_none(), "{change:?}");
        }
    }

    #[test]
    fn environments_and_tags_get_diagnostic_lines() {
        let rulebook = rulebook();
        assert_eq!(
            diagnostic(&StateChange::EnvironmentEntered("dark".into()), &rulebook).text,
            "Environment entered: Dark"
        );
        assert_eq!(
            diagnostic(&StateChange::TagAdded("thief".into()), &rulebook).text,
            "Tag added: Thief"
        );
        assert_eq!(
            diagnostic(&StateChange::TagRemoved("unknown".into()), &rulebook).text,
            "Tag removed: unknown"
        );
    }

    #[test]
    fn story_state_changes_are_internal() {
        let rulebook = rulebook();
        for change in [
            StateChange::VariableChanged {
                id: "spoke".into(),
                from: oink_core::StoryValue::Flag(false),
                to: oink_core::StoryValue::Flag(true),
            },
            StateChange::VariableChanged {
                id: "visits".into(),
                from: oink_core::StoryValue::Counter(0),
                to: oink_core::StoryValue::Counter(1),
            },
            StateChange::VariableChanged {
                id: "ratio".into(),
                from: oink_core::StoryValue::Number(0.0),
                to: oink_core::StoryValue::Number(0.5),
            },
            StateChange::VariableChanged {
                id: "note".into(),
                from: oink_core::StoryValue::Text("old".into()),
                to: oink_core::StoryValue::Text("new".into()),
            },
            StateChange::VariableChanged {
                id: "n".into(),
                from: oink_core::StoryValue::Counter(1),
                to: oink_core::StoryValue::Number(1.5),
            },
        ] {
            assert!(notice(&change, &rulebook).is_none(), "{change:?}");
            assert_eq!(diagnostic(&change, &rulebook).text, change.to_string());
        }
    }

    #[test]
    fn the_outcome_word_replaces_underscores() {
        assert_eq!(outcome_word("pass"), "passed");
        assert_eq!(outcome_word("fail"), "failed");
        assert_eq!(outcome_word("critical_success"), "critical success");
    }
}
