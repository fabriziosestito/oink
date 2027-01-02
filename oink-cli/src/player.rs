//! The transcript player. Scenes print one after another like a log, and
//! picks come from lines on stdin or from a fixed list. In a terminal the
//! full-screen player in `tui` takes over unless `--plain` asks for this one.

use std::error::Error;
use std::fmt;
use std::io::{self, BufRead, IsTerminal, Write};

use oink_core::markup;
use oink_core::oink_rulebook::{Rulebook, StateChange};
use oink_core::{CheckRecord, Choice, CombatAction, EngineError, Event};
use oink_ui::reader;
use ratatui::crossterm::terminal;

use crate::picture::Images;
use crate::tui;
use crate::wrap::wrap_plain;
use oink_bundle::{game, Bundle, THE_END};

const PROMPT: &str = "> ";
const MIN_WIDTH: usize = 20;
const MAX_WIDTH: usize = 100;
const DEFAULT_WIDTH: usize = 80;

pub struct Options {
    /// Seed the dice so every run rolls the same.
    pub seed: Option<u64>,
    /// Picks to play without waiting, as 0-based indexes.
    pub choices: Option<Vec<usize>>,
    /// Print the transcript even in a terminal.
    pub plain: bool,
    /// How pictures draw in the full-screen player. The transcript never
    /// draws pictures.
    pub images: Images,
    /// Show check calculations and internal state changes. In the
    /// transcript the details print under the reader lines; the player
    /// reveals them on hover.
    pub debug: bool,
}

/// Where picks come from.
pub enum Input {
    /// A fixed list, no waiting. The run stops when the list runs out.
    Scripted(std::vec::IntoIter<usize>),
    /// One number per line on stdin, for pipes, files, and `--plain`.
    Lines,
}

impl Input {
    /// The next pick, or `None` when the player quits or the input ends.
    fn pick(&mut self, count: usize, out: &mut dyn Write) -> Result<Option<usize>, Box<dyn Error>> {
        match self {
            Input::Scripted(list) => {
                let Some(pick) = list.next() else {
                    return Ok(None);
                };
                if pick >= count {
                    return Err(PlayError::OutOfRange {
                        pick: pick + 1,
                        count,
                    }
                    .into());
                }
                writeln!(out, "{PROMPT}{}", pick + 1)?;
                writeln!(out)?;
                Ok(Some(pick))
            }
            Input::Lines => pick_from_lines(count, out),
        }
    }
}

#[derive(Debug)]
pub enum PlayError {
    OutOfRange { pick: usize, count: usize },
}

impl fmt::Display for PlayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlayError::OutOfRange { pick, count } => {
                let noun = if *count == 1 { "choice" } else { "choices" };
                write!(
                    f,
                    "choice {pick} is out of range: this scene has {count} {noun}"
                )
            }
        }
    }
}

impl Error for PlayError {}

/// Play a bundle. Interactive terminals get the full-screen player; pipes,
/// scripted picks, and `--plain` get the transcript on `out`.
pub fn play(bundle: &Bundle, options: Options, out: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let interactive = io::stdin().is_terminal() && io::stdout().is_terminal();
    let input = match options.choices {
        Some(list) => Input::Scripted(list.into_iter()),
        None if interactive && !options.plain => {
            return tui::run(bundle, options.seed, options.images, options.debug)
        }
        None => Input::Lines,
    };
    let width = text_width(io::stdout().is_terminal());
    run(bundle, options.seed, input, options.debug, width, out)
}

/// How the transcript renders the record lines: the rulebook for the
/// display names, the debug flag, and the column width.
struct Details {
    rulebook: std::rc::Rc<Rulebook>,
    debug: bool,
    width: usize,
}

