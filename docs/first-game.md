---
title: Write your first game
---

# Write your first game

In this tutorial you build The Cellar, a game with one dice check, one item, and
one fight. You run the game after every step.

You need stable Rust and a checkout of the oink repository. Run every command
from the root of that checkout.

## Create the game

A game is a folder with three files. Create the folder beside the checkout:

```sh
mkdir ../cellar
```

Create `../cellar/config.yaml` with the title:

```yaml
title: The Cellar
```

Create `../cellar/rulebook.yaml`. The game has no rules yet, so the file holds
an empty map:

```yaml
{}
```

Create `../cellar/story.ink`:

```ink
The cellar door is stuck.
-> END
```

Run the game:

```sh
cargo run -p oink-cli -- run ../cellar
```

The game fills the terminal and shows your sentence. The line under it,
`La tua vita e la tua missione terminano qui`, is Italian for "your life and
your mission end here". oink prints it at every ending. Press `q` to quit.

## Add a choice

Replace `story.ink`:

```ink
The cellar door is stuck.
* [Push it]
    It does not move.
    -> END
* [Go back upstairs]
    You leave the cellar for another day.
    -> END
```

A line that starts with `*` is a choice. The text in square brackets is the
label that the reader picks.

Run the game again with `--choices`, which plays your picks and prints the story
as text:

```sh
cargo run -p oink-cli -- run ../cellar --choices 1
```

The output lists both choices, picks the first one, and ends with
`It does not move.`

## Roll a check

A check needs an ability, and an ability needs a characteristic. Replace
`rulebook.yaml`:

```yaml
characteristics:
  body: { name: Body, min: 1, max: 12, default: 7, bonus: direct }

abilities:
  strength: { name: Strength, characteristic: body }
```

With `bonus: direct`, the check adds the Body value, 7, to the dice.

Replace `story.ink`:

```ink
EXTERNAL roll_check(ability, difficulty, tags, modifier)
VAR outcome = ""

The cellar door is stuck.
* [Push it]
    ~ outcome = roll_check("strength", 15, "", 0)
    { outcome == "success" or outcome == "critical_success":
        The door opens.
    - else:
        It does not move.
    }
    -> END
* [Go back upstairs]
    You leave the cellar for another day.
    -> END
```

`EXTERNAL` declares a function that the engine provides. The check rolls two
six-sided dice, adds 7, and succeeds at 15 or more.

The dice are random, so add `--seed` to get the same roll every time. Add
`--debug` to see the calculation:

```sh
cargo run -p oink-cli -- run ../cellar --seed 1 --choices 1 --debug
```

With seed 1 the door opens. Change the seed to 7, and it does not move.

## Give the reader an item

Add this section to the end of `rulebook.yaml`:

```yaml
items:
  lantern: { name: Lantern, description: A brass lantern. }
```

Replace `story.ink`:

```ink
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL add_item(id)
VAR outcome = ""

The cellar door is stuck.
* [Push it]
    ~ outcome = roll_check("strength", 15, "", 0)
    { outcome == "success" or outcome == "critical_success":
        The door opens, and a lantern hangs inside.
        ~ add_item("lantern")
    - else:
        It does not move.
    }
    -> END
* [Go back upstairs]
    You leave the cellar for another day.
    -> END
```

Run it:

```sh
cargo run -p oink-cli -- run ../cellar --seed 1 --choices 1
```

The output now has the line `Added to inventory: Lantern`. The story names the
item by its ID, `lantern`, and the engine shows the name from the rulebook.

## Add a fight

A fight needs hit points, a `combat` block for the player, and an enemy. Add
these sections to the end of `rulebook.yaml`:

```yaml
resources:
  health: { name: Health, min: 0, max: 10 }

combat:
  hp_resource: health
  attack_ability: strength
  player_defense: 12

enemies:
  rat:
    name: Cellar Rat
    hp: 4
    defense: 12
    damage: 1
    attack: { ability: strength }
```

Replace `config.yaml` to show Health in the bottom bar:

```yaml
title: The Cellar

ui:
  bottom_bar:
    stats:
      - { type: resource, name: health }
```

Replace `story.ink`:

```ink
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL add_item(id)
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
VAR outcome = ""

The cellar door is stuck.
* [Push it]
    ~ outcome = roll_check("strength", 15, "", 0)
    { outcome == "success" or outcome == "critical_success":
        The door opens, and a lantern hangs inside.
        ~ add_item("lantern")
        -> rat
    - else:
        It does not move.
        -> END
    }
* [Go back upstairs]
    You leave the cellar for another day.
    -> END

=== rat ===
# mode: combat
A rat drops from the beam.
~ start_combat("rat")
+ [Fight]
    { combat_outcome() == "won":
        The cellar is yours.
    - else:
        The rat drives you back up the stairs.
    }
    -> END
```

`=== rat ===` starts a knot, a named part of the story. `start_combat` pauses the
story there. The engine runs the fight with its own menu, then takes the
`[Fight]` choice for the reader. The text under that choice tells what happened.

Play the fight in the full-screen player:

```sh
cargo run -p oink-cli -- run ../cellar --seed 1
```

1. Press `1` to push the door. The rat appears, and the bottom bar shows
   `Health 10/10`.
2. Press `1` to attack. With seed 1 the rat hits back, and Health drops to 7.
3. Press `1` to attack again. The rat falls to 0.
4. Press Enter to leave the fight. The story ends with `The cellar is yours.`

## Next steps

You have a complete game. From here you can:

- Let the reader flee or bribe an enemy. See
  [Enemies and combat](reference/yaml.md#enemies-and-combat).
- Give an item a bonus. See [Modifiers](reference/yaml.md#modifiers).
- Add a portrait or a picture. See [Scene tags](reference/ink-api.md#scene-tags).
- Open the game as a book in the [desktop player](desktop.md#add-a-game).
- Send the game to a [Kobo](kobo.md#add-a-game) or a [Nintendo 3DS](3ds.md#add-a-game).
- Read `examples/high-pass`, a longer game that uses most of the engine.
