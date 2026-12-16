# Fight

A scene with the combat layout opens a fight. The reader sees both fighters
and picks an action each round. After the last round, the story goes on.

## Sub-features

- `fight-open` shows both fighters and five actions.
- `fight-item` uses an item from the pick list and spends it.
- `fight-empty` reports that there is no item to use.
- `fight-spell` casts a spell and spends focus.
- `fight-attack` resolves a round and lowers the health of the enemy.
- `fight-flee` leaves the fight after an endurance check.
- `fight-bribe` pays the enemy after an empathy check, and a failed check costs a round.
- `fight-return` shows the last round, then the story goes on.

## How to get to it (user POV)

- In the demo, take the preset, cross the ravine, and leave the shrine-keeper.
- Press 1 to 5, or use the arrow keys and Enter, or click an action.

## Driving it with drive.sh

Preconditions: the baseline in [README.md](./README.md), and no run named `fight`, `fight-empty`, `fight-flee`, or `fight-bribe`.

- **Collect rations.** Run `$D start fight --seed 7` and `$D wait fight "Take the veteran preset"`. Run `$D keys fight 1` and `$D wait fight "Shoulder the pack"`. Run `$D keys fight 1` and `$D wait fight "Search the cairn"`. Run `$D keys fight 3` and `$D wait fight "Leave an offering"`.
- **Open the fight.** Run `$D keys fight 2` and `$D wait fight "5. bribe"`. The columns show `You  12/12` and `Orc  4/4`. Run `$D snap fight open`.
- **Open the item list.** Run `$D keys fight 2` and `$D wait fight "Trail Ration"`. The title is `Use item`. Run `$D snap fight items`.
- **Use a ration.** Run `$D keys fight Enter` and `$D wait fight "score 6 vs 12"`, then `$D keys fight Enter` and `$D wait fight "You use the Trail Ration."`. The orc attacked and missed. Run `$D snap fight item-used`.
- **Attack.** Run `$D keys fight 1` and `$D wait fight "score 12 vs 7"`, then `$D keys fight Enter` and `$D wait fight "Orc  0/4"`. The last round shows no actions. Run `$D snap fight won`.
- **Return to the story.** Run `$D keys fight Enter` and `$D wait fight "any key or click"`, then `$D keys fight Enter` and `$D wait fight "The orc drops its cleaver"`. Run `$D snap fight story`.
- **See the spent item.** Run `$D keys fight i` and `$D wait fight "Trail Ration"`. The list shows two rations, not three. Run `$D snap fight inventory`.
- **Clean up.** Run `$D stop fight`.
- **Try without items.** Run `$D start fight-empty --seed 7` and `$D wait fight-empty "Take the veteran preset"`. Run `$D keys fight-empty 1` and `$D wait fight-empty "Shoulder the pack"`. Run `$D keys fight-empty 1` and `$D wait fight-empty "Climb the rockfall"`. Run `$D keys fight-empty 1` and `$D wait fight-empty "Leave an offering"`. Run `$D keys fight-empty 1` and `$D wait fight-empty "5. bribe"`. Run `$D keys fight-empty 2` and `$D wait fight-empty "Nothing to use."`. Run `$D snap fight-empty nothing`.
- **Cast a spell.** Run `$D keys fight-empty 3` and `$D wait fight-empty "Telekinesis"`, then `$D keys fight-empty Enter` and `$D wait fight-empty "arcana check"`. The bottom bar shows `Focus 3/5`. Run `$D snap fight-empty spell`.
- **Clean up.** Run `$D stop fight-empty`.
- **Flee.** Run `$D start fight-flee --seed 7` and `$D wait fight-flee "Take the veteran preset"`. Run `$D keys fight-flee 1` and `$D wait fight-flee "Shoulder the pack"`. Run `$D keys fight-flee 1` and `$D wait fight-flee "Climb the rockfall"`. Run `$D keys fight-flee 3` and `$D wait fight-flee "Leave an offering"`. Run `$D keys fight-flee 2` and `$D wait fight-flee "5. bribe"`. Run `$D snap fight-flee open`. Run `$D keys fight-flee 4` and `$D wait fight-flee "score 8 vs 8"`, then `$D keys fight-flee Enter` and `$D wait fight-flee "You slip away."`. The orc still has `4/4`. Run `$D snap fight-flee fled`.
- **Go on after the escape.** Run `$D keys fight-flee Enter` and `$D wait fight-flee "any key or click"`, then `$D keys fight-flee Enter` and `$D wait fight-flee "You slip past"`. Run `$D snap fight-flee story`.
- **Clean up.** Run `$D stop fight-flee`.
- **Fail a bribe.** Run `$D start fight-bribe --seed 7` and `$D wait fight-bribe "Take the veteran preset"`. Run `$D keys fight-bribe 1` and `$D wait fight-bribe "Shoulder the pack"`. Run `$D keys fight-bribe 1` and `$D wait fight-bribe "Climb the rockfall"`. Run `$D keys fight-bribe 1` and `$D wait fight-bribe "Leave an offering"`. Run `$D keys fight-bribe 1` and `$D wait fight-bribe "5. bribe"`. Run `$D snap fight-bribe open`. Run `$D keys fight-bribe 5` and `$D wait fight-bribe "score 10 vs 12"`, then `$D keys fight-bribe Enter` and `$D wait fight-bribe "score 7 vs 12"`. Run `$D keys fight-bribe Enter` and `$D wait fight-bribe "The Orc waves you off."`. The orc attacked and missed, and the actions are back. Run `$D snap fight-bribe refused`.
- **Bribe again.** Run `$D keys fight-bribe 5` and `$D wait fight-bribe "score 13 vs 12"`, then `$D keys fight-bribe Enter` and `$D wait fight-bribe "The Orc takes your coin."`. Run `$D snap fight-bribe bribed`.
- **Go on after the bribe.** Run `$D keys fight-bribe Enter` and `$D wait fight-bribe "any key or click"`, then `$D keys fight-bribe Enter` and `$D wait fight-bribe "waves you through"`. Run `$D snap fight-bribe story`.
- **Clean up.** Run `$D stop fight-bribe`.

## Gotchas

- A round can open two overlays, one for each fighter. Wait for the score line, not only for `any key or click`.
- `Nothing to use.` replaces the bottom bar and goes away at the next key.
- The demo has no story trigger that ends a fight. To prove one, use another bundle with `OINK_BUNDLE`.
