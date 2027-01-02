---
title: Play on a Nintendo 3DS
---

# Play on a Nintendo 3DS

oink runs on every Nintendo 3DS and 2DS model as homebrew, which is software
without a signature from Nintendo. One `.3dsx` file works on all of them.

## Check what you need

- A 3DS or 2DS with custom firmware and the Homebrew Launcher.
- An SD card reader on the computer.
- Docker, or a local toolchain, to build the player.

To try the player without a console, open the `.3dsx` file in Azahar, a 3DS
emulator for the computer.

## Build the player

Run the commands from the root of the oink checkout.

### With Docker

The dev container has the whole toolchain. It holds devkitARM, a pinned Rust
nightly with rust-src, clang, cargo-3ds, and ImageMagick:

```sh
docker build -t oink-3ds .devcontainer
docker run --rm -v "$PWD":/workspaces/oink -w /workspaces/oink oink-3ds make 3ds-release
```

On Linux, open the repository in an editor that supports dev containers instead,
and run `make 3ds-release` there. The editor maps your user ID into the
container, so the build output belongs to you.

### With a local toolchain

1. Install devkitPro with devkitARM. Follow the
   [devkitPro getting started guide](https://devkitpro.org/wiki/Getting_Started).
2. Install clang with libclang, and ImageMagick for the picture scripts.
3. Set the devkitPro variables:

   ```sh
   export DEVKITPRO=/opt/devkitpro
   export DEVKITARM=$DEVKITPRO/devkitARM
   export PATH=$DEVKITPRO/tools/bin:$DEVKITARM/bin:$PATH
   ```

   The build calls `arm-none-eabi-gcc`, `tex3ds`, `mkbcfnt`, `smdhtool`, and
   `3dsxtool` from `PATH`.

4. Install Rust nightly and cargo-3ds:

   ```sh
   rustup toolchain install nightly
   rustup component add rust-src clippy --toolchain nightly
   cargo install --locked cargo-3ds
   ```

5. Build the player:

   ```sh
   make 3ds-release
   ```

The build writes `oink-3ds.3dsx` and `oink-3ds.smdh` to
`players/3ds/target/armv6k-nintendo-3ds/release/`. The `.smdh` file holds the icon
and the title.

## Copy the player to the console

1. Put the SD card in the computer, and find where the computer mounted it.
2. Copy the player. Replace the path with the path of your card:

   ```sh
   make 3ds-copy SD=/run/media/$USER/<card>
   ```

3. Put the card back in the console.
4. Open the Homebrew Launcher and start oink.

`make 3ds-copy` copies the release build. If you built a debug version with
`make 3ds`, add `PROFILE=debug`.

## Add a game

1. Pack the game into one file:

   ```sh
   cargo run -p oink-cli -- pack path/to/game -o my-game.oink
   ```

2. Copy `my-game.oink` to `<card>/3ds/oink/`.

The library lists the built-in game first, then your games by file name.

### Make the pictures load faster

The console is slow to read the pictures inside a `.oink` file. You can convert
them on the computer instead. This needs `tex3ds`, which comes with devkitPro,
and ImageMagick. The script scales pictures larger than 1024 px down to fit the
3DS texture limit, and names the picture when a conversion fails.

1. Pack the game without pictures:

   ```sh
   cargo run -p oink-cli -- pack path/to/game --no-images -o my-game.oink
   ```

2. Convert the pictures into an `art` folder on the card:

   ```sh
   sh players/3ds/scripts/art.sh path/to/game <card>/3ds/oink/my-game/art
   ```

   Name the folder above `art` after the `.oink` file. The script deletes the
   `art` folder first if it exists.

3. Copy `my-game.oink` to `<card>/3ds/oink/`.

## Play

Hold the console like a book, with the hinge on the right. You read on the top
screen and tap on the bottom screen.

| Control | Action |
| --- | --- |
| Tap a title | Open the game |
| Tap a numbered choice | Take the choice |
| R, or ZR on New models | Go to the next view |
| L, or ZL on New models | Go to the previous view |
| SELECT | Open the library, or return to the game |
| START | Exit to the Homebrew Launcher |

The views are Text, Sheet, Map, Inventory, Log, and Saves. A game can add up to two
views of its own, before Saves. The touch page turns the reading page and the library
list with the `Next page →` and `← Previous page` rows. On the page of an extension,
these two stand side by side at the foot of the touch page.

The values of the game's bottom bar show in a thin line at the foot of the
text, with the page number of a long scene at the right. The values of its
top bar show at the right of the title.

Check results and notices have a small mark in front, the same marks as on
the Kobo: ⚄ for a check, ⚔ between the fighters of a fight card, and a mark
for the kind of notice, such as ▣ for an item. A light grey wash marks the
outcome of a roll, a gain or a loss, and a fighter close to defeat.

A fight card shows both fighters in two columns, with a life bar, hit points,
and attack, then the lines of the last round in muted grey. A dialog scene
puts the speaker's name above the prose and applies the mood style; **Show
picture** opens the speaker's portrait full page. An image scene keeps the
prose and offers **Show picture** on the touch screen; the picture opens full
page. If the game does not include the picture, the alt text shows in brackets
above the prose.

![A fight on a 3DS, with both fighters, their life bars, hit points, and attack on the reading page, and the action menu on the touch page](../assets/player-3ds-fight.png)

![A scene on a 3DS, with two inventory notices marked and washed, and the bottom bar values at the foot of the page](../assets/player-3ds-notices.png)

The Map view shows the map label as a centred ribbon above the framed map
picture on the top screen. A ringed dot marks where the character is, and a
numbered circle marks each spot the story marked. The touch screen shows the
legend, which names your place and each number. A map without a picture shows
its label and legend as text on the top screen.

![The map of the demo on a 3DS, with a ringed dot on the shrine and a circle with the number 1 on the eyrie, and the legend on the touch screen](../assets/player-3ds-map.png)

- Long scenes and lists have buttons for the next and the previous page.
- In the Inventory, each entry shows its description and weight, with a small
  picture beside it when the game has one. **Next page →** and **More items →**
  turn the reading page and the list together, so the two stay on the same
  items. Tap an item to see its details;
  **Show picture** opens its picture full page and **Back to details** returns.

![The Inventory on a 3DS, with item thumbnails, names, descriptions, and weights on the reading page, and item rows on the touch page](../assets/player-3ds-inventory.png)

- If a scene has a picture, tap **Show picture** to see it full page and **Back
  to text** to return.
- Some scenes show the dice after a roll, with the name of the check, each die
  and the total, and the score against the target with the outcome. The dice
  tumble in for a moment unless Dice animation is off. Tap **Continue** to go
  on.
- In a fight, tap an action. **Use item** and **Special** open a list to pick from.
  If the game rejects an action, the reason shows under the prose. Tap
  **Continue** at the end of the fight.
- At the end of a story, tap **Restart** to play again.

### Extension pages

Some games draw a page with an [extension](reference/extensions.md), such as a
backpack with slots, or a lock to pick. The touch screen shows what you can tap: the
pieces of a board, the buttons, and the lists. The top screen shows the text. When
the touch screen has no room for everything, tap **More** and **Back**.

If the script of a page fails, the top screen shows the error. The inventory, the
sheet, and the map then show their plain page under it.

## Save and load

The player saves automatically on every scene change. The Saves view is a
framed dialog with two sections. **Bookmarks** shows the three slots with the
first words of the saved scene, or **empty** in faint italic. Tap **Save to
slot** to save by hand, **Load from slot** to load a filled slot, or **Load
autosave** to return to the last scene. A failed save or load shows the reason
at the top of the dialog.

**Settings** holds **Dice animation**, which turns the dice card motion on or
off. The choice is kept in `<card>/3ds/oink/settings.json`.

![The Saves dialog on a 3DS, with long slot and autosave labels cut with an ellipsis inside the frame, and the save rows on the touch page](../assets/player-3ds-saves.png)

Each game has its own saves, in `<card>/3ds/oink/saves/<game>/`.

## Change the built-in game

Each build holds one game, which is the demo by default. To build with another
game, run:

```sh
make 3ds-game GAME=path/to/game
make 3ds-release
```

To return to the demo, run `make 3ds-demo` and build again.

The first build converts the pictures, the logo, the dice photos, and the marks. Later
builds reuse them. If you change one, convert it again before you build:

| Change | Command |
| --- | --- |
| Pictures of the demo | `make 3ds-art` |
| Pictures of another built-in game | `make 3ds-game GAME=path/to/game` |
| Logo | `make 3ds-logo` |
| Dice photos | `make 3ds-dice` |
| Marks in front of check, fight, and notice lines | `make 3ds-marks` |
| Text fonts | `make 3ds-fonts` |
| Page paper | `make 3ds-paper` |

## Know the limits

- The Sheet, Map, and Log views turn their pages with the `Next page →` and
  `← Previous page` rows on the touch page.
- A picture that the console cannot read does not show.
- There is no `.cia` file to install on the home menu. That build needs makerom
  and bannertool, which the devkitPro repositories do not have.
