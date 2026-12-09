# oink for 3DS

oink plays gamebook bundles on the Nintendo 3DS and 2DS family as homebrew.
This crate is the device player. M0 is closed: the book-mode UI runs on a
real 2DS, and this README documents the state of that spike and the build.

## What it does

The reader holds the console with the hinge on the right, like a book with
the spine on the right: the reading page (top screen) sits on the right, the
touch page on the left. The 3DS framebuffer is natively portrait, so the
framebuffer coordinates are the book coordinates and the player applies no
view rotation.

- The reading page shows the prose with its emphasis, the scene picture when
  one exists, and every description.
- The touch page shows only the story choices. A scene with a picture adds
  one entry: Mostra immagine, and Torna al testo while the picture shows.
- The shoulder buttons (L and R, plus ZL and ZR on New models) cycle the
  views: the scene, then the menu pages (Scheda, Mappa, Inventario,
  Diario). One press steps once, and a menu closes with Chiudi menu on the
  touch page.
- Interactions stay on the touch everywhere. START exits to the Homebrew
  Launcher.

The spike's scene picture is a placeholder. Real pictures, dice overlays,
and panels arrive with the bundles in M2.

## Build

The build runs inside a Podman container, so the host never installs
devkitPro. The Containerfile is local only (gitignored); build it first:

```sh
make 3ds-image            # builds the oink-3ds image (network, once)
make 3ds-fetch PODMAN=1   # fills the cargo registry volume (network, once)
make 3ds PODMAN=1 NET=1   # first build: warms the std dependencies
make 3ds PODMAN=1         # routine builds: offline, about one second
```

The base image is devkitPro's `devkitpro/devkitarm`, pinned by digest. The
derived image adds clang with libclang (bindgen needs it for ctru-sys),
Rust nightly with rust-src and clippy (the 3DS target ships no prebuilt std,
so cargo-3ds compiles std from source), and cargo-3ds.

With a local devkitPro install instead, the same targets run without
`PODMAN=1`: `make 3ds` runs `cargo 3ds build` in `players/3ds` directly.

Artifacts land in `players/3ds/target/armv6k-nintendo-3ds/debug/`: the
`.elf`, the `.3dsx` (the file the Homebrew Launcher runs), and the `.smdh`
(title metadata).

The staged spike builds select one cargo feature:

```sh
make 3ds PODMAN=1 ARGS="--features spike0"   # services and link only
make 3ds PODMAN=1 ARGS="--features spike1"   # citro2d frames, no text
make 3ds PODMAN=1                            # the full spike
```

## Run on the console

Copy the `.3dsx` to the SD card, into the folder the Homebrew Launcher
reads, or run `make 3ds-copy SD=<mount>`:

```sh
make 3ds-copy SD=/run/media/$USER/<card>   # copies to <card>/3ds/
```

Open the Homebrew Launcher and start oink. Azahar, the community fork of
Citra, also runs the `.3dsx` on the host.

## Build targets

- `make 3ds` builds the `.3dsx`
- `make 3ds-release` builds with the release profile
- `make 3ds-lint` runs formatting and clippy checks
- `make 3ds-test` builds the tests (running them needs 3dslink)
- `make 3ds-copy SD=<mount>` copies the artifacts to an SD card
- `make 3ds-cia` builds the `.cia`: planned for M3, it needs makerom in the
  container image

## Engine and next steps

The crate already declares the engine dependencies for M1:
`oink-core`, `oink-bundle` without `fs`, and `oink-ui` without `render`.
The next steps: play the demo bundle from a `.oink` archive with the story
choices on the touch page, then the panels behind the shoulder cycling with
their descriptions on the reading page, the dice overlay, saves, and the
library. See `3ds_issue.md` at the repository root for the design record.

## Licence

Apache-2.0, like the rest of the workspace. libctru and citro2d have
permissive licenses, so the player keeps the workspace license.
