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
         "win": "56", "escape": "4"}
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

The engine has no combat system. Express each fight as a loop of scenes
that spend a health-like resource. Enemy health lives in an Ink variable.
One shared variable per enemy is enough when fights never overlap.

```ink
VAR imp_hp = 6
VAR outcome = ""

=== section_3 ===
# dice: overlay
A cave imp blocks the tunnel.
+ [Fight]
    -> combat_imp
+ [Flee to the ridge]
    -> section_4

=== combat_imp ===
# dice: overlay
~ outcome = roll_check("combat", 14, "", 0)
{ outcome == "success" or outcome == "critical_success":
    ~ imp_hp = imp_hp - 2
    { imp_hp <= 0:
        The imp falls. The tunnel opens. -> section_6
    - else:
        The imp reels, still standing. -> combat_imp
    }
- else:
    { spend_resource("health", 6):
        { resource("health") <= 0:
            -> death_imp
        - else:
            The imp claws you. -> combat_imp
        }
    - else:
        -> death_imp
    }
}

=== death_imp ===
The imp's claws find your heart. -> END
```

Rules for the recipe:

- Set the check difficulty from the enemy attack number. With a `bonus:
  direct` skill characteristic, the score is dice plus skill, so pick a
  difficulty that makes the fight contested. A difficulty at or below the
  skill plus the minimum dice roll can never fail.
- Damage per hit: the book's fixed wound value, or 2 when the book compares
  attack strengths. Use `check_degrees()` for degree-based damage only when
  the profile defines degrees.
- `spend_resource` is all-or-nothing above the minimum. A payment that lands
  exactly on the minimum succeeds, so check `resource("health") <= 0` after
  every payment and divert to death.
- Reset the enemy variable before each fight when the same enemy can appear
  again. Use one variable per enemy otherwise.
- Keep escape choices where the book offers them.
- Call `end_scene()` on a round boundary only when timed conditions must
  advance during the fight.

## Inventory

| Book mechanic | oink call |
| --- | --- |
| Pick up an item | `add_item(id)`; repeated adds form a stack |
| Drop or lose an item | `remove_item(id)` (drops the whole stack) |
| Eat, drink, apply | `use_item(id)` for a consumable |
| Gate on ownership | `has_item(id)` guard |
| Item bonus | `modifiers` on the rulebook item |
| Item picture | `image: art/<file>` on the rulebook item |

Every item id needs a rulebook definition. Add missing items through the
approved diff. The engine has no equipment slots and no carrying limit.
Report both as approximations when the book enforces them.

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
- A book flag or counter: an Ink `VAR`. The engine has no world-state API.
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
- A book map: a `ui.maps` entry and `# map: <id>` on the scenes in that
  area. Map geometry is not supported. Report it.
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
| Equipment slots, carrying limit | item tags and modifiers; report the limit as unenforced |
| World flags, counters | Ink variables |
| Simultaneous combats | one loop per enemy, sequential; report |
| Random starting stats | fixed values or a check roll; report |
| Book dice differ from the ruleset | keep the user's profile; report |
| Map geometry | label and markers only; report |
| Time limits, real-time rounds | scene boundaries and conditions; report |

Record every approximation in `CONVERSION.md`.
