//! YAML loading and validation.

use crate::dice::parse_notation;
use crate::model::{DifficultyRef, Effects, OutcomeRule, Rulebook};
use std::fmt;

#[derive(Debug)]
pub enum LoadError {
    Yaml(serde_yaml::Error),
    Validation(Vec<String>),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Yaml(error) => write!(f, "failed to parse rulebook YAML: {error}"),
            LoadError::Validation(errors) => {
                write!(f, "invalid rulebook: {}", errors.join("; "))
            }
        }
    }
}

impl std::error::Error for LoadError {}

impl From<serde_yaml::Error> for LoadError {
    fn from(error: serde_yaml::Error) -> Self {
        LoadError::Yaml(error)
    }
}

/// A loaded rulebook plus the warnings from validation.
#[derive(Debug)]
pub struct Loaded {
    pub rulebook: Rulebook,
    pub warnings: Vec<String>,
}

impl Rulebook {
    pub fn load(source: &str) -> Result<Loaded, LoadError> {
        let mut rulebook: Rulebook = serde_yaml::from_str(source)?;
        rulebook.normalize();
        let mut errors = Vec::new();
        rulebook.parse_dice(&mut errors);
        let warnings = rulebook.validate(&mut errors);
        if errors.is_empty() {
            Ok(Loaded { rulebook, warnings })
        } else {
            Err(LoadError::Validation(errors))
        }
    }

    fn normalize(&mut self) {
        for characteristic in self.characteristics.values_mut() {
            characteristic.bonus.sort_thresholds();
        }
        for resource in self.resources.values_mut() {
            resource.sort_thresholds();
        }
        if let Some(levelling) = self.levelling.as_mut() {
            levelling.xp_curve.sort_by_key(|entry| entry.level);
        }
    }

    fn parse_dice(&mut self, errors: &mut Vec<String>) {
        for (id, profile) in self.dice.profiles.iter_mut() {
            match parse_notation(&profile.notation) {
                Ok(pool) => profile.pool = pool,
                Err(error) => errors.push(format!(
                    "dice profile `{id}` has invalid notation `{}`: {error}",
                    profile.notation
                )),
            }
        }
    }

