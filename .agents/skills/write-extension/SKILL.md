---
name: write-extension
version: 1.0.0
description: |
  Write an extension for an oink game: a Rhai script that draws a custom page,
  runs a minigame or a custom fight, creates the character, or changes what
  counts in a check. Use when the user describes a mechanic that Ink and the
  rulebook cannot express, such as a backpack with slots, a lock to pick, a card
  game, or a duel with its own rules, and when convert-gamebook finds one in a
  book. The skill decides whether an extension is needed, writes the script from
  a template, and tests it with `oink extension`.
---

# Write an extension

An extension is a script inside the game folder. The same script runs in every
player, so it says what is on the page and not how the page looks.

Read [`docs/reference/extensions.md`](../../../docs/reference/extensions.md)
completely before you write a script. It is the contract: every function of oink,
field, component, and limit. This skill does not repeat it. The functions for text,
lists, and maps, such as `remove`, `index_of`, and `split`, come from
[Rhai](https://rhai.rs/book/).

## Hard rules

- Change only the game folder. Do not change a crate or a player.
- Do not invent a function. If the contract has no function for a need, tell the
  user, and propose the nearest rule that works.
- Keep the data of items, enemies, and abilities in `rulebook.yaml`. Put values
  that only the script needs in the `data` map of an item.
- Leave `examples/high-pass/` untouched.

## Step 1: check that the game needs an extension

An extension is more work to write and to test than Ink. Use the first line that
fits:

| The mechanic | Use |
| --- | --- |
| A test, an opposed roll, a bonus from an item or a condition | The rulebook and `roll_check` |
| A fight with rounds, flight, bribes, spells, or a round limit | `start_combat` and combat triggers |
| A riddle, a code to enter, a guess, a few linked choices | Ink choices and variables |
| Points to spend or a past to choose at the start | `character_creation` and Ink, unless the book needs one page for all of it |
| Only some of the carried items count | An extension with `item_active` |
| A page that the reader uses at any time | An extension in `ui.pages` |
| A board, cards, dice to keep, or a fight with its own rules | An extension that the story opens |

If Ink or the rulebook is enough, say so and stop.

## Step 2: agree on the design

Write these points down in a few lines, and show them to the user before you
write the script:

- What the reader sees, and what each tap does.
- How it ends, with a name for each outcome, and what the story does after each.
- What it takes from the character and what it gives back.
- Which part comes from the book, and which part you added.

In a conversion, the book decides the rules. Report each difference.

## Step 3: start from the template

[`template/`](template) is a complete small game with both kinds of script:

- `extensions/satchel.rhai` is a page in `ui.pages` that also changes what
  counts in a check.
- `extensions/dice-game.rhai` is a game that the story opens. `story.ink` shows
  the knot for it.

Copy the script that is nearer into the `extensions` folder of the game, and
declare it in `config.yaml`. `examples/sealed-tower` has larger scripts: a
backpack with slots, a lock, a duel, and a page that creates the character.

## Step 4: write the script

These points cause most of the errors:

- **A function gets copies.** A change to `state` inside a helper function is
  lost. Return the value: `state = push(state)`, or `state.outcome = pay()`.
- **`hero` is a copy too.** Use the functions of the contract to change the
  character. `hero` keeps its old values until the next call.
- **A statement outside a function never runs**, so a top level `const` does not
  exist. Use a function: `fn size() { 5 }`.
- **A `|item|` function sees only its own arguments.** `list.filter(|item| item.id == wanted)`
  fails, because `wanted` is outside it. Use a `for` loop.
- **Only `input` can end a game.** The engine ignores an outcome that another
  function sets.
- **There are only integers.** `7 / 2` is 3, and `1.5` is an error.
- **A missing key gives `()`.** Compare with `()` before you read a field of it.
- **The loop counter comes second:** `for (item, index) in list`.
- **An action is a text.** Put the target in it, such as `"take:" + id`, and read
  it with `action.split(":")[1]`. Do not use a comma.
- **A result between two turns needs a button.** Keep what happened in the state,
  show it with one button such as "Next", and go on in `input`.
- **The text of the knot stays above every page of the game.** Write it so that it
  is still true in the last turn. Put "your turn" in the page.
- **Shuffle by drawing.** Build the deck in `start`, and take cards with
  `deck.remove(roll(deck.len()) - 1)`.
- **`update` runs after each step of the story.** Use it to drop an item that the
  hero no longer has.

Design the page for the smallest screen:

- Give every piece of a board a short label in words. The terminal and the Kobo
  show it in place of the picture, or beside it.
- Give a card about 3 by 3 cells. Four of them fill a board of 12 columns. A piece
  without an action only shows something, such as a card on the table.
- Use tap and then tap, such as "select the item, then its slot". No player can
  drag.
- Keep a board at 14 columns or fewer, also as the sum of two boards in a row. On
  a 3DS, a wider one has pieces that are too small to tap.
- Put the result of a check on the page as text. The player does not show it.
- Offer a way out of a game that the story opens, unless the book forbids it.
- Keep a page to about six buttons, or it takes two screens on a small device.

## Step 5: test the script

`oink extension` shows the page as text, with its actions and the state. From the
oink checkout:

```sh
cargo run -p oink-cli -- extension GAME satchel
cargo run -p oink-cli -- extension GAME satchel --actions hold:knife
cargo run -p oink-cli -- extension GAME --choices 1 --actions throw,stop
```

Give the `id` for a page of `ui.pages`. Leave it out for a game that the story
opens, and give the picks that lead to it. `--seed` changes the dice.

1. Play each route by hand with `--actions`. Compare the page and the state with
   the design after each one.
2. Let random actions look for errors:

   ```sh
   cargo run -p oink-cli -- extension GAME --choices 1 --explore 2000
   ```

   Each walk has its own seed, and an error names the seed and the actions that
   repeat it. The command counts the outcomes, so check that **each** outcome of
   the design is there. If one is missing, play the actions that should reach it.
   A hard one, such as winning a duel, can be out of reach of random actions.
3. Play the knot with `oink run GAME --plain --seed 1 --choices ...` once for each
   outcome, and check the text that follows. While the game is open, a pick is the
   number of an action on the page, as the transcript prints it. Try other seeds
   when the dice decide the outcome.
4. Run `oink pack GAME`. It checks the pictures that the archive needs.

The random actions do not know the game, so their wins say nothing about how hard
it is. For a fight, choose a simple plan, such as "ward when the foe charges, else
attack". Play it with `--actions` on ten seeds, and count the wins.

## Step 6: show it to the user

Give the user the command to play it, and say where the extension is:

```sh
cargo run -p oink-cli -- run GAME
```

Report the outcomes you reached, the rules that you added or changed, and what you
did not test. The command does not show the look of the page. If nobody opened it
in a player, say so.
