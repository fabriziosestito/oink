# oink for 3DS

oink plays gamebook bundles on the Nintendo 3DS and 2DS family as homebrew.
This crate is the device player. It runs on real hardware, and it has the
engine, the panels, the saves, the library, and the dice overlay.

## What it does

The reader holds the console sideways, with the hinge upright like the spine of a
book. The reading page is the top screen, on the right. The touch page is on the
left. The 3DS framebuffer is natively portrait, so the
framebuffer coordinates are the book coordinates and the player applies no
view rotation. On New models the player unlocks the 804 MHz CPU and the L2
cache.

- The startup shows the mascot with "powered by oink", then the library.
  The library lists the built-in game first, then every `.oink` archive in
  `sdmc:/3ds/oink/`.
- A tap opens a title, behind the same splash, and the story starts.
  SELECT returns to the library at any point, and SELECT inside the
  library goes back to the open game.
- The reading page shows the prose with its emphasis, the check records, the
  state notices, and every description, including those in the panels. The
  text uses bitmap versions of Literata, the desktop Oink serif, and falls
  back to the console system font when the fonts are missing or do not cover
  a string. A header band carries the running title on the left and the top
  bar values on the right, over a thin rule; the foot line carries the bottom
  bar values and the page number. A paper texture and the shade of the spine
  near the hinge sit behind both pages. A dialog scene puts the speaker's name
  above the prose and applies the mood style; Show picture opens the speaker's
  portrait full page. An image scene keeps the prose and offers Show picture
  on the last reading page; the picture shows full page on the top screen. If
  the game does not include the picture, the alt text shows above the prose.
- The touch page shows the story choices as a numbered book list, with
  underlines on the choices and a wash on the pressed row. The story choices
  show on the last reading page of a scene; the labelled rows `Next page →`
  and `← Previous page` turn the reading page and sit under the choices and
  the other rows. Every other paged view uses the same rows, and the library
  rows turn its title list. A scene with a picture adds one entry on its last
  page. It reads Show picture, or Back to text while the picture shows. A long
  choice wraps to more lines, and a long title shrinks in the header, so
  neither runs off the screen.
- Along the bottom of the touch page a bar holds the view tabs while a game
  is open: Text, Sheet, Map, Items, Log, and Saves. The tabs fill the bar and
  switch the view at a tap, like the shoulder buttons.
- A fight opens with a card on the reading page: both fighters in two columns,
  each with a life bar, hit points, and attack, a washed name for a fighter
  close to defeat, and the swords mark between them. The lines of the last
  round follow in muted grey. The touch page shows the action menu, and a
  failed action writes its reason under the prose.
  Use item and Special open their list, one row per consumable or spell,
  with Back to the menu. The last screen of a fight offers Continue, which
  returns to the story. A fight that a story trigger stops ends the same way, and
  the story branches on `interrupted`.
- The shoulder buttons (L and R, plus ZL and ZR on New models) cycle the
  views: Text, Sheet, Map, Inventory, Log, and Saves. The library stays
  out of the rotation.
- The Sheet, the Map, and the Log show their panels, turned with the page
  rows. The Map draws its label as a centred ribbon above the framed
  picture of the active map, with the reader's place and the marked spots
  on the picture, and puts its legend on the touch page. A map without a
  picture shows its label and legend as text.
- The Inventory lists the carried items with their description and weight,
  and a small thumbnail beside each entry when the game has one. A tap on an
  entry opens its page on the reading page. The page shows the description,
  the weight, the tags, the consumable flag, and the count; Show picture
  opens its picture full page when the game has one. The page rows and the
  rows More items and Previous items keep the reading page and the list on
  the same items: a turn of either one moves both.
- An extension page puts the pieces of its boards, its buttons, and its lists on
  the touch page, and its text, bars, and pictures on the reading page. A game can
  add up to two views, each with a tab before Saves. A page with more than the
  touch page holds gets More and Back, and a long text gets Next page and Previous
  page below them.
- The Saves view is a framed dialog with Bookmarks and Settings. Bookmarks
  holds three save slots on the SD card, plus the autosave the player writes
  on every scene change. A tap saves into a slot, a filled slot offers Load,
  and the autosave offers Load autosave. Settings holds the Dice animation
  switch, which turns the tumble of the dice card on or off and is kept in
  `sdmc:/3ds/oink/settings.json`.
- Each game keeps its own saves, keyed by its story or its file name.
- A scene tagged `# dice: overlay` shows its checks as the dice overlay,
  with one photo per rolled die, the total, and the outcome. The dice tumble
  in unless Dice animation is off, and the touch page shows Continue to the
  next check.
- Every other action uses the touch screen. START exits to the Homebrew
  Launcher.

## Build

### With the dev container

The easiest way to get the toolchain is the dev container in `.devcontainer/`.
It has devkitARM, a pinned Rust nightly with rust-src, clang, cargo-3ds, and
ImageMagick, so you need only Docker on the host. Open the repository in any
editor with dev container support, or build straight from a shell:

```sh
docker build -t oink-3ds .devcontainer
docker run --rm -v "$PWD":/workspaces/oink -w /workspaces/oink oink-3ds make 3ds
```

On Linux, open the repository in an editor. The editor maps your user ID into the
container, so you own the build output.

### With a local install

The build needs a local devkitPro install with devkitARM, the Rust nightly
toolchain, and cargo-3ds. The 3DS target ships no prebuilt std, so cargo-3ds
compiles std from source and needs the rust-src component. bindgen needs
clang with libclang for the ctru-sys bindings.

1. Install devkitPro with devkitARM. Follow the
   [devkitPro getting started guide](https://devkitpro.org/wiki/Getting_Started).
2. Install ImageMagick for the picture scripts.
3. Set `DEVKITPRO` and `DEVKITARM`, and put the devkitPro tools and the
   devkitARM linker on your `PATH`. The build calls `arm-none-eabi-gcc`,
   `tex3ds`, `mkbcfnt`, `smdhtool`, and `3dsxtool` by name:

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
make 3ds-fonts            # players/tauri/ui/fonts -> romfs bitmap fonts
```

The demo art converts the same way, so the console imports the scene and
item pictures whole instead of decoding PNGs at runtime. Games from the
SD card keep their PNGs and take the decode path:

```sh
make 3ds-art              # examples/high-pass art -> romfs textures
```

The built-in game packs without its pictures, because the console loads
them from the romfs textures. Each build has one built-in game. `make 3ds-game`
packs the story and the art of your game into the romfs, and the library lists it
first:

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

The build writes the `.elf` and the `.3dsx` to
`players/3ds/target/armv6k-nintendo-3ds/debug/`. The Homebrew Launcher runs the
`.3dsx`. The build ends with `3dsxtool` re-packing the `.3dsx` with the oink icon and the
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
- `make 3ds-paper` converts the paper photo to the page background texture
- `make 3ds-fonts` converts the shared Oink serif to bitmap fonts

## Limits

- A `.cia` build needs makerom and bannertool, which the devkitPro
  repositories do not have. Both are on GitHub.

## Licence

Apache-2.0, like the rest of the workspace. libctru and citro2d have
permissive licenses, so the player keeps the workspace license. lodepng
vendors under its own zlib-style license in `c/`.
