# Ruleset generation

Use this reference when the user has no `config.yaml` or `rulebook.yaml`.
Ask three questions, pick a template, adapt the names, and show both files
for approval before any write. The generated files then act as the user's
ruleset for the rest of the conversion.

## The questions

Ask with AskUser, in one questionnaire:

1. Which dice system? Options: `2d6 over` (classic gamebook tests, margin
   degrees), `d20 over` (d20 plus a modifier against a difficulty),
   `d% under` (percentile roll under a skill, tens degrees).
2. Which stat names? Options: template defaults, Fighting Fantasy
   (Skill, Luck, Stamina), Lone Wolf (Combat Skill, Endurance), or custom
   names from the book.
3. Which health resource? Options: Health 24, Stamina 24, Endurance 30, or
   a custom name and maximum.

Read the title from the book cover or rules page. Confirm it with the
approval step. The book's own rules text still drives the mapping phase.
The dice choice here wins over the book's dice unless the user approves a
change later. Report that approximation.

## Naming presets

Apply a preset as a rename of the template ids and display names. Keep the
template structure.

| Preset | Characteristic ids | Health id |
| --- | --- | --- |
| Fighting Fantasy | `skill`, `luck` | `stamina` |
| Lone Wolf | `combat_skill`, `willpower` | `endurance` |

Rename the health id in both files, including the ui bar stat. Lone Wolf
books roll d10 for combat. The chosen dice profile still runs. Report the
difference in `CONVERSION.md`.

## Template: 2d6 over

`rulebook.yaml`:

```yaml
difficulties:
  easy: 8
  medium: 10
  hard: 12
  formidable: 14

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

characteristics:
  skill:
    name: Skill
    min: 1
    max: 12
    default: 7
    bonus: direct
  luck:
    name: Luck
    min: 1
    max: 12
    default: 7
    bonus: direct

abilities:
  combat: { name: Combat, characteristic: skill }
  evasion: { name: Evasion, characteristic: luck }

items: {}

resources:
  health: { name: Health, min: 0, max: 24 }

starting_character:
  characteristics: { skill: 7, luck: 7 }
  abilities: { combat: 0 }
  resources: { health: 24 }
```

`config.yaml`:

```yaml
title: "TITLE"

ui:
  top_bar:
    buttons: [sheet, inventory, log, menu]
  bottom_bar:
    buttons: []
    stats:
      - { type: resource, name: health }
      - { type: conditions }
```

## Template: d20 over

`rulebook.yaml`:

```yaml
difficulties:
  easy: 10
  medium: 13
  hard: 16
  formidable: 19

dice:
  default: standard
  profiles:
    standard:
      notation: "1d20"
      direction: over
      degrees: margin
      passive: 10
      outcomes:
        - { any_max: true, outcome: critical_success }
        - { any_min: true, outcome: critical_failure }
        - { margin_at_least: 0, outcome: success }
        - { outcome: failure }

characteristics:
  prowess:
    name: Prowess
    min: 1
    max: 20
    default: 10
    bonus:
      thresholds:
        - { at: 1, bonus: -2 }
        - { at: 8, bonus: -1 }
        - { at: 10, bonus: 0 }
        - { at: 12, bonus: 1 }
        - { at: 14, bonus: 2 }
        - { at: 16, bonus: 3 }
        - { at: 18, bonus: 4 }
  wits:
    name: Wits
    min: 1
    max: 20
    default: 10
    bonus:
      thresholds:
        - { at: 1, bonus: -2 }
        - { at: 8, bonus: -1 }
        - { at: 10, bonus: 0 }
        - { at: 12, bonus: 1 }
        - { at: 14, bonus: 2 }
        - { at: 16, bonus: 3 }
        - { at: 18, bonus: 4 }

abilities:
  combat: { name: Combat, characteristic: prowess }
  stealth: { name: Stealth, characteristic: prowess }
  lore: { name: Lore, characteristic: wits }

items: {}

resources:
  health: { name: Health, min: 0, max: 20 }

starting_character:
  characteristics: { prowess: 10, wits: 10 }
  abilities: { combat: 1 }
  resources: { health: 20 }
```

`config.yaml`: the same ui block as the 2d6 template, with the book title.

## Template: d% under

`rulebook.yaml`:

```yaml
difficulties:
  easy: 20
  medium: 0
  hard: -20
  formidable: -40

dice:
  default: standard
  profiles:
    standard:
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

characteristics:
  combat_skill:
    name: Combat Skill
    min: 1
    max: 100
    default: 50
    bonus: direct
  willpower:
    name: Willpower
    min: 1
    max: 100
    default: 40
    bonus: direct

abilities:
  combat: { name: Combat, characteristic: combat_skill }
  knowledge: { name: Knowledge, characteristic: willpower }

items: {}

resources:
  health: { name: Health, min: 0, max: 20 }

starting_character:
  characteristics: { combat_skill: 50, willpower: 40 }
  abilities: { combat: 0 }
  resources: { health: 20 }
```

`config.yaml`: the same ui block as the 2d6 template, with the book title.

For an under profile, the difficulty adds to the target. A positive
difficulty makes the test easier. A negative difficulty makes it harder.

## After generation

Validate both files with the scratch-bundle load check from SKILL.md
Phase 1. Then continue the conversion. The mapping phase renames stats to
the book's names and adds the book's items through the approved diff.
