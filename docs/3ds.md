---
title: Play on a Nintendo 3DS
sidebar_position: 9
---

# Play on a Nintendo 3DS

oink runs on the Nintendo 3DS and 2DS family as homebrew, software that runs
without a signature from Nintendo. The player lives in `players/3ds` and ships
as a `.3dsx` file that the Homebrew Launcher starts.
One binary covers every model, because they share the `armv6k` target: 3DS,
2DS, New 3DS, and New 2DS XL.

## What you need

- A Nintendo 3DS or 2DS family console with custom firmware (CFW). CFW
  software that runs unsigned code is a requirement for homebrew.
- A computer with devkitPro, Rust nightly, and cargo-3ds.
- An SD card reader on the computer.
- Azahar, the community fork of Citra, to run a `.3dsx` on the computer.

## Build the player

The build needs a local devkitPro install with devkitARM. The 3DS target ships
no prebuilt std, so cargo-3ds compiles std from source and needs the rust-src
component. bindgen needs clang with libclang for the ctru-sys bindings.

1. Install devkitPro with devkitARM. Follow the
   [devkitPro getting started guide](https://devkitpro.org/wiki/Getting_Started).
2. Set `DEVKITPRO` and `DEVKITARM`. The devkitPro environment script sets
   them, for example `DEVKITPRO=/opt/devkitpro` and
   `DEVKITARM=/opt/devkitpro/devkitARM`.
3. Install Rust nightly, the rust-src component, and clippy:

   ```sh
   rustup toolchain install nightly
   rustup component add rust-src clippy --toolchain nightly
   ```

4. Install cargo-3ds:

   ```sh
   cargo install --locked cargo-3ds
   ```

5. Build the player from the repository root:

   ```sh
   make 3ds             # debug
   make 3ds-release     # release
   ```

The build writes the `.elf`, the `.3dsx`, and the `.smdh` to
`players/3ds/target/armv6k-nintendo-3ds/debug/`. The build ends with
`3dsxtool` re-packing the `.3dsx` with the oink icon and the title from
`smdhtool`, so the Homebrew Launcher shows the mascot and the name Oink.
It starts the `.3dsx` file.

The dice face photos become textures with tex3ds, which ships with devkitPro:

```sh
make 3ds-dice
```

The demo art and the mascot logo become romfs textures the same way, so the
console imports the scene pictures and the splash with no PNG decode:

```sh
make 3ds-art
make 3ds-logo
```

The demo archive packs without its pictures, because the console loads them
from the romfs textures; the startup parses the story alone:

```sh
make 3ds-demo
```

A game you pack yourself keeps its pictures inside the archive, as every
device player expects.

## Copy the player to the console

Put the SD card in the computer and find its mount point. Then run:

```sh
make 3ds-copy SD=/run/media/$USER/<card>
```

The command copies the `.3dsx` and the `.smdh` to `<card>/3ds/`. Put the card
back in the console, open the Homebrew Launcher, and start oink. Azahar runs
the same `.3dsx` file on the computer.

## Add a game

Pack a bundle into one `.oink` archive on the computer:

```sh
cargo run -p oink-cli -- pack path/to/game -o my-game.oink
```

Copy the archive to `<card>/3ds/oink/`. Start oink and choose the game in the
Library. Each game keeps its own saves. The demo is built into the player.

## Controls

Hold the console with the hinge on the right, like a book with the spine on
the right. The reading page (top screen) shows the prose, the check records,
the notices, the pictures, and every description. The touch page (bottom
screen) shows the story choices. The startup shows the mascot with "powered
by oink" while the story loads, for at least three seconds.

- Tap a numbered choice to take it.
- Press L or R to cycle the views: Text, Sheet, Map, Inventory, Log, Saves,
  and Library. New models also use ZL and ZR.
- Tap an item in the Inventory to open its page on the reading page.
- Tap a slot in the Saves panel to save. A filled slot offers Load.
- A scene with a picture adds Show picture to the touch page. Back to
  text returns to the prose.
- A scene tagged `# dice: overlay` shows its checks as the dice overlay, with
  one real photo per die, the total, and the outcome. Tap Continue for the
  next check.
- Press START to exit to the Homebrew Launcher.

## Saves

The player writes one autosave on every scene change and holds three numbered
slots. The files live in `<card>/3ds/oink/saves/<game>/` and come from the
same snapshot format as the terminal player and the Kobo player.

## Limits

- The player ships as a `.3dsx` only. A `.cia` build needs makerom and
  bannertool, which the devkitPro repositories do not carry.
- A panel longer than one page pages with the touch entries in the Inventory
  and Saves. The Sheet, the Map, and the Log have no touch interaction, so
  their overflows wait for physical paging.
- The demo art ships as romfs textures. The pictures of the games from the SD
  card decode at runtime with lodepng. A picture that does not decode stays
  off the page.
