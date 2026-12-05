//! The combat state machine.
//!
//! One fight has one enemy and one player. Each round the player picks one
//! action, the engine resolves it, and a living enemy answers with its own
//! attack. The fight ends with one outcome that the story reads through
//! `combat_outcome()`.

use crate::engine::{CheckRecord, EngineError, RuleState};
use oink_rulebook::{Character, CheckRequest, Checks, DifficultyRef, Enemy, Rulebook};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

/// One action of the combat menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CombatAction {
    Attack,
    UseItem,
    Special,
    Flee,
    Bribe,
}

impl CombatAction {
    /// The label a player draws on the action menu.
    pub fn label(self) -> &'static str {
        match self {
            Self::Attack => "attack",
            Self::UseItem => "use item",
            Self::Special => "special",
            Self::Flee => "flee",
            Self::Bribe => "bribe",
        }
    }
}

/// The view of one fighter, for the two-column combat screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Combatant {
    pub name: String,
    pub hp: i32,
    pub hp_max: i32,
    /// The attack line, for example `Might +1`.
    pub attack: String,
}

/// The engine state of one fight. The `text` and `tags` keep the scene the
/// story had read when `start_combat` paused the pump, so every combat
/// event redraws the same screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fight {
    pub enemy_id: String,
    pub hp: i32,
    pub hp_max: i32,
    pub round: u32,
    /// The lines of the last resolved round.
    pub log: Vec<String>,
    pub actions: Vec<CombatAction>,
    /// The conditions the enemy sheet carries, from spell effects.
    pub enemy_conditions: Vec<String>,
    /// The scene text read before the fight paused the story.
    pub text: Vec<String>,
    /// The scene tags read before the fight paused the story.
    pub tags: Vec<String>,
    /// Set when the fight ends: `won`, `lost`, `fled`, or `bribed`.
    pub outcome: Option<String>,
}

impl Fight {
    /// Build the fight for one enemy id. The action list starts with
    /// attack, item, and special, and grows with what the enemy allows.
    pub fn new(rulebook: &Rulebook, enemy_id: &str) -> Result<Self, EngineError> {
        let enemy = rulebook
            .enemies
            .get(enemy_id)
            .ok_or_else(|| EngineError::Story(format!("unknown enemy `{enemy_id}`")))?;
        let mut actions = vec![
            CombatAction::Attack,
            CombatAction::UseItem,
            CombatAction::Special,
        ];
        if enemy.actions.flee {
            actions.push(CombatAction::Flee);
        }
        if enemy.actions.bribe.is_some() {
            actions.push(CombatAction::Bribe);
        }
        Ok(Self {
            enemy_id: enemy_id.to_string(),
            hp: enemy.hp,
            hp_max: enemy.hp,
            round: 0,
            log: Vec::new(),
            actions,
            enemy_conditions: Vec::new(),
            text: Vec::new(),
            tags: Vec::new(),
            outcome: None,
        })
    }
}

/// The player weapon damage: the largest `effects.damage` of the carried
/// items. Unarmed is zero damage.
fn weapon_damage(rulebook: &Rulebook, character: &Character) -> i32 {
    character
        .item_ids()
        .filter_map(|id| rulebook.items.get(id))
        .map(|item| item.effects.damage)
        .max()
        .unwrap_or(0)
}

fn check_record(
    ability: &str,
    difficulty: i32,
    result: &oink_rulebook::CheckResult,
) -> CheckRecord {
    CheckRecord::from_active(ability.to_string(), difficulty, result)
}

fn check_error(error: oink_rulebook::CheckError) -> EngineError {
    EngineError::Story(error.to_string())
}

/// Resolve one player action and the enemy answer. The caller reads the
/// fight state again afterwards: the fight may have ended. A rejected
/// action, for example a spell the balance cannot pay, leaves the fight
/// untouched: the round and its log come back, so the pick costs
/// nothing and the player tries again on the same round.
pub(crate) fn resolve_action(
    rulebook: &Rc<Rulebook>,
    state: &mut RuleState,
    action: CombatAction,
    arg: Option<&str>,
) -> Result<(), EngineError> {
    let Some(fight) = state.combat.as_ref() else {
        return Err(EngineError::Story("no combat is running".to_string()));
    };
    let (round, log) = (fight.round, fight.log.clone());
    if let Err(error) = resolve_round(rulebook, state, action, arg) {
        // The rejected pick had advanced the round and cleared the log
        // before its validation failed; both come back.
        if let Some(fight) = state.combat.as_mut() {
            fight.round = round;
            fight.log = log;
        }
        return Err(error);
    }
    Ok(())
}

