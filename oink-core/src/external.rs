//! External functions bound into every story.

use crate::engine::{CheckRecord, EngineError, Shared};
use crate::extension::Running;
use bladeink::story::external_functions::{ExternalFunctionError, ExternalFunctionResult};
use bladeink::story::Story;
use bladeink::value_type::ValueType;
use oink_rulebook::{CheckRequest, Checks, CreationPointKind};
use std::rc::Rc;

pub(crate) fn bind_external_functions(
    story: &mut Story,
    state: &Shared,
) -> Result<(), EngineError> {
    {
        let state = Rc::clone(state);
        bind(story, "roll_check", false, move |_name, args| {
            if args.len() != 4 && args.len() != 5 {
                return Err(external_error("roll_check expects 4 or 5 arguments"));
            }
            // Type-check the fixed args here so a wrong pool type also fails
            // with a clear message instead of a default value.
            for (index, expected) in ['s', 'i', 's', 'i', 's']
                .iter()
                .enumerate()
                .take(args.len())
            {
                let valid = matches!(
                    (expected, &args[index]),
                    ('s', ValueType::String(_)) | ('i', ValueType::Int(_))
                );
                if !valid {
                    let kind = if *expected == 's' {
                        "string"
                    } else {
                        "integer"
                    };
                    return Err(external_error(format!(
                        "roll_check argument {} must be {kind}",
                        index + 1
                    )));
                }
            }
            let ability = arg_string(args, 0);
            let tags = parse_tags(&arg_string(args, 2));
            let tag_refs: Vec<&str> = tags.iter().map(String::as_str).collect();
            let pool_owned = if args.len() == 5 {
                Some(arg_string(args, 4))
            } else {
                None
            };
            let request = CheckRequest {
                ability: ability.as_str(),
                difficulty: arg_int(args, 1),
                tags: &tag_refs,
                modifier: arg_int(args, 3),
                pool: pool_owned.as_deref(),
            };
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            let checks =
                Checks::new(&state.rulebook, &state.character).with_hooks(state.extensions.hooks());
            let result = checks
                .active(state.dice.as_mut(), &request)
                .map_err(external_error)?;
            let outcome = result.outcome.as_str().to_string();
            let record =
                CheckRecord::from_active(request.ability.to_string(), request.difficulty, &result);
            state.checks.push(record);
            state.last_check = Some(result);
            string_result(&outcome)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "passive_check", false, move |_name, args| {
            let owned = request_from_args(args, true);
            let tag_refs: Vec<&str> = owned.tags.iter().map(String::as_str).collect();
            let request = CheckRequest {
                ability: &owned.ability,
                difficulty: owned.difficulty,
                tags: &tag_refs,
                modifier: owned.modifier,
                pool: None,
            };
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            let checks =
                Checks::new(&state.rulebook, &state.character).with_hooks(state.extensions.hooks());
            let result = checks.passive(&request).map_err(external_error)?;
            let pool = state.rulebook.dice.default.clone();
            state.checks.push(CheckRecord {
                ability: request.ability.to_string(),
                difficulty: request.difficulty,
                outcome: if result.passed {
                    "pass".to_string()
                } else {
                    "fail".to_string()
                },
                pool,
                score: result.value,
                target: request.difficulty,
                margin: result.value.saturating_sub(request.difficulty),
                degrees: 0,
                dice: None,
                breakdown: result.breakdown,
            });
            int_result(i32::from(result.passed))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "passive_value", true, move |_name, args| {
            let owned = request_from_args(args, false);
            let tag_refs: Vec<&str> = owned.tags.iter().map(String::as_str).collect();
            let request = CheckRequest {
                ability: &owned.ability,
                difficulty: owned.difficulty,
                tags: &tag_refs,
                modifier: owned.modifier,
                pool: None,
            };
            let guard = state.borrow();
            let checks =
                Checks::new(&guard.rulebook, &guard.character).with_hooks(guard.extensions.hooks());
            let result = checks.passive(&request).map_err(external_error)?;
            int_result(result.value)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "check_breakdown", true, move |_name, args| {
            let owned = request_from_args(args, false);
            let tag_refs: Vec<&str> = owned.tags.iter().map(String::as_str).collect();
            let request = CheckRequest {
                ability: &owned.ability,
                difficulty: owned.difficulty,
                tags: &tag_refs,
                modifier: owned.modifier,
                pool: None,
            };
            let guard = state.borrow();
            let checks =
                Checks::new(&guard.rulebook, &guard.character).with_hooks(guard.extensions.hooks());
            let breakdown = checks
                .breakdown(request.ability, request.tags, request.modifier)
                .map_err(external_error)?;
            string_result(&breakdown.to_string())
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "check_roll", true, move |_name, _args| {
            let guard = state.borrow();
            let last = guard
                .last_check
                .as_ref()
                .ok_or_else(|| external_error("no active check yet"))?;
            int_result(last.roll.total)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "check_score", true, move |_name, _args| {
            let guard = state.borrow();
            let last = guard
                .last_check
                .as_ref()
                .ok_or_else(|| external_error("no active check yet"))?;
            int_result(last.score)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "check_target", true, move |_name, _args| {
            let guard = state.borrow();
            let last = guard
                .last_check
                .as_ref()
                .ok_or_else(|| external_error("no active check yet"))?;
            int_result(last.target)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "check_margin", true, move |_name, _args| {
            let guard = state.borrow();
            let last = guard
                .last_check
                .as_ref()
                .ok_or_else(|| external_error("no active check yet"))?;
            int_result(last.margin)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "check_degrees", true, move |_name, _args| {
            let guard = state.borrow();
            let last = guard
                .last_check
                .as_ref()
                .ok_or_else(|| external_error("no active check yet"))?;
            int_result(last.degrees)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "check_die", true, move |_name, args| {
            let guard = state.borrow();
            let last = guard
                .last_check
                .as_ref()
                .ok_or_else(|| external_error("no active check yet"))?;
            let index = arg_int(args, 0);
            if index < 0 {
                return Err(external_error(format!(
                    "check_die index {index} is out of range"
                )));
            }
            let face = last.roll.dice.get(index as usize).copied().ok_or_else(|| {
                external_error(format!("check_die index {index} is out of range"))
            })?;
            int_result(i32::from(face))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "end_scene", false, move |_name, _args| {
            let mut guard = state.borrow_mut();
            let changes = guard.character.on_scene_end();
            guard.changes.extend(changes);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "difficulty", true, move |_name, args| {
            let name = arg_string(args, 0);
            let guard = state.borrow();
            let value = guard
                .rulebook
                .difficulties
                .get(&name)
                .copied()
                .ok_or_else(|| external_error(format!("unknown difficulty `{name}`")))?;
            int_result(value)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "enter_environment", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            ensure(
                state.rulebook.environments.contains_key(&id),
                format!("unknown environment `{id}`"),
            )?;
            let changes = state.character.enter_environment(&state.rulebook, &id);
            state.changes.extend(changes);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "clear_environment", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            let changes = state.character.clear_environment(&id);
            state.changes.extend(changes);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "has_item", true, move |_name, args| {
            let guard = state.borrow();
            bool_result(guard.character.has_item(&arg_string(args, 0)))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "add_item", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            ensure(
                state.rulebook.items.contains_key(&id),
                format!("unknown item `{id}`"),
            )?;
            ensure(
                state.character.meets_prerequisite(&state.rulebook, &id),
                format!("missing prerequisites for `{id}`"),
            )?;
            let changes = state.character.add_item(&state.rulebook, &id);
            state.changes.extend(changes);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "remove_item", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            let changes = state.character.remove_item(&id);
            state.changes.extend(changes);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "use_item", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            let item = state
                .rulebook
                .items
                .get(&id)
                .ok_or_else(|| external_error(format!("unknown item `{id}`")))?
                .clone();
            let consumable = item.consumable;
            let effects = item.effects.clone();
            // Both condition lists apply: the legacy `applies_conditions`
            // and the `conditions` of the effects block.
            let mut conditions = item.applies_conditions.clone();
            conditions.extend(effects.conditions.iter().cloned());
            let mut used = false;
            if consumable && state.character.has_item(&id) {
                for (resource, amount) in &effects.resources {
                    let changes = if *amount >= 0 {
                        state
                            .character
                            .restore_resource(&state.rulebook, resource, *amount)
                    } else {
                        state
                            .character
                            .spend_resource(&state.rulebook, resource, -*amount)
                    };
                    state.changes.extend(changes);
                }
                for condition in conditions {
                    let changes = state.character.add_condition(&state.rulebook, &condition);
                    state.changes.extend(changes);
                }
                let changes = state.character.consume_item(&id, 1);
                state.changes.extend(changes);
                used = true;
            }
            bool_result(used)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "mark_spot", false, move |_name, args| {
            let id = arg_string(args, 0);
            state.borrow_mut().map_marks.marked.insert(id);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "unmark_spot", false, move |_name, args| {
            let id = arg_string(args, 0);
            state.borrow_mut().map_marks.marked.remove(&id);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "has_perk", true, move |_name, args| {
            let guard = state.borrow();
            bool_result(guard.character.has_perk(&arg_string(args, 0)))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "add_perk", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            ensure(
                state.rulebook.perks.contains_key(&id),
                format!("unknown perk `{id}`"),
            )?;
            ensure(
                state.character.meets_prerequisite(&state.rulebook, &id),
                format!("missing prerequisites for `{id}`"),
            )?;
            let changes = state.character.add_perk(&state.rulebook, &id);
            state.changes.extend(changes);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "remove_perk", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            let changes = state.character.remove_perk(&id);
            state.changes.extend(changes);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "has_condition", true, move |_name, args| {
            let guard = state.borrow();
            bool_result(guard.character.has_condition(&arg_string(args, 0)))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "add_condition", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            ensure(
                state.rulebook.conditions.contains_key(&id),
                format!("unknown condition `{id}`"),
            )?;
            let changes = state.character.add_condition(&state.rulebook, &id);
            state.changes.extend(changes);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "remove_condition", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            let changes = state.character.remove_condition(&id);
            state.changes.extend(changes);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "points_available", true, move |_name, args| {
            let kind = parse_creation_kind(&arg_string(args, 0))?;
            let guard = state.borrow();
            int_result(
                i32::try_from(guard.character.points_available(&guard.rulebook, kind))
                    .unwrap_or(i32::MAX),
            )
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "spend_point", false, move |_name, args| {
            let kind = parse_creation_kind(&arg_string(args, 0))?;
            let id = arg_string(args, 1);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            bool_result(state.character.spend_point(&state.rulebook, kind, &id))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "apply_preset", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            bool_result(state.character.apply_preset(&state.rulebook, &id))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "set_characteristic", false, move |_name, args| {
            let id = arg_string(args, 0);
            let value = arg_int(args, 1);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            bool_result(
                state
                    .character
                    .set_characteristic(&state.rulebook, &id, value),
            )
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "set_ability", false, move |_name, args| {
            let id = arg_string(args, 0);
            let level = arg_int(args, 1);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            bool_result(state.character.set_ability(&state.rulebook, &id, level))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "reset_character", false, move |_name, _args| {
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            state.character.reset_character(&state.rulebook);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "xp", true, move |_name, _args| {
            let guard = state.borrow();
            int_result(i32::try_from(guard.character.xp()).unwrap_or(i32::MAX))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "add_xp", false, move |_name, args| {
            let amount = arg_int(args, 0);
            ensure(amount >= 0, "xp amount must be nonnegative".to_string())?;
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            state.character.add_xp(amount as u32);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "level", true, move |_name, _args| {
            let guard = state.borrow();
            int_result(i32::try_from(guard.character.level()).unwrap_or(i32::MAX))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "level_up_ready", true, move |_name, _args| {
            let guard = state.borrow();
            bool_result(guard.character.level_up_ready(&guard.rulebook))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "level_up", false, move |_name, _args| {
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            bool_result(state.character.level_up(&state.rulebook))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "has_tag", true, move |_name, args| {
            let tag = arg_string(args, 0);
            let guard = state.borrow();
            bool_result(guard.character.has_tag(&guard.rulebook, &tag))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "ability_level", true, move |_name, args| {
            let guard = state.borrow();
            int_result(guard.character.ability_level(&arg_string(args, 0)))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "characteristic", true, move |_name, args| {
            let id = arg_string(args, 0);
            let guard = state.borrow();
            let value = guard
                .character
                .characteristic(&id)
                .ok_or_else(|| external_error(format!("unknown characteristic `{id}`")))?;
            int_result(value)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "characteristic_bonus", true, move |_name, args| {
            let id = arg_string(args, 0);
            let guard = state.borrow();
            let value = guard.character.characteristic(&id).unwrap_or(0);
            let bonus = guard
                .rulebook
                .characteristics
                .get(&id)
                .map(|definition| definition.bonus_for(value))
                .ok_or_else(|| external_error(format!("unknown characteristic `{id}`")))?;
            int_result(bonus)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "resource", true, move |_name, args| {
            let id = arg_string(args, 0);
            let guard = state.borrow();
            let value = guard
                .character
                .resource(&id)
                .ok_or_else(|| external_error(format!("unknown resource `{id}`")))?;
            int_result(value)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "resource_max", true, move |_name, args| {
            let id = arg_string(args, 0);
            let guard = state.borrow();
            let value = guard
                .character
                .resource_max(&guard.rulebook, &id)
                .ok_or_else(|| external_error(format!("unknown resource `{id}`")))?;
            int_result(value)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "spend_resource", false, move |_name, args| {
            let id = arg_string(args, 0);
            let amount = arg_int(args, 1);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            ensure(
                state.rulebook.resources.contains_key(&id),
                format!("unknown resource `{id}`"),
            )?;
            ensure(
                amount >= 0,
                "resource amount must be nonnegative".to_string(),
            )?;
            let paid = state
                .character
                .can_spend_resource(&state.rulebook, &id, amount);
            let changes = state.character.spend_resource(&state.rulebook, &id, amount);
            state.changes.extend(changes);
            bool_result(paid)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "restore_resource", false, move |_name, args| {
            let id = arg_string(args, 0);
            let amount = arg_int(args, 1);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            ensure(
                state.rulebook.resources.contains_key(&id),
                format!("unknown resource `{id}`"),
            )?;
            ensure(
                amount >= 0,
                "resource amount must be nonnegative".to_string(),
            )?;
            let changes = state
                .character
                .restore_resource(&state.rulebook, &id, amount);
            let changed = !changes.is_empty();
            state.changes.extend(changes);
            bool_result(changed)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "cast_spell", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            let result = oink_rulebook::spell::cast_with_hooks(
                &state.rulebook,
                &mut state.character,
                &id,
                state.dice.as_mut(),
                state.extensions.hooks(),
            )
            .map_err(external_error)?;
            let spell = &state.rulebook.spells[&id];
            let difficulty = spell
                .check
                .difficulty
                .resolve(&state.rulebook)
                .expect("cast validated difficulty");
            let record = CheckRecord::from_active(spell.ability.clone(), difficulty, &result.check);
            state.checks.push(record);
            state.last_check = Some(result.check.clone());
            state.changes.extend(result.changes);
            string_result(result.outcome.as_str())
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "add_combat_trigger", false, move |_name, args| {
            let name = arg_string(args, 0);
            let kind = arg_string(args, 1);
            let threshold = arg_int(args, 2);
            let continue_only = arg_int(args, 3) != 0;
            let mut guard = state.borrow_mut();
            crate::combat::register_trigger(&mut guard, &name, &kind, threshold, continue_only)
                .map_err(external_error)?;
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "start_combat", false, move |_name, args| {
            let id = arg_string(args, 0);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            if state.combat.is_some() {
                return Err(external_error("a combat is already running"));
            }
            if state.running.is_some() {
                return Err(external_error("an extension is already running"));
            }
            let mut fight =
                crate::combat::Fight::new(&state.rulebook, &id).map_err(external_error)?;
            // The fight takes the triggers registered since the last one,
            // and the hp it starts from, so the damage kind counts from
            // the first round.
            let hp_resource = state
                .rulebook
                .combat
                .hp_resource
                .as_deref()
                .ok_or_else(|| external_error("combat has no hp_resource"))?;
            fight.player_hp_start = state.character.resource(hp_resource).unwrap_or(0);
            fight.triggers = std::mem::take(&mut state.pending_triggers);
            // Ink gathers the choices of the fight knot right after this
            // call, so the name of an earlier interrupt must not reach
            // them: it belongs to the fight that just ended.
            if let Some(last) = state.last_fight.as_mut() {
                last.fired = None;
            }
            state.combat = Some(fight);
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "start_extension", false, move |_name, args| {
            let id = arg_string(args, 0);
            let argument = arg_string(args, 1);
            let mut guard = state.borrow_mut();
            let state = &mut *guard;
            if state.combat.is_some() || state.running.is_some() {
                return Err(external_error(
                    "a combat or an extension is already running",
                ));
            }
            state
                .extensions
                .start(&id, &argument, &state.character, &mut state.dice)
                .map_err(external_error)?;
            state.extension_outcome.clear();
            state.running = Some(Running {
                id,
                text: Vec::new(),
            });
            void_result()
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "extension_outcome", true, move |_name, _args| {
            string_result(&state.borrow().extension_outcome)
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "combat_outcome", true, move |_name, args| {
            let guard = state.borrow();
            if !args.is_empty() {
                return Err(external_error("combat_outcome expects no arguments"));
            }
            string_result(&crate::combat::outcome_of(&guard))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "combat_trigger", true, move |_name, args| {
            let guard = state.borrow();
            if !args.is_empty() {
                return Err(external_error("combat_trigger expects no arguments"));
            }
            string_result(&crate::combat::trigger_of(&guard))
        })?;
    }

    {
        let state = Rc::clone(state);
        bind(story, "enemy_hp", true, move |_name, args| {
            let guard = state.borrow();
            if !args.is_empty() {
                return Err(external_error("enemy_hp expects no arguments"));
            }
            int_result(crate::combat::enemy_hp_of(&guard))
        })?;
    }

    Ok(())
}

fn bind<F>(
    story: &mut Story,
    name: &str,
    lookahead_safe: bool,
    mut function: F,
) -> Result<(), EngineError>
where
    F: FnMut(&str, &[ValueType]) -> ExternalFunctionResult + 'static,
{
    story
        .bind_external_function(
            name,
            move |name, args| {
                if name == "roll_check" {
                    if args.len() != 4 && args.len() != 5 {
                        return Err(external_error(
                            "roll_check expects 4 or 5 arguments".to_string(),
                        ));
                    }
                    let expected = ['s', 'i', 's', 'i', 's'];
                    for (index, argument) in args.iter().enumerate() {
                        let want = expected[index];
                        let valid = matches!(
                            (want, argument),
                            ('s', ValueType::String(_)) | ('i', ValueType::Int(_))
                        );
                        if !valid {
                            let kind = if want == 's' { "string" } else { "integer" };
                            return Err(external_error(format!(
                                "{name} argument {} must be {kind}",
                                index + 1
                            )));
                        }
                    }
                    return function(name, args);
                }
                let signature = match name {
                    "passive_check" => "sisi",
                    "passive_value" | "check_breakdown" => "ssi",
                    "spend_resource" | "restore_resource" => "si",
                    "spend_point" | "start_extension" => "ss",
                    "set_characteristic" | "set_ability" => "si",
                    "add_combat_trigger" => "ssii",
                    "check_die" | "add_xp" => "i",
                    "end_scene" | "check_roll" | "check_score" | "check_target"
                    | "check_margin" | "check_degrees" | "reset_character" | "xp" | "level"
                    | "level_up_ready" | "level_up" | "combat_outcome" | "combat_trigger"
                    | "enemy_hp" | "extension_outcome" => "",
                    _ => "s",
                };
                if args.len() != signature.len() {
                    return Err(external_error(format!(
                        "{name} expects {} arguments",
                        signature.len()
                    )));
                }
                for (index, (argument, expected)) in args.iter().zip(signature.chars()).enumerate()
                {
                    let valid = matches!(
                        (expected, argument),
                        ('s', ValueType::String(_)) | ('i', ValueType::Int(_))
                    );
                    if !valid {
                        let kind = if expected == 's' { "string" } else { "integer" };
                        return Err(external_error(format!(
                            "{name} argument {} must be {kind}",
                            index + 1
                        )));
                    }
                }
                function(name, args)
            },
            lookahead_safe,
        )
        .map_err(EngineError::from)
}

fn request_from_args(args: &[ValueType], has_difficulty: bool) -> OwnedRequest {
    let ability = arg_string(args, 0);
    let difficulty = if has_difficulty { arg_int(args, 1) } else { 0 };
    let tags_index = if has_difficulty { 2 } else { 1 };
    let tags = parse_tags(&arg_string(args, tags_index));
    let modifier = arg_int(args, tags_index + 1);
    OwnedRequest {
        ability,
        difficulty,
        tags,
        modifier,
    }
}

/// Owns its strings so a `CheckRequest` can borrow from it.
struct OwnedRequest {
    ability: String,
    difficulty: i32,
    tags: Vec<String>,
    modifier: i32,
}

fn external_error(error: impl std::fmt::Display) -> ExternalFunctionError {
    ExternalFunctionError::new(error.to_string())
}

fn parse_creation_kind(value: &str) -> Result<CreationPointKind, ExternalFunctionError> {
    CreationPointKind::parse(value)
        .ok_or_else(|| external_error(format!("unknown point kind `{value}`")))
}

fn ensure(condition: bool, message: String) -> ExternalFunctionResult {
    if condition {
        void_result()
    } else {
        Err(external_error(message))
    }
}

fn arg_string(args: &[ValueType], index: usize) -> String {
    match args.get(index) {
        Some(ValueType::String(value)) => value.string.clone(),
        Some(ValueType::Int(value)) => value.to_string(),
        _ => String::new(),
    }
}

fn arg_int(args: &[ValueType], index: usize) -> i32 {
    match args.get(index) {
        Some(ValueType::Int(value)) => *value,
        _ => 0,
    }
}

fn parse_tags(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_string)
        .collect()
}

fn int_result(value: i32) -> ExternalFunctionResult {
    Ok(Some(ValueType::new(value)))
}

fn bool_result(value: bool) -> ExternalFunctionResult {
    Ok(Some(ValueType::new(value)))
}

fn string_result(value: &str) -> ExternalFunctionResult {
    Ok(Some(ValueType::from(value)))
}

fn void_result() -> ExternalFunctionResult {
    Ok(None)
}