    fn validate(&self, errors: &mut Vec<String>) -> Vec<String> {
        let mut warnings = Vec::new();

        for (id, characteristic) in &self.characteristics {
            if characteristic.min > characteristic.max {
                errors.push(format!(
                    "characteristic `{id}`: min {} is greater than max {}",
                    characteristic.min, characteristic.max
                ));
            }
            if let Some(default) = characteristic.default {
                if default < characteristic.min || default > characteristic.max {
                    errors.push(format!(
                        "characteristic `{id}`: default {default} is outside {}..={}",
                        characteristic.min, characteristic.max
                    ));
                }
            }
            if characteristic.bonus.is_empty_table() {
                warnings.push(format!(
                    "characteristic `{id}` has no bonus thresholds, so checks add 0"
                ));
            }
        }

        if !self.dice.profiles.contains_key(&self.dice.default) {
            errors.push(format!(
                "dice default `{}` names an unknown profile",
                self.dice.default
            ));
        }
        for (id, profile) in &self.dice.profiles {
            if let Some(name) = &profile.advantage {
                if !self.dice.profiles.contains_key(name) {
                    errors.push(format!(
                        "dice profile `{id}` names an unknown advantage pool `{name}`"
                    ));
                }
            }
            if let Some(name) = &profile.disadvantage {
                if !self.dice.profiles.contains_key(name) {
                    errors.push(format!(
                        "dice profile `{id}` names an unknown disadvantage pool `{name}`"
                    ));
                }
            }
            if profile.outcomes.is_empty() {
                warnings.push(format!(
                    "dice profile `{id}` has no outcome rows, so unmatched checks return failure"
                ));
            } else if let Some(last) = profile.outcomes.last() {
                if row_has_tests(last) {
                    warnings.push(format!(
                        "dice profile `{id}` has no catch-all row, so unmatched checks return failure"
                    ));
                }
            }
            for (index, rule) in profile.outcomes.iter().enumerate() {
                let row = format!("dice profile `{id}` outcome row {index}");
                check_bound_pair(
                    errors,
                    &row,
                    "score_at_least",
                    "score_at_most",
                    rule.score_at_least,
                    rule.score_at_most,
                );
                check_bound_pair(
                    errors,
                    &row,
                    "margin_at_least",
                    "margin_at_most",
                    rule.margin_at_least,
                    rule.margin_at_most,
                );
                check_bound_pair(
                    errors,
                    &row,
                    "degrees_at_least",
                    "degrees_at_most",
                    rule.degrees_at_least,
                    rule.degrees_at_most,
                );
                check_bound_pair(
                    errors,
                    &row,
                    "target_at_least",
                    "target_at_most",
                    rule.target_at_least,
                    rule.target_at_most,
                );
                check_bound_pair(
                    errors,
                    &row,
                    "degrees_min",
                    "degrees_max",
                    rule.degrees_min,
                    rule.degrees_max,
                );
            }
        }

        for (id, ability) in &self.abilities {
            if !self.characteristics.contains_key(&ability.characteristic) {
                errors.push(format!(
                    "ability `{id}` references unknown characteristic `{}`",
                    ability.characteristic
                ));
            }
            for tag in &ability.tags {
                self.warn_tag(&mut warnings, tag, &format!("ability `{id}`"));
            }
        }

        for (id, tag) in &self.tags {
            for ability in &tag.grants.abilities {
                if !self.abilities.contains_key(ability) {
                    errors.push(format!("tag `{id}` grants unknown ability `{ability}`"));
                }
            }
            for perk in &tag.grants.perks {
                if !self.perks.contains_key(perk) {
                    errors.push(format!("tag `{id}` grants unknown perk `{perk}`"));
                }
            }
        }

        for (id, perk) in &self.perks {
            for tag in &perk.grants_tags {
                self.warn_tag(&mut warnings, tag, &format!("perk `{id}`"));
            }
            for tag in perk.modifiers.tags.keys() {
                self.warn_tag(&mut warnings, tag, &format!("perk `{id}`"));
            }
        }

        for (id, condition) in &self.conditions {
            for tag in &condition.grants_tags {
                self.warn_tag(&mut warnings, tag, &format!("condition `{id}`"));
            }
            for tag in condition.modifiers.tags.keys() {
                self.warn_tag(&mut warnings, tag, &format!("condition `{id}`"));
            }
        }

        for (id, environment) in &self.environments {
            for tag in &environment.tags {
                self.warn_tag(&mut warnings, tag, &format!("environment `{id}`"));
            }
            for tag in environment.modifiers.tags.keys() {
                self.warn_tag(&mut warnings, tag, &format!("environment `{id}`"));
            }
        }

        for (id, item) in &self.items {
            for condition in &item.applies_conditions {
                if !self.conditions.contains_key(condition) {
                    errors.push(format!(
                        "item `{id}` applies unknown condition `{condition}`"
                    ));
                }
            }
            for tag in item.modifiers.tags.keys() {
                self.warn_tag(&mut warnings, tag, &format!("item `{id}`"));
            }
            self.check_effects(errors, &item.effects, &format!("item `{id}`"));
        }

        for (id, enemy) in &self.enemies {
            if enemy.hp <= 0 {
                errors.push(format!("enemy `{id}` has no positive hit points"));
            }
            if !self.abilities.contains_key(&enemy.attack.ability) {
                errors.push(format!(
                    "enemy `{id}` attacks with unknown ability `{}`",
                    enemy.attack.ability
                ));
            }
            if enemy.attack.level < 0 {
                errors.push(format!("enemy `{id}` has a negative attack level"));
            }
            for condition in &enemy.on_hit {
                if !self.conditions.contains_key(condition) {
                    errors.push(format!(
                        "enemy `{id}` applies unknown condition `{condition}`"
                    ));
                }
            }
            if enemy.actions.flee && self.combat.flee.is_none() {
                errors.push(format!(
                    "enemy `{id}` allows flee, but combat has no flee rule"
                ));
            }
            if let Some(bribe) = &enemy.actions.bribe {
                if !self.abilities.contains_key(&bribe.ability) {
                    errors.push(format!(
                        "enemy `{id}` bribe names unknown ability `{}`",
                        bribe.ability
                    ));
                }
                if let DifficultyRef::Named(name) = &bribe.difficulty {
                    if !self.difficulties.contains_key(name) {
                        errors.push(format!(
                            "enemy `{id}` bribe names unknown difficulty `{name}`"
                        ));
                    }
                }
            }
        }

        if !self.enemies.is_empty() {
            match &self.combat.hp_resource {
                Some(resource) if self.resources.contains_key(resource) => {}
                Some(resource) => errors.push(format!(
                    "combat hp_resource `{resource}` names an unknown resource"
                )),
                None => errors.push("combat has no hp_resource, but enemies exist".to_string()),
            }
            match &self.combat.attack_ability {
                Some(ability) if self.abilities.contains_key(ability) => {}
                Some(ability) => errors.push(format!(
                    "combat attack_ability `{ability}` names an unknown ability"
                )),
                None => errors.push("combat has no attack_ability, but enemies exist".to_string()),
            }
            if self.combat.player_defense.is_none() {
                errors.push("combat has no player_defense, but enemies exist".to_string());
            }
        }

        if let Some(flee) = &self.combat.flee {
            if !self.abilities.contains_key(&flee.ability) {
                errors.push(format!(
                    "combat flee names unknown ability `{}`",
                    flee.ability
                ));
            }
            if let DifficultyRef::Named(name) = &flee.difficulty {
                if !self.difficulties.contains_key(name) {
                    errors.push(format!("combat flee names unknown difficulty `{name}`"));
                }
            }
        }

        for (id, resource) in &self.resources {
            if resource.max_from.is_empty() && resource.min > resource.max {
                errors.push(format!(
                    "resource `{id}`: min {} is greater than max {}",
                    resource.min, resource.max
                ));
            }
            for entry in &resource.max_from {
                if !self.characteristics.contains_key(&entry.characteristic) {
                    errors.push(format!(
                        "resource `{id}` derives from unknown characteristic `{}`",
                        entry.characteristic
                    ));
                }
            }
        }

        for (id, prerequisite) in &self.prerequisites {
            if !self.perks.contains_key(id)
                && !self.abilities.contains_key(id)
                && !self.items.contains_key(id)
                && !self.spells.contains_key(id)
            {
                errors.push(format!(
                    "prerequisite `{id}` gates unknown perk, ability, item, or spell"
                ));
            }
            for requires in prerequisite.requires.characteristics.keys() {
                if !self.characteristics.contains_key(requires) {
                    errors.push(format!(
                        "prerequisite `{id}` requires unknown characteristic `{requires}`"
                    ));
                }
            }
            for requires in prerequisite.requires.abilities.keys() {
                if !self.abilities.contains_key(requires) {
                    errors.push(format!(
                        "prerequisite `{id}` requires unknown ability `{requires}`"
                    ));
                }
            }
            for requires in prerequisite.requires.resources.keys() {
                if !self.resources.contains_key(requires) {
                    errors.push(format!(
                        "prerequisite `{id}` requires unknown resource `{requires}`"
                    ));
                }
            }
        }

        if let Some(levelling) = &self.levelling {
            let mut seen = std::collections::BTreeSet::new();
            for entry in &levelling.xp_curve {
                if entry.level < 2 || entry.level > levelling.max_level {
                    errors.push(format!(
                        "levelling curve level {} is outside 2..={}",
                        entry.level, levelling.max_level
                    ));
                }
                if !seen.insert(entry.level) {
                    errors.push(format!(
                        "levelling curve level {} appears twice",
                        entry.level
                    ));
                }
            }
            if let Some(interval) = &levelling.rewards.interval {
                if interval.every == 0 {
                    errors.push("levelling interval every must be positive".to_string());
                }
            }
        }

        for (id, spell) in &self.spells {
            if spell.cost.amount < 0 {
                errors.push(format!("spell `{id}` has a negative resource cost"));
            }
            if !self.abilities.contains_key(&spell.ability) {
                errors.push(format!(
                    "spell `{id}` references unknown ability `{}`",
                    spell.ability
                ));
            }
            if !self.resources.contains_key(&spell.cost.resource) {
                errors.push(format!(
                    "spell `{id}` costs unknown resource `{}`",
                    spell.cost.resource
                ));
            }
            if let DifficultyRef::Named(name) = &spell.check.difficulty {
                if !self.difficulties.contains_key(name) {
                    errors.push(format!(
                        "spell `{id}` references unknown difficulty `{name}`"
                    ));
                }
            }
            for tag in &spell.check.tags {
                self.warn_tag(&mut warnings, tag, &format!("spell `{id}`"));
            }
            self.check_effects(errors, &spell.effects, &format!("spell `{id}`"));
        }

        let starting = &self.starting_character;
        for id in starting.characteristics.keys() {
            if !self.characteristics.contains_key(id) {
                errors.push(format!(
                    "starting character has unknown characteristic `{id}`"
                ));
            }
        }
        for id in starting.abilities.keys() {
            if !self.abilities.contains_key(id) {
                errors.push(format!("starting character has unknown ability `{id}`"));
            }
        }
        for tag in &starting.tags {
            self.warn_tag(&mut warnings, tag, "starting character");
        }
        for id in &starting.perks {
            if !self.perks.contains_key(id) {
                errors.push(format!("starting character has unknown perk `{id}`"));
            }
        }
        for id in &starting.inventory {
            if !self.items.contains_key(id) {
                errors.push(format!("starting character has unknown item `{id}`"));
            }
        }
        for id in starting.resources.keys() {
            if !self.resources.contains_key(id) {
                errors.push(format!("starting character has unknown resource `{id}`"));
            }
        }

        if let Some(creation) = &self.creation {
            if creation.costs.characteristics == 0 {
                errors.push(
                    "character creation cost for characteristics must be positive".to_string(),
                );
            } else if creation.pools.characteristic_points % creation.costs.characteristics != 0 {
                errors.push(format!(
                    "character creation characteristic_points {} must be a multiple of cost {}",
                    creation.pools.characteristic_points, creation.costs.characteristics
                ));
            }
            if creation.costs.abilities == 0 {
                errors.push("character creation cost for abilities must be positive".to_string());
            } else if creation.pools.ability_points % creation.costs.abilities != 0 {
                errors.push(format!(
                    "character creation ability_points {} must be a multiple of cost {}",
                    creation.pools.ability_points, creation.costs.abilities
                ));
            }
            for id in creation.base.characteristics.keys() {
                if !self.characteristics.contains_key(id) {
                    errors.push(format!(
                        "character creation base has unknown characteristic `{id}`"
                    ));
                }
            }
            for id in creation.base.abilities.keys() {
                if !self.abilities.contains_key(id) {
                    errors.push(format!(
                        "character creation base has unknown ability `{id}`"
                    ));
                }
            }
            for (preset, definition) in &creation.presets {
                for id in definition.characteristics.keys() {
                    if !self.characteristics.contains_key(id) {
                        errors.push(format!(
                            "character creation preset `{preset}` has unknown characteristic `{id}`"
                        ));
                    }
                }
                for id in definition.abilities.keys() {
                    if !self.abilities.contains_key(id) {
                        errors.push(format!(
                            "character creation preset `{preset}` has unknown ability `{id}`"
                        ));
                    }
                }
                for id in &definition.perks {
                    if !self.perks.contains_key(id) {
                        errors.push(format!(
                            "character creation preset `{preset}` has unknown perk `{id}`"
                        ));
                    }
                }
                for tag in &definition.tags {
                    self.warn_tag(
                        &mut warnings,
                        tag,
                        &format!("character creation preset `{preset}`"),
                    );
                }
            }
        }

        warnings
    }

