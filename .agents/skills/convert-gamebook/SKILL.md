---
name: convert-gamebook
version: 1.2.0
description: |
  Convert an existing gamebook (PDF, EPUB, HTML, or text) into a playable
  oink bundle: story.ink scenes, rulebook.yaml rules, config.yaml ui, and
  extracted pictures. Use when the user asks to convert, import, or port a
  gamebook, librogame, Fighting Fantasy or Lone Wolf style book, or any
  numbered-section interactive book into oink. The skill asks for the source
  path and the ruleset files, generates a ruleset when none exists, maps
  combats to the engine fight loop, extracts pictures into the bundle
  art folder, and playtests the result with the oink CLI.
---

# Convert a gamebook

Turn a gamebook file into an oink bundle that plays in the terminal. The
user supplies the ruleset, or the skill generates one after a few questions.
The existing CLI is the playtest tool. Read `references/mapping.md` before
you write any Ink, and `references/rulesets.md` before you generate a
ruleset. Load the `simple-english` skill before you write reports or docs.

## Hard rules

- Make no engine, crate, or workspace changes. The skill only writes a bundle,
  a workdir, and its own venv.
- Never rewrite an existing rulebook definition. Add missing definitions only
  after the user approves the diff.
- Keep book prose verbatim. Add only emphasis markup and scene tags.
- Never use sudo or install system packages. The venv is the only install.
- Leave `examples/high-pass/` untouched.
- Converted copyrighted books are for personal use. Say so in the report.

## Phase 0: ask the questions

Ask with AskUser, in one questionnaire:

1. The source book path (PDF, EPUB, HTML, Markdown, or text).
2. The target bundle directory. The skill writes `config.yaml`,
   `rulebook.yaml`, `story.ink`, and `art/` there.
3. The `config.yaml` path (title and ui block) and the `rulebook.yaml` path
   (ruleset). One directory that holds both files is accepted.

oink keeps rules and ui in two files. If the user points at one combined
file, split it: `title` and `ui` go to `config.yaml`, the rest goes to
`rulebook.yaml`.

If the user has no ruleset files, generate them. Ask the three questions in
`references/rulesets.md` (dice system, stat names, health resource), build
both files from the matching template, and show them for approval. Then
continue with the generated files as the user's ruleset.

## Phase 1: preflight

Validate the ruleset through the real binary before any conversion work.
Copy `config.yaml` and `rulebook.yaml` into a scratch directory, add a
`story.ink` that holds only `-> END`, and run:

```sh
oink run SCRATCH --plain < /dev/null
```

Exit 0 and empty stderr mean the files load. Read load errors from stderr
and fix the files with the user before you continue.

Set up extraction. From the skill folder:

```sh
python3 -m venv .venv
.venv/bin/pip install pymupdf
```

pymupdf is the only third-party dependency. EPUB, HTML, and text use the
Python standard library. If pip fails, fall back to system `pdftotext` and
`pdfimages` when they exist. Otherwise stop and name the missing tool.

## Phase 2: extract

```sh
.venv/bin/python scripts/extract.py SOURCE --out WORKDIR
```

The script writes per-page or per-chapter text, pictures with provenance,
and `turn to N` link candidates. Read its stdout summary. If it reports a
missing PDF dependency, return to Phase 1.

## Phase 3: build the section map

Read the extracted text. Build `WORKDIR/sections.json` with one entry per
numbered section. The schema is in `references/mapping.md`. Record prose,
choices and targets, effects (items, stat changes, checks, combats), picture
refs, and ending flags. Use the link candidates as hints, not as truth.

If the book has no numbered sections, fall back to chapter knots with the
explicit links you find. Report the lower confidence in the final report.

## Phase 4: map the rules and approve the diff

Read the book's rules and character creation text. Propose a mapping table:
book stat to rulebook id, book test to check call, book combat to an enemy
definition plus a fight knot, book mid-fight event to a combat trigger.
Propose a rulebook diff for missing
definitions: book items, a health-like resource when absent, conditions,
difficulties, the `combat` block, and one enemy per book fight. Take the
combat values from the book, and set `damage_per_degree: 0` for fixed-damage
combat.

Show the table and the diff to the user. Apply only approved additions.
Keep the user's dice profiles unless the user approves a change. Add the
health resource to a bar in the ui block so the player sees it. After the
approved additions, re-run the scratch load check from Phase 1 on the updated
files: combat validation only runs when a rulebook holds enemies.

### Mechanics that need an extension

Some books have a mechanic that Ink and the rulebook cannot express: a pack with
slots, a board or a card game, a fight with its own rules. An
[extension](../../../docs/reference/extensions.md) is a script in the bundle that
can do it. List these mechanics for the user with the section numbers, and give
two options for each:

- The nearest approximation from `references/mapping.md`.
- An extension, with one line about what the reader would see and do.

Use an extension only after the user chooses it. Then load the
`write-extension` skill, and give it the rules of the book word for word. Convert
the rest of the book first, with the approximation in place, so that the bundle
plays before the script exists.

