---
title: Play on a computer
---

# Play on a computer

The desktop player opens a game as a book in a window, with two pages side by
side. It runs on macOS, Linux, and Windows, and includes the demo, The High Pass.

![The shrine-keeper scene of the demo in the Oink theme, with the text on the left page and the portrait on the right page](../assets/player-desktop-oink.jpg)

oink has no published downloads yet, so you build the player.

## Check what you need

- Stable Rust.
- On Linux, WebKitGTK. On Debian or Ubuntu, run
  `sudo apt-get install libwebkit2gtk-4.1-dev librsvg2-dev`.
- On Windows, WebView2. Windows 11 includes it.

The [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) list the
packages for other systems.

## Start the player

From the root of the oink checkout, run:

```sh
make tauri
```

To build an installer, add the Tauri CLI and package the player:

```sh
cargo install tauri-cli --version "^2" --locked
make tauri-package
```

The results are in `players/tauri/target/release/bundle/`.

## Build a portable Linux AppImage

You need Docker for this. From the root of the checkout, run:

```sh
make tauri-appimage
```

This writes `target/linux/<arch>/oink-<version>-<arch>.AppImage`. The architecture
is `x86_64` or `aarch64` and defaults to the host architecture. You can choose
the other architecture with `ARCH=...`, for example:

```sh
make tauri-appimage ARCH=aarch64
```

Building the other architecture uses emulation and is slow. On macOS, use
Docker Desktop. Apple Silicon builds the `aarch64` image natively and the
`x86_64` image through emulation. The build runs in a pinned Arch Linux
container, so the host needs no WebKitGTK or GTK packages.

The AppImage carries all the libraries it needs, including glibc and its
`ld-linux` loader, WebKitGTK and its helper processes, GTK with its Wayland and
X11 backends, the Wayland client libraries, GIO modules, gdk-pixbuf loaders,
GSettings schemas, GStreamer, and Mesa. The application and its WebKit helper
processes start with the bundled loader and glibc, not the system glibc. The
AppImage runtime is static and does not need libfuse2.

It runs on both Wayland and X11. The player does not force `GDK_BACKEND`; GTK
uses the session's display server and respects `GDK_BACKEND` if you set it.
The desktop file is named `oink.desktop`, which matches the Wayland `app_id`
of the player.

On a system without FUSE, unpack and run the image with:

```sh
./oink-<version>-x86_64.AppImage --appimage-extract-and-run
```

The AppImage uses the host's proprietary NVIDIA driver when one is installed.
It was built against a recent glibc so the driver's user-space libraries can
load. The NVIDIA kernel module must match the running kernel; the AppImage
cannot fix a missing or mismatched driver. If the driver needs a newer glibc
than the AppImage contains, it cannot load either. On some NVIDIA systems
WebKitGTK shows a blank window or crashes with the DMA-BUF renderer. As a
workaround, start the AppImage with:

```sh
WEBKIT_DISABLE_DMABUF_RENDERER=1 ./oink-<version>-x86_64.AppImage
```

The player does not set this variable by default.

The AppImage removes its bundle environment and library variables before it
starts host programs such as `xdg-open`.

## Test the portable Linux AppImage

`make tauri-appimage-test` runs the AppImage in clean containers without GTK
or WebKitGTK, saves screenshots, and checks the processes and `/proc` maps.
It checks the bundled glibc and loader, WebKit helper processes, Wayland or
X11 backend, desktop file, single instance, opening a `.oink` argument, file
dialogs, and the opener plugin. A second container runs the headless compositor
or X server so it does not share GTK or WebKitGTK with the application.

```sh
make tauri-appimage-test
```

The test follows the current session by default. On a Wayland session it runs
the Wayland test, on an X11 session the X11 test, and with no graphical session
on Linux, or on macOS, it runs both headless. If a real graphical session
exists, it also starts the AppImage once on the host in that session, with the
other display variable unset, and closes only the process it started.