    fn warn_tag(&self, warnings: &mut Vec<String>, tag: &str, context: &str) {
        if !self.tags.contains_key(tag) {
            warnings.push(format!(
                "{context} uses tag `{tag}`, which is not in the tags registry"
            ));
        }
    }

    /// Check one effects block: every resource exists, no resource amount
    /// is the one value that cannot be negated, every condition exists, and
    /// the damage is not negative.
    fn check_effects(&self, errors: &mut Vec<String>, effects: &Effects, context: &str) {
        for (resource, amount) in &effects.resources {
            if !self.resources.contains_key(resource) {
                errors.push(format!(
                    "{context} effects name unknown resource `{resource}`"
                ));
            }
            // The use sites spend a negative amount by negating it, and
            // `-i32::MIN` overflows: a debug build panics and a release
            // build wraps. Reject that one value before it can reach them.
            if *amount == i32::MIN {
                errors.push(format!(
                    "{context} effects name an unrepresentable amount for resource `{resource}`"
                ));
            }
        }
        for condition in &effects.conditions {
            if !self.conditions.contains_key(condition) {
                errors.push(format!(
                    "{context} effects name unknown condition `{condition}`"
                ));
            }
        }
        if effects.damage < 0 {
            errors.push(format!("{context} has negative damage"));
        }
    }
}

fn check_bound_pair(
    errors: &mut Vec<String>,
    context: &str,
    low_name: &str,
    high_name: &str,
    low: Option<i32>,
    high: Option<i32>,
) {
    if let (Some(low), Some(high)) = (low, high) {
        if low > high {
            errors.push(format!(
                "{context}: {low_name} {low} is greater than {high_name} {high}"
            ));
        }
    }
}

fn row_has_tests(rule: &OutcomeRule) -> bool {
    rule.all_max
        || rule.all_min
        || rule.any_max
        || rule.any_min
        || rule.doubles
        || rule.score_at_least.is_some()
        || rule.score_at_most.is_some()
        || rule.margin_at_least.is_some()
        || rule.margin_at_most.is_some()
        || rule.degrees_at_least.is_some()
        || rule.degrees_at_most.is_some()
        || rule.target_at_least.is_some()
        || rule.target_at_most.is_some()
}
