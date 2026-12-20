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

The block has four parts. `top_bar` and `bottom_bar` set the two bars.
Each bar lists the values to show and the fixed-page buttons to draw.
`characters` names the characters a scene can show. `maps` names the map
pages. The block does not set the page sizes, the sheet order, or the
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
`inventory`, `log`, and `menu`. A name can appear once in a bar. The
default for `bottom_bar` is all five buttons. The default for `top_bar` is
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
`label` is the display name. It is required. The map page draws the label
and the locations that the current scene offers. An id that is not in the
block falls back to the raw id as the label.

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
`label`. Every other field is optional. A missing field keeps its default.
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
- An unknown mood style.

## Demo

The demo bundle sets every block in `examples/high-pass/config.yaml`.
