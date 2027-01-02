---
title: YAML reference
sidebar_position: 1
---

# YAML reference

The engine loads `config.yaml` and `rulebook.yaml` as two separate documents.
`config.yaml` requires a string `title`. It also accepts a `ui` block, described
in [UI configuration](ui.md), and an `extensions` list, described in
[Extensions](extensions.md). All sections below belong to `rulebook.yaml`. Each section is optional unless a referenced definition
needs it.

## IDs and display names

Definitions are maps keyed by stable string IDs, such as `lockpicking` or
`night_vision`. Each definition requires a string `name`.
Descriptions are optional strings. Lists and modifier maps default to empty.
The `names` block sets the display label of each section.

```yaml
names:
  characteristics: Attributes
  abilities: Skills
  perks: Talents
  conditions: Conditions
  items: Inventory
  resources: Resources
  spells: Powers
  tags: Tags
  environments: Environments
```

Omitted labels use the section names in title case. Labels change presentation
only. YAML keys and Ink function names stay the same.

## Characteristics

| Field | Type | Default | Meaning |
| --- | --- | --- | --- |
| `name` | string | Required | Display name |
| `description` | string | Absent | Description |
| `min` | integer | `1` | Lowest starting value |
| `max` | integer | `10` | Highest starting value |
| `default` | integer | `min` when building a character | Starting value unless overridden |
| `bonus.thresholds` | list | Empty | Entries with integer `at` and `bonus` |
| `bonus` | string | Threshold table | `direct` passes the stored value untouched |

The loader sorts thresholds from highest to lowest. The highest threshold
reached by the value supplies the bonus. A value below the lowest threshold
uses the bonus of the lowest threshold. An empty table returns 0 and produces
a loader warning. `bonus: direct` is for percentile systems, where the
characteristic is the target base.

```yaml
characteristics:
  strength:
    name: Strength
    min: 1
    max: 14
    default: 10
    bonus:
      thresholds:
        - { at: 1, bonus: -2 }
        - { at: 10, bonus: 1 }
        - { at: 13, bonus: 2 }
  weapon_skill:
    name: Weapon Skill
    min: 1
    max: 100
    bonus: direct
```

## Abilities and difficulties

An ability requires `name` and `characteristic`. The `characteristic` field
holds a characteristic ID. An ability also accepts `description` and a list of
`tags`. The starting character assigns ability levels. A missing ability
contributes level 0.

```yaml
abilities:
  climbing:
    name: Climbing
    characteristic: strength
    tags: [physical]
difficulties:
  easy: 8
  medium: 10
  hard: 12
```

The `difficulties` section maps difficulty names to integers. Without the
section, the rulebook has no difficulty table. The sample rulebook defines one.
Ability tags are metadata, and a check does not read them. The tags of a check
come from the check API call and the active environments.

## Modifiers

Perks, conditions, items, and environments accept the same modifier fields:

```yaml
modifiers:
  characteristics: { strength: 1 }
  abilities: { climbing: -2 }
  tags: { physical: 2 }
```

Each value is a signed integer that the engine adds to the check total.
A characteristic modifier applies to checks based on that characteristic.
The modifier does not rewrite the stored characteristic or recalculate its
threshold bonus.
Tag modifiers apply when the check has the named tag.
See [checks and modifiers](checks.md) for stacking rules.

## Perks and conditions

