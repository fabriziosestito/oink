---
title: Extensions
sidebar_position: 7
---

# Extensions

An extension is a script that travels inside the game. It can draw a page,
change what counts in a check, and run a minigame or a fight that the story
opens. Extensions are written in [Rhai](https://rhai.rs/book/), a small language that runs inside the
player. A script cannot read files, use the network, or start programs.

Every player runs extensions, so one game file works on all of them.

To have an agent write one, describe what the reader sees and what each tap does.
The [`write-extension`](https://github.com/fabriziosestito/oink/blob/main/.agents/skills/write-extension/SKILL.md)
skill writes the script from a template and tests it.

[`examples/sealed-tower`](https://github.com/fabriziosestito/oink/tree/main/examples/sealed-tower)
is a complete example: a backpack with slots, where only worn gear counts, a new
page of spells, a lock that the reader picks, a duel with its own rules, and a page that creates
the character.

## Declaration

```yaml
# config.yaml
extensions:
  - id: backpack
    script: extensions/backpack.rhai

ui:
  pages:
    inventory: backpack
```

The script does not say where its page appears. To show it as a standard page or
behind a new button, name it in [`ui.pages`](ui.md#pages). The story can also
open it, as in a [minigame](#minigames). One script can do both, with one state.

| Field | Default | Meaning |
| --- | --- | --- |
| `id` | Required | Names the extension in saves and in error messages. Do not change it after a release |
| `script` | Required | The script file, relative to the bundle directory |
| `pictures` | Empty | Pictures that only the script names. `oink pack` adds them to the archive |

A picture that the rulebook or the story already uses does not go in
`pictures`. Put the values that an item needs, such as its size, in the
[`data`](yaml.md#items) map of the item.

## Functions

The engine calls these functions. Each one is optional, but a script in
`ui.pages` needs `view`, and a script that the story opens needs `start`, `view`,
and `input`.

| Function | Returns | When it runs |
| --- | --- | --- |
| `init(hero)` | The first state | A new game |
| `start(state, hero, argument)` | The new state | When the story opens the extension |
| `update(state, hero)` | The new state | After each step of the story and of a fight, and after a page changes the character |
| `view(state, hero)` | The page | When the player draws the page |
| `input(state, hero, action)` | The new state | When the reader selects something on the page |
| `item_active(state, hero, id)` | `true` or `false` | In each check and each hit, for each carried item |
| `check_modifiers(state, hero, check)` | A list of `#{ source, value }` | In each check of the hero |

The scripts can also use the functions of Rhai for text, lists, and maps. They have no
decimal numbers. A function in a call, such as `list.filter(|item| item.count > 1)`,
sees only its own arguments. Use a `for` loop when it needs another variable.

The state is an object map, such as `#{ worn: [] }`. It can hold text, integers,
booleans, lists, and maps. The engine saves it with the game. Only `init`,
`start`, `update`, and `input` can change it. Statements outside a function never run.

An item that is not active adds no modifiers and no weapon damage. It stays in
the inventory. Each entry of `check_modifiers` shows its `source` in the
breakdown of the check. `check` has the fields `ability` and `tags`. The checks
of an enemy do not call the script.

`hero` is a copy of the character, so a change to it has no effect. To change
the character, call a [function of the rules](#dice-rules-and-changes):

| Field | Content |
| --- | --- |
| `items` | A list of maps with `id`, `count`, `name`, `description`, `image`, `weight`, `tags`, `consumable`, `damage`, `resources`, `modifiers`, and `data` |
| `characteristics`, `abilities` | Maps from an ID to its value or level. An ability that the character does not have is 0 |
| `resources` | A map from an ID to `#{ value, max }` |
| `perks`, `conditions` | Lists of IDs |
| `level` | The level |
| `points` | The points to spend: `characteristic`, `ability`, and `perk` |
| `busy` | `true` on a page of `ui.pages` while a fight or an extension runs, and after the end of the story |
| `map` | On a page of `ui.pages`, the map of the scene: `id`, `label`, `image`, `here`, and `marked`. `()` when there is none, and in every other call |

`here` is the spot of the character, or `()`. `marked` is the list of spots that
the story marked. A spot has `id`, `label`, `x`, and `y`, as in
[`maps`](ui.md#maps). `x` and `y` are `()` for a spot that the map does not name.

## Dice, rules, and changes

These functions work only in `start` and `input`, except `enemy` and
`definitions`, which work everywhere. They use the same dice as the story, so a seed and a save repeat the
same rolls.

| Function | Returns | Behavior |
| --- | --- | --- |
| `roll(sides)` | The number | Rolls one die of 1 to 65535 sides |
| `roll_check(ability, difficulty, tags, modifier)` | A map | Makes a check of the hero, with the same arguments as [`roll_check` in Ink](ink-api.md#checks) |
| `spend_resource(id, amount)` | `true` or `false` | Pays the full amount, or changes nothing and returns `false` |
| `damage_resource(id, amount)` | The new value | Takes the amount, and stops at the minimum |
| `restore_resource(id, amount)` | The new value | Adds the amount, and stops at the maximum |
| `add_item(id)` | Nothing | Adds one item |
| `remove_item(id)` | Nothing | Removes all items with this ID |
| `use_item(id)` | `true` or `false` | Uses one consumable: applies its effects and removes it. Returns `false` when the item is not consumable or the hero has none |
| `spend_point(kind, id)` | `true` or `false` | Spends one point of the kind `characteristic`, `ability`, or `perk`. Returns `false` when it cannot |
| `apply_preset(id)` | `true` or `false` | Replaces the character with a preset of the rulebook |
| `reset_character()` | Nothing | Starts the [creation](yaml.md#character-creation) again, with no items |
| `definitions(kind)` | A list of maps | Reads each `characteristic`, `ability`, `perk`, or `preset` of the rulebook: `id`, `name`, and `description`. A characteristic also has `min` and `max`, and an ability has `characteristic` |
| `enemy(id)` | A map | Reads an enemy of the rulebook: `name`, `description`, `image`, `hp`, `defense`, `damage`, and `attack` with `ability` and `level` |

The map of `roll_check` has `success`, `outcome`, `score`, `target`, `margin`,
`degrees`, `dice`, and `breakdown`. The check includes the gear and the
`check_modifiers` of every extension, which see their states from before the
call. The player does not show this check, so put its result on the page.

A change counts at once, but the `hero` argument keeps its old values until the
next call. The player logs each change like one from the story. When `start` or
`input` fails, or the `update` after it, all the changes are undone.

A page of `ui.pages` can change the character only while the story waits for a
choice. When `hero.busy` is `true`, each function that changes the character fails, so
leave out the button. The choices on the page of the story stay as they are until the
next step.

## Minigames

The story opens an extension and waits until the script ends it. While it waits,
the same extension in `ui.pages` shows its page but takes no action.

| Ink function | Return value | Behavior |
| --- | --- | --- |
| `start_extension(id, argument)` | void | Calls `start` with the text `argument`, and pauses the story |
| `extension_outcome()` | string | How the last extension ended. Empty before the first one ends and while one runs |

As in a [fight](ink-api.md#combat), the knot must end with one placeholder
choice. The reader never sees it, and its body reads the outcome:

```text
EXTERNAL start_extension(id, argument)
EXTERNAL extension_outcome()

=== side_door ===
The side door has an old lock.
~ start_extension("lockpick", "3")
+ [Play]
    { extension_outcome() == "open":
        The door swings open.
    - else:
        The door stays shut.
    }
    -> hall
```

The script ends the game when `input` sets `state.outcome` to a text. The story
goes on at once, so show a result in the story or behind a button. The engine
takes the outcome out of the state, and ignores one that another function sets. The text of the knot stays above the page
until the script ends. Tags on this knot have no effect. Put `# map:`, `# image:`,
and `# dice: overlay` on the scene before it. While the game runs, its page must
offer at least one action.

```js
fn start(state, hero, argument) {
    #{ secret: roll(6), tries: parse_int(argument) }
}

fn view(state, hero) {
    let parts = [bar("Tries", state.tries, 3)];
    for number in 1..7 {
        parts.push(button("" + number, "guess:" + number));
    }
    column(parts)
}

fn input(state, hero, action) {
    state.tries -= 1;
    if action == "guess:" + state.secret {
        state.outcome = "open";
    } else if state.tries == 0 {
        state.outcome = "shut";
    }
    state
}
```

For a custom fight, keep the life of the enemy in the state, and use
`damage_resource` for the hero:

```js
fn input(state, hero, action) {
    let foe = enemy("wolf");
    let check = roll_check("might", foe.defense, "", 0);
    if check.success { state.life -= 3; }
    if state.life <= 0 {
        state.outcome = "won";
    } else if damage_resource("health", foe.damage) == 0 {
        state.outcome = "lost";
    }
    state
}
```

## Components

`view` returns one component. The script says what is on the page, and each
player decides how it looks.

| Component | Shows |
| --- | --- |
| `heading(text)`, `text(text)` | Text. Set `dim` on a `text` to make it quiet |
| `button(label, action)` | A button |
| `bar(label, value, max)` | A bar |
| `picture(image, alt)` | A picture, or the `alt` text when the player cannot draw it |
| `list(entries)` | Lines made with `entry(label, action)`. Optional fields: `detail`, `selected` |
| `row(children)`, `column(children)` | Components side by side, or one below the other. A row stacks when it is too narrow |
| `board(columns, rows, pieces)` | Pieces at free places |

A board has 1 to 24 columns and rows. `piece(x, y, width, height, label)` puts a
piece of any size on it, so a grid, a deck of cards, and a figure with slots are
all boards. A later piece covers an earlier one. The reader cannot select a piece that one
later piece covers completely. Optional fields are `action`,
`image`, `selected`, and `dim`:

```js
fn view(state, hero) {
    let sword = piece(0, 1, 1, 3, "Sword");
    sword.action = "take:sword";
    sword.selected = state.held == "sword";
    board(4, 4, [sword])
}
```

A player that draws `image` leaves out the label. The terminal player draws pictures
only in a terminal with a graphics protocol, and shows the label in any other one and on a very small piece, so
give every piece a label. The Kobo player shows the label on the key of a piece
that has an action. Keep the label short, and use words where a sign such as `+`
says too little. The 3DS player puts boards, buttons, and lists on the touch screen and the rest
on the reading page. A label that does not fit its piece shows there in full.

An action is a text that the script chooses. The engine passes it to `input`
only when the current page offers it. Design for a tap and not for a drag,
because a reader can use the arrow keys.

## Test a script

`oink extension` shows a page as text, with its actions and the state of the script:

```sh
cargo run -p oink-cli -- extension examples/sealed-tower backpack --choices 5,3,1 --actions take:rod,wear:hand
```

Without an `id`, it shows the extension that the story opened, so `--choices` must
lead to it. `--explore` takes random actions in many walks, each with its own seed. It
counts the outcomes, and names the seed and the actions that repeat an error:

```sh
cargo run -p oink-cli -- extension examples/sealed-tower --choices 5,3,1,4 --explore 2000
```

`--seed` changes the dice. The command fails when the script fails, or when a page
names a picture that `oink pack` leaves out.

## Limits and errors

| Limit | Value |
| --- | --- |
| Script file | 64 KB |
| Extensions in a game | 16 |
| One choice or one tap, for all the scripts together | 500,000 steps, 5 seconds, and 32 MB of memory |
| Calls inside each other | 12 |
| Variables in one function | 32 |
| One value | 128 KB of text, 2048 list entries, and 6000 map fields, with everything inside it |
| The state | 64 KB, and 32 lists or maps inside each other |
| A page | 600 parts, 8 levels, 24 boards, 16 KB and 1000 lines of text |
| A row | 24 children |
| A label, a heading, and the `alt` of a picture | 200 characters |
| The `detail` of an entry | 1000 characters |
| A number | 32 bits |

An expression with very many levels does not load. Divide it into variables. An
action has 1 to 200 characters in one line. A line break in a label becomes a space, because only
`text(text)` has more than one line. `hero` counts as one value, with the
descriptions of all its items.

An error names the extension and the problem. A script that does not load stops
the game at the start. When `view` fails on a standard page, the player shows the error and
its own page. A new page shows the error. When `input`
fails in a minigame, the player shows the error and the game stays where it was. When
`start`, `update`, or a check function fails in a step of the story, the player shows
the error and the story stays at the choice before it. `oink run --plain` stops at
the first error.