/// Resolve one round: the player action, then the enemy answer. The
/// round advances here; the caller rolls it back when the action fails
/// its validation.
fn resolve_round(
    rulebook: &Rc<Rulebook>,
    state: &mut RuleState,
    action: CombatAction,
    arg: Option<&str>,
) -> Result<(), EngineError> {
    let enemy_id = {
        let fight = fight_of(state)?;
        fight.round = fight.round.saturating_add(1);
        fight.log.clear();
        fight.enemy_id.clone()
    };
    let enemy = rulebook
        .enemies
        .get(&enemy_id)
        .cloned()
        .ok_or_else(|| EngineError::Story(format!("unknown enemy `{enemy_id}`")))?;
    let hp_resource = hp_resource(rulebook)?;
    let damage_per_degree = rulebook.combat.damage_per_degree;

    match action {
        CombatAction::Attack => {
            let ability = attack_ability(rulebook)?;
            let checks = Checks::new(rulebook, &state.character);
            let result = checks
                .active(
                    state.dice.as_mut(),
                    &CheckRequest::new(&ability, enemy.defense),
                )
                .map_err(check_error)?;
            state
                .checks
                .push(check_record(&ability, enemy.defense, &result));
            let weapon = weapon_damage(rulebook, &state.character);
            if result.outcome.is_success() {
                let degrees = result.degrees.max(0);
                let damage = weapon.saturating_add(degrees.saturating_mul(damage_per_degree));
                wound_enemy(state, damage, &enemy.name);
            } else {
                log(state, format!("You miss the {}.", enemy.name));
            }
            state.last_check = Some(result);
        }
        CombatAction::UseItem => {
            use_item(state, rulebook, arg)?;
        }
        CombatAction::Special => {
            cast_spell(state, rulebook, arg, &enemy)?;
        }
        CombatAction::Flee => {
            let flee = rulebook
                .combat
                .flee
                .clone()
                .ok_or_else(|| EngineError::Story("combat has no flee rule".to_string()))?;
            let difficulty = resolve_difficulty(rulebook, &flee.difficulty)?;
            let checks = Checks::new(rulebook, &state.character);
            let result = checks
                .active(
                    state.dice.as_mut(),
                    &CheckRequest::new(&flee.ability, difficulty),
                )
                .map_err(check_error)?;
            state
                .checks
                .push(check_record(&flee.ability, difficulty, &result));
            if result.outcome.is_success() {
                log(state, "You slip away.".to_string());
                state.last_check = Some(result);
                finish(state, "fled");
                return Ok(());
            }
            log(state, "You cannot get away.".to_string());
            state.last_check = Some(result);
        }
        CombatAction::Bribe => {
            let bribe = enemy.actions.bribe.clone().ok_or_else(|| {
                EngineError::Story(format!("enemy `{enemy_id}` cannot be bribed"))
            })?;
            let difficulty = resolve_difficulty(rulebook, &bribe.difficulty)?;
            let checks = Checks::new(rulebook, &state.character);
            let result = checks
                .active(
                    state.dice.as_mut(),
                    &CheckRequest::new(&bribe.ability, difficulty),
                )
                .map_err(check_error)?;
            state
                .checks
                .push(check_record(&bribe.ability, difficulty, &result));
            if result.outcome.is_success() {
                log(state, format!("The {} takes your coin.", enemy.name));
                state.last_check = Some(result);
                finish(state, "bribed");
                return Ok(());
            }
            log(state, format!("The {} waves you off.", enemy.name));
            state.last_check = Some(result);
        }
    }

    // The enemy answers a player action that left it standing.
    let alive = fight_of(state)?.hp > 0;
    if alive {
        enemy_attack(state, rulebook, &enemy, hp_resource, damage_per_degree)?;
    }
    if fight_of(state)?.hp <= 0 {
        finish(state, "won");
        return Ok(());
    }
    let player_hp = state.character.resource(hp_resource).unwrap_or(0);
    if player_hp <= 0 {
        finish(state, "lost");
    }
    Ok(())
}