pub fn run(
    bundle: &Bundle,
    seed: Option<u64>,
    mut input: Input,
    debug: bool,
    width: usize,
    out: &mut dyn Write,
) -> Result<(), Box<dyn Error>> {
    let mut engine = game::load(bundle, seed)?;
    let details = Details {
        rulebook: std::rc::Rc::clone(&engine.data.rulebook),
        debug,
        width,
    };
    let title = engine.data.config.title.clone();
    writeln!(out, "{title}")?;
    writeln!(out, "{}", "=".repeat(title.chars().count()))?;
    writeln!(out)?;

    let mut event = engine.start()?;
    loop {
        let checks = engine.take_checks();
        let changes = engine.take_changes();
        match event {
            Event::TheEnd { text, .. } => {
                print_scene(
                    out,
                    &text,
                    &checks,
                    &changes,
                    &details.rulebook,
                    details.debug,
                    details.width,
                )?;
                writeln!(out, "{THE_END}")?;
                return Ok(());
            }
            Event::Scene { text, choices, .. } => {
                print_scene(
                    out,
                    &text,
                    &checks,
                    &changes,
                    &details.rulebook,
                    details.debug,
                    details.width,
                )?;
                print_choices(out, &choices, details.width)?;
                let Some(pick) = input.pick(choices.len(), out)? else {
                    return Ok(());
                };
                event = engine.choose(pick)?;
            }
            Event::Combat { .. } => {
                let Event::Combat {
                    ref text,
                    ref enemy,
                    ref player,
                    ref round,
                    ref actions,
                    ..
                } = event
                else {
                    unreachable!("the arm matched a combat event")
                };
                print_scene(
                    out,
                    text,
                    &checks,
                    &changes,
                    &details.rulebook,
                    details.debug,
                    details.width,
                )?;
                print_combat(out, player, enemy, round, details.width)?;
                if actions.is_empty() {
                    // The fight just ended: the last round shows once, and
                    // the story continues without another prompt.
                    event = engine.choose(0)?;
                    continue;
                }
                let lines: Vec<String> = actions
                    .iter()
                    .enumerate()
                    .map(|(index, action)| format!("{}. {}", index + 1, action.label()))
                    .collect();
                print_numbered(out, &lines, details.width)?;
                let Some(pick) = input.pick(lines.len(), out)? else {
                    return Ok(());
                };
                let next = match actions[pick] {
                    CombatAction::UseItem => {
                        let items = engine.combat_item_ids();
                        if items.is_empty() {
                            // No consumable to use: back to the menu
                            // without spending the round.
                            writeln!(out, "Nothing to use.")?;
                            writeln!(out)?;
                            continue;
                        }
                        let names = |id: &str| {
                            engine
                                .data
                                .rulebook
                                .items
                                .get(id)
                                .map(|item| item.name.clone())
                        };
                        let lines = numbered(&items, names);
                        let Some(event) = pick_until_resolved(
                            out,
                            &mut input,
                            items.len(),
                            &lines,
                            details.width,
                            |target| engine.combat_use_item(&items[target]),
                        )?
                        else {
                            return Ok(());
                        };
                        event
                    }
                    CombatAction::Special => {
                        let spells = engine.combat_spell_ids();
                        if spells.is_empty() {
                            writeln!(out, "No spells.")?;
                            writeln!(out)?;
                            continue;
                        }
                        let names = |id: &str| {
                            engine
                                .data
                                .rulebook
                                .spells
                                .get(id)
                                .map(|spell| spell.name.clone())
                        };
                        let lines = numbered(&spells, names);
                        let Some(event) = pick_until_resolved(
                            out,
                            &mut input,
                            spells.len(),
                            &lines,
                            details.width,
                            |target| engine.combat_cast_spell(&spells[target]),
                        )?
                        else {
                            return Ok(());
                        };
                        event
                    }
                    _ => engine.choose(pick)?,
                };
                event = next;
            }
            Event::Extension { ref text, ref page } => {
                print_scene(
                    out,
                    text,
                    &checks,
                    &changes,
                    &details.rulebook,
                    details.debug,
                    details.width,
                )?;
                for line in page.lines() {
                    for wrapped in crate::wrap::wrap_plain(&line, details.width) {
                        writeln!(out, "{wrapped}")?;
                    }
                }
                writeln!(out)?;
                let lines: Vec<String> = page
                    .choices()
                    .iter()
                    .enumerate()
                    .map(|(index, (label, _))| format!("{}. {label}", index + 1))
                    .collect();
                print_numbered(out, &lines, details.width)?;
                let Some(pick) = input.pick(lines.len(), out)? else {
                    return Ok(());
                };
                event = engine.choose(pick)?;
            }
        }
    }
}

