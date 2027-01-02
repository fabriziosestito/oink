---
title: Play on a Kobo
---

# Play on a Kobo

oink runs on Kobo e-readers through [Cobalt](https://bandarlabs.github.io/Cobalt/),
an application runtime for Kobo devices. The player includes the demo, The High
Pass. You can add your own games over Wi-Fi.

## Check what you need

- A Kobo that Cobalt supports, with firmware older than 5.x. Cobalt refuses
  firmware 5.x. oink is tested on a Libra 2 with firmware 4.38.23852, and in the
  simulator with the screen of a Clara BW. Other models show an untested-device
  notice.
- A computer with stable Rust and a USB cable.
- A C cross-compiler for ARM. Install one of these:
  - On Debian or Ubuntu, run `sudo apt-get install gcc-arm-linux-gnueabihf`.
  - On other systems, download zig from [ziglang.org](https://ziglang.org/download/)
    and put it on the `PATH`.
- Wi-Fi on the reader, to add your own games.

## Install Cobalt

1. Connect the reader to the computer, and tap **Connect** on the reader.
2. Run the Cobalt installer in a terminal:

   ```sh
   curl -fsSL https://bandarlabs.github.io/Cobalt/install.sh | sh
   ```

   This installer also turns on SSH with a key that only this computer holds. You
   need SSH to add games. The
   [browser installer](https://bandarlabs.github.io/Cobalt/install/) also
   installs Cobalt.

3. Eject the drive, and then unplug the reader.
4. Hold the power button until the reader restarts.
5. Open the menu in the bottom-right corner and choose **Cobalt**.

## Install the player

The player is built into Cobalt, so you build both on your computer. The install
replaces the Cobalt on the reader and its list of built-in applications. It keeps
your books, settings, and application data. To undo it, install the published
Cobalt again.

1. Put a checkout of [Cobalt](https://github.com/BandarLabs/Cobalt) beside the
   oink checkout:

   ```text
   oink/
   Cobalt/
   ```

2. Connect the reader, tap **Connect**, and find where the computer mounted the
   drive.
3. From the root of the oink checkout, build the package and copy it. Replace the
   path with the path of your drive:

   ```sh
   make kobo-install VOLUME=/run/media/$USER/KOBOeReader
   ```

4. Eject the drive, and then unplug the reader.
5. Hold the power button until the reader restarts. The install runs during the
   restart.

If a step fails, run its two parts on their own:

```sh
players/kobo/scripts/build-package.sh /path/to/Cobalt
players/kobo/scripts/install-package.sh target/kobo/KoboRoot.tgz /run/media/$USER/KOBOeReader
```

The first script adds the player to the Cobalt checkout and builds
`target/kobo/KoboRoot.tgz`. The second script stops if the drive has no `.kobo`
folder, and checks the size of the copy.

## Add a game

1. Pack the game into one file:

   ```sh
   cargo run -p oink-cli -- pack path/to/game -o my-game.oink
   ```

   The file holds the rules, the compiled story, and the pictures.

2. Connect the reader to Wi-Fi.
3. Send the file. Replace `<address>` with the network address of the reader:

   ```sh
   players/kobo/scripts/push.sh my-game.oink <address>
   ```

4. Open oink on the reader and tap **Refresh**. The game appears under the demo.

You cannot copy a game over USB. [Architecture](architecture.md#kobo) explains
why.

## Play

- Tap a numbered choice to take it. The choices start on the last page of a
  scene.
- Use the page arrows on the screen, or the page-turn buttons, to move through a
  long scene, choice list, or inventory.
- The buttons at the top right open the character sheet, the map, the
  inventory, the log, and the save slots. The top bar has room for two buttons.
  If a game has more, the first button shows as a word. Tap **⋯** next to it to
  see the others in a small menu. Tap an item in the inventory to see its
  details.
- Tap **Back** to leave a page, then the story, then the application.

The Kobo player puts the buttons of both bars in the top bar, in the order of
`config.yaml`. The first button in that order is the one that shows as a word.
To choose it, list it first. For example, `buttons: [map, sheet, inventory,
log, menu]` shows **Map**, and puts **Sheet** in the **⋯** menu.

The values of the game's top bar show in a thin line under the title. The
values of its bottom bar show in a thin line at the bottom of the screen.

The map page shows the picture of the active map. A ringed dot marks where
the character is. A numbered circle marks each spot the story marked, and the
list under the map names each number. A map without a picture shows the list
only. The map page hides the clock and the battery to give the map more room.

![The map of the demo on a Kobo, with a ringed dot on the shrine and a circle with the number 1 on the eyrie](../assets/player-kobo-map.png)

Check results, inventory and sheet changes, and fight lines use a different
style from the story text. A light grey wash marks the outcome of
a roll, a gain or a loss, and a fighter close to defeat. A symbol in front of
each line says what the line is about:

- a die for a check
- crossed swords for a fight
- a box for an item, a star for a perk, and a spark for an ability
- a half circle for a condition, and an arrow for a resource

Pictures and portraits show above the prose. If a smaller picture keeps a scene
and its choices on one page, the player makes the picture smaller. In a dialog,
the speaker's name shows as a heading under the portrait. If a picture is
missing, its description shows in brackets.

Some scenes show the dice on their own page after a roll. A dropped die is
faded. Tap **Continue** to go on. A passive check shows one line, such as
`Logic check: passed (7 vs 5)`. The player never shows the calculation.

A fight shows the hit points and the last round as text, and the actions as
choices. The `use item` and `special` actions do nothing on a Kobo, because the
player cannot pick an item or a spell yet.

## Extension pages

Some games draw a page with an [extension](reference/extensions.md), such as a
backpack with slots, or a lock to pick. A Kobo cannot take a tap on a picture, so
the pieces of a board carry numbers. Tap the key with the same number under the
board. A page that is too long for the screen has page arrows.

On a board of equal squares without pictures, tap the squares themselves. This
works for a single board of up to 12 columns and 81 squares, when at least half
of the squares do something and each label fits in its square.

If the script of a page fails, the player shows the error. On the inventory, the
sheet, and the map, tap **Show the plain page** to see the page without the
extension.

## Save and load

The player saves automatically when you leave the application or the reader goes
to sleep. When you open oink again, it returns to the same game and scene.

To save by hand, tap **Save**, or open the **⋯** menu and tap **Save**. Then
choose one of the three slots. All games share the slots. If you load a slot
from another game, that game opens.

If you replace a game with a version that has a different story or rulebook, its
old saves stop working. The player refuses them.

## Try the simulator

The simulator shows the player in a browser, with the layout and text sizes of
the reader.

1. Install the `kobo` command from the Cobalt checkout:

   ```sh
   cargo install --path crates/kobo-cli
   ```

2. From the root of the oink checkout, start the simulator:

   ```sh
   make kobo-sim
   ```

3. Open `http://127.0.0.1:8787` and tap **The High Pass**.

If you change the player, run `make kobo-test` to check that every screen fits a
Clara BW.

## Fix problems

**The game does not appear after Refresh.** List the games on the reader, and
compare the names with the library:

```sh
kobo shell --device <address> ls -1 /mnt/onboard/.adds/cobalt/data/oink
```

**The push cannot connect.** The reader accepts only the computer that ran the
terminal installer. Send the game from that computer.

**The reader refuses the application.** Check the firmware version. Cobalt does
not run on 5.x.

**The player says that a game is not valid.** Pack the game again, and send it
again.

**Cargo cannot find Cobalt.** If the checkouts are not side by side, change the
Cobalt paths in `players/kobo/Cargo.toml`.

For any other problem, read the log with `kobo logs --device <address>`.
