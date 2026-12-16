# Transcript

With `--plain`, a pipe, or `--choices`, the player prints the story as text. Scripts
and CI use it, and it is the quickest proof of story logic and rules.

## Sub-features

- `text-walk` plays a list of picks to the ending.
- `text-repeat` prints the same text for the same seed.
- `text-debug` adds the details of each check.
- `text-error` fails with a clear message on a bad pick.

## How to get to it (user POV)

- Run `oink run <bundle> --seed 7 --choices 1,1,1`.
- Pipe picks into `oink run <bundle>`, one for each line.
- Add `--plain` in a terminal, and `--debug` for the details.

## Driving it with drive.sh

Preconditions: the baseline in [README.md](./README.md). `plain` needs no session.

- **Play to the ending.** Run `$D plain text walk --seed 7 --choices 1,1,1,1,1,1,1,1`. The exit code is 0. Run `grep "terminano qui" target/verify-oink/text/evidence/walk.stdout`. One line matches.
- **Repeat the seed.** Run `$D plain text again --seed 7 --choices 1,1,1,1,1,1,1,1` and `cmp target/verify-oink/text/evidence/walk.stdout target/verify-oink/text/evidence/again.stdout`. `cmp` prints nothing.
- **Show the details.** Run `$D plain text debug --debug --seed 7 --choices 1,1,1,1,1,1,1,1` and `grep "Environment entered: Dark" target/verify-oink/text/evidence/debug.stdout`. The plain walk does not have this line.
- **Make a bad pick.** Run `$D plain text bad --choices 9`. The helper prints `exit code: 1`. Run `grep "choice 9 is out of range: this scene has 2 choices" target/verify-oink/text/evidence/bad.stderr`.
- **Pipe the picks.** Run `printf '1\n1\nq\n' | $D plain text pipe --seed 7` and `grep "Search the cairn" target/verify-oink/text/evidence/pipe.stdout`. The exit code is 0.
- **Clean up.** Run `$D stop text`.

## Gotchas

- If the picks run out, the run stops without an error. Look for the ending line: exit code 0 alone does not prove that the story ended.
- `plain` reports the exit code of `oink` as text and in `<name>.exit`. The helper itself exits 0.
- `plain` without `--choices` reads stdin. Pipe the picks in, or it waits.
- The transcript prints no dice overlay and no page titles.