/// `id. name` lines for a pick list, in list order.
fn numbered<N: Fn(&str) -> Option<String>>(ids: &[String], names: N) -> Vec<String> {
    ids.iter()
        .enumerate()
        .map(|(index, id)| {
            let name = names(id).unwrap_or_else(|| id.clone());
            format!("{}. {name}", index + 1)
        })
        .collect()
}

/// Ask for one entry of a pick list until the engine resolves it. A
/// failed pick, for example a spell the balance cannot pay, is
/// recoverable: the notice re-prompts the list, the way the
/// full-screen player keeps the list open (app.rs). `None` returns
/// when the input ends.
fn pick_until_resolved(
    out: &mut dyn Write,
    input: &mut Input,
    count: usize,
    lines: &[String],
    width: usize,
    mut resolve: impl FnMut(usize) -> Result<Event, EngineError>,
) -> Result<Option<Event>, Box<dyn Error>> {
    loop {
        print_numbered(out, lines, width)?;
        let Some(target) = input.pick(count, out)? else {
            return Ok(None);
        };
        match resolve(target) {
            Ok(event) => return Ok(Some(event)),
            Err(error) => {
                writeln!(out, "{error}")?;
                writeln!(out)?;
            }
        }
    }
}

/// One combat status line, then the round log.
fn print_combat(
    out: &mut dyn Write,
    player: &oink_core::Combatant,
    enemy: &oink_core::Combatant,
    round: &[String],
    width: usize,
) -> io::Result<()> {
    let line = format!(
        "[combat] {} {}/{} ({}) vs {} {}/{} ({})",
        player.name,
        player.hp,
        player.hp_max,
        player.attack,
        enemy.name,
        enemy.hp,
        enemy.hp_max,
        enemy.attack,
    );
    for line in wrap_plain(&line, width) {
        writeln!(out, "{line}")?;
    }
    for line in round {
        for wrapped in wrap_plain(line, width) {
            writeln!(out, "{wrapped}")?;
        }
    }
    writeln!(out)?;
    Ok(())
}

fn print_numbered(out: &mut dyn Write, lines: &[String], width: usize) -> io::Result<()> {
    for line in lines {
        for wrapped in wrap_plain(line, width) {
            writeln!(out, "{wrapped}")?;
        }
    }
    writeln!(out)?;
    Ok(())
}

fn text_width(terminal: bool) -> usize {
    let columns = match terminal::size() {
        Ok((columns, _)) if terminal && columns > 0 => columns as usize,
        _ => DEFAULT_WIDTH,
    };
    columns.clamp(MIN_WIDTH, MAX_WIDTH)
}

fn print_scene(
    out: &mut dyn Write,
    text: &[String],
    checks: &[CheckRecord],
    changes: &[StateChange],
    rulebook: &Rulebook,
    debug: bool,
    width: usize,
) -> io::Result<()> {
    for paragraph in text {
        for line in wrap_plain(&markup::plain(paragraph), width) {
            writeln!(out, "{line}")?;
        }
        writeln!(out)?;
    }
    let mut records = false;
    for check in checks {
        if check.dice.is_none() {
            // A passive check has one compact reader line in both modes;
            // debug mode adds the calculation under it.
            for line in wrap_plain(&reader::passive_result(check, rulebook), width) {
                writeln!(out, "{line}")?;
            }
            if debug {
                // The wrap trims leading spaces, so the detail keeps a
                // marker of its own instead of an indent.
                for line in wrap_plain(&format!("↳ {}", check.describe()), width) {
                    writeln!(out, "{line}")?;
                }
            }
            records = true;
        } else if debug {
            // An active check calculation is a diagnostic.
            for line in wrap_plain(&check.describe(), width) {
                writeln!(out, "{line}")?;
            }
            records = true;
        }
    }
    for change in changes {
        match reader::notice(change, rulebook) {
            Some(notice) => {
                for line in wrap_plain(&notice.text, width) {
                    writeln!(out, "{line}")?;
                }
                if debug {
                    for line in wrap_plain(&format!("↳ {change}"), width) {
                        writeln!(out, "{line}")?;
                    }
                }
                records = true;
            }
            None => {
                if debug {
                    for line in wrap_plain(&reader::diagnostic(change, rulebook).text, width) {
                        writeln!(out, "{line}")?;
                    }
                    records = true;
                }
            }
        }
    }
    if records {
        writeln!(out)?;
    }
    Ok(())
}

