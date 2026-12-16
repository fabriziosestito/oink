# Save and load

The reader saves the game to one of three slots and later returns to the same
scene, also after the player closed.

## Sub-features

- `save-write` saves to a slot and reports it.
- `save-load` returns to the saved scene in the same session.
- `save-empty` reports an empty slot and keeps the menu open.
- `save-restart` loads the slot in a new process.

## How to get to it (user POV)

- Press `m` on any scene, or click `Menu` in the top bar.
- Move to a row with the arrow keys and press Enter, or click the row.

## Driving it with drive.sh

Preconditions: the baseline in [README.md](./README.md), and no run named `save`.

- **Reach the ravine.** Run `$D start save --seed 7` and `$D wait save "Take the veteran preset"`. Run `$D keys save 1` and `$D wait save "Shoulder the pack"`. Run `$D keys save 1` and `$D wait save "Search the cairn"`. Run `$D snap save scene`.
- **Open the menu.** Run `$D keys save m` and `$D wait save "Load slot 1 (empty)"`.
- **Save by mouse.** Run `$D click save "Save to slot 1"` and `$D wait save "Saved slot 1."`. The row `Load slot 1` no longer says `(empty)`. Run `$D snap save saved` and `$D slot save 1`. The command prints the path of the copied save file.
- **Try an empty slot.** Run `$D click save "Load slot 2"` and `$D wait save "Slot 2 is empty."`. The menu stays open. Run `$D snap save empty`.
- **Move on.** Run `$D keys save BSpace` and `$D wait save "Search the cairn"`. Run `$D keys save 3` and `$D wait save "Leave an offering"`. Run `$D snap save moved-on`.
- **Load in the same session.** Run `$D keys save m` and `$D wait save "Load slot 1"`. Run `$D click save "Load slot 1"` and `$D wait save "Search the cairn"`. The ravine is back. Run `$D snap save loaded`.
- **Quit.** Run `$D keys save q` and `$D exit save`. The output is `exit code: 0`.
- **Load in a new process.** Run `$D start save --seed 7` and `$D wait save "Take the veteran preset"`. Run `$D keys save m` and `$D wait save "Load slot 1"`. Run `$D keys save Down Enter` and `$D wait save "Search the cairn"`. Run `$D snap save restarted`.
- **Look at the pack.** Run `$D keys save i` and `$D wait save "Climbing Rope (2)"`. The items came back with the scene. Run `$D snap save pack`.
- **Clean up.** Run `$D stop save`.

## Gotchas

- The player writes `saves/slot-<n>.json` in the bundle directory. `start` gives each run a copy, so the saves of the user are safe.
- A second `start` on the same run, after the player exits, keeps the saves. `stop` deletes them.
- A loaded scene does not repeat its notices, so compare the prose and the choices.
- The transcript player has no save menu.
