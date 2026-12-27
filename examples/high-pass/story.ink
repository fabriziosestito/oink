// Mountain pass: body-or-mind creation, a gear check, then trials,
// a heroic climb, a spell, a level-up milestone and a verdict.
// The optional waybill scene shows story flags and counters in choices.
// The reader feedback comes from the notices; the scenes tagged
// `# dice: overlay` open the dice overlay after a check.
// Note: multi-branch "- condition:" blocks do not work with bladeink,
// so outcomes use nested conditionals.

EXTERNAL roll_check(ability, difficulty, tags, modifier, dice)
EXTERNAL passive_check(ability, dc, tags, modifier)
EXTERNAL check_roll()
EXTERNAL points_available(kind)
EXTERNAL spend_point(kind, id)
EXTERNAL apply_preset(id)
EXTERNAL characteristic(id)
EXTERNAL ability_level(id)
EXTERNAL add_perk(id)
EXTERNAL has_item(id)
EXTERNAL add_item(id)
EXTERNAL use_item(id)
EXTERNAL has_condition(id)
EXTERNAL enter_environment(id)
EXTERNAL clear_environment(id)
EXTERNAL end_scene()
EXTERNAL resource(id)
EXTERNAL resource_max(id)
EXTERNAL level()
EXTERNAL xp()
EXTERNAL add_xp(amount)
EXTERNAL level_up_ready()
EXTERNAL level_up()
EXTERNAL cast_spell(id)
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
EXTERNAL enemy_hp()
EXTERNAL mark_spot(id)
EXTERNAL unmark_spot(id)

VAR outcome = ""
VAR ready = false
VAR warned = false
VAR notes = 0

Snow on the high pass. A courier run, alone.
+ [Take the veteran preset]
    ~ apply_preset("veteran")
    No questions asked. -> sheet
+ [Train yourself]
    -> spend

=== spend ===
Body or mind? Points: {points_available("characteristic")}.
{ points_available("characteristic") > 0:
    * [Build Physique]
        ~ spend_point("characteristic", "physique")
        -> spend
    * [Sharpen Intellect]
        ~ spend_point("characteristic", "intellect")
        -> spend
    * [Sharpen Psyche]
        ~ spend_point("characteristic", "psyche")
        -> spend
- else:
    -> spend_ability
}

=== spend_ability ===
Hands to train? Skill points: {points_available("ability")}.
{ points_available("ability") > 0:
    * [Drill Logic]
        ~ spend_point("ability", "logic")
        -> spend_ability
    * [Drill Endurance]
        ~ spend_point("ability", "endurance")
        -> spend_ability
- else:
    -> spend_perk
}

=== spend_perk ===
One talent to claim.
{ points_available("perk") > 0:
    * [Learn Night Vision]
        ~ spend_point("perk", "night_vision")
        -> spend_perk
- else:
    -> sheet
}

=== sheet ===
# mode: image
# image: art/pass.png
# alt: the high pass under an evening sky
~ add_item("climbing_rope")
{ not has_item("rusty_cleaver"):
    ~ add_item("rusty_cleaver")
}
You go through the pack before the climb: the cleaver is strapped to the side, the guild papers are dry, and the climbing rope is coiled on top.
+ [Shoulder the pack]
    -> pass1
+ [Read the guild waybill]
    -> waybill

=== waybill ===
{ notes == 0:
    The guild waybill holds three warnings. The first two are enough to walk the pass safely.
- else:
    { notes == 1:
        One warning is copied down. One more will do.
    - else:
        Two warnings are copied down. The waybill is ready to fold.
    }
}
+ { notes < 1 } [Read the first warning]
    ~ notes = notes + 1
    The cairn hides a climber's cache, not a grave. -> waybill
+ { notes == 1 } [Read the second warning]
    ~ notes = notes + 1
    The bridge orc takes coin or steel, never both. -> waybill
+ { notes >= 2 } [Fold the waybill and mark it read]
    ~ warned = true
    The route is clear now. -> pass1
* [Put the waybill away]
    { notes == 0:
        The warnings stay unread.
    - else:
        You put the waybill away.
    }
    -> pass1

=== pass1 ===
# map: ravine
# at: cairn
~ enter_environment("dark")
~ mark_spot("shrine")
Darkness fills the ravine. Loose stones tick above you. A warning cairn stands beside the rockfall.
{ passive_check("logic", 5, "", 0):
    The cairn looks recently disturbed, as if someone rebuilt it in a hurry.
}
* [Climb the rockfall]
    ~ outcome = roll_check("endurance", 8, "", 0, "standard")
    { outcome == "success" or outcome == "critical_success":
        The rockfall gives you just enough handholds. -> shrine
    - else:
        You scrape up the rockfall, palms burning. -> shrine
    }