Choose the tests explicitly with `DISPLAY_SERVER`:

```sh
make tauri-appimage-test DISPLAY_SERVER=auto
make tauri-appimage-test DISPLAY_SERVER=wayland
make tauri-appimage-test DISPLAY_SERVER=x11
make tauri-appimage-test DISPLAY_SERVER=both
```

The test prints the chosen tests and why. The container tests cover Debian 11,
Debian 12, Rocky Linux 9, Fedora, Arch Linux, and Alpine Linux, with the
AppImage architecture selected by `ARCH`. On `aarch64`, Arch Linux is skipped
because it has no official arm64 Docker image. Results and screenshots are in
`target/linux/<arch>/test-results/`. Before you share an AppImage, run
`make tauri-appimage-test DISPLAY_SERVER=both` so both Wayland and X11 are
tested. The tests need Docker and `cargo`; building the other architecture
uses emulation and is slow.

## Add a game

1. Pack the game into one file:

   ```sh
   cargo run -p oink-cli -- pack path/to/game -o my-game.oink
   ```

2. Add the file in one of these ways:
   - Put it in the `Oink` folder inside your Documents folder. The player reads
     the folder when it starts and when you return to the shelf.
   - Choose **Add a game** on the first page.
   - Drop it on the window.
   - Open it from the file manager, after you install the application.

The last three ways copy the game into the folder. To use a different folder, choose
**Choose another folder** on the first page.

## Play

- Click a choice, or press its number from 1 to 9.
- When a text needs more than one page, click the arrows, or press the left and
  right arrow keys.
- The round buttons open the picture, the character sheet, the map, the
  inventory, and the log.
- Click the gear, or press Esc, to open the bookmarks and the settings.

## Save and load

The player saves after every choice. To keep a scene, open the bookmarks and click
**Save** next to one of the three slots. To return to it, click **Load**.

Each game has its own slots. If you change the story or the rulebook of a game, it
gets new, empty slots. If the autosave does not load, the game starts from the
beginning, and the player keeps the old file as `auto.old.json`. The saves are JSON files in the application data folder:

| System | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/io.github.fabriziosestito.oink/saves` |
| Linux | `~/.local/share/io.github.fabriziosestito.oink/saves` |
| Windows | `%APPDATA%\io.github.fabriziosestito.oink\saves` |

## Change the look

The settings have six themes:

| Theme | Look |
| --- | --- |
| Oink | A modern book drawn in pencil on dotted paper. This is the default. |
| Pencil | A rough pencil drawing of a book on a tavern table |
| E-ink | A flat grey page that flashes when it changes |
| Old book | A leather book with parchment pages |
| Cosmic | A torn book on a carved stone table |
| Terminal | Two old computer screens that type the text, in amber or green |

| | |
| --- | --- |
| ![The shrine-keeper scene in the Pencil theme, on a rough wooden table](../assets/player-desktop-pencil.jpg) | ![The same scene in the E-ink theme, on flat grey pages](../assets/player-desktop-eink.jpg) |
| ![The same scene in the Old book theme, on parchment in a leather cover](../assets/player-desktop-book.jpg) | ![The same scene in the Cosmic theme, on torn pages beside a green crystal](../assets/player-desktop-cosmic.jpg) |
| ![The same scene in the Terminal theme, in amber letters on two screens](../assets/player-desktop-terminal.jpg) | |

You can also set these:

- **Pages.** Automatic shows two pages in a wide window and one in a narrow
  window.
- **Paper.** Choose white or sepia pages. Only Oink has this setting.
- **Pictures.** Show them in colour, in greys, in sepia, or in black ink. Pencil
  starts with greys and keeps its own choice. Terminal has only greys and black
  ink.
- **Animation.** Turn off the page turn, the typing, and the rolling dice. They
  also stop if your system asks for reduced motion.
- **Text size.** Choose one of four sizes.