## Phase 5: generate the bundle

Write the four parts. Follow every recipe in `references/mapping.md`.

- `story.ink`: one knot per section, choices with diverts, guards for book
  conditions, EXTERNAL declarations for every function used, fight knots with
  `start_combat`, `combat_outcome`, and one trigger branch per mid-fight
  event, inventory calls, and `-> END` for endings.
- `config.yaml`: the user's ui block, the book title, speakers for dialog
  scenes, and the health resource on a bar.
- `rulebook.yaml`: the user's file plus approved additions.
- `art/`: the selected pictures, PNG, PGM, or PPM only. Reference them with
  `# mode: image` and `# image: art/<file>`. Item pictures use the rulebook
  `image:` field.

## Phase 6: playtest until green

Write `WORKDIR/walks.json`: a load walk, one walk per main route, one win and
one lose walk per combat, one walk per item pickup and use, and one walk per
creation branch. Use the seed search for dice-dependent outcomes. The schema
is in `scripts/playtest.py`.

```sh
python3 scripts/playtest.py BUNDLE --walks WORKDIR/walks.json --bin oink
```

The driver runs `oink run BUNDLE --seed N --choices ... --plain` per walk.
It asserts exit 0, empty stderr, expected text, and the ending line when the
walk must end. It also audits the story: every divert target exists, every
knot is reachable, and every converted section has a knot.

Combat walks follow the engine's own menu:

- During a fight each `--choices` pick resolves one engine action menu pick.
  The placeholder choice consumes no pick. The item and special actions take
  a second pick, described below.
- The menu numbers are 1 attack, 2 use item, 3 special, then 4 flee and
  5 bribe when the enemy allows them. The numbers shift when the enemy
  offers fewer actions. The transcript prints the menu before each prompt.
- An item or spell pick opens a numbered list of its own: consumables for
  the item list, the rulebook spells for the special list. Both lists are
  sorted by id, not by rulebook or inventory order. A rejected cast keeps
  the list open and spends the pick, not the round. A number past the end
  of a list ends the run with an error.
- Round counts change with the seed. Pad the attack picks, and make every
  pick after the fight ends either intentional or unreachable.
- Write one win and one lose walk per fight. Add a flee or bribe walk when
  the book offers it, and an item or spell walk when the conversion uses
  one.
- A fight with a mid-fight event needs one walk per trigger route. A round
  gate fires on a fixed round, so its walk is stable: pad the attack picks to
  the gate and pin the branch prose. A damage trigger fires on the first hit
  that crosses the threshold, so pin the scene after it. Branch text is the
  evidence; the engine does not print the outcome word.
- Pin expectations to verbatim book prose or engine log lines, never to
  invented prose. Give every combat walk engine markers: the whole `[combat]`
  status line with both names and both maxima, a round-log line such as
  `You hit the <enemy> for N.` or `The <enemy> hits you for N.`, and the
  numbered menu lines. The driver matches substrings, so these markers are
  necessary evidence, not proof: a story that never calls `start_combat`
  cannot produce them by following this recipe, and only a story written to
  imitate the engine could. Use `forbid` to block the route the walk must
  not take.
- A conditional fight instruction ("If the imp kills you, ...") belongs in
  the outcome branches and nowhere else, the way a "turn to N" line becomes
  a choice. The book's death prose in the `lost` branch gives the lose walk a
  stable sentence to pin, without letting opening narration satisfy it.

Fix the bundle and rerun until every walk and the audit pass. Do not weaken
an assertion to make a walk pass. Fix the story instead.

## Phase 7: report and hand off

Write `CONVERSION.md` in the bundle: coverage counts, the mapping table,
approximations and unsupported mechanics, applied rulebook additions,
playtest results, picture provenance, and the personal-use note.

Give the user the interactive command and the exact scripted walks:

```sh
oink run BUNDLE
oink run BUNDLE --seed 7 --choices 1,2,1 --plain
```

## Verify the skill itself

After a change to the skill, run the end-to-end self-test:

```sh
.venv/bin/python scripts/make_fixture.py target/convert-selftest/book.pdf
.venv/bin/python scripts/extract.py target/convert-selftest/book.pdf --out target/convert-selftest/work
```

Convert the fixture into `target/convert-selftest/bundle` with
`tests/config.yaml` and `tests/rulebook.yaml`, then run:

```sh
python3 scripts/playtest.py target/convert-selftest/bundle --walks tests/walks.json
```

Every walk and the audit must pass. Then run `make test` and `make lint`.

## What not to do

- Do not summarize or rewrite book prose.
- Do not invent rulebook definitions without approval.
- Do not change the combat engine, add a new crate, or add a new playtest
  engine tool.
- Do not write an extension for a mechanic that the user did not approve.
- Do not run the conversion against the demo bundle.
- Do not commit the venv, the workdir, or converted copyrighted text.
