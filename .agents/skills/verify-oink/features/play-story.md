# Play a story

A reader opens a game, reads a scene, picks choices, and reaches an ending. The
player then exits and gives the terminal back.

## Sub-features

- `story-key` picks a choice with a number key.
- `story-click` picks a choice with the mouse.
- `story-highlight` picks a choice with the arrow keys and Enter.
- `story-dice` shows the dice overlay for a tagged check.
- `story-end` shows the ending, and the player exits with code 0.

## How to get to it (user POV)

- Run `oink run <bundle>` in a terminal, or `make run` for the demo.
- Press 1 to 9, or use the arrow keys and Enter, or click a choice.

## Driving it with drive.sh

Preconditions: the baseline in [README.md](./README.md), and no run named `story`.

- **Open the game.** Run `$D start story --seed 7` and `$D wait story "Take the veteran preset"`. The title is `The High Pass`, and the bottom bar shows `Health 12/12`. Run `$D snap story start`.
- **Pick by key.** Run `$D keys story 1` and `$D wait story "Added to inventory: Climbing Rope"`. The pack scene shows its picture text in brackets and two notices.
- **Pick by mouse.** Run `$D click story "Shoulder the pack"` and `$D wait story "Logic check: passed (7 vs 5)"`. The ravine scene shows three choices.
- **Meet the keeper.** Run `$D keys story 1` and `$D wait story "The Shrine-Keeper"`. The speaker name is above the prose. Run `$D snap story keeper`.
- **Win the fight.** Run `$D keys story 1` and `$D wait story "1. attack"`, then `$D keys story 1` and `$D wait story "any key or click"`. The dice overlay shows `critical success`. Run `$D snap story dice`.
- **Close the overlay.** Run `$D keys story Enter` and `$D wait story "You hit the Orc for 7."`.
- **Climb.** Run `$D keys story Enter` and `$D wait story "score 22 vs 12"`, then `$D keys story Enter` and `$D wait story "Save your strength"`.
- **Pick by highlight.** Run `$D keys story Down Enter` and `$D wait story "Level 2."`. The second choice was taken, so the prose has no pebble and the bottom bar still shows `Focus 5/5`. Run `$D snap story level-up`.
- **Ask for judgment.** Run `$D keys story 2` and `$D wait story "Ask for judgment"`, then `$D keys story 1` and `$D wait story "any key or click"`.
- **Reach the ending.** Run `$D keys story Enter` and `$D wait story "La tua vita e la tua missione terminano qui"`. Oka speaks the verdict. Run `$D snap story ending`.
- **Leave.** Run `$D keys story Enter` and `$D exit story`. The output is `exit code: 0`.
- **Clean up.** Run `$D stop story`.

## Gotchas

- Enter, a number from 1 to 9, or a click closes the dice overlay and does nothing else. A pick sent too early is lost. `q` and Escape quit the player from the overlay too.
- A roll without the `# dice: overlay` tag shows nothing. The rolls of the rockfall and the shrine are silent on purpose.
- After an ending, Enter closes the player. On every other scene it takes the highlighted choice.
- With seed 7, the scores above hold only for these exact picks.
