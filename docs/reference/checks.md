---
title: Checks and modifiers
sidebar_position: 2
---

# Checks and modifiers

An active check rolls the profile dice pool. The rulebook adds a characteristic
contribution, an ability level, and matching modifiers. Over adds dice plus
contribution against difficulty. Under rolls dice alone against contribution
plus difficulty. A passive check uses the same contribution with the profile
passive constant in place of the dice.

## Active checks

```text
over: score = dice + contribution, target = difficulty, margin = score - target
under: score = dice, target = contribution + difficulty, margin = target - score
```

Success needs a margin of zero or more. The ordered outcome table decides
criticals and normal results. The first matching row wins. Face tests look at
kept dice only. Dropped dice never trigger a face test.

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

This example uses `lockpicking` from the sample rulebook. The final argument
adds a penalty of -1 to this check only. A fifth argument names another dice
profile, such as `roll_check("melee_basic", 20, "", 0, "wfrp")`. Four-argument
calls use the default profile and keep working.

Degrees come from the profile formula: `margin` uses the margin, `tens` uses
the tens digits, and `none` stays 0. WFRP Success Levels use `tens`. The
matched outcome row can bound degrees with `degrees_min` and `degrees_max`.

## Passive checks and queries

```text
value = contribution + passive constant
```

`passive_check(ability, dc, tags, modifier)` returns 1 when the value meets the
difficulty, otherwise 0. It records a check for the UI. The constant comes
from the default profile. A missing constant means 0. Direction does not
change the comparison.
`passive_value(ability, tags, modifier)` returns the value without recording a check.
`check_breakdown(ability, tags, modifier)` returns the contributions without the
passive constant or dice. It does not record a check either.
`check_roll()`, `check_score()`, `check_target()`, `check_margin()`,
`check_degrees()`, and `check_die(index)` read the last active check. They
return story errors when no check ran yet or the index is out of range.

```ink
EXTERNAL passive_check(ability, dc, tags, modifier)
EXTERNAL passive_value(ability, tags, modifier)

{ passive_check("empathy", 8, "", 0):
    His smile does not reach his eyes.
}
Your passive value is {passive_value("empathy", "artist", -1)}.
-> END
```

The terminal player shows recorded passive failures as well as successes.
A host UI can hide failed passive checks if the story needs hidden thresholds.

## How modifiers combine

For an ability check, the engine reads the ability's parent characteristic.
It converts the stored value through its bonus table, or passes it untouched
with `bonus: direct`. It then adds the owned ability level. If the character
lacks that ability, its level is 0.

It then adds matching modifiers from carried items, owned perks, active
conditions, and active environments. A characteristic modifier targets checks
based on that characteristic. An ability modifier targets only that ability.
A tag modifier targets a tag present on the check.

The check tag set combines explicit tags with active environment tags.
Pass explicit tags as a comma-separated string, such as `"thief,dark"`.
Spaces are trimmed and empty entries are ignored. Repeated tags do not stack.
Ability metadata tags and character tags are not added automatically.

Each owned source is visited once. A source with several matching modifier
entries contributes all of them. There is no total modifier cap. Totals
saturate at the `i32` bounds, so extreme values clamp instead of overflowing.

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

Here the environment subtracts 2 from Lockpicking. Night Vision adds 2 to any
check tagged `dark`, including other abilities while this environment is active.
Use narrower check tags when a bonus must apply only to visual tasks.

A perk or condition with `advantage: true` selects the advantage pool. One
with `disadvantage: true` selects the disadvantage pool. Both together cancel.
A story pool argument beats the state flags.

## Which profile runs

The engine picks the profile in this order. When the story names a pool, it
uses that pool and ignores advantage and disadvantage; an unknown name is an
error. Otherwise it starts from the rulebook default profile. With advantage
only it uses the `advantage` pool named by that profile, with disadvantage
only the `disadvantage` pool. With both or neither it keeps the base profile.
When the base profile names no pool for the winning side, it also keeps the
base profile. Passive checks and spell checks always use the default profile.

The result reports the profile that ran, which can differ from the requested
one when advantage or disadvantage applies. `CheckResult.pool` and
`CheckRecord.pool` carry that id.

## Check records

The engine exposes each active check, passive check, and spell check through
`Engine::take_checks()`. Each record contains the pool, score, target, margin,
degrees, result, and a typed modifier breakdown. Active and spell records
include the dice log with kept flags.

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

