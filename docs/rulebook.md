---
title: Rulebook overview
---

# Rulebook overview

A game has three files. Each one answers a different question.

| File | Question |
| --- | --- |
| `config.yaml` | What is the game called, and what does the screen show? |
| `rulebook.yaml` | Who is the character, and what are the rules? |
| `story.ink` | What happens, and what can the reader choose? |

The split lets you change one part without the others. You can rebalance a fight
in the rulebook without touching the prose. To build all three files step by
step, follow [Write your first game](first-game.md).

## The configuration

The configuration needs only a title:

```yaml
title: "The High Pass"
```

An optional `ui` block sets the bars, the names and portraits of the speakers,
and the map labels. It changes how a player presents the game and never changes
the rules. See [UI configuration](reference/ui.md).

## The rulebook

The rulebook defines everything that the engine tracks: characteristics,
abilities, items, conditions, resources, spells, and enemies. It also sets the
starting character.

This rulebook has one characteristic and one ability:

```yaml
characteristics:
  dexterity:
    name: Dexterity
    min: 1
    max: 14
    default: 10
    bonus:
      thresholds:
        - { at: 1, bonus: -2 }
        - { at: 4, bonus: -1 }
        - { at: 7, bonus: 0 }
        - { at: 10, bonus: 1 }
        - { at: 13, bonus: 2 }
abilities:
  lockpicking:
    name: Lockpicking
    characteristic: dexterity
starting_character:
  abilities: { lockpicking: 2 }
```

The keys, such as `dexterity` and `lockpicking`, are IDs. The rulebook and the
story use IDs to refer to each definition. The `name` is only for display, so you
can rename or translate it without changing the story.

## The story

The story calls engine functions to use the rules. It declares each function with
`EXTERNAL`, and the engine connects the function when the story loads.

This story works with the rulebook above:

```ink
EXTERNAL roll_check(ability, difficulty, tags, modifier)

VAR outcome = ""

The lock is old, but the door is solid.
* [Pick the lock]
    ~ outcome = roll_check("lockpicking", 10, "", 0)
    { outcome == "success" or outcome == "critical_success":
        The lock opens.
    - else:
        The lock holds.
    }
    -> END
```

The engine decides if the check succeeds. The story decides what success means.
The [Ink API](reference/ink-api.md) lists every function.

## What a check does

The reader picks the lock, and the engine does four things:

1. It rolls the dice. Without a `dice` section, that is two six-sided dice.
2. It adds the characteristic bonus. Dexterity 10 gives +1.
3. It adds the ability level. Lockpicking is at level 2.
4. It compares the total with the difficulty, 10.

So this check rolls `2d6 + 3` against 10. Items, perks, conditions, and
environments can add their own modifiers.

The dice are part of the rulebook. A `dice` section can define d20, percentile,
or keep-highest pools, and decides which rolls are critical. A story can also
pick a pool for one check. See [Dice pools](reference/yaml.md#dice-pools).

A passive check has no roll. It uses a fixed number in place of the dice, so the
reader does not know that a check happened unless it shows on the page.
[Checks and modifiers](reference/checks.md) has the full calculation.
