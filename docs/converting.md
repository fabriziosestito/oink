---
title: Convert a gamebook
sidebar_position: 7
---

# Convert a gamebook

The `convert-gamebook` skill turns an existing gamebook into a playable oink
bundle. It reads a PDF, EPUB, HTML, or text file. It writes `story.ink`,
`rulebook.yaml`, `config.yaml`, and an `art` folder into a bundle directory.
The existing CLI playtests the result. The skill lives in
[.agents/skills/convert-gamebook](https://github.com/fabriziosestito/oink/blob/main/.agents/skills/convert-gamebook/SKILL.md).
Ask your coding agent to convert a gamebook, and the skill loads.

## What the skill asks

The skill asks a few questions before it starts:

1. The source book path.
2. The target bundle directory.
3. The `config.yaml` path (title and ui) and the `rulebook.yaml` path
   (ruleset). One directory that holds both files is accepted.

If you have no ruleset files, the skill generates them. It asks for
the dice system (2d6 over, d20 over, or d% under), the stat names, and the health
resource. It shows both files for approval before it
writes them.

## What it converts

- Every numbered section becomes an Ink knot. Choices become Ink choices
  with diverts. Book conditions become guards.
- Tests become [checks](reference/checks.md) with your rulebook abilities
  and difficulties.
- Items become [inventory](reference/state.md) calls. Missing item
  definitions go into a rulebook diff that you approve first.
- Pictures are extracted into the bundle `art` folder. A section with a
  picture gets the `# mode: image` and `# image: art/<file>` tags. The
  `# alt:` tag names the picture for a player that cannot draw it. See the
  [Ink API](reference/ink-api.md#scene-tags).
- Fights and key checks get the `# dice: overlay` tag, which shows the dice
  of each roll.
- Character creation uses point pools, presets, or direct stat values, as
  your rulebook supports.

## Combat

Each book fight becomes one engine fight. The skill writes three parts:

- One enemy in the `enemies:` section of `rulebook.yaml`, with the numbers
  from the book.
- The `combat:` block in `rulebook.yaml`. It sets the player side of every
  fight.
- One knot with the `# mode: combat` tag. The knot calls
  `~ start_combat("<enemy>")` and ends with one placeholder choice.

```ink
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

The engine runs the rounds through its own action menu. The reader never sees
the placeholder choice. The engine takes that choice when the fight ends, so
the outcome branches in its body read `combat_outcome()`. A lost fight does
not end the story. The `lost` branch holds the defeat text of the book.

### The combat block

```yaml
combat:
  hp_resource: health
  attack_ability: combat
  player_defense: 14
  damage_per_degree: 0
  flee: { ability: evasion, difficulty: 14 }
```

A rulebook with enemies must set `hp_resource`, `attack_ability`, and
`player_defense`. If one is missing, the bundle does not load.

Always write `damage_per_degree`. The default is 1, which adds damage for each
degree of success. If the book deals fixed damage, set it to 0.

Escape choices stay where the book offers them. The enemy sets
`actions.flee: true`, and the `flee` rule in the `combat:` block names the
check. The `fled` branch goes to the escape section of the book. See
[Enemies and combat](reference/yaml.md#enemies-and-combat) for every field.

### Events during a fight

Some fights change before they end. For example, a bite poisons the hero, or
the hero has four rounds to win. The skill turns each event into a trigger and
registers it before `start_combat`:

```ink
~ add_combat_trigger("poison", "player_damage", 2, 0)
~ start_combat("snake")
```

A trigger that fires ends the fight with the `interrupted` outcome. The
outcome branches then read `combat_trigger()`, which returns the name of the
trigger. See [Combat triggers](reference/ink-api.md#combat-triggers) for the
trigger kinds and the order of the tests.

The skill reports every approximation in `CONVERSION.md` inside the bundle.

## Mechanics that need a script

Some books have a mechanic that Ink and the rulebook cannot express, such as a
pack with slots, a card game, or a duel with its own rules. The skill lists each one
and offers an approximation or an [extension](reference/extensions.md). If you
choose the extension, the
[write-extension](https://github.com/fabriziosestito/oink/blob/main/.agents/skills/write-extension/SKILL.md)
skill writes the script and tests it. You can also ask for that skill on its own:
describe what the reader sees and what each tap does.

## Playtest

The skill drives the CLI, not a new engine tool. It runs
`oink run BUNDLE --seed N --choices ... --plain` once for each walk, which is
one scripted path through the story. The walks cover:

- A load test.
- Every main route and every character creation branch.
- Every item pickup and use.
- One win and one loss for each fight.
- One walk for each trigger route of a fight.

Each combat walk also looks for text that the engine prints during a fight:
the `[combat]` status line, a line of the round log, and the action menu. A
seed search finds a seed for each outcome that depends on dice. A static audit
makes sure that every divert target exists and that every converted section is
reachable. The skill fixes the bundle until every walk passes.

## Limits

The skill makes no engine changes. It keeps your prose verbatim and your
dice profiles unless you approve a change. Equipment slots and carrying
limits have no engine support. The skill approximates them with item tags and
reports each one, or proposes an [extension](reference/extensions.md). Story flags and counters become Ink variables, which the
engine exposes and saves. A book map becomes a map with a label. To show the
reader's place on it, add the map picture and its spots yourself. See
[Maps](reference/ui.md#maps).

## Copyright

Convert books you own, for personal use. Do not redistribute a converted
copyrighted book. The skill writes this note into every conversion report.
