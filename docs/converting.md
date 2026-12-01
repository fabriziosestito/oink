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
Ask Droid to convert a gamebook, and the skill loads.

## What the skill asks

The skill asks a few questions before it starts:

1. The source book path.
2. The target bundle directory.
3. The `config.yaml` path (title and ui) and the `rulebook.yaml` path
   (ruleset). One directory that holds both files is accepted.

If you have no ruleset files, the skill generates them. It asks three more
questions: the dice system (2d6 over, d20 over, or d% under), the stat
names, and the health resource. It shows both files for approval before it
writes them.

## What it converts

- Every numbered section becomes an Ink knot. Choices become Ink choices
  with diverts. Book conditions become guards.
- Tests become [checks](reference/checks.md) with your rulebook abilities
  and difficulties.
- Items become [inventory](reference/state.md) calls. Missing item
  definitions go into a rulebook diff that you approve first.
- Pictures are extracted into the bundle `art` folder. A section with a
  picture gets the `image` layout and an `# image:` tag. See the
  [Ink API](reference/ink-api.md#scene-tags).
- Character creation uses what your rulebook supports: point pools,
  presets, or direct stat values.

## Combat

The engine has no combat system. The skill expresses each fight as a loop
of scenes. Each round rolls a check against the enemy attack number. A hit
subtracts enemy health, held in an Ink variable. A wound spends your health
resource. A zero balance ends the story. Escape choices stay where the book
offers them. The skill reports every approximation in `CONVERSION.md`
inside the bundle.

## Playtest

The skill drives the CLI, not a new engine tool. It runs
`oink run BUNDLE --seed N --choices ... --plain` for a load check, every
main route, every combat win and loss, and every item pickup. A seed search
finds a seed for each dice-dependent outcome. A static audit checks that
every divert target exists and every converted section is reachable. The
skill fixes the bundle until every walk passes.

## Limits

The skill makes no engine changes. It keeps your prose verbatim and your
dice profiles unless you approve a change. Equipment slots, carrying
limits, map geometry, and world flags have no engine support. The skill
approximates them with item tags, Ink variables, and map labels, and
reports each one.

## Copyright

Convert books you own, for personal use. Do not redistribute a converted
copyrighted book. The skill writes this note into every conversion report.
