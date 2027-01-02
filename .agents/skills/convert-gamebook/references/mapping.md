# Conversion mapping

The contract between a gamebook and an oink bundle. Read the authoritative
engine docs before you deviate: [YAML](../../../../docs/reference/yaml.md),
[checks](../../../../docs/reference/checks.md),
[state](../../../../docs/reference/state.md),
[Ink API](../../../../docs/reference/ink-api.md),
[ui](../../../../docs/reference/ui.md).

## Bundle layout

One directory, three fixed file names, plus an art folder:

```
bundle/
├── config.yaml    # title + ui block
├── rulebook.yaml  # ruleset
├── story.ink      # the converted story
└── art/           # extracted pictures, bundle-relative paths
```

## sections.json schema

Build one entry per numbered section in the workdir:

```json
{
  "title": "The Book Title",
  "numbered": true,
  "sections": [
    {
      "id": "12",
      "prose": ["paragraph one", "paragraph two"],
      "choices": [
        {"text": "Open the door", "target": "34", "condition": "has rope"}
      ],
      "effects": [
        {"kind": "add_item", "item": "rope"},
        {"kind": "check", "ability": "combat", "difficulty": 12,
         "success": "56", "failure": "78"},
        {"kind": "combat", "enemy": "Cave Imp", "skill": 6, "health": 6,
         "damage": 2, "win": "56", "lose": "death", "escape": "4",
         "on_hit": ["poisoned"],
         "mid_fight": [{"kind": "player_damage", "threshold": 2,
                        "continue_only": false, "target": "40"}],
         "bribe": {"ability": "bargain", "difficulty": 11, "price": "10 gold"}}
      ],
      "image": "img-p0004-x12.png",
      "ending": null
    }
  ],
  "unmapped": ["mechanics the engine cannot express"]
}
```

`ending` is `win`, `death`, or null. Keep prose verbatim. Record every
choice the book offers, including escape and retry routes.

The combat record maps to one enemy definition plus a fight knot: `skill` is
the book's enemy attack number, which becomes the enemy `defense`, the number
the player attack must beat; `health` the enemy hit points; `escape` the flee
target. An enemy skill or attack bonus the book also gives goes to
`attack: { ability, level }`, never to `skill`. `damage` is the wound the
enemy deals, `lose` the defeat target or `death` for the book's generic death
ending, `on_hit` the conditions an enemy hit applies, and `bribe` the
talk-or-pay option with its ability, difficulty, and price. Infer a fact the
fight paragraph omits from the book's general rules page, and record the
inference.

## Ink structure

One knot per section: `=== section_12 ===`. Put section 1's prose and
choices before the first knot, or end the opening declarations with
`-> section_1`. Ink does not enter the first knot on its own. An opening
with only EXTERNAL and VAR declarations ends the story at once. A "turn to
N" instruction becomes the choice that diverts to section N. Keep the
narrative prose verbatim. Book conditions become guards:

```ink
=== section_12 ===
# mode: prose
The door is locked.
+ { has_item("key") } [Unlock the door]
    -> section_34
+ [Force the door]
    ~ outcome = roll_check("combat", 12, "", 0)
    { outcome == "success" or outcome == "critical_success":
        -> section_56
    - else:
        -> section_78
    }
```

bladeink does not support multi-branch `- condition:` blocks. Use nested
conditionals for three or more outcomes, as the demo does.

Declare every function the story calls, with the fixed arity:

```ink
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL roll_check(ability, difficulty, tags, modifier, dice)
EXTERNAL passive_check(ability, dc, tags, modifier)
EXTERNAL passive_value(ability, tags, modifier)
EXTERNAL check_roll()
EXTERNAL check_margin()
EXTERNAL check_degrees()
EXTERNAL difficulty(name)
EXTERNAL has_item(id)
EXTERNAL add_item(id)
EXTERNAL remove_item(id)
EXTERNAL use_item(id)
EXTERNAL has_perk(id)
EXTERNAL add_perk(id)
EXTERNAL remove_perk(id)
EXTERNAL has_condition(id)
EXTERNAL add_condition(id)
EXTERNAL remove_condition(id)
EXTERNAL has_tag(tag)
EXTERNAL enter_environment(id)
EXTERNAL clear_environment(id)
EXTERNAL end_scene()
EXTERNAL ability_level(id)
EXTERNAL characteristic(id)
EXTERNAL characteristic_bonus(id)
EXTERNAL resource(id)
EXTERNAL resource_max(id)
EXTERNAL spend_resource(id, amount)
EXTERNAL restore_resource(id, amount)
EXTERNAL points_available(kind)
EXTERNAL spend_point(kind, id)
EXTERNAL apply_preset(id)
EXTERNAL set_characteristic(id, value)
EXTERNAL set_ability(id, value)
EXTERNAL reset_character()
EXTERNAL xp()
EXTERNAL add_xp(amount)
EXTERNAL level()
EXTERNAL level_up_ready()
EXTERNAL level_up()
EXTERNAL cast_spell(id)
EXTERNAL start_combat(enemy)
EXTERNAL add_combat_trigger(name, kind, threshold, continue_only)
EXTERNAL combat_outcome()
EXTERNAL combat_trigger()
EXTERNAL enemy_hp()
```

