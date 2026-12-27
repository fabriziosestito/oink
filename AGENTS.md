# AGENTS.md

oink is a gamebook engine for e-ink devices, written in Rust. A game bundle
holds its story in Ink, and its rules and presentation in YAML.

This file holds only the rules that the code, the checks, and the docs do not
show. Do not add feature descriptions, API lists, or plans here.

## Where to look

- [docs/architecture.md](docs/architecture.md) describes the crates, what each one
  owns, and how the players differ.
- [docs/reference/](docs/reference/) is the contract for Ink functions, scene tags,
  YAML, the `ui` block, and the Rust API.
- [CONTRIBUTING.md](CONTRIBUTING.md) lists the commands and the player flags.

## Rules

- Keep `oink-core` and `oink-rulebook` free of display, input, and file access.
  Players own those.
- Keep item, perk, and enemy data in `rulebook.yaml`. Ink refers to it by ID.
- Read bundles through `oink-bundle` in every player. Do not parse the bundle
  files in a player.
- If you change an Ink function, a scene tag, a YAML field, or a public Rust
  API, update its page in `docs/reference/` in the same change.
- Put future designs in GitHub issues, not in the docs.
- Do not use `examples/high-pass/` in `oink-core` or `oink-rulebook` tests. Use
  `oink-core/tests/fixtures/` or inline YAML, because the demo story changes.

## Before you finish

- Run `make fmt`, `make lint`, and `make test`.
- If you change what a reader sees in the terminal player or the 3DS player,
  prove it with the `verify-oink` skill.
- The workspace commands skip `players/kobo`. If you change `oink-core`,
  `oink-bundle`, or `oink-ui`, also run `make kobo-test`. It needs a Cobalt
  checkout at `../Cobalt`. If there is none, report that you did not run it.
- The workspace commands also skip `players/3ds`. If you change it or one of those
  crates, run `make 3ds-lint` and `make 3ds-test`. They need devkitPro, which the
  dev container in `.devcontainer/` has. If you cannot run them, report it.
- The workspace commands also skip `players/tauri`. If you change it or one of those
  crates, run `make tauri-lint` and `make tauri-test`.
- Do not run `make kobo-install` without a request from the user. It replaces the
  Cobalt runtime on the connected reader.

## Commits and pull requests

- Write one Conventional Commits line of at most 100 characters, with no body:
  `fix(cli): clamp the scroll offset`. A `Signed-off-by:` trailer is allowed.
- Open each pull request with `--assignee @me` and at least one `--label`. The
  `pr-metadata` check fails without them. To run it, use `make pr-check PR=<number>`.
- Never add `Co-Authored-By:`, "Generated with", or any other tool credit. The
  user is the only author.
