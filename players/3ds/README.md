# oink for 3DS

oink plays gamebook bundles on the Nintendo 3DS and 2DS family as homebrew.
This crate is the device player. M2 is in: the book-mode UI runs on real
hardware, and the player carries the engine, the panels, the saves, the
library, and the dice overlay.

## What it does

The reader holds the console with the hinge on the right, like a book with
the spine on the right: the reading page (top screen) sits on the right, the
touch page on the left. The 3DS framebuffer is natively portrait, so the
framebuffer coordinates are the book coordinates and the player applies no
view rotation. On New models the player unlocks the 804 MHz CPU and the L2
cache.

- The startup shows the mascot with "powered by oink", then the library:
  the built-in game first, then every `.oink` archive found in
  `sdmc:/3ds/oink/`.
- A tap opens a title, behind the same splash, and the story starts.
  SELECT returns to the library at any point, and SELECT inside the
  library goes back to the open game.
- The reading page shows the prose with its emphasis, the check records, the
  state notices, and every description: the panels included.
- The touch page shows only the story choices. A scene with a picture adds
  one entry: Show picture, and Back to text while the picture shows. A long
  choice wraps inside a taller button, and a long title shrinks in the top
  bar, so neither runs off the screen.
- A fight shows its own page: both fighters with their damage, then the
  lines of the last round. The touch page carries the action menu, and a
  failed action writes its reason under the prose instead of vanishing.
  Use item and Special open their list, one row per consumable or spell,
  with Back to the menu. The last screen of a fight offers Continue, which
  hands the story back; a fight a story trigger stops ends the same way and
  branches on `interrupted` in the story.
- The reading page shows the values of the bottom bar in a thin line at
  its foot, next to the page number, and the values of the top bar at the
  right of the title.
- The shoulder buttons (L and R, plus ZL and ZR on New models) cycle the
  views: Text, Sheet, Map, Inventory, Log, and Saves. The library stays
  out of the rotation.
- The Sheet, the Map, and the Log show their panels. The Map draws the
  picture of the active map with the reader's place and the marked spots,
  and puts its legend on the touch page. These menus take no touch
  interaction.
- The Inventory lists the carried items, and a tap on one opens its page
  on the reading page: description, weight, tags, consumable flag, count,
  and picture when the game has one.
- The Saves panel holds three save slots on the SD card, plus the autosave
  the player writes on every scene change. A tap saves into a slot, a
  filled slot offers Load, and the autosave offers Load autosave.
- Each game keeps its own saves, keyed by its story or its file name.
- A scene tagged `# dice: overlay` shows its checks as the dice overlay:
  one real photo per rolled die, with the total and the outcome. The touch
  page carries Continue to the next check.
- Interactions stay on the touch everywhere. START exits to the Homebrew
  Launcher.

## Build

### With the dev container

The easiest way to get the toolchain is the dev container in `.devcontainer/`:
it ships devkitARM, a pinned Rust nightly with rust-src, clang, cargo-3ds, and
ImageMagick, so Docker is all you need on the host. Open the repository in any
editor with dev container support, or build straight from a shell:

```sh
docker build -t oink-3ds .devcontainer
docker run --rm -v "$PWD":/workspaces/oink -w /workspaces/oink oink-3ds make 3ds
```

On Linux, prefer the editor route: it maps your user ID into the container, so
the build output stays owned by you.

### With a local install

The build needs a local devkitPro install with devkitARM, the Rust nightly
toolchain, and cargo-3ds. The 3DS target ships no prebuilt std, so cargo-3ds
compiles std from source and needs the rust-src component. bindgen needs
clang with libclang for the ctru-sys bindings.

