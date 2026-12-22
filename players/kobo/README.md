# oink for Kobo

oink plays gamebook bundles on a Kobo e-reader through Cobalt, a runtime for
Kobo devices. The player is a Cobalt application: the runtime owns the panel,
the input, and the files, and this crate describes screens.

## What it does

- The demo story, The High Pass, is built into the binary and plays offline.
- A bundle arrives as one `.oink` file on the application's shelf, and the
  library lists what is there.
- A scene shows the scene picture, the prose with its emphasis, the check
  results and notices with their marks, the numbered choices, and the pages of
  a long scene or a long choice list. The player makes the picture smaller to
  keep a scene and its choices on one page. When an image scene cannot show
  its picture, its `# alt:` text takes its place.
- The values of the top bar show in a thin line under the title, and the
  values of the bottom bar in a thin line at the bottom of the screen.
- A dialog scene shows the portrait and names its speaker in a heading, with
  the mood's own picture when the story gives one.
- A scene tagged `# dice: overlay` shows each active check as a real photo of
  every die rolled, the total, and the outcome. A large pool pages with the
  page arrows.
- The inventory lists the carried items, and each row opens a page with the
  item's picture, weight, tags, and description.
- The buttons in the top bar open the character sheet, the map, the
  inventory, the log, and the save slots. The first button shows as a word,
  and the rest are in the **⋯** menu.
- The map page shows the map picture with the reader's place and a numbered
  marker on each spot the story marked.
- The application saves on every scene it leaves, and it reopens the saved
  game with its autosave when it starts again.

## Build

The application needs a Cobalt checkout beside this repository:

```text
oink/
  players/kobo/      this crate
Cobalt/              github.com/BandarLabs/Cobalt
```

The path in `Cargo.toml` is `../../../Cobalt/crates/kobo-sdk`. Move either
checkout and update the four paths there.

```sh
make kobo-demo     # packs examples/high-pass into players/kobo/assets
cd players/kobo
cargo test         # the screens, validated on a Clara BW panel
cargo build
kobo dev           # the browser simulator
```

`kobo dev` serves the simulator at <http://127.0.0.1:8787>. The `kobo`
command comes from the Cobalt checkout:
`cargo install --path crates/kobo-cli`.

The demo asset is generated, not committed by hand:

```sh
cargo run -p oink-cli -- pack examples/high-pass -o players/kobo/assets/high-pass.oink
```

## Build for the reader

The device binary is a static ARMv7 hard-float executable. It needs the Rust
target and an ARM C cross-compiler, because the TLS stack and the bundled
SQLite library contain C:

```sh
rustup target add armv7-unknown-linux-musleabihf
sudo apt-get install gcc-arm-linux-gnueabihf      # Debian and Ubuntu
cd players/kobo
cargo build --release --target armv7-unknown-linux-musleabihf
```

## Install and play

A Cobalt app cannot be side-loaded: the runtime only admits signed packages
from the Store, or applications built into the runtime. The player therefore
ships inside Cobalt, and installing it replaces the runtime on the reader.

Plug the reader in, tap Connect on its screen, and run this from the
repository root:

```sh
make kobo-install VOLUME=/run/media/$USER/KOBOeReader
```

It copies the player into the Cobalt checkout as `apps/oink`, builds
`target/kobo/KoboRoot.tgz`, and copies it to the reader's `.kobo` folder,
checking the bytes. Eject, unplug, and hold the power button until the reader
restarts.

The build needs a C cross-compiler for ARM, because the TLS stack and the
bundled SQLite library contain C: `sudo apt-get install
gcc-arm-linux-gnueabihf`, or zig on the PATH. It builds with Rust stable,
because the Cobalt checkout pins 1.85.1 and the oink engine's Ink runtime
needs a newer compiler.

With a reader already on Wi-Fi, the same package goes across without USB:

```sh
RUSTUP_TOOLCHAIN=stable kobo deploy --device <address>
```

## Add a bundle

1. Pack the bundle on the computer:

   ```sh
   cargo run -p oink-cli -- pack path/to/bundle -o my-story.oink
   ```

2. Push it to the application shelf with
   `players/kobo/scripts/push.sh my-story.oink <address>`.
3. In oink, tap Refresh. The bundle appears under the demo.

See [docs/kobo.md](../../docs/kobo.md) for the user guide and
[docs/reference/yaml.md](../../docs/reference/yaml.md) for the bundle files.

## Limits

- Cobalt apps read their own shelf, not a folder on the card. There is no
  `/oink` folder to copy into over USB. The push above is the supported way
  in, and it needs Wi-Fi.
- A `dialog` scene shows its portrait above the prose, not in a column beside
  it: the runtime lays prose out at the full width of the page.
- A callback has 250 ms. Loading a bundle parses YAML and the story inside
  one callback, which is measured at about 30 ms for the demo.

## Licence

The application is AGPL-3.0-only, because `kobo-sdk` is AGPL-3.0-only with no
linking exception. The oink crates it uses stay Apache-2.0. Story content
packed into an archive keeps its own licence, and The High Pass ships with
this repository under the same terms as the rest of it.