Declare only the ones the story uses. String arguments are Ink strings.
Numeric arguments are integers. Tags are a comma-separated string, or `""`.

## Checks

| Book mechanic | oink call |
| --- | --- |
| Test against a difficulty | `roll_check(ability, difficulty, tags, modifier)` |
| Test against a fixed number | `roll_check(ability, N, "", 0)` with integer N |
| Passive sense or threshold | `passive_check(ability, dc, tags, modifier)` |
| One-off bonus or penalty | the `modifier` argument |
| Named dice system | the fifth `dice` argument, a rulebook profile |
| Read the roll or margin | `check_roll()`, `check_margin()`, `check_degrees()` |

Map the book stat to the rulebook ability whose parent characteristic holds
it. Use `bonus: direct` characteristics for percentile or raw-value stats.
Put `# dice: overlay` on combat scenes and key check scenes.

## Combat

Every book fight becomes one engine fight. The story opens the fight in a
knot tagged `# mode: combat`, the engine runs the rounds through its own
action menu, and the story resumes at the placeholder choice with the
outcome. The declarations need an opening divert, or the story ends before
the first scene:

```ink
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
-> section_3

=== section_3 ===
# mode: combat
# dice: overlay
A cave imp blocks the tunnel.
~ start_combat("cave_imp")
+ [Fight]
    { combat_outcome() == "won":
        -> section_6
    - else:
        { combat_outcome() == "lost":
            Your quest ends here. -> END
        - else:
            -> section_4
        }
    }
```

Rules for the recipe:

- The placeholder must be the first visible choice of the knot, and the knot
  should hold no other choice. The engine takes choice index 0 when the fight
  ends and does not check the count, so any visible choice written before the
  placeholder, including one a sticky choice left behind on a revisit, is
  taken instead of the outcome branch.
- Use a sticky `+` placeholder when the story can revisit the fight knot. A
  once-only `*` choice is consumed by the first fight, so the next visit
  reaches the end of the knot with nothing to pick and fails at runtime
  ("ran out of content").
- The engine runs every round through its own menu. The story never rolls a
  fight round, tracks enemy hit points, or spends health by hand.
- `start_combat` builds a fresh fight from the enemy definition on every
  call, so a repeated fight needs no state reset.
- A lost fight does not end the story. The story decides what defeat means,
  and death is one `-> END` branch among the possibilities.
- Branch on `combat_outcome()`: `won`, `lost`, `fled`, or `bribed`.
  `enemy_hp()` reads the hit points left of the running or the last fight.
- bladeink needs nested conditionals for three or more outcomes.

All four outcomes, one level deeper for each check:

```ink
+ [Fight]
    { combat_outcome() == "won":
        -> section_6
    - else:
        { combat_outcome() == "lost":
            -> section_9
        - else:
            { combat_outcome() == "fled":
                -> section_4
            - else:
                -> section_7
            }
        }
    }
```

### Enemies

One rulebook enemy definition per book fight. Read the fight paragraph, and
the book's general combat rules when the paragraph repeats no numbers:

| Book fact | Enemy field |
| --- | --- |
| Enemy health or stamina | `hp` |
| Enemy attack number (the difficulty the player attack must meet) | `defense` |
| Enemy skill or attack bonus | `attack: { ability, level }` |
| Wound value the enemy deals | `damage` |
| Escape route the fight offers | `actions.flee: true`, plus `combat.flee` |
| Talk, bribe, or pay option | `actions.bribe: { ability, difficulty }` |
| Effect of an enemy hit (fear, poison) | `on_hit` conditions |

The enemy sheet carries the rulebook characteristic defaults, and the enemy
attack ability sits at the `level` you give it. For a book that compares
attack strengths, put the enemy attack contribution near the player's and
set `player_defense` near the enemy `defense`, so both sides hit at similar
odds.

For an under dice profile, the check adds the difficulty to the fighter's own
score instead of rolling over a target. `defense` therefore adds to the
player's score, and a larger number makes the player attack easier. Set it so
the total matches the book's hit threshold.

