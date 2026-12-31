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

## Build an AppImage for any Linux

The AppImage from `make tauri-package` needs a glibc at least as new as the one
on the computer that built it. To build one that carries its own glibc and
WebKitGTK, use Docker:

```sh
make tauri-appimage
```

The result is `target/appimage/oink-<arch>.AppImage`, for the architecture of
your computer. The build runs in an Arch Linux container, so it also works on
macOS.

If the AppImage does not start because the system has no FUSE, add
`--appimage-extract-and-run`.

If the window stays blank, turn off the DMA-BUF renderer of WebKit:

```sh
WEBKIT_DISABLE_DMABUF_RENDERER=1 ./oink-x86_64.AppImage
```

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
