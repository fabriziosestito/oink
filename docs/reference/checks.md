---
title: Checks and modifiers
sidebar_position: 2
---

# Checks and modifiers

An active check rolls the dice pool of a dice profile. The contribution is the
characteristic bonus, plus the ability level, plus the matching modifiers. In
the `over` direction, the score is the dice plus the contribution, and the
target is the difficulty. In the `under` direction, the score is the dice
alone, and the target is the contribution plus the difficulty. A passive check
uses the same contribution, with the profile's passive constant in place of
the dice.

## Active checks

```text
over: score = dice + contribution, target = difficulty, margin = score - target
under: score = dice, target = contribution + difficulty, margin = target - score
```

Success needs a margin of zero or more. The ordered outcome table decides
criticals and normal results. The first matching row wins. A face test reads
the kept dice only. Dropped dice never trigger a face test.

```ink
EXTERNAL roll_check(ability, difficulty, tags, modifier)

VAR result = ""

~ result = roll_check("lockpicking", 12, "thief", -1)
{ result == "success" or result == "critical_success":
    The door opens.
- else:
    The door stays shut.
}
-> END
```

The example uses `lockpicking` from the sample rulebook. The `modifier`
argument adds a penalty of -1 to this check only. An optional fifth argument
names another dice profile, as in
`roll_check("melee_basic", 20, "", 0, "wfrp")`. A call with four arguments
starts from the default profile.

The `degrees` field of the profile sets how the engine counts degrees.
`margin` uses the margin. `tens` uses the tens digits of the score and the
target. `none` gives 0. The WFRP Success Levels use `tens`. The matched outcome
row can bound the degrees with `degrees_min` and `degrees_max`.

## Passive checks and queries

```text
value = contribution + passive constant
```

`passive_check(ability, dc, tags, modifier)` returns 1 when the value is equal
to or greater than the difficulty, and 0 otherwise. `passive_check` records a
check for the UI. The passive constant comes from the `passive` field of the
default profile. A missing `passive` field gives a constant of 0. The
profile's direction does not change the comparison.
`passive_value(ability, tags, modifier)` returns the value and records no
check.
`check_breakdown(ability, tags, modifier)` returns the contributions, without
the passive constant and without the dice. `check_breakdown` records no check
either.
`check_roll()`, `check_score()`, `check_target()`, `check_margin()`,
`check_degrees()`, and `check_die(index)` read the last active check. These
functions return a story error when no active check has run, or when the
`check_die` index is out of range.

```ink
EXTERNAL passive_check(ability, dc, tags, modifier)
EXTERNAL passive_value(ability, tags, modifier)

{ passive_check("empathy", 8, "", 0):
    His smile does not reach his eyes.
}
Your passive value is {passive_value("empathy", "artist", -1)}.
-> END
```

The terminal player shows recorded passive failures and recorded passive
successes. A host UI can hide failed passive checks when the story needs hidden
thresholds.

## How modifiers combine

For an ability check, the engine reads the stored value of the ability's parent
characteristic. It converts that value through the characteristic's bonus
table. With `bonus: direct`, it uses the stored value unchanged. The engine
then adds the ability level. If the character does not own the ability, the
level is 0.

The engine then adds the matching modifiers from carried items, owned perks,
active conditions, and active environments. An [extension](extensions.md) can
leave out a carried item and add modifiers of its own. A characteristic modifier applies
to checks based on that characteristic. An ability modifier applies only to
checks of that ability. A tag modifier applies to a check that has the tag.

The tags of a check are the explicit tags plus the tags of every active
environment. The story passes explicit tags as one comma-separated string, such
as `"thief,dark"`. The engine trims spaces and drops empty entries. A repeated
tag counts once. The engine does not add the ability's metadata tags or the
character's tags.

The engine reads each owned source once. A source with several matching
modifier entries adds all of them. The total modifier has no cap. Totals clamp
at the `i32` bounds instead of overflowing.

```yaml
perks:
  night_vision:
    name: Night Vision
    modifiers:
      tags: { dark: 2 }
environments:
  dark:
    name: Darkness
    tags: [dark]
    modifiers:
      abilities: { lockpicking: -2 }
```

In this example, the `dark` environment subtracts 2 from `lockpicking`
checks. The `night_vision` perk adds 2 to any check tagged `dark`. While the
`dark` environment is active, every check has the `dark` tag, so the
`night_vision` perk also applies to checks of other abilities. Use a narrower
check tag when a bonus must apply to visual tasks only.

A perk or a condition with `advantage: true` selects the advantage profile. A
perk or a condition with `disadvantage: true` selects the disadvantage profile.
When both flags are present, the two flags cancel. A profile that the story
names in the call overrides both flags.

