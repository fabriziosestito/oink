---
title: Play on a Kobo
sidebar_position: 8
---

# Play on a Kobo

oink runs on Kobo e-readers through Cobalt, an application runtime for Kobo
devices. This page describes how to install the player, how to add a bundle,
and how to play.

## What you need

- A supported Kobo. The player is tested on the Clara BW. Other models that
  Cobalt supports also work and show an untested-device notice.
- Firmware older than 5.x. Cobalt refuses firmware 5.x.
- A computer with Rust, and a Cobalt checkout beside this one (see
  [Build the player from source](#build-the-player-from-source)).
- Wi-Fi on the reader for the bundle transfer.

## Install Cobalt on the reader

Connect the reader to the computer with a USB cable. The reader asks whether
to connect. Tap Connect.

Then run one of these:

- Open <https://bandarlabs.github.io/Cobalt/install/> in a browser. The page
  writes Cobalt into the reader.
- In a terminal, run:

  ```sh
  curl -fsSL https://bandarlabs.github.io/Cobalt/install.sh | sh
  ```

The terminal installer also turns on SSH with a key that only this computer
holds. The bundle transfer needs that SSH connection. Keep the reader on
Wi-Fi for the remaining steps.

Eject the drive before you unplug the reader. Hold the power button until the
reader restarts. Open the menu in the bottom-right corner and choose Cobalt.

## Build the player from source

The player needs the Cobalt source code, because `kobo-sdk` is not published
to crates.io. Put the two checkouts side by side:

```text
oink/
  players/kobo/
Cobalt/
```

Then run:

```sh
make kobo-demo                       # packs the demo story
cd players/kobo
cargo test                           # checks every screen fits a Clara BW
cargo build                          # host build, for the simulator
```

To build for the reader, add the ARM target and an ARM C compiler. The C
compiler is needed because the network and database libraries contain C:

```sh
rustup target add armv7-unknown-linux-musleabihf
sudo apt-get install gcc-arm-linux-gnueabihf
cargo build --release --target armv7-unknown-linux-musleabihf
```

## Try it in the simulator

The simulator draws the application on this computer, with the same layout
and the same measured text sizes as the reader:

```sh
cd players/kobo
kobo dev
```

Open <http://127.0.0.1:8787>. Tap The High Pass. The story starts with the
built-in demo.

## Install the player on the reader

```sh
kobo setup                        # once, over USB
kobo deploy --device <address>    # installs this application over Wi-Fi
```

`kobo setup` also saves the reader, so later commands can leave out
`--device`. Replace `<address>` with the address that `kobo devices` prints.

## Play

The demo plays without any transfer. For your own game:

1. Pack the game into one file on the computer:

   ```sh
   cargo run -p oink-cli -- pack path/to/game -o my-game.oink
   ```

   The pack step reads `config.yaml`, `rulebook.yaml`, and the story. It
   compiles `story.ink` into the story JSON that the reader loads, and it
   copies every picture the game references. The reader never compiles Ink.

2. Send the file to the application shelf:

   ```sh
   players/kobo/scripts/push.sh my-game.oink <address>
   ```

   The script copies the file through SSH, checks its size and checksum, and
   renames it into place only when it is complete.

3. On the reader, open oink and tap Refresh. The game appears under the demo.

## Controls

- Tap a numbered choice to take it. The choices appear on the last page of a
  scene.
- A scene with a picture shows it above the prose, fitted to the page. When
  the picture is missing, its alt text shows in brackets instead.
- A dialog scene names the speaker and shows the portrait above the prose.
- A scene tagged `# dice: overlay` shows each active check on its own page: a
  picture of every die, the total, and the outcome. Tap Continue for the next
  check.
- Tap Panels for the character sheet, the map, the inventory, the log, and
  the save slots. The inventory lists the items carried, and a tap on one
  opens its page with the picture, the weight, and the tags.
- The page arrows and the physical page-turn buttons move through a long
  scene. The choices appear on the last page of the scene.
- Back leaves a panel, then the story, then the application.

## Saves

The player saves to one autosave slot every time you leave the application or
put the reader to sleep. It restores that autosave, and the last game you
opened, the next time it starts.

Three numbered slots hold manual saves. Open Panels, then Save and load, and
choose a slot.

## Why there is no /oink folder

Other e-reader software reads a folder on the card. A Cobalt application
cannot: it reads its own private shelf, and the platform has no public call
for a shared folder yet. The push script above writes into that shelf through
SSH. A plain copy into a folder called `/oink` over USB does not reach the
application.

## Troubleshooting

If the game does not appear after Refresh, run `kobo shell --device <address>
ls -1 /mnt/onboard/.adds/cobalt/data/oink` and compare the name with the one
in the library.

If the reader refuses the application, check the firmware version. Cobalt
refuses firmware 5.x.

If the player says a bundle is not valid, pack it again. A file that was
truncated in transfer fails the checksum in the push script, so it never
reaches the shelf under its final name.

Read the runtime log with `kobo logs --device <address>`.

## Build the player from source, step by step

The player crate is `players/kobo`, outside the oink workspace. It depends on
the oink crates by relative path and on `kobo-sdk` from the Cobalt checkout.
The four paths are in `players/kobo/Cargo.toml`. Move either checkout and
update them.

The demo asset `players/kobo/assets/high-pass.oink` is generated by
`make kobo-demo`. Rebuild it after you change the demo story.
