---
title: UI configuration
sidebar_position: 6
---

# UI configuration

A game bundle sets its presentation in the optional `ui` block of
`config.yaml`. The block changes how a player presents the game. It does not
change the story or the rules. Every player reads the same block. The engine
never reads it. The `--plain` transcript ignores it.

A bundle without the block uses the player defaults. The block is not
required.

The block has five parts. `top_bar` and `bottom_bar` set the two bars.
Each bar lists the values to show and the fixed-page buttons to draw.
`characters` names the characters a scene can show. `maps` names the map
pages. `pages` names the pages that extensions draw. The block does not set the page sizes, the sheet order, or the
palettes. Those are fixed player choices.

## Example

```yaml
title: "The High Pass"

ui:
  top_bar:
    buttons: [sheet, map, inventory, log, menu]

  bottom_bar:
    buttons: []
    stats:
      - { type: resource, name: focus }
      - { type: conditions }
      - { type: level }

  characters:
    keeper:
      name: The Shrine-Keeper
      portrait: art/keeper.png
      moods:
        calm:
          portrait: art/keeper-calm.png
          style: dim
    oka:
      name: Oka

  maps:
    ravine:
      label: The Ravine
      image: art/map.png
      spots:
        cairn: { label: Warning cairn, x: 54, y: 71 }
        shrine: { label: The shrine, x: 68, y: 32 }
```

## The bars

`top_bar` and `bottom_bar` each have three fields. `stats` lists the values
in display order. `buttons` lists the fixed-page buttons in display order.
`hidden` hides the bar on every page when it is `true`. It defaults to
`false`. A player draws each bar with its values on the left and its buttons
on the right. A hidden bar takes no space.

`stats` is a list of values. Each value has a `type`. The `resource` and
`characteristic` types also take a `name`. The types are:

- `resource` shows a live resource value such as `Focus 5/5`. It needs a
  `name` that exists in `rulebook.yaml`.
- `characteristic` shows a live characteristic value such as `Intellect 5`.
  It needs a `name` that exists in `rulebook.yaml`.
- `level` shows the character level. It takes no `name`.
- `conditions` shows the active condition names. It takes no `name`. A
  player hides the value when the character has no conditions.

A `name` on `level` or `conditions` is an error. A missing `name` on
`resource` or `characteristic` is also an error. A player hides a `level`
value when the rulebook has no `levelling` block.

