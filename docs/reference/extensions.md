---
title: Extensions
sidebar_position: 7
---

# Extensions

An extension is a script that travels inside the game. It can draw the
inventory page, and it can change what counts in a check. Extensions are
written in [Rhai](https://rhai.rs/book/), a small language that runs inside the
player. A script cannot read files, use the network, or start programs.

The terminal player and the desktop player run extensions. The Kobo player and
the 3DS player refuse a game that has one, and say why.

[`examples/backpack`](https://github.com/fabriziosestito/oink/tree/main/examples/backpack)
is a complete example: a backpack with slots, where only worn gear counts.

## Declaration

```yaml
# config.yaml
extensions:
  - id: backpack
    script: extensions/backpack.rhai
    replaces: inventory
```

| Field | Default | Meaning |
| --- | --- | --- |
| `id` | Required | Names the extension in saves and in error messages. Do not change it after a release |
| `script` | Required | The script file, relative to the bundle directory |
| `replaces` | Absent | The page that the script draws. The only value is `inventory`. One extension can replace a page |
| `pictures` | Empty | Pictures that only the script names. `oink pack` adds them to the archive |

A picture that the rulebook or the story already uses does not go in
`pictures`. Put the values that an item needs, such as its size, in the
[`data`](yaml.md#items) map of the item.

## Functions

The engine calls these functions. Each one is optional, but a script with
`replaces` needs `view`.

| Function | Returns | When it runs |
| --- | --- | --- |
| `init(hero)` | The first state | A new game |
| `update(state, hero)` | The new state | After each step of the story and of a fight |
| `view(state, hero)` | The page | When the player draws the page |
| `input(state, hero, action)` | The new state | When the reader selects something on the page |
| `item_active(state, hero, id)` | `true` or `false` | In each check and each hit, for each carried item |
| `check_modifiers(state, hero, check)` | A list of `#{ source, value }` | In each check of the hero |

The state is an object map, such as `#{ worn: [] }`. It can hold text, integers,
booleans, lists, and maps. The engine saves it with the game. Only `init`,
`update`, and `input` can change it. Statements outside a function never run.

An item that is not active adds no modifiers and no weapon damage. It stays in
the inventory. Each entry of `check_modifiers` shows its `source` in the
breakdown of the check. `check` has the fields `ability` and `tags`. The checks
of an enemy do not call the script.

`hero` is a copy of the character, so a change to it has no effect:

| Field | Content |
| --- | --- |
| `items` | A list of maps with `id`, `count`, `name`, `description`, `image`, `weight`, `tags`, `consumable`, `damage`, `modifiers`, and `data` |
| `characteristics`, `abilities` | Maps from an ID to its value or level |
| `resources` | A map from an ID to `#{ value, max }` |
| `perks`, `conditions` | Lists of IDs |
| `level` | The level |

## Components

`view` returns one component. The script says what is on the page, and each
player decides how it looks.

| Component | Shows |
| --- | --- |
| `heading(text)`, `text(text)` | Text. Set `dim` on a `text` to make it quiet |
| `button(label, action)` | A button |
| `bar(label, value, max)` | A bar |
| `picture(image, alt)` | A picture. The terminal player shows the `alt` text |
| `list(entries)` | Lines made with `entry(label, action)`. Optional fields: `detail`, `selected` |
| `row(children)`, `column(children)` | Components side by side, or one below the other. A row stacks when it is too narrow |
| `board(columns, rows, pieces)` | Pieces at free places |

A board has 1 to 24 columns and rows. `piece(x, y, width, height, label)` puts a
piece of any size on it, so a grid, a deck of cards, and a figure with slots are
all boards. A later piece covers an earlier one, and a piece that is fully
covered is not selectable. Optional fields are `action`,
`image`, `selected`, and `dim`:

```js
fn view(state, hero) {
    let sword = piece(0, 1, 1, 3, "Sword");
    sword.action = "take:sword";
    sword.selected = state.held == "sword";
    board(4, 4, [sword])
}
```

An action is a text that the script chooses. The engine passes it to `input`
only when the current page offers it. Design for a tap and not for a drag,
because a reader can use the arrow keys.

## Limits and errors

A call can use 500,000 script steps and 32 nested calls. A text holds at most
16 KB, and a list or a map holds at most 2048 entries. A page holds at most 600
parts, in at most 8 levels. Numbers are 32-bit integers.

An error names the extension and the problem. A script that does not load stops
the game at the start. When `view` fails, the player shows the error and its
normal inventory. When a check function fails, the check fails as a story error.