fn print_choices(out: &mut dyn Write, choices: &[Choice], width: usize) -> io::Result<()> {
    for (number, choice) in choices.iter().enumerate() {
        let text = format!("{}. {}", number + 1, markup::plain(&choice.text));
        for line in wrap_plain(&text, width) {
            writeln!(out, "{line}")?;
        }
    }
    writeln!(out)?;
    Ok(())
}

fn pick_from_lines(count: usize, out: &mut dyn Write) -> Result<Option<usize>, Box<dyn Error>> {
    let stdin = io::stdin();
    let mut line = String::new();
    loop {
        write!(out, "{PROMPT}")?;
        out.flush()?;
        line.clear();
        if stdin.lock().read_line(&mut line)? == 0 {
            writeln!(out)?;
            return Ok(None);
        }
        let answer = line.trim();
        if answer.eq_ignore_ascii_case("q") {
            writeln!(out)?;
            return Ok(None);
        }
        match answer.parse::<usize>() {
            Ok(number) if (1..=count).contains(&number) => {
                writeln!(out, "{number}")?;
                writeln!(out)?;
                return Ok(Some(number - 1));
            }
            _ => writeln!(out, "Type a number from 1 to {count}, or q to quit.")?,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oink_bundle::Story;
    use std::path::PathBuf;

    const RULEBOOK: &str = "
characteristics:
  body:
    name: Body
    min: 1
    max: 9
    default: 5
    bonus:
      thresholds:
        - { at: 1, bonus: 0 }
abilities:
  might: { name: Might, characteristic: body }
items:
  key: { name: Key }
starting_character:
  characteristics: { body: 5 }
  abilities: { might: 1 }
";

    const STORY: &str = r#"
EXTERNAL roll_check(ability, difficulty, tags, modifier)
EXTERNAL passive_check(ability, dc, tags, modifier)
EXTERNAL add_item(id)
A door, and a *long* corridor behind it that goes on and on and on for a while.
+ [Open the **door**]
    ~ add_item("key")
    ~ roll_check("might", 7, "", 0)
    -> inside
+ [Leave]
    You leave.
    -> END
=== inside ===
Inside.
{ passive_check("might", 3, "", 0):
    The corridor hums quietly.
}
+ [Sit]
    -> END
"#;

    fn bundle() -> Bundle {
        Bundle {
            dir: PathBuf::new(),
            config: "title: Têst".to_string(),
            rulebook: RULEBOOK.to_string(),
            story: Story::Ink(STORY.to_string()),
            scripts: Default::default(),
        }
    }

    fn transcript(picks: Vec<usize>, width: usize, debug: bool) -> Result<String, Box<dyn Error>> {
        let mut out = Vec::new();
        run(
            &bundle(),
            Some(7),
            Input::Scripted(picks.into_iter()),
            debug,
            width,
            &mut out,
        )?;
        Ok(String::from_utf8(out).unwrap())
    }

    #[test]
    fn scripted_run_prints_the_transcript_to_the_end() {
        let text = transcript(vec![0, 0], 40, false).unwrap();
        assert!(text.starts_with("Têst\n====\n\n"), "{text}");
        assert!(
            text.contains("A door, and a long corridor behind it\n"),
            "{text}"
        );
        assert!(
            text.contains("1. Open the door\n2. Leave\n\n> 1\n\n"),
            "{text}"
        );
        assert!(
            !text.contains("might check: die"),
            "an active check calculation is hidden: {text}"
        );
        assert!(
            !text.contains("might sense"),
            "no modifier breakdown by default: {text}"
        );
        assert!(text.contains("Might check: passed (7 vs 3)"), "{text}");
        assert!(text.contains("Added to inventory: Key"), "{text}");
        assert!(
            text.contains("Added to inventory: Key\n\n1. Sit\n\n> 1\n\n"),
            "{text}"
        );
        assert!(text.ends_with(&format!("{THE_END}\n")), "{text}");
    }

    #[test]
    fn scripted_run_in_debug_shows_the_details_under_the_reader_lines() {
        let text = transcript(vec![0, 0], 200, true).unwrap();
        // The humanized lines stay in both modes, once each.
        assert!(text.contains("Might check: passed (7 vs 3)"), "{text}");
        assert_eq!(
            text.matches("Might check: passed (7 vs 3)").count(),
            1,
            "no duplicate compact line: {text}"
        );
        assert!(text.contains("Added to inventory: Key"), "{text}");
        // The details follow the reader lines, marked with an arrow.
        assert!(
            text.contains("Might check: passed (7 vs 3)\n↳ * might sense"),
            "{text}"
        );
        assert!(
            text.contains("Added to inventory: Key\n↳ item added: key"),
            "{text}"
        );
        // An active check calculation is a diagnostic line.
        assert!(text.contains("* might check: die "), "{text}");
        assert!(text.ends_with(&format!("{THE_END}\n")), "{text}");
    }

    #[test]
    fn scripted_run_stops_when_the_picks_run_out() {
        let text = transcript(vec![], 80, false).unwrap();
        assert!(text.ends_with("1. Open the door\n2. Leave\n\n"), "{text}");
    }

    #[test]
    fn scripted_pick_out_of_range_is_an_error() {
        let error = transcript(vec![2], 80, false).unwrap_err();
        assert_eq!(
            error.to_string(),
            "choice 3 is out of range: this scene has 2 choices"
        );
    }

    const COMBAT_RULEBOOK: &str = "
characteristics:
  body:
    name: Body
    min: 1
    max: 9
    default: 5
    bonus:
      thresholds:
        - { at: 1, bonus: 0 }
abilities:
  might: { name: Might, characteristic: body }
  spark: { name: Spark, characteristic: body }
resources:
  stamina: { name: Stamina, min: 0, max: 1 }
  health: { name: Health, min: 0, max: 12 }
items:
  sword:
    name: Sword
    effects:
      damage: 1
spells:
  zap:
    name: Zap
    ability: spark
    cost: { resource: stamina, amount: 2 }
    check: { difficulty: 8 }
  bolt:
    name: Bolt
    ability: spark
    cost: { resource: stamina, amount: 0 }
    check: { difficulty: 100 }
combat:
  hp_resource: health
  attack_ability: might
  player_defense: 30
  damage_per_degree: 1
enemies:
  goblin:
    name: Goblin
    hp: 1
    attack: { ability: might, level: 0 }
    defense: 1
    damage: 0
starting_character:
  characteristics: { body: 5 }
  abilities: { might: 9, spark: 1 }
  inventory: [sword]
  resources: { stamina: 1, health: 12 }
";

    const COMBAT_STORY: &str = r#"
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
-> fight

=== fight ===
# mode: combat
A goblin blocks the path.
~ start_combat("goblin")
* [Fight]
    { combat_outcome() == "won":
        The goblin falls.
    - else:
        The goblin stands.
    }
    -> END
"#;

    fn combat_bundle() -> Bundle {
        Bundle {
            dir: PathBuf::new(),
            config: "title: Spells".to_string(),
            rulebook: COMBAT_RULEBOOK.to_string(),
            story: Story::Ink(COMBAT_STORY.to_string()),
            scripts: Default::default(),
        }
    }

    fn combat_transcript(picks: Vec<usize>) -> Result<String, Box<dyn Error>> {
        let mut out = Vec::new();
        run(
            &combat_bundle(),
            Some(7),
            Input::Scripted(picks.into_iter()),
            false,
            80,
            &mut out,
        )?;
        Ok(String::from_utf8(out).unwrap())
    }

    #[test]
    fn an_unaffordable_combat_spell_notices_and_reprompts() {
        // The walk pins seed 7. Might 9 always beats the goblin
        // defense 1, and the goblin never beats the player defense 30.
        // Only the Bolt check is seed-bound: at difficulty 100 it
        // fizzles unless the dice land a critical, and seed 7 rolls no
        // critical there. The spells come out of a BTreeMap, so Bolt
        // lists first and Zap second.
        let text = combat_transcript(vec![2, 1, 0, 0]).unwrap();
        // The action menu prints before the prompt, so an interactive
        // player learns which number picks which action.
        assert!(
            text.contains("1. attack\n2. use item\n3. special\n\n> 3\n\n"),
            "the menu labels the numbers: {text}"
        );
        // The special pick, then the unaffordable Zap.
        assert!(
            text.contains("\n> 3\n\n1. Bolt\n2. Zap\n\n> 2\n\n"),
            "{text}"
        );
        assert!(
            text.contains("not enough stamina: need 2, have 1\n\n"),
            "the failed pick prints its notice: {text}"
        );
        // The notice re-prompts the same list, and the game goes on.
        assert_eq!(
            text.matches("1. Bolt\n2. Zap").count(),
            2,
            "the list asks again after the notice: {text}"
        );
        assert!(text.contains("The Bolt fizzles."), "{text}");
        assert!(text.contains("The goblin falls."), "{text}");
        assert!(text.ends_with(&format!("{THE_END}\n")), "{text}");
    }

    const TRIGGER_STORY: &str = r#"
EXTERNAL add_combat_trigger(name, kind, threshold, continue_only)
EXTERNAL start_combat(enemy)
EXTERNAL combat_outcome()
EXTERNAL combat_trigger()
~ add_combat_trigger("goblin_gate", "rounds", 1, 0)
-> fight

=== fight ===
# mode: combat
A goblin blocks the path.
~ start_combat("goblin")
* [Fight]
    { combat_outcome() == "interrupted":
        The {combat_trigger()} springs shut.
    - else:
        The goblin falls.
    }
    -> END
"#;

    fn trigger_bundle() -> Bundle {
        Bundle {
            dir: PathBuf::new(),
            config: "title: Triggers".to_string(),
            rulebook: COMBAT_RULEBOOK.to_string(),
            story: Story::Ink(TRIGGER_STORY.to_string()),
            scripts: Default::default(),
        }
    }

    fn trigger_transcript(picks: Vec<usize>) -> Result<String, Box<dyn Error>> {
        let mut out = Vec::new();
        run(
            &trigger_bundle(),
            Some(7),
            Input::Scripted(picks.into_iter()),
            false,
            80,
            &mut out,
        )?;
        Ok(String::from_utf8(out).unwrap())
    }

    #[test]
    fn an_interrupted_fight_resumes_the_story() {
        // The gate fires after the first round. The player attack lands,
        // the last round shows once, and the story branches on the
        // interrupt without asking for another pick.
        let text = trigger_transcript(vec![0]).unwrap();
        assert!(
            text.contains("You hit the Goblin for"),
            "the last round shows: {text}"
        );
        assert!(
            text.contains("The goblin_gate springs shut."),
            "the story branches on the interrupt: {text}"
        );
        assert!(
            !text.contains("The goblin falls."),
            "the interrupt replaces the win: {text}"
        );
        assert!(text.ends_with(&format!("{THE_END}\n")), "{text}");
    }
}