The bribe action is one ability check. The engine spends nothing and does not
gate the menu entry on what the hero carries. When the book sets a price,
apply `spend_resource` or `remove_item` in the `bribed` branch, and guard
that branch when the book requires means to pay. Report that the action
itself is not affordability-gated. A successful bribe logs `The <enemy> takes
your coin.` and a failed one logs `The <enemy> waves you off.`, whatever the
book's price. Those lines are narrative: the engine has spent nothing, so the
story branch is the only place the price is paid.

### The combat block

| Field | Value |
| --- | --- |
| `hp_resource` | the health-like resource |
| `attack_ability` | the mapped combat ability |
| `player_defense` | the difficulty of the enemy attack |
| `damage_per_degree` | damage scaling, see below |
| `flee` | the ability and difficulty of the book's escape rule |

One round is one action and one enemy answer. The enemy attacks after every
action that leaves it standing: a used item, a cast or fizzled spell, and a
failed flee or bribe all draw its attack. Only an action that ends the fight
skips the answer.

`damage_per_degree` follows the book. Set it to 0 for fixed-damage combat,
the common gamebook case, so a hit deals exactly the book's wound value. Use
a positive value only when the book scales damage with the roll margin, or
when the user approves a degree-damage approximation. Report the choice. The
engine default is 1, so a block that omits the field gives degree-scaled
damage without any warning; write the field explicitly.

For an under dice profile, `player_defense` adds to the enemy target number.

### One-sided book combat

Many books roll for the player only. The engine always rolls an enemy answer.
Mirror the player's numbers onto the enemy and report the two-sided fight as
an approximation.

### Damage and items

Player weapon damage is the largest `effects.damage` of the carried items.
Unarmed is zero damage. Without a weapon a hit deals only the degrees times
`damage_per_degree`, so an unarmed fixed-damage fight deals no damage at all.
Give the hero a weapon item when the book assumes one, and report the item as
a conversion addition.

Combat item use is for consumables only, because a non-consumable would apply
its effects on every round. Spells go through the special action, and a spell
delivers its `effects` only when its check lands.

### Fights inside a section

A fight knot keeps exactly one choice. A book escape route inside a fight
section becomes the flee action, not a choice before the fight, and the
`fled` branch diverts to the book's escape target. Route an option that skips
the fight entirely around the fight knot from the section before it, or map it
to an enemy action.

### Mid-fight events

Some book fights change before they end: a bite poisons the hero, or the
fight has a round limit. Record the event in `mid_fight`, and turn it into a
trigger. Register the trigger before `start_combat`, and the engine ends the
fight when it holds. The outcome is `interrupted`, and `combat_trigger()`
names the trigger that fired.

```ink
EXTERNAL start_combat(enemy)
EXTERNAL add_combat_trigger(name, kind, threshold, continue_only)
EXTERNAL combat_outcome()
EXTERNAL combat_trigger()
-> section_12

=== section_12 ===
# mode: combat
The snake's bite burns.
~ add_combat_trigger("veleno", "player_damage", 2, 0)
~ add_combat_trigger("quattro_scontri", "rounds", 4, 1)
~ start_combat("snake")
+ [Fight]
    { combat_outcome() == "interrupted":
        { combat_trigger() == "veleno":
            -> section_40
        - else:
            -> section_41
        }
    - else:
        { combat_outcome() == "won":
            -> section_6
        - else:
            -> section_9
        }
    }
```

| Book wording | Kind | Threshold | `continue_only` |
| --- | --- | --- | --- |
| If you lose N or more health, turn to X | `player_damage` | N | `0` |
| If you kill it within N rounds, turn to X | `rounds` | N | `1` |
| When the enemy is down to N health, turn to X | `enemy_hp` | N | `0` |
| At N health or less, turn to X | `player_hp` | N | `0` |

Rules for the trigger recipe:

- The threshold is a nonnegative integer. The name is a non-blank string, and
  the branch compares it with `combat_trigger()`.
- `continue_only` is `1` or `0`. A `0` trigger checks before the win test, so
  it also interrupts the round that kills the enemy. A `1` trigger checks
  after the win and loss tests, so it fires only while the fight still runs.
  A "kill it within N rounds" rule uses `1`: the kill gives `won`, and the
  trigger ends the fight only when the rounds run out first.
- The player death checks first, so a fatal round ends `lost` even when a
  trigger also holds.
- A successful flee or bribe ends the fight before any trigger check.
- The triggers apply to the next `start_combat`, and that call empties the
  list. Register them in the fight knot, not in the section before it.
- `combat_trigger()` is empty before the first interrupt and while a later
  fight runs. Branch on the name inside the placeholder body, never on a
  choice condition of the fight knot.

### Timed conditions