Passive outcomes are `pass` and `fail`; their dice field is `None`.
The dice log names its die (`DiceRoll.die`), so a player can draw the right
die shape for the profile that ran.
`CheckRecord::describe()` returns a text summary with dropped dice marked and
the score against the target with degrees. It is the debug detail: the
transcript prints it under the compact line with `oink run --debug`, and the
full-screen player shows it in a tooltip on hover. A graphical UI can instead
draw each die and format each breakdown entry separately.

## Combat attacks

A fight resolves each attack through the same check machinery. The player
attacks with `combat.attack_ability` against the enemy `defense`. The enemy
attacks with its own `attack` ability against `combat.player_defense`. On a
success the defender loses hit points: the attacker `damage`, plus the degrees
of success times `combat.damage_per_degree`. The player weapon damage is the
largest `effects.damage` of the carried items, so unarmed is the degrees alone.

```text
player attack: Checks::active(attack_ability, enemy.defense)
enemy attack:  Checks::active(enemy.attack.ability, player_defense)
damage:        damage + max(0, degrees) * damage_per_degree
```

One round is one player action and one enemy answer. The actions are attack,
use item, special, flee, and bribe; flee and bribe are checks against the
rules the rulebook names, and each enemy decides whether they exist. A hit
applies the enemy `on_hit` conditions to the player. Hit points are resources:
the player HP is `combat.hp_resource`, and a hit can take the balance to the
resource floor. Every attack roll lands in the `CheckRecord` queue, so the
dice overlay and the debug details keep working inside a fight.

A story event between rounds is a combat trigger, registered with
`add_combat_trigger` before `start_combat`. After each round the engine checks
them in this order:

1. A player at zero hit points or less loses the fight.
2. The first trigger with `continue_only` clear that holds interrupts the
   fight, before the win test.
3. An enemy at zero hit points or less is beaten.
4. The first trigger with `continue_only` set that holds interrupts the fight,
   and only while it still runs.

A trigger ends the fight with the `interrupted` outcome. A successful flee or
bribe ends the fight before the trigger check, and a rejected action fires no
trigger. See [Combat triggers](ink-api.md#combat-triggers).

The reading page shows reader feedback, not diagnostics. A passive check has
one compact line, such as `Logic check: passed (7 vs 5)`, with the ability
name from the rulebook and the score against the difficulty. Item, perk,
ability, condition, and resource changes have one short reader notice each,
such as `Added to inventory: Climbing Rope`. An active check calculation, an
environment entry, and a character tag are diagnostics: the CLI hides them by
default and shows them with `--debug`; the Kobo player never shows them. See
the [scene tags](ink-api.md#scene-tags).

The terminal player shows the compact passive line on every scene. A scene
tagged `# dice: overlay` shows its active checks only as the dice overlay:
one picture per rolled die, the total, and the outcome word, closed by any
key or click. A scene without the tag shows no active check at all by
default: the outcome reaches the reader through the story prose. `oink run
--debug` brings the diagnostics back: every check calculation, plus the
environment and tag lines. In the full-screen player a hover over a compact
passive line or a reader notice reveals its raw detail in a tooltip; in the
transcript the detail prints under the reader line. The face photos live
in `players/assets/dice`, the same folder the Kobo player embeds, and the
terminal player draws the photo
of the rolled face. The d2 borrows the d4 art, the d8 borrows the d10
art, and the d12 borrows the d20 art until their own photos arrive. A
percentile pair uses the d10 art: the tens face from `00` to `90`, the
units face from `0` to `9`. A face outside the manifest, or a broken
file, draws the generated half-block pixel art instead, one pixel per
half cell, so it stays
legible on every terminal, Alacritty included. A terminal without a
graphics protocol, and `--images text`, keeps the generated art for every
die. `--images halfblocks` redraws the photos as half blocks. A graphics
protocol keeps the photo's transparency, and the terminal blends it over
its own background; a dropped die fades to half opacity there. The half
blocks flatten the photo onto the paper gray, and a dropped die washes
out toward that gray, like the parentheses in the check line. The page
draws no check line for those rolls. Passive checks have no dice,
so they keep their compact line in a tagged scene too. See the [scene
tags](ink-api.md#scene-tags).