1. Install devkitPro with devkitARM. Follow the
   [devkitPro getting started guide](https://devkitpro.org/wiki/Getting_Started).
2. Install ImageMagick for the picture scripts.
3. Set `DEVKITPRO` and `DEVKITARM`, and put the devkitPro tools and the
   devkitARM linker on your `PATH` (the build calls `arm-none-eabi-gcc`,
   `tex3ds`, `smdhtool`, and `3dsxtool` by name):

   ```sh
   export DEVKITPRO=/opt/devkitpro
   export DEVKITARM=$DEVKITPRO/devkitARM
   export PATH=$DEVKITPRO/tools/bin:$DEVKITARM/bin:$PATH
   ```

4. Install Rust nightly, the rust-src component, and clippy:

   ```sh
   rustup toolchain install nightly
   rustup component add rust-src clippy --toolchain nightly
   ```

5. Install cargo-3ds:

   ```sh
   cargo install --locked cargo-3ds
   ```

Then build from the repository root:

```sh
make 3ds             # debug .3dsx
make 3ds-release     # release .3dsx
```

The crate is its own workspace. You can also run `cargo 3ds build` in
`players/3ds` directly.

The picture scripts scale pictures larger than 1024 px down to fit the 3DS
texture limit, and name the picture when a conversion fails. The dice face
photos convert to textures with tex3ds, which ships with devkitPro:

```sh
make 3ds-dice             # players/assets/dice -> romfs textures
make 3ds-marks            # players/assets/marks -> romfs textures
```

The demo art converts the same way, so the console imports the scene and
item pictures whole instead of decoding PNGs at runtime. Games from the
SD card keep their PNGs and take the decode path:

```sh
make 3ds-art              # examples/high-pass art -> romfs textures
```

The built-in game packs without its pictures, because the console loads
them from the romfs textures. One build is one game: `make 3ds-game` packs
the game of your choice into the romfs, story and art together, and the
library lists it first:

```sh
make 3ds-demo                     # the demo
make 3ds-game GAME=path/to/game   # your game
```

The built-in game keys its saves by the fingerprint of its story, so two
builds never share save slots. The mascot logo converts the same way for
the startup splash:

```sh
make 3ds-logo             # assets/logo.png -> romfs texture
```

Artifacts land in `players/3ds/target/armv6k-nintendo-3ds/debug/`: the
`.elf` and the `.3dsx` (the file the Homebrew Launcher runs). The build
ends with `3dsxtool` re-packing the `.3dsx` with the oink icon and the
title from `smdhtool`, so the launcher shows the mascot and the name
Oink.

## Run on the console

Copy the `.3dsx` to the SD card, into the folder the Homebrew Launcher
reads, or run `make 3ds-copy SD=<mount>`:

```sh
make 3ds-copy SD=/run/media/$USER/<card>   # copies to <card>/3ds/
```

Open the Homebrew Launcher and start oink. Azahar, the community fork of
Citra, also runs the `.3dsx` on the host. The player boots into the
library. Your own games go into `<card>/3ds/oink/` as `.oink` archives,
packed on the computer:

```sh
cargo run -p oink-cli -- pack path/to/bundle -o my-story.oink
```

For a fast load, pack without the pictures and convert them beside the
archive, into a folder named after the game. The player reads them as
textures, with no PNG decode on the console:

```sh
cargo run -p oink-cli -- pack path/to/bundle --no-images -o my-story.oink
sh players/3ds/scripts/art.sh path/to/bundle <card>/3ds/oink/my-story/art
```

## Build targets

- `make 3ds` builds the `.3dsx`
- `make 3ds-release` builds with the release profile
- `make 3ds-fetch` downloads the crate dependencies
- `make 3ds-lint` runs formatting and clippy checks
- `make 3ds-test` builds the tests (running them needs 3dslink)
- `make 3ds-copy SD=<mount>` copies the artifacts to an SD card
- `make 3ds-game [GAME=dir]` packs a game into the romfs, with its art
- `make 3ds-demo` packs the demo story into the romfs
- `make 3ds-art` converts the demo art to romfs textures
- `make 3ds-logo` converts the mascot logo to a romfs texture
- `make 3ds-dice` converts the dice photos to textures
- `make 3ds-marks` converts the line marks to textures

## Limits

- A `.cia` build needs makerom and bannertool, which the devkitPro repositories do not carry; they would come from their GitHub releases.
- A panel longer than one page pages with the touch entries in the
  Inventory and Saves; the Sheet, the Map, and the Log have no
  touch interaction, so their overflows wait for physical paging.

## Licence

Apache-2.0, like the rest of the workspace. libctru and citro2d have
permissive licenses, so the player keeps the workspace license. lodepng
vendors under its own zlib-style license in `c/`.
