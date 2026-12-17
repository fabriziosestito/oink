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

### With the dev container

The easiest way to get the toolchain is the dev container in `.devcontainer/`:
it ships devkitARM, a pinned Rust nightly with rust-src, clang, and cargo-3ds,
so Docker is all you need on the host. Open the repository in any editor with
dev container support, or build straight from a shell:

```sh
docker build -t oink-3ds .devcontainer
docker run --rm -v "$PWD":/workspaces/oink -w /workspaces/oink oink-3ds make 3ds
```

On Linux, prefer the editor route: it maps your user ID into the container, so
the build output stays owned by you.

### With a local install

The build needs a local devkitPro install with devkitARM. The 3DS target ships
no prebuilt std, so cargo-3ds compiles std from source and needs the rust-src
component. bindgen needs clang with libclang for the ctru-sys bindings.

1. Install devkitPro with devkitARM. Follow the
   [devkitPro getting started guide](https://devkitpro.org/wiki/Getting_Started).
2. Set `DEVKITPRO` and `DEVKITARM`, and put the devkitPro tools and the
   devkitARM linker on your `PATH` (the build calls `arm-none-eabi-gcc`,
   `tex3ds`, `smdhtool`, and `3dsxtool` by name):

   ```sh
   export DEVKITPRO=/opt/devkitpro
   export DEVKITARM=$DEVKITPRO/devkitARM
   export PATH=$DEVKITPRO/tools/bin:$DEVKITARM/bin:$PATH
   ```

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

On a fresh checkout, the first build also converts the demo art, the mascot
logo, and the dice photos to romfs textures. Later builds reuse them, so rerun
the matching target below after you change one of those pictures.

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

The built-in game packs without its pictures, because the console loads them
from the romfs textures; the startup parses the story alone. One build is one
game: `make 3ds-game` packs the game of your choice into the player romfs,
story and art together, and the library lists it first:

```sh
make 3ds-demo                       # the demo as the built-in game
make 3ds-game GAME=path/to/bundle   # your game as the built-in game
```

The built-in game keys its saves by the fingerprint of its story, so two
builds never share save slots.

## Copy the player to the console

Put the SD card in the computer and find its mount point. Then run:

```sh
make 3ds-copy SD=/run/media/$USER/<card>
```

The command copies the `.3dsx` and the `.smdh` to `<card>/3ds/`. Put the card
back in the console, open the Homebrew Launcher, and start oink. Azahar runs
the same `.3dsx` file on the computer.

## Add a game

The player boots into the library: the built-in game first, then every
`.oink` archive in `<card>/3ds/oink/`, by file name. Tap a title to open it.

Pack a bundle into one `.oink` archive on the computer:

```sh
cargo run -p oink-cli -- pack path/to/game -o my-game.oink
```

Copy the archive to `<card>/3ds/oink/`. Each game keeps its own saves.

A game loads faster without the pictures inside the archive. Pack it with
`--no-images` and convert its pictures beside the archive instead:

```sh
cargo run -p oink-cli -- pack path/to/game --no-images -o my-game.oink
sh players/3ds/scripts/art.sh path/to/game <card>/3ds/oink/my-game/art
```

The folder must sit under the name of the archive without the `.oink`
suffix, and it must be named `art`. The console then imports every picture
as a texture, with no PNG decode on the way. A game packed the plain way
still works: the player decodes its pictures at runtime.

## Controls

Hold the console with the hinge on the right, like a book with the spine on
the right. The reading page (top screen) shows the prose, the check records,
the notices, the pictures, and every description. The touch page (bottom
screen) shows the library and the story choices. The startup shows the mascot
with "powered by oink" for three seconds, then the library. A game opens
behind the same splash, which holds for a moment while the archive loads.

- Tap a title in the library to open it.
- Press SELECT in game to open the library. SELECT there returns to the
  open game.
- Tap a numbered choice to take it.
- Press L or R to cycle the views: Text, Sheet, Map, Inventory, Log, and
  Saves. New models also use ZL and ZR.
- Tap an item in the Inventory to open its page on the reading page.
- Tap a slot in the Saves panel to save. A filled slot offers Load, and
  the autosave offers Load autosave.
- A scene with a picture adds Show picture to the touch page. Back to
  text returns to the prose. A long choice wraps inside its button, and a
  long title shrinks in the top bar, so neither runs off the screen.
- A fight draws both fighters and the last round on the reading page. Tap
  an action on the touch page: attack, use item, special, flee, or bribe.
  Use item and special open the list of what you can use, with Back to the
  menu. A rejected action writes its reason under the prose. Continue on
  the last screen hands the story back, and a story trigger can stop the
  fight early: the story then takes the `interrupted` branch.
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
- The built-in game ships its pictures as romfs textures, and a game from
  the card can ship a converted `art` folder beside its archive. A game
  packed the plain way decodes its PNGs at runtime; a picture that does not
  decode stays off the page.