## Which profile runs

The engine picks the profile in this order. When the story names a profile,
the engine uses that profile and ignores advantage and disadvantage. An unknown
profile name is an error. Otherwise, the engine starts from the rulebook's
default profile. With advantage only, the engine uses the profile in the
`advantage` field of the default profile. With disadvantage only, the engine
uses the profile in the `disadvantage` field of the default profile. With both
or neither, the engine keeps the default profile. When the default profile
names no profile for the side that applies, the engine also keeps the default
profile. Passive checks and spell checks always use the default profile.

The result names the profile that ran. That profile can differ from the
requested profile when advantage or disadvantage applies. `CheckResult.pool`
and `CheckRecord.pool` hold the ID of the profile that ran.

## Check records

`Engine::take_checks()` returns a record for each active check, passive check,
and spell check. Each record holds the profile ID, the score, the target, the
margin, the degrees, the outcome, and a typed modifier breakdown. Active and
spell records also hold the dice log with the kept flags.

```rust
pub struct CheckRecord {
    pub ability: String,
    pub difficulty: i32,
    pub outcome: String,
    pub pool: String,
    pub score: i32,
    pub target: i32,
    pub margin: i32,
    pub degrees: i32,
    pub dice: Option<DiceRoll>,
    pub breakdown: Breakdown,
}
```

The outcome of a passive record is `pass` or `fail`. The `dice` field of a
passive record is `None`.
`DiceRoll.die` names the die of the dice log, so a player can draw the right
die shape for the profile that ran.
`CheckRecord::describe()` returns a text summary. The summary marks the
dropped dice and shows the score against the target, with the degrees. The
summary is the debug detail. With `oink run --debug`, the transcript prints
the summary of a passive check under its compact line. With `--debug`, the
full-screen player shows that summary in a tooltip when the pointer is over the
compact line. A graphical UI can instead draw each die and format each
breakdown entry separately.

## Combat attacks

A fight resolves each attack as an active check. The player attacks with
`combat.attack_ability` against the enemy's `defense`. The enemy attacks
with the ability in its own `attack` field against `combat.player_defense`. On
a success, the defender loses hit points. The loss is the attacker's
`damage`, plus the degrees of success times `combat.damage_per_degree`. The
player's `damage` is the largest `effects.damage` of the carried items.
A player with no such item deals damage from the degrees alone.

```text
player attack: Checks::active(attack_ability, enemy.defense)
enemy attack:  Checks::active(enemy.attack.ability, player_defense)
damage:        damage + max(0, degrees) * damage_per_degree
```

One round is one player action and one enemy answer. The player actions are
attack, use item, special, flee, and bribe. Flee and bribe are checks with
rules from the rulebook. Each enemy sets whether the player can flee from it or
bribe it. An enemy hit adds the enemy's `on_hit` conditions to the player.
Hit points are a resource. `combat.hp_resource` names the resource that holds
the player hit points. A hit can take the balance down to the floor of that
resource. Every attack roll goes into the `CheckRecord` queue, so the dice
overlay also works inside a fight. With `--debug`, the transcript prints the
calculation of each attack roll.

A combat trigger is a story event between rounds. The story registers a combat
trigger with `add_combat_trigger` before `start_combat`. After each round, the
engine runs these tests in this order:

1. A player at zero hit points or less loses the fight.
2. The first trigger that holds and has `continue_only` clear interrupts the
   fight. This test runs before the win test.
3. An enemy at zero hit points or less is beaten.
4. The first trigger that holds and has `continue_only` set interrupts the
   fight. This test runs only when no earlier test ended the fight.

A trigger ends the fight with the `interrupted` outcome. A successful flee or
bribe ends the fight before the trigger tests. A rejected action fires no
trigger. See [Combat triggers](ink-api.md#combat-triggers).

## What the reader sees

Players show the results to the reader and hide the calculations.

| Record | Shown as |
| --- | --- |
| Passive check | One line with the score and the difficulty, such as `Logic check: passed (7 vs 5)` |
| Change to an item, perk, ability, condition, or resource | One notice, such as `Added to inventory: Climbing Rope` |
| Active check in a scene with the `# dice: overlay` tag | The dice, the total, and the outcome. The transcript shows nothing |
| Active check in any other scene | Nothing. The story text tells the outcome |
| Change to an environment or a character tag | Nothing |

With `oink run --debug`, the terminal player shows the hidden records and the
calculations. The full-screen player does not show the calculation of a check
that the dice overlay shows, or of a check in a fight. The Kobo player never
shows the hidden records or the calculations. See
[Play in a terminal](../terminal.md#see-the-calculations) and the
[scene tags](ink-api.md#scene-tags).