fn fight_of(state: &mut RuleState) -> Result<&mut Fight, EngineError> {
    state
        .combat
        .as_mut()
        .ok_or_else(|| EngineError::Story("no combat is running".to_string()))
}

fn hp_resource(rulebook: &Rulebook) -> Result<&str, EngineError> {
    rulebook
        .combat
        .hp_resource
        .as_deref()
        .ok_or_else(|| EngineError::Story("combat has no hp_resource".to_string()))
}

fn attack_ability(rulebook: &Rulebook) -> Result<String, EngineError> {
    rulebook
        .combat
        .attack_ability
        .clone()
        .ok_or_else(|| EngineError::Story("combat has no attack_ability".to_string()))
}

fn resolve_difficulty(rulebook: &Rulebook, difficulty: &DifficultyRef) -> Result<i32, EngineError> {
    difficulty
        .resolve(rulebook)
        .ok_or_else(|| EngineError::Story(format!("unknown difficulty `{difficulty:?}`")))
}

fn log(state: &mut RuleState, line: String) {
    if let Some(fight) = state.combat.as_mut() {
        fight.log.push(line);
    }
}

fn wound_enemy(state: &mut RuleState, damage: i32, enemy_name: &str) {
    if damage <= 0 {
        log(state, format!("You hit the {enemy_name} for no damage."));
        return;
    }
    let Some(fight) = state.combat.as_mut() else {
        return;
    };
    fight.hp = (fight.hp - damage).max(0);
    log(state, format!("You hit the {enemy_name} for {damage}."));
}

/// The enemy turn: one attack check against the player defense.
fn enemy_attack(
    state: &mut RuleState,
    rulebook: &Rc<Rulebook>,
    enemy: &Enemy,
    hp_resource: &str,
    damage_per_degree: i32,
) -> Result<(), EngineError> {
    let defense = rulebook
        .combat
        .player_defense
        .ok_or_else(|| EngineError::Story("combat has no player_defense".to_string()))?;
    let mut sheet = Character::from_enemy(rulebook, enemy);
    apply_enemy_conditions(state, rulebook, &mut sheet);
    let checks = Checks::new(rulebook, &sheet);
    let result = checks
        .active(
            state.dice.as_mut(),
            &CheckRequest::new(&enemy.attack.ability, defense),
        )
        .map_err(check_error)?;
    state
        .checks
        .push(check_record(&enemy.attack.ability, defense, &result));
    if result.outcome.is_success() {
        let degrees = result.degrees.max(0);
        let damage = enemy
            .damage
            .saturating_add(degrees.saturating_mul(damage_per_degree));
        let changes = state
            .character
            .damage_resource(rulebook, hp_resource, damage);
        state.changes.extend(changes);
        log(state, format!("The {} hits you for {damage}.", enemy.name));
        for condition in &enemy.on_hit {
            let changes = state.character.add_condition(rulebook, condition);
            state.changes.extend(changes);
        }
    } else {
        log(state, format!("The {} misses you.", enemy.name));
    }
    state.last_check = Some(result);
    Ok(())
}

/// The conditions the fight applied to the enemy sheet, from spell
/// effects. The sheet is rebuilt for every check, so the fight carries
/// them.
fn apply_enemy_conditions(state: &RuleState, rulebook: &Rc<Rulebook>, sheet: &mut Character) {
    let Some(fight) = state.combat.as_ref() else {
        return;
    };
    for condition in fight.enemy_conditions.clone() {
        sheet.add_condition(rulebook, &condition);
    }
}

