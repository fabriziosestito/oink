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

The block has four parts. `top_bar` and `bottom_bar` set the two bars. They
list the values to show and the fixed-page buttons to draw. `characters`
names the speakers a scene can show. `maps` names the map pages. Page sizes,
the sheet order, and the palettes are fixed player choices, so the block
does not set them.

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

`stats` is a list. Each value has a `type` and, for two of the types, a
`name`. The types are:

- `resource` shows a live resource value such as `Focus 5/5`. It needs a
  `name` that exists in `rulebook.yaml`.
- `characteristic` shows a live characteristic value such as `Intellect 5`.
  It needs a `name` that exists in `rulebook.yaml`.
- `level` shows the character level. It takes no `name`.
- `conditions` shows the active condition names. It takes no `name`. It
  hides itself when the character has no conditions.

A `name` on `level` or `conditions` is an error. A missing `name` on
`resource` or `characteristic` is an error too. A player hides a `level`
value when the character cannot level up.

`buttons` is a list of fixed-page buttons. The values are `sheet`, `map`,
`inventory`, `log`, and `menu`. A name can appear once. The default for
`bottom_bar` is all five buttons. The default for `top_bar` is an empty
list. An empty list draws no buttons. The buttons open the fixed pages. They
do not depend on the mode of the scene.

## Characters

`characters` names the people a scene can show. The key is the id from the
`# speaker: <id>` and `# portrait: <id>` tags. See the
[scene tags](ink-api.md#scene-tags). Each entry has a `name` and two optional
fields.

`name` is the display name and is required. `portrait` is a picture file,
relative to the bundle directory. A player that draws pictures loads the file
when a scene shows the character.

`moods` maps a mood id to a variant. The key is the id from the
`# mood: <id>` tag. A variant has an optional `portrait` and an optional
`style`. A missing portrait falls back to the base portrait of the character.
The style applies to the prose of the scene. The values are `normal`, `bold`,
`italic`, and `dim`. The default is `normal`.

A character without a portrait file, or with a file that does not read, draws
with the name only. A terminal without a graphics protocol draws the name
only too, and shows the alt text of a scene picture in its place. An id that
is not in the block falls back to the raw id as the display name.

## Maps

`maps` names the map pages. The key is the id from the `# map: <id>` tag.
`label` is the display name and is required. The map page draws the label and
the locations the current scene offers. An id that is not in the block falls
back to the raw id as the label.

## Fixed pages and modes

The player has five fixed pages: `sheet`, `map`, `inventory`, `log`, and
`menu`. A bar button opens one of them, and the terminal player also opens
each from a key. The pages do not change between scenes. The map page shows
the map of the active scene, which the `# map: <id>` tag sets.

The scene layout is a story choice, not a configuration choice. The
`# mode: <id>` tag picks one of four layouts: `prose` (the default),
`dialog`, `image`, and `combat`. The story picks the layout in Ink. The `ui`
block cannot change it. See the [scene tags](ink-api.md#scene-tags) for the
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

Every field is optional. A missing field keeps its default. A missing or
empty block keeps every default too. Unknown fields in the block are errors,
so a typo fails instead of passing in silence.

## Errors

The player stops with an error when the block has bad YAML, an unknown
field, a `resource` or `characteristic` without a `name`, a `level` or
`conditions` with a `name`, a `name` that is not in the rulebook, an unknown
stat type, a bottom bar with an unknown or repeated button, a character
without a `name`, a map without a `label`, or a mood style that is not known.

## Demo

The demo bundle sets every block in `examples/high-pass/config.yaml`.