* [Light a lantern first]
    ~ add_item("lantern")
    { has_item("lantern"):
        You light the lantern and push back the darkness. -> shrine
    }
* [Search the cairn]
    -> cache
+ { warned } [Take the waybill's safe path]
    The margin route winds past the rockfall. -> shrine

=== cache ===
# at: cache
A flat cairn hides a climber's cache: three rations, wrapped in oilcloth.
~ add_item("trail_ration")
~ add_item("trail_ration")
~ add_item("trail_ration")
The bread is hard, and the meat will keep. -> shrine

=== shrine ===
// No dice tag: the logic roll of this scene shows only through its prose
// outcome, and the climb roll before it stays behind the scenes.
# mode: image
# image: art/shrine.png
# alt: the wayside shrine, older than the guild
# at: shrine
~ unmark_spot("shrine")
A wayside shrine, older than the guild.
~ outcome = roll_check("logic", 8, "", 0, "standard")
{ outcome == "success" or outcome == "critical_success":
    The runes align. -> keeper
- else:
    The runes stay silent. -> keeper
}

=== keeper ===
# mode: dialog
# speaker: keeper
# mood: calm
# side: right
~ clear_environment("dark")
~ mark_spot("eyrie")
A brazier burns beside the shrine, and its light reaches the keeper's face. The shrine-keeper offers night-sight training, for sharp minds only. An orc holds the bridge to the eyrie, she adds, and it wants a toll.
+ { characteristic("intellect") >= 5 } [Accept eagle-eyes training]
    ~ add_perk("eagle_eyes")
    -> orcfight
+ [Leave an offering]
    -> orcfight

=== orcfight ===
// The fight opens the combat screen: the engine runs the rounds and the
// menu, and the story resumes when the fight ends, through the placeholder
// choice the knot ends with.
# mode: combat
# dice: overlay
An orc holds the bridge, a rusty cleaver resting on its shoulder.
~ start_combat("orc")
* [Fight]
    { combat_outcome() == "won":
        The orc drops its cleaver into the ravine and follows it. -> eyrie
    - else:
        { combat_outcome() == "lost":
            The bridge takes you. -> END
        - else:
            { combat_outcome() == "fled":
                You slip past while the orc looks away. -> eyrie
            - else:
                The orc takes your coin and waves you through. -> eyrie
            }
        }
    }
}

=== eyrie ===
// The dice tag opens the overlay for the checks of this scene: the
// heroic 1d20 climb.
# dice: overlay
# at: eyrie
~ unmark_spot("eyrie")
The storm breaks over the ridge. One rope, one chance.
~ outcome = roll_check("endurance", 12, "", 0, "heroic")
{ outcome == "critical_success":
    You dance up the ice. -> nightcamp
- else:
    { outcome == "success":
        Slow and steady. -> nightcamp
    - else:
        { outcome == "critical_failure":
            The rope sings, then holds. Barely. -> nightcamp
        - else:
            You haul yourself up, shaking. -> nightcamp
        }
    }
}

=== nightcamp ===
~ use_item("cigarette")
{ has_condition("nicotine_rush"):
    Steady hands for the spell.
}
Focus {resource("focus")}/{resource_max("focus")}, the working costs 2.
* [Cast light into the dark]
    ~ outcome = cast_spell("telekinesis")
    { outcome == "success" or outcome == "critical_success":
        A pebble lifts from the snow, drifts, and hangs in the air. -> milestone
    - else:
        A pebble jumps, then drops back into the snow. -> milestone
    }
* [Save your strength]
    -> milestone

=== milestone ===
// The tag covers the checks that roll on the way here, so the spell
// cast in the night camp opens the overlay too.
# dice: overlay
~ add_xp(150)
~ ready = level_up_ready()
{ ready:
    ~ level_up()
    Something settles into place. Level {level()}. -> levelup
- else:
    -> verdict
}

=== levelup ===
* [Keen senses: empathy +1]
    ~ spend_point("ability", "empathy")
    -> verdict
* [Move on]
    -> verdict

=== verdict ===
~ end_scene()
The guild seal waits at the pass head.
* [Ask for judgment]
    // The tag sits in the choice body, so the roll keeps the overlay
    // even though it ends the story.
    # dice: overlay
    ~ outcome = roll_check("empathy", 10, "artist", 0, "standard")
    { outcome == "success" or outcome == "critical_success":
        "The pass is open," Oka says. -> END
    - else:
        "The mountain waits," Oka says. -> END
    }