Combat rounds do not call `end_scene()`. Timed conditions advance only at
story scene boundaries. Report a book that ticks an effect per round.

## Inventory

| Book mechanic | oink call |
| --- | --- |
| Pick up an item | `add_item(id)`; repeated adds form a stack |
| Drop or lose an item | `remove_item(id)` (drops the whole stack) |
| Eat, drink, apply | `use_item(id)` for a consumable |
| Gate on ownership | `has_item(id)` guard |
| Item bonus | `modifiers` on the rulebook item |
| Weapon damage | `effects.damage` on the item; the largest carried value wins |
| Item picture | `image: art/<file>` on the rulebook item |

Every item id needs a rulebook definition. Add missing items through the
approved diff. The engine has no equipment slots and no carrying limit.
Report both as approximations when the book enforces them, or propose an
extension that draws the inventory. Combat use takes
consumables only, the same as `use_item` in the story.

## Character creation

Use what the user's rulebook supports:

- A `character_creation` section: build pool scenes with
  `points_available`, `spend_point`, and `apply_preset`, like the demo.
- No creation section: set the book's rolled or fixed stats with
  `set_characteristic` and `set_ability` in the first scene, or apply a
  preset silently.
- Random starting stats: roll with `roll_check` and read `check_roll()`, or
  use fixed starting values and report the approximation. Do not add a
  random-number external function. The engine binds none.

## Conditions, perks, tags, environments

- A timed book effect (poison, fear, a blessing): a rulebook condition with
  `duration`, applied with `add_condition`. Call `end_scene()` once on each
  route that leaves a scene.
- A permanent talent: a perk with `add_perk`.
- A situational bonus (darkness, crowd): an environment with
  `enter_environment` and `clear_environment`.
- A book flag or counter: an Ink `VAR`. The engine exposes the same variable
  to Rust and saves it; no extra binding is needed.
- Luck spend: `spend_resource` on a luck-like resource, or a `roll_check`
  on the mapped ability. Report which one you chose.

## Levelling and spells

- Experience: `add_xp`, then `level_up_ready()` and `level_up()` at the
  book's milestones.
- A book spell with a cost: a rulebook spell and `cast_spell(id)`. The story
  owns every consequence beyond the resource cost.

## Scene tags and pictures

- A section with an illustration: `# mode: image` and `# image: art/<file>`.
  The prose describes the picture. Copy the picture into `bundle/art/`.
  PNG, PGM, and PPM only. Convert other formats to PNG during extraction.
- A named speaker passage: `# mode: dialog`, `# speaker: <id>`, and a
  `ui.characters` entry with the name and an optional portrait. Use
  `# side:` and `# mood:` when the book marks them.
- A book map: a `ui.maps` entry with the map picture in `image` and one
  spot per place, with `x` and `y` as whole percentages of the picture.
  Set `# map: <id>` on the first scene in that area and `# at: <spot>` on
  every scene set at a spot. Mark goals with `mark_spot` and clear them with
  `unmark_spot` on arrival. Add `map` to the bar buttons. Check the spot
  positions by drawing them on a copy of the picture. If the source has no
  map picture, ask the user for one before you invent the geometry.
- No tag means `prose`. A prose scene draws no picture even with an image
  tag.

## Endings

Divert to `-> END`. The player prints the house line under every ending:
`~ La tua vita e la tua missione terminano qui ~`. Write the book's ending
prose before the divert. Do not print the house line yourself.

## Emphasis markup

Convert book italics to `*text*` or `_text_`, and bold to `**text**`. A
marker opens only before a non-space character and closes only after one.
An underscore inside a word is never a marker. Ink reads `*` at line start
as a choice, so use `_italic_` there. Keep every other character verbatim.

## Approximation table

| Book mechanic | Approach |
| --- | --- |
| Equipment slots, carrying limit | item tags and modifiers; report the limit as unenforced. An extension can enforce both |
| Board, card, or dice game with its own rules | Ink choices when they are enough; otherwise propose an extension |
| Fight with rules that the combat block cannot express | the nearest engine fight; or propose an extension |
| World flags, counters | Ink variables |
| Simultaneous combats | one engine fight at a time, sequential; report |
| One-sided book combat | the engine rolls an enemy answer each round; report |
| Per-round timed effects | conditions tick at scene boundaries only; report |
| Degree-scaled damage | the engine adds degrees times `damage_per_degree`; set 0 for fixed-damage books; report any deviation |
| Bribe price | the engine action is a check only; the story branch applies the payment; report |
| Random starting stats | fixed values or a check roll; report |
| Book dice differ from the ruleset | keep the user's profile; report |
| Time limits, real-time rounds | scene boundaries and conditions; report |

Record every approximation in `CONVERSION.md`.