`buttons` is a list of fixed-page buttons. The values are `sheet`, `map`,
`inventory`, `log`, `menu`, and each new page of [`pages`](#pages). A name can
appear once in a bar. The default for `bottom_bar` is all of them. The default for `top_bar` is
an empty list. An empty list draws no buttons. The buttons open the fixed
pages. The buttons do not depend on the mode of the scene.

A player with little room can draw fewer buttons than the list holds. If the
Kobo player has more than two buttons, it shows the first one and puts the rest
in a menu. See [Kobo](../kobo.md#play).

## Characters

`characters` names the characters a scene can show. The key is the id from the
`# speaker: <id>` and `# portrait: <id>` tags. See the
[scene tags](ink-api.md#scene-tags). Each entry has a `name` and two optional
fields.

`name` is the display name. It is required. `portrait` is the path of a
picture file, relative to the bundle directory. A player that draws pictures
loads the file when a scene shows the character.

`moods` maps a mood id to a variant. The key is the id from the
`# mood: <id>` tag. A variant has an optional `portrait` and an optional
`style`. A missing portrait falls back to the base portrait of the character.
The style applies to the prose of the scene. The values are `normal`, `bold`,
`italic`, and `dim`. The default is `normal`.

When a character has no portrait file, or the file does not read, a player
draws the name only. A terminal without a graphics
protocol also draws the name only. That terminal shows the alt text of a
scene picture in place of the picture. An id that is not in the block falls
back to the raw id as the display name.

## Maps

`maps` names the map pages. The key is the id from the `# map: <id>` tag.
Each entry has a `label` and two optional fields.

`label` is the display name. It is required. The map page draws the label
above the map. An id that is not in the block falls back to the raw id as
the label.

`image` is the path of the map picture, relative to the bundle directory.
The map page draws the picture with a bullseye where the character is and a
numbered disc on each marked spot. A list under the picture names the place
of the character and each number. A player that draws no pictures, or a map
without a picture, shows the list only.

`spots` names the places on the map. The key is the spot id that the story
uses in the `# at: <spot>` tag and in `mark_spot`. See the
[map marks](ink-api.md#map-marks). Each spot has three required fields.
`label` is the display name of the spot. `x` and `y` place the spot on the
picture. They are whole percentages of the picture width and height, from 0
to 100. The point `x: 0, y: 0` is the top left corner, and `x: 100, y: 100`
is the bottom right corner. A spot id that is not in the block falls back to
the raw id as the label.

## Pages

`pages` shows the page of an [extension](extensions.md) as a standard page, or
adds a new page with its own button:

```yaml
extensions:
  - { id: backpack, script: extensions/backpack.rhai }
  - { id: spells, script: extensions/spells.rhai }

ui:
  pages:
    inventory: backpack
    spells: { extension: spells, title: Spells, icon: star }
  top_bar:
    buttons: [inventory, spells, sheet, log, menu]
```

The standard pages `sheet`, `map`, and `inventory` take only the `id` of an
extension. Any other name is a new page, and a game can have two. The names `log`,
`menu`, `story`, and `picture` are taken.

| Field of a new page | Default | Meaning |
| --- | --- | --- |
| `extension` | Required | The `id` of the extension that draws the page |
| `title` | Required | The title of the page and the label of its button |
| `icon` | `book` | The icon of the button in the desktop player: `book`, `flask`, `key`, `people`, `quill`, or `star` |

A bar with its own `buttons` list shows a new page only when the list names it.

## Fixed pages and modes

The player has five fixed pages: `sheet`, `map`, `inventory`, `log`, and
`menu`. A bar button opens one fixed page. The terminal player also opens
each fixed page from a key. The pages do not change between scenes. The map
page shows the map that the `# map: <id>` tag of the active scene sets.

The story sets the scene layout in Ink. The `# mode: <id>` tag picks one of
four layouts: `prose`, `dialog`, `image`, and `combat`. The default is
`prose`. The `ui` block cannot change the layout. See the [scene tags](ink-api.md#scene-tags) for the
tags that each layout reads.

## Fixed player choices

Some numbers and colors are fixed in the player, so the `ui` block does not
set them:

- The inventory shows 8 items on one page.
- The session log keeps 50 entries.
- The menu has 3 numbered save slots.
- The character sheet has five groups in this order: characteristics,
  abilities, perks, conditions, and spells.
- The e-ink palette is fixed at four Gray4 tones: paper `15`, ink `0`, dim
  `7`, and accent `4`.
- The terminal palette is fixed. The `NO_COLOR` environment variable switches
  the terminal player to monochrome.

## Defaults

A stat needs a `type`, a character needs a `name`, and a map needs a
`label`. A spot needs a `label`, an `x`, and a `y`. Every other field is
optional. A missing field keeps its default.
A missing or empty block keeps every default. An unknown field in the block
is an error. A misspelled field name is an unknown field, so it stops the
player.

## Errors

The player stops with an error when the block has any of these problems:

- YAML that does not parse.
- An unknown field.
- A `resource` or `characteristic` without a `name`.
- A `level` or `conditions` with a `name`.
- A `name` that is not in the rulebook.
- An unknown stat type.
- A bar with an unknown or repeated button.
- A character without a `name`.
- A map without a `label`.
- A spot without a `label`, an `x`, or a `y`.
- A spot `x` or `y` that is not a whole number from 0 to 100.
- An unknown mood style.
- A page with an unknown extension, a taken name, or an unknown icon.
- A new page without a `title`, or a standard page with a `title` or an `icon`.
- More than two new pages.

## Demo

The demo bundle sets every block in `examples/high-pass/config.yaml`.