Perks accept `name`, `description`, `modifiers`, `grants_tags`, `advantage`,
and `disadvantage`. Conditions accept those fields plus an optional nonnegative
integer `duration`. The duration counts explicit `end_scene()` calls, as
described in [scene boundaries](state.md#scene-boundaries).
A perk or condition with `advantage: true` selects the profile advantage pool,
and `disadvantage: true` selects the disadvantage pool.
Advantage and disadvantage together cancel to the base profile. Several
sources on one side do not stack.

```yaml
perks:
  steady_hands:
    name: Steady Hands
    modifiers:
      abilities: { climbing: 1 }
  lucky:
    name: Lucky
    advantage: true
conditions:
  shaken:
    name: Shaken
    duration: 2
    modifiers:
      abilities: { climbing: -2 }
```

Omit `duration` to keep a condition until the story removes it.
Adding an existing condition resets its duration without stacking its modifiers.
A duration of 0 expires at the next `end_scene()` call.

## Prerequisites

The optional `prerequisites` map gates perks, abilities, items, and spells by
ID behind minimum values. A characteristic requirement reads the stored value.
An ability requirement reads the owned level, and an absent ability counts as
level 0. A resource requirement reads the current balance.

```yaml
prerequisites:
  juggernaut:
    requires:
      characteristics: { physique: 6 }
  telekinesis:
    requires:
      abilities: { arcana: 2 }
      resources: { focus: 2 }
```

The Ink functions `add_perk`, `add_item`, and `cast_spell` refuse a gated ID
with an error. During character creation, `spend_point` returns false, and
presets skip gated perks.

## Environments

Environments accept `name`, `description`, `tags`, and `modifiers`.
An environment describes the current surroundings of the story. While an
environment is active, its tags join the explicit check tags. Its modifiers
apply to both active and passive checks.

```yaml
environments:
  rain:
    name: Heavy Rain
    tags: [wet]
    modifiers:
      abilities: { climbing: -2 }
```

The story enters and clears environments by ID. An environment does not
expire when a condition expires or when a scene ends.

## Items

Items accept `name`, `description`, `image`, `tags`, `modifiers`, a
nonnegative integer `weight` (default 0), `consumable` (default false),
`applies_conditions`, `effects`, and `data`. Each condition in `applies_conditions`
must exist in the rulebook. `image` is a picture file, relative to the bundle
directory. The picture can be a PNG, a PGM, or a PPM. A player that draws
pictures shows the picture on the item detail page. A missing or unreadable
file draws no picture.

```yaml
items:
  climbing_rope:
    name: Climbing Rope
    description: Hemp rope, dry and strong.
    image: art/rope.png
    weight: 2
    tags: [tool]
    modifiers:
      abilities: { climbing: 1 }
  calming_tea:
    name: Calming Tea
    consumable: true
    applies_conditions: [calm]
  healing_potion:
    name: Healing Potion
    consumable: true
    effects:
      resources: { health: 3 }
  rusty_cleaver:
    name: Rusty Cleaver
    effects:
      damage: 2
conditions:
  calm:
    name: Calm
    duration: 2
```

The inventory stores item IDs with a count for each one. Repeated additions
form a stack. The inventory has no equipment slots. Carried items supply
modifiers and tags. Weight is metadata, and the engine enforces no carrying
limit. An [extension](extensions.md) can add slots, and can stop an item from
adding its modifiers. `data` is a free map of values that only an extension
reads.

For a carried consumable, `use_item()` applies the `effects.resources`
amounts and the conditions of `applies_conditions` and `effects.conditions`.
It then consumes one unit and returns true. A positive resource amount
restores the resource, and a negative amount spends it. For an item the
character does not carry, or for a non-consumable, `use_item()` changes
nothing and returns false. `remove_item()` drops the
whole stack. In combat, the largest `effects.damage` of the carried items is
the player weapon damage.

### Effects

`effects` is the shared block of items and spells. It accepts `resources`, a
nonnegative integer `damage`, and a `conditions` list. `resources` maps a
resource ID to an amount. A positive amount restores the resource, and a
negative amount spends it. Every resource and condition must exist in the
rulebook.

For an item, the effects apply when the item is used, in and out of combat.
Only a consumable can be used, so a permanent item cannot repeat an effect
every round. For a spell, the effects apply when the spell check lands
in combat. `damage` hits the enemy, and `conditions` apply to the enemy
sheet. The resource amounts restore or spend the balance of the caster. A
fizzled cast delivers no effects and pays only the cost. A resolved cast pays
the cost on success or failure.

## Tags and grants

Tags accept `name`, `description`, and optional `grants.abilities` and
`grants.perks` lists. Granted abilities start at level 0. A grant keeps an
existing ability level.

```yaml
tags:
  climber:
    name: Climber
    description: Trained for steep ground.
    grants:
      abilities: [climbing]
      perks: [steady_hands]
```

Character tags, perk tags, condition tags, and carried item tags contribute to
`has_tag()`. Environment tags belong to checks. They do not count for
`has_tag()`. Grants remain after their source tag is removed. Grant
expansion continues until the sheet stops changing.

## Resources

Resources require `name`. A resource sets its maximum with integer `max`
(default 0) or with a `max_from` derivation list. A non-empty `max_from`
replaces `max`. Resources also accept integer `min` (default 0) and boolean
`start_full` (default true). `starting_character.resources` overrides the
initial value.

```yaml
resources:
  health:
    name: Health
    min: 0
    max_from:
      - characteristic: physique
        mode: thresholds
        thresholds:
          - { at: 1, value: 10 }
          - { at: 11, value: 40 }
      - characteristic: psyche
        mode: per_point
        base: 0
        value_per_point: 2
  focus: { name: Focus, min: 0, max: 5, start_full: false }
```

A `thresholds` entry reads the highest `at` the characteristic reaches, like a
bonus table. A `per_point` entry computes
`base + value_per_point * characteristic`. The maximum is the sum of the
entries. Derivation reads stored characteristic values, so a condition never
changes a resource maximum.

Character creation pools are in `character_creation`. Each pool grants points
that `spend_point` consumes at the flat `costs` rate. A preset marks every
pool spent. `validate: all_points_spent` requires each pool to reach zero. See
[Character creation](#character-creation).

Starting values are clamped to the bounds. A payment succeeds only when the
balance stays at or above the minimum. A refused payment spends nothing.
Restoration stops at the maximum.

## Spells

Spell definitions require `name`, `ability`, `cost`, and `check`.
`description` is optional. `cost` requires a `resource` ID and a
nonnegative integer `amount`. `check.difficulty` accepts an integer or a
name from `difficulties`.

```yaml
spells:
  sure_footing:
    name: Sure Footing
    ability: climbing
    cost: { resource: focus, amount: 2 }
    check: { difficulty: medium, tags: [physical] }
```

Every build loads and casts spells. See the
[Ink API](ink-api.md#spells) for cost and failure behavior.

## Enemies and combat

The optional `combat` block describes the player side of every fight. The
optional `enemies` section defines one entry per enemy. A rulebook without
enemies needs neither section. A fight exists only when a story calls
`start_combat()`. When enemies exist, `combat` requires `hp_resource`,
`attack_ability`, and `player_defense`.

```yaml
combat:
  hp_resource: health        # the resource that acts as player hit points
  attack_ability: endurance  # the ability the player attacks with
  player_defense: 12         # difficulty of the enemy attack check
  damage_per_degree: 1       # extra damage per degree of success
  flee: { ability: endurance, difficulty: 8 }

enemies:
  orc:
    name: Orc
    description: It holds the bridge and wants a toll.
    hp: 4
    attack: { ability: endurance, level: 2 }
    defense: 7
    damage: 2
    on_hit: [shaken]
    image: art/orc.png
    actions:
      flee: true
      bribe: { ability: empathy, difficulty: 12 }
```

`hp` must be positive. `attack.ability` must exist in the rulebook. Every
condition in `on_hit` applies to the player when the enemy hits. An enemy with
`actions.flee: true` needs the `combat.flee` rule. An enemy with a `bribe`
rule needs its `ability` and `difficulty`. The difficulty is an integer or a
name from `difficulties`. A rulebook that carries enemies but misses one of
the three `combat` fields fails to load. The error names the missing field.

See [Combat attacks](checks.md#combat-attacks) for the attack resolution and
[Combat](ink-api.md#combat) for the fight knot pattern.

## Character creation

The optional `character_creation` section describes point-buy creation.
Without the section, stories use `starting_character` directly. Levelling
needs no creation section. Without one, level rewards still grant points, and
each pick costs 1 point. Creation runs only when the story calls its
functions. A story can apply a preset without showing it and skip point
spending.

```yaml
character_creation:
  mode: pool
  base:
    characteristics: { intellect: 2, physique: 2 }
    abilities: { logic: 0 }
  pools:
    characteristic_points: 10
    ability_points: 5
    perk_points: 1
  costs:
    characteristics: 1
    abilities: 1
  validate: all_points_spent
  presets:
    bruiser:
      name: Bruiser
      characteristics: { physique: 8 }
      abilities: { endurance: 3 }
      perks: [juggernaut]
      tags: [strong]
```

Each cost is a flat number of points per pick. A cost defaults to 1. The
loader rejects a zero cost for characteristics or abilities. Each point pool
must hold a multiple of its cost. A pool that leaves a remainder fails to
load. Preset and base entries that reference
unknown characteristics, abilities, or perks also fail to load.

## Levelling

The optional `levelling` section sets the XP curve, the level cap, and the
rewards. Sheets start at level 1 with 0 XP. Experience comes only from the
story through `add_xp`. Checks never grant XP. Rewards work without a
`character_creation` section. Each pick then costs 1 point.

```yaml
levelling:
  max_level: 10
  xp_curve:
    - { level: 2, xp: 100 }
    - { level: 3, xp: 250 }
  rewards:
    per_level:
      characteristic_points: 1
      ability_points: 2
    interval:
      every: 3
      perk_points: 1
```

Each curve entry names the XP needed to reach its level. `level_up()` rises
one level when the banked XP reaches the next curve entry. Each new level
grants the per-level points. A new level that is a multiple of
`interval.every` also grants the interval perk points. Curve levels must lie
from 2 to `max_level`, with no duplicates. A present `interval.every`
must be positive.

## Dice pools

The `dice` section names the default profile and the named profiles. Each
profile accepts these fields:

- `notation`, the dice notation string.
- `direction`, `over` or `under`.
- `degrees`, the degrees formula: `margin`, `tens`, or `none`.
- `passive`, an optional passive constant.
- `advantage` and `disadvantage`, optional pool names.
- `outcomes`, the ordered outcome table.

The first matching outcome row wins. A row without tests always matches. When
no row matches, the check returns `failure`. The loader warns about a table
without a catch-all row.

```yaml
dice:
  default: standard
  profiles:
    standard:
      notation: "2d6"
      direction: over
      degrees: margin
      passive: 6
      outcomes:
        - { all_max: true, outcome: critical_success }
        - { all_min: true, outcome: critical_failure }
        - { margin_at_least: 5, outcome: critical_success }
        - { margin_at_least: 0, outcome: success }
        - { margin_at_least: -4, outcome: failure }
        - { outcome: critical_failure }
    wfrp:
      notation: "d%"
      direction: under
      degrees: tens
      outcomes:
        - { score_at_most: 5, outcome: critical_success, degrees_min: 1 }
        - { score_at_least: 96, outcome: critical_failure, degrees_max: -1 }
        - { doubles: true, margin_at_least: 0, outcome: critical_success }
        - { doubles: true, margin_at_most: -1, outcome: critical_failure }
        - { margin_at_least: 0, outcome: success }
        - { outcome: failure }
```

A pool holds 1 to 10 dice. The supported dice are d2, d4, d6, d8, d10, d12,
d20, and d%. Advantage pools use keep notation, such as `2d20kh1` and
`2d20kl1`. `d100` and `1d100` are aliases for `d%`. A plain `2d10` stays a
sum. When the section is absent, the loader inserts the 2d6 `standard` profile
above. In that profile, a roll with every die at its maximum is a critical
success, and a roll with every die at its minimum is a critical failure. On
2d6, these rows match double sixes and double ones. A margin of 5 or more is
also a critical success, and a margin of -5 or less is a critical failure.

## Starting character

```yaml
starting_character:
  characteristics: { strength: 10 }
  abilities: { climbing: 2 }
  tags: [climber]
  perks: [steady_hands]
  inventory: [climbing_rope]
  resources: { focus: 3 }
```

All fields are optional. Characteristics and resources use their definition
defaults when omitted. The remaining collections start empty.
The engine applies tag grants when it builds the character.
Conditions and environments start empty.

## Loading errors and warnings

The loader rejects a rulebook with any of these problems:

- Malformed YAML.
- Reversed bounds on characteristics, resources, and outcome row pairs.
- Invalid characteristic defaults.
- Unknown ability parents.
- Unknown grant targets.
- Unknown starting IDs.
- Bad dice notation and unknown die sizes.
- Unknown dice defaults and unknown advantage or disadvantage pools.
- Unknown conditions applied by items.
- Invalid spell references and negative spell costs.
- Prerequisite entries that gate an unknown perk, ability, item, or spell, or
  that reference unknown characteristics, abilities, or resources.
- Levelling curve levels outside 2 to `max_level`, duplicate curve levels,
  and a zero `interval.every`.

An unknown tag produces a warning when one of these uses it: an ability, the
`grants_tags` of a perk or condition, an environment, a spell check, a tag
modifier, the starting character, or a creation preset. Descriptive item tags
need no registry entry. An empty or missing bonus table also produces a
warning.
`GameData.warnings` exposes the warnings to the host.

Validation is not exhaustive. The loader ignores unknown YAML fields. The
loader does not check characteristic or ability IDs inside modifier maps.
