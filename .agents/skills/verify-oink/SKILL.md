---
name: verify-oink
description: |
  Drive the oink terminal player (`oink run`, full-screen TUI and plain
  transcript) the way a reader does, and capture evidence. Use to prove that a
  change to oink-cli, oink-core, oink-rulebook, oink-bundle, or the demo game
  works in the real app: scenes, choices, dice rolls, fights, the dice overlay,
  the sheet, map, inventory, and log pages, saves, and endings. It also drives
  the Nintendo 3DS player (players/3ds) in the Azahar emulator. It does not
  cover the Kobo player.
---

# Verify oink

oink plays a gamebook bundle in the terminal. This skill runs the real binary
in a private tmux server, presses real keys, and saves what the screen shows.
You need `cargo` and `tmux`. There is no server, port, login, or database.

Run every command from the repository root. The examples use this variable:

```sh
D=.agents/skills/verify-oink/scripts/drive.sh
```

`$D` with no arguments prints the command list. In zsh and bash, `$D build`
works as written.

## Launch

Build once after each code change:

```sh
$D build
```

Then open a player. Pick a new run name for each proof, for example `fix-log`:

```sh
$D start fix-log --seed 7
$D wait fix-log "Take the veteran preset"
```

If `wait` prints `saw:`, the player is ready. `start` alone does not prove that. Flags after the run name go to `oink run`. The window is 100 by 40.

`start` copies `examples/high-pass` without its saves, because the player
writes `saves/` beside the bundle. Never drive the player on
`examples/high-pass` itself: that can overwrite the saves of the user. To drive
another bundle, set `OINK_BUNDLE=<dir>` on every command of the run.

Each run has its own tmux server and bundle copy, so runs can go side by side.
All runs share `target/debug/oink`. Do not build while a run is live.

## Doctor

When anything looks wrong, run this first. It changes nothing:

```sh
$D doctor fix-log
```

It prints `ok` or `BAD` lines and exits 1 on any `BAD` line. The lines cover the
binary, its age against the sources, the process, and the screen. If the binary
is older than the sources, stop the run, build, and start again.

## Drive

Read [features/README.md](features/README.md), then follow the file of the
feature you changed. The pattern is always the same: act, wait for text, snap.

```sh
$D keys fix-log 1                        # pick choice 1
$D wait fix-log "Shoulder the pack"      # the next scene is on the screen
$D click fix-log "Shoulder the pack"     # a mouse click on visible text
$D screen fix-log                        # look, save nothing
```

| Key | Effect |
|---|---|
| `1` to `9` | pick a choice |
| `Up`, `Down`, `Enter` | move the highlight, take it |
| `s` `a` `i` `l` `m` | sheet, map, inventory, log, save menu |
| `BSpace` | close a page |
| `PPage`, `NPage`, `Home`, `End` | scroll or turn pages |
| `q`, `Escape` | quit |

Wait for text that is new on the next screen. Text that both screens show makes
`wait` return too early. Pass `--seed`, because the dice are random without it.

## Evidence

```sh
$D snap fix-log after-pick     # 01-after-pick.txt and 01-after-pick.ansi
$D slot fix-log 1              # a copy of the save file
$D exit fix-log                # the exit code, after the player quits
```

Evidence goes to `target/verify-oink/<run>/evidence/`. Git ignores that folder,
and `make clean` deletes it. `actions.log` there lists every start, key, click,
wait, and exit code, with the git revision. The `.ansi` file keeps colors and the
highlight: view it with `cat`.

A proof meets these rules:

- Use keys, clicks, and `oink run` flags. A unit test or an edited save file is
  not a proof of the player.
- Snap before and after the action, not only the last screen.
- Prove side effects too. For a save, copy the slot file and load it again in a
  new process.
- For a bug fix, show the failure on the old build and the pass on the new one.
- Use the transcript to prove story logic and rules. It cannot prove layout,
  keys, the dice overlay, or saves.
- Report each step you skipped, and why.

## Cleanup

```sh
$D stop fix-log
```

This stops the tmux server of this run and deletes the bundle copy with its
saves. The evidence stays. If you use the same run name again, new snapshots
join the old ones. Run `stop` after failed attempts too. Never use
`pkill oink` or `tmux kill-server`: the user can have a game open.

## The 3DS player

The 3DS player has its own driver, `scripts/drive3ds.py`, and needs the Azahar
emulator. Follow [features/3ds-player.md](features/3ds-player.md).

## Limits

- `start` adds `--images text`, so pictures show as alt text. Pass
  `--images halfblocks` to see drawn pictures. Kitty, iTerm2, and Sixel output
  needs a person with such a terminal.
- The Kobo player is a separate workspace: use `make kobo-test` and
  `make kobo-sim`.