fn use_item(
    state: &mut RuleState,
    rulebook: &Rc<Rulebook>,
    arg: Option<&str>,
) -> Result<(), EngineError> {
    let id =
        arg.ok_or_else(|| EngineError::Story("combat_use_item expects an item id".to_string()))?;
    let item = rulebook
        .items
        .get(id)
        .cloned()
        .ok_or_else(|| EngineError::Story(format!("unknown item `{id}`")))?;
    // Only consumables are usable in combat, matching the story-level
    // `use_item()`: effects on a non-consumable would apply every round.
    if !item.consumable {
        return Err(EngineError::Story(format!("item `{id}` is not consumable")));
    }
    if !state.character.has_item(id) {
        return Err(EngineError::Story(format!(
            "item `{id}` is not in the inventory"
        )));
    }
    for (resource, amount) in &item.effects.resources {
        let changes = if *amount >= 0 {
            state
                .character
                .restore_resource(rulebook, resource, *amount)
        } else {
            state.character.spend_resource(rulebook, resource, -*amount)
        };
        state.changes.extend(changes);
    }
    // Both condition lists apply: the legacy `applies_conditions` and
    // the `conditions` of the effects block.
    for condition in item
        .applies_conditions
        .iter()
        .chain(item.effects.conditions.iter())
    {
        let changes = state.character.add_condition(rulebook, condition);
        state.changes.extend(changes);
    }
    let changes = state.character.consume_item(id, 1);
    state.changes.extend(changes);
    log(state, format!("You use the {}.", item.name));
    Ok(())
}

fn cast_spell(
    state: &mut RuleState,
    rulebook: &Rc<Rulebook>,
    arg: Option<&str>,
    enemy: &Enemy,
) -> Result<(), EngineError> {
    let id =
        arg.ok_or_else(|| EngineError::Story("combat_cast_spell expects a spell id".to_string()))?;
    let spell = rulebook
        .spells
        .get(id)
        .cloned()
        .ok_or_else(|| EngineError::Story(format!("unknown spell `{id}`")))?;
    let result =
        oink_rulebook::spell::cast(rulebook, &mut state.character, id, state.dice.as_mut())
            .map_err(|error| EngineError::Story(error.to_string()))?;
    let damage_per_degree = rulebook.combat.damage_per_degree;
    let difficulty = result.check.target;
    state
        .checks
        .push(check_record(&spell.ability, difficulty, &result.check));
    state.last_check = Some(result.check.clone());
    state.changes.extend(result.changes);
    if result.outcome.is_success() {
        // The spell lands with its whole payload. The resource amounts
        // touch the caster: positive amounts restore, negative ones
        // spend.
        for (resource, amount) in &spell.effects.resources {
            let changes = if *amount >= 0 {
                state
                    .character
                    .restore_resource(rulebook, resource, *amount)
            } else {
                state.character.spend_resource(rulebook, resource, -*amount)
            };
            state.changes.extend(changes);
        }
        let degrees = result.check.degrees.max(0);
        let damage = spell
            .effects
            .damage
            .saturating_add(degrees.saturating_mul(damage_per_degree));
        if damage > 0 {
            let Some(fight) = state.combat.as_mut() else {
                return Ok(());
            };
            fight.hp = (fight.hp - damage).max(0);
            log(
                state,
                format!("The {} hits the {} for {damage}.", spell.name, enemy.name),
            );
        } else {
            log(
                state,
                format!("The {} hits the {}.", spell.name, enemy.name),
            );
        }
        if let Some(fight) = state.combat.as_mut() {
            fight
                .enemy_conditions
                .extend(spell.effects.conditions.clone());
        }
    } else {
        // A fizzled cast delivers no effects; the cost alone was paid.
        log(state, format!("The {} fizzles.", spell.name));
    }
    Ok(())
}

/// End the fight with one outcome. The engine moves the fight to the
/// last-fight slot and shows its last round once before the story
/// resumes.
fn finish(state: &mut RuleState, outcome: &str) {
    let Some(mut fight) = state.combat.take() else {
        return;
    };
    fight.outcome = Some(outcome.to_string());
    state.last_fight = Some(fight);
    state.fight_over = true;
}

/// One ended fight, for the outcome queries.
pub(crate) fn outcome_of(state: &RuleState) -> String {
    state
        .last_fight
        .as_ref()
        .and_then(|fight| fight.outcome.clone())
        .unwrap_or_default()
}

/// The enemy hit points of the running or the last fight.
pub(crate) fn enemy_hp_of(state: &RuleState) -> i32 {
    if let Some(fight) = state.combat.as_ref() {
        return fight.hp;
    }
    state.last_fight.as_ref().map(|fight| fight.hp).unwrap_or(0)
}
