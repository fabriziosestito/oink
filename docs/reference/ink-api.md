---
title: Ink API
sidebar_position: 4
---

# Ink API

Declare every engine function that your story calls with `EXTERNAL`.
Function names and argument counts are fixed. Renaming a display label in YAML
does not rename an external function.

String arguments must be Ink strings. Numeric arguments must be integers.
Wrong types or argument counts produce a story error instead of a default value.
All IDs below refer to the loaded rulebook.

## Story state

Story flags and counters are ordinary Ink global variables. Declare them with
`VAR` and read or write them with Ink expressions. No `EXTERNAL` function is
needed. The engine exposes the same variables from Rust and keeps them in the
save. See [Character state and scenes](state.md#story-state) and the
[Rust API](rust-api.md#story-state).

```ink
VAR spoke_with_guard = false
VAR visits = 0

~ spoke_with_guard = true
~ visits = visits + 1

{ spoke_with_guard:
    The guard remembers you.
- else:
    The guard does not know you.
}
Visits: {visits}.
-> END
```

Booleans are flags, integers are counters, and floats and strings are also
exposed to Rust. Ink lists and divert targets stay internal to Ink. Rulebook
checks cannot read Ink variables directly; the story branches on them and
passes any needed value to a check function.

## Checks

| Function | Return value | Behavior |
| --- | --- | --- |
| `roll_check(ability, difficulty, tags, modifier)` | string | Rolls the default profile, records the check, and returns `critical_failure`, `failure`, `success`, or `critical_success` |
| `roll_check(ability, difficulty, tags, modifier, dice)` | string | Rolls the named profile and records the check |
| `check_roll()` | integer | Returns the kept dice total, or the 1..100 value for d% |
| `check_score()` | integer | Returns the score. The score is the dice plus the contribution for `over`, and the dice alone for `under` |
| `check_target()` | integer | Returns the target number |
| `check_margin()` | integer | Returns the margin |
| `check_degrees()` | integer | Returns the degrees, or 0 when the profile uses `none` |
| `check_die(index)` | integer | Returns one face in roll order. For d%, index 0 is the tens die and index 1 is the units die, with faces 0..9 |
| `passive_check(ability, dc, tags, modifier)` | integer | Records the passive check and returns 1 on a pass or 0 on a failure |
| `passive_value(ability, tags, modifier)` | integer | Returns the passive value without recording a check |
| `check_breakdown(ability, tags, modifier)` | string | Returns the contribution list and subtotal without dice or the passive constant |
| `difficulty(name)` | integer | Looks up a configured difficulty |

`ability`, `tags`, `name`, and `dice` are strings. `difficulty`, `dc`, and `modifier`
are integers. `modifier` is a one-off bonus or penalty for this check.
Use 0 when there is no one-off modifier.
`tags` is a comma-separated list, or `""` for none.
`dice` names a profile from the rulebook dice section.

Unknown abilities, difficulty names, and dice profiles produce errors. Tags need not be
registered to match at runtime. See [checks](checks.md) for the calculation.
Query functions read the last active check and produce errors when no check ran
yet. `check_die` also produces an error when the index is out of range.

```ink
EXTERNAL passive_value(ability, tags, modifier)
EXTERNAL check_breakdown(ability, tags, modifier)
EXTERNAL difficulty(name)

Passive value: {passive_value("empathy", "artist", -1)}.
Contributions: {check_breakdown("empathy", "artist", -1)}.
Target: {difficulty("medium")}.
-> END
```

## Inventory

| Function | Return value | Behavior |
| --- | --- | --- |
| `has_item(id)` | boolean | Tests ownership. Returns false for an absent ID |
| `add_item(id)` | void | Adds one unit of a known item and applies its tag grants. A repeated add grows the stack |
| `remove_item(id)` | void | Removes the whole stack of an owned item. An absent ID does nothing |
| `use_item(id)` | boolean | Applies the conditions of an owned consumable and removes one unit. Returns false when nothing was used |

All arguments are strings. `add_item()` and `use_item()` reject unknown definitions.
`add_item()` also rejects gated items whose prerequisites fail.
Using a known but absent item does nothing and returns false. Using a
non-consumable does nothing and returns false.
Items stack by ID. The engine has no equipment slots.

```ink
EXTERNAL add_item(id)
EXTERNAL has_item(id)
EXTERNAL remove_item(id)

~ add_item("lantern")
{ has_item("lantern"):
    You can see the steps below.
}
~ remove_item("lantern")
-> END
```

## Perks, conditions, and tags

| Function | Return value | Behavior |
| --- | --- | --- |
| `has_perk(id)` | boolean | Tests perk ownership |
| `add_perk(id)` | void | Adds a known perk and applies its grants |
| `remove_perk(id)` | void | Removes the perk if present |
| `has_condition(id)` | boolean | Tests whether a condition is active |
| `add_condition(id)` | void | Adds a known condition with its configured duration, or resets it and emits a refresh notice |
| `remove_condition(id)` | void | Removes the condition if present |
| `has_tag(tag)` | boolean | Tests character, perk, condition, and carried-item tags |

Arguments are strings. Adding an unknown perk or condition produces an error.
Adding a perk or an item whose prerequisites fail produces an error. Casting
a gated spell whose prerequisites fail produces an error.
Queries return false for absent IDs. Removing an absent ID does nothing.
Removing a source does not remove the abilities or perks that the source granted.
There are no `add_tag()` or `remove_tag()` Ink bindings.

## Environments and scenes

| Function | Return value | Behavior |
| --- | --- | --- |
| `enter_environment(id)` | void | Activates a known environment. A repeated entry does not stack the environment |
| `clear_environment(id)` | void | Removes the environment if active |
| `end_scene()` | void | Advances timed conditions once and reports expired conditions |

Environment IDs are strings. Entering an unknown environment produces an error.
Clearing an absent ID does nothing. `end_scene()` takes no arguments.
The writer chooses the boundaries. See [scene boundaries](state.md#scene-boundaries).

```ink
EXTERNAL enter_environment(id)
EXTERNAL clear_environment(id)
EXTERNAL end_scene()

~ enter_environment("dark")
The corridor is dark.
* [Step outside]
    ~ end_scene()
    ~ clear_environment("dark")
    The daylight hurts your eyes.
    -> END
```

## Scene tags

The engine reads the scene tags from the Ink source. A line that holds only a
tag at the top of a knot configures that scene:

```ink
=== meeting ===
# mode: dialog
# speaker: guard
# side: right
The guard leans on the wall.
+ [Climb the watchtower]
    -> watchtower

=== watchtower ===
# mode: image
# image: art/watchtower.png
# alt: the watchtower over the pass
The watchtower leans over the pass.
+ [Look out]
    -> END
```

The tags configure the whole scene, not a single line. Each tag takes a value
after the colon, with optional spaces, and the key in any case. When a scene
crosses several knots, the value of the last knot wins. A tag with an empty
value does not overwrite a previous value.

| Tag | Meaning |
| --- | --- |
| `mode: <id>` | Selects the page layout. The values are `prose` (the default), `dialog`, `image`, and `combat`. |
| `speaker: <id>` | Names the character that speaks. The player resolves the ID against `ui.characters`. |
| `mood: <id>` | Selects a mood variant of the speaker: its portrait and its prose style. The player resolves the ID against the `moods` of the speaker. |
| `portrait: <id>` | Overrides the portrait of a dialog scene. Without the tag, the scene shows the portrait of the speaker. |
| `side: <left\|right>` | Places the dialog portrait column on one side of the prose. The default is `left`. |
| `map: <id>` | Sets the active map of the fixed map page. The player resolves the ID against `ui.maps`. |
| `at: <spot>` | Places the character at a spot of the active map. The spot stays until another scene sets one. The player resolves the ID against the `spots` of the map. |
| `image: <path>` | Shows the picture of an `image`-layout scene. The path is relative to the bundle directory. |
| `alt: <text>` | Names the scene picture. A player that cannot draw the picture shows the text in its place. |
| `dice: <id>` | Selects how the player shows the active checks of the scene. `overlay` draws the dice overlay and no check line. Without the tag, an active check draws no line by default. `oink run --debug` reveals the calculations. Passive checks keep their compact line in both cases. |

The four layouts differ in what they draw:

- `prose` draws the text and the choices. It is the default and draws no
  picture, even when the scene has an `image` tag.
- `dialog` draws the speaker name and a portrait column beside the prose. The
  `side` tag picks the column side. The `mood` tag picks the portrait and the
  prose style.
- `image` draws the scene picture above the prose. The prose is the
  description of the picture. The `alt` tag names the picture.
- `combat` draws both fighters, the round log, and the engine
  action menu. The knot opens the fight with `start_combat`, and the engine
  runs the rounds through its own menu. See [Combat](#combat).

The map is not a layout. The `map` tag sets the active map that the fixed map
page shows. See [UI configuration](ui.md#fixed-pages-and-modes). The `at`
tag and the [map marks](#map-marks) functions tell the map page where the
character is and which spots to mark. See [Maps](ui.md#maps) for how the map
page draws them.

The player resolves character and map IDs against the `ui.characters` and
`ui.maps` blocks of `config.yaml`. See the
[UI configuration reference](ui.md). An unknown ID falls back to the raw ID.
A character without a portrait file draws with the name only. A mood without a
portrait variant keeps the base portrait and the `normal` style.

The `image` tag takes a file path, not an ID, so a scene picture needs no
entry in `config.yaml`. The file can be a PNG, a PGM, or a PPM. A missing or
unreadable file draws no picture and shows one warning in the status bar. The
player then falls back to the `prose` layout. The terminal player draws the
picture above the prose. A window too short for a picture keeps all the rows
for the text.

A player that cannot draw the picture shows the alt text in brackets in its
place, for example `[ the watchtower over the pass ]`. The terminal player
shows the alt text on a terminal without a graphics protocol, and on every
terminal with `--images text`. See
[Choose how pictures look](../terminal.md#choose-how-pictures-look).
A scene without an `alt` tag falls back to the `prose` layout with no marker.
A terminal without a graphics protocol also skips the cover, the portraits,
and the item pictures. The game title, the speaker name, and the item name take
their places.

The `dice` tag applies to the checks that roll while the scene runs, even
when the roll sits in the body of the choice that leads into the scene. Put
the tag at the top of the knot the reader lands in, or inside the choice
body that rolls. A roll that ends the story keeps the tag of its choice
body. With the tag, the active checks of the scene show as the dice
overlay, and the player draws no check line for them. Passive checks have
no dice, so they keep their compact line. Without the tag, an active check
draws no line by default, and the outcome reaches the reader through the
story prose. The compact passive lines and the reader notices stay on the
page in every case. `oink run --debug` brings the check calculations back.
The full-screen player shows them on hover, and the transcript shows them
inline. See the [checks reference](checks.md) for the compact line and the
dice overlay.

## Map marks

The story marks the spots of the maps. The `# at: <spot>` scene tag places
the character, and these functions mark the spots of a goal.

| Function | Return value | Behavior |
| --- | --- | --- |
| `mark_spot(id)` | void | Marks a spot. A repeated mark does nothing |
| `unmark_spot(id)` | void | Removes the mark of a spot. An unmarked ID does nothing |

Spot IDs are strings. The engine does not read the `ui` block, so it keeps
any ID. The player resolves the IDs against the `spots` of the map, and an
unknown ID falls back to the raw ID. The engine keeps the spot and the marks
in the save, so the marks are the same in every player.

```ink
EXTERNAL mark_spot(id)
EXTERNAL unmark_spot(id)
-> camp

=== camp ===
# map: ravine
# at: cairn
~ mark_spot("shrine")
The keeper waits at the shrine.
+ [Climb]
    -> shrine

=== shrine ===
# at: shrine
~ unmark_spot("shrine")
The shrine is cold.
+ [Rest]
    -> END
```

## Character values and resources

| Function | Return value | Behavior |
| --- | --- | --- |
| `ability_level(id)` | integer | Returns the owned level, or 0 if absent or unknown |
| `characteristic(id)` | integer | Returns the stored characteristic value |
| `characteristic_bonus(id)` | integer | Returns the threshold bonus of the characteristic, or the raw value with `bonus: direct` |
| `resource(id)` | integer | Returns the current resource balance |
| `resource_max(id)` | integer | Returns the effective maximum, derived when `max_from` is set |
| `spend_resource(id, amount)` | boolean | Pays the full amount or returns false without a change |
| `restore_resource(id, amount)` | boolean | Restores up to the maximum. Returns true if the balance changed |

IDs are strings. Amounts are nonnegative integers. Unknown characteristics
or resources produce errors. Value queries do not include temporary check modifiers.
A zero payment succeeds without a change record. Negative amounts produce errors.

## Character creation

These functions track point pools. Without a `character_creation` section,
the initial pools are zero and each pick costs 1 point, so `points_available`
and `spend_point` count level rewards only. `apply_preset` still fails
without presets to apply. Creation runs only when
the story calls these functions, so a story can apply a preset without showing it.

| Function | Return value | Behavior |
| --- | --- | --- |
| `points_available(kind)` | integer | Returns the unspent points. `kind` is `characteristic`, `ability`, or `perk` |
| `spend_point(kind, id)` | boolean | Spends the flat cost and applies one pick, or returns false without a change |
| `apply_preset(id)` | boolean | Applies a preset as the complete sheet and marks every pool spent |
| `set_characteristic(id, value)` | boolean | Sets a characteristic clamped to its bounds, spending nothing |
| `set_ability(id, value)` | boolean | Sets an ability level floored at zero, spending nothing |
| `reset_character()` | void | Rebuilds the sheet from the creation base |

Unknown point kinds produce errors. Unknown targets produce false. A preset
marks every pool spent, so preset and manual spending cannot stack. Stories
gate progress on `points_available`, for example `{ points_available("characteristic") > 0: ... }`.

## Levelling

XP comes only from the story. `add_xp` banks the XP without levelling, so the
story controls when the sheet changes. Sheets start at level 1.

| Function | Return value | Behavior |
| --- | --- | --- |
| `xp()` | integer | Returns the banked XP |
| `add_xp(amount)` | void | Banks a nonnegative amount of XP |
| `level()` | integer | Returns the current level |
| `level_up_ready()` | boolean | True when banked XP reaches the next curve level below the cap |
| `level_up()` | boolean | Rises one level with its rewards, or returns false when not ready |

Negative amounts produce errors. Without a `levelling` section, `add_xp` still
banks, but readiness and level-ups stay false.

## Spells

`cast_spell(id)` returns an active-check outcome string. The string ID must name
a spell in the rulebook.

Casting validates the prerequisites, the spell, the resource balance, and the
check before it applies a cost.
A resolved cast pays its full cost on success or failure, including critical failure.
An invalid, gated, or unaffordable cast produces a story error without spending or rolling.
The engine records both the resource change and the individual dice.

```ink
EXTERNAL cast_spell(id)
EXTERNAL resource(id)

VAR result = ""

{ resource("focus") >= 2:
    ~ result = cast_spell("telekinesis")
    { result == "success" or result == "critical_success":
        The key rises from the floor.
    - else:
        The key stays where it is.
    }
- else:
    You need more focus.
}
-> END
```

This example uses the sample spell, whose cost is 2 Focus with a minimum of 0.
The story owns all spell consequences beyond the resource cost.

## Combat

A fight opens with `start_combat(enemy)` in a knot tagged `# mode: combat`.
The knot must end with one placeholder choice, such as `* [Fight]`, and that
choice must be the first choice of the knot. The engine pauses the story at
the placeholder choice and runs the rounds through its own action menu. When
the fight ends, the engine takes choice index 0, so the outcome branches in
the choice body read the final result.

| Function | Return value | Behavior |
| --- | --- | --- |
| `start_combat(enemy)` | void | Opens the fight and pauses the story until it ends |
| `add_combat_trigger(name, kind, threshold, continue_only)` | void | Registers one event for the next fight |
| `combat_outcome()` | string | `won`, `lost`, `fled`, `bribed`, or `interrupted` after a fight. Empty before any fight has ended |
| `combat_trigger()` | string | The name of the trigger that interrupted the last fight. Empty before the first interrupt and while a later fight runs |
| `enemy_hp()` | integer | Enemy hit points left, of the running or the last fight |

The engine owns the action menu. The menu offers attack, use item, special (a
spell), flee, and bribe. Flee and bribe show only when the enemy allows them.
The menu resolves one round per pick, and a standing enemy answers with its
own attack. A lost fight does not end the story. The story decides what a
defeat means.

```ink
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
-> bridge

=== bridge ===
# mode: combat
# dice: overlay
An orc holds the bridge.
~ start_combat("orc")
* [Fight]
    { combat_outcome() == "won":
        The orc falls. -> across
    - else:
        { combat_outcome() == "lost":
            The bridge takes you. -> END
        - else:
            { combat_outcome() == "fled":
                You slip past. -> across
            - else:
                The orc takes your coin. -> across
            }
        }
    }
}

=== across ===
+ [Walk on]
    -> END
```

The placeholder choice never shows in the player. The engine replaces the menu
with the combat actions while the fight runs. bladeink does not support
multi-branch `- condition:` blocks, so the example nests its conditionals, as
the demo story does.

### Combat triggers

A trigger is a scripted event in the middle of a fight. For example, a poison
takes hold after a wound, or a gate opens after a set number of rounds.
Register a trigger before `start_combat`. The engine checks the trigger after
every round. When a trigger holds, the fight ends at once with the `interrupted`
outcome, and the story branches on it.

| Kind | Holds when |
| --- | --- |
| `rounds` | The resolved round count is at least the threshold |
| `player_damage` | The player lost at least the threshold hit points since the fight began |
| `enemy_hp` | The enemy has the threshold hit points or less |
| `player_hp` | The player has the threshold hit points or less |

The threshold is a nonnegative integer. `continue_only` is `1` or `0`. Any
other integer counts as set. The name is a non-blank string, and the story
branches on it.

The engine checks the triggers after every round, in this order:

1. A player at zero hit points or less loses the fight. This check comes
   before every other check.
2. The first trigger with `continue_only` set to `0` that holds interrupts the
   fight. This check comes before the win test, so the trigger can interrupt
   the round that kills the enemy.
3. An enemy at zero hit points or less is beaten.
4. The first trigger with `continue_only` set to `1` that holds interrupts the
   fight. It fires only while the fight still runs.
5. Otherwise the fight goes on.

A successful flee or bribe ends the fight before any trigger check. A rejected
action, such as a spell the balance cannot pay, leaves the round unchanged and
fires no trigger.

The triggers apply to the next `start_combat`, and that call empties the list,
so the fight after it starts without them. A save made between the
registration and the fight keeps the list. `combat_trigger()` names the trigger
that ended the last fight. The name is empty before the first interrupt and
while a later fight runs. Ink gathers the choices of a fight knot when the fight
opens, so the name of the finished fight would otherwise select one of those
choices. Branch on the name inside the choice body, as the example does.

```ink
EXTERNAL start_combat(enemy)
EXTERNAL add_combat_trigger(name, kind, threshold, continue_only)
EXTERNAL combat_outcome()
EXTERNAL combat_trigger()
-> bridge

=== bridge ===
# mode: combat
The orc's blade is poisoned.
~ add_combat_trigger("poison", "player_damage", 3, 0)
~ add_combat_trigger("toll", "rounds", 5, 1)
~ start_combat("orc")
* [Fight]
    { combat_outcome() == "interrupted":
        { combat_trigger() == "poison":
            The poison reaches your heart. -> collapse
        - else:
            The orc calls for the toll. -> toll
        }
    - else:
        { combat_outcome() == "won":
            The orc falls. -> across
        - else:
            { combat_outcome() == "lost":
                The bridge takes you. -> END
            - else:
                You slip past. -> across
            }
        }
    }

=== collapse ===
+ [Fall]
    -> END

=== toll ===
+ [Pay]
    -> across

=== across ===
+ [Walk on]
    -> END
```

The poison interrupts the round in which the player has lost 3 hit points. The
toll waits for the fifth round, and it stays silent on a round that ends the
fight in another way.

## Extensions

| Function | Return value | Behavior |
| --- | --- | --- |
| `start_extension(id, argument)` | void | Opens an extension of the game and pauses the story until it ends |
| `extension_outcome()` | string | How the last extension ended. Empty before the first one ends and while one runs |

See [minigames](extensions.md#minigames) for the knot and the script.

## Emphasis in prose

Ink has no inline formatting. oink reads a small markup in story text and in
choice text. Wrap a stretch in `**` for bold, and in `*` or `_` for italic.

```ink
The wind *howls* across the **high pass**. Keep _calm_ and walk on.
+ [Walk on, ***slowly***]
    -> END
```

The markup follows these rules:

- A marker opens only when a non-space character follows it. A marker closes
  only when a non-space character precedes it. The text `5 * 3` stays as
  written.
- An underscore inside a word, as in `snake_case`, is never a marker.
- A marker without a partner prints as a literal character.
- Ink reads `*` at the start of a line as a choice. If a line must start with
  an emphasized word, use `_italic_`.

The terminal player shows the emphasis as bold and italic text. The transcript
mode removes the markers. The engine passes the text through unchanged.

## Execution and errors

Queries without side effects can run during bladeink's lookahead, its evaluation
of upcoming content. Dice rolls, mutations, `end_scene()`, recorded passive
checks, and the map marks are bound as not lookahead-safe.

A passage must reach a choice or an ending within 10 seconds. A story that loops
for longer stops with `EngineError::Story`.

An external-function error becomes `EngineError::Story`. The host decides how
to display it. These functions do not provide a transaction over an entire
passage. Mutations completed before a later error remain applied.
