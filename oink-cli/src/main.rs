//! `oink`: play a game bundle in the terminal.

mod bundle;
mod game;
mod picture;
mod player;
mod saves;
mod tui;
mod wrap;

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use bundle::Bundle;
use picture::Images;
use player::Options;

#[derive(Parser)]
#[command(name = "oink", version, about = "Gamebooks for e-ink")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Play a game bundle in the terminal.
    ///
    /// In a terminal the game opens full screen: keys 1 to 9, the arrow
    /// keys with Enter, or a mouse click pick a choice, and Esc or q quits.
    /// When stdin or stdout is a pipe, or with --plain, the scenes print as
    /// a transcript and picks are read one per line.
    Run(RunArgs),
}

#[derive(Args)]
struct RunArgs {
    /// Directory with config.yaml, rulebook.yaml, and story.ink.
    bundle: PathBuf,
    /// Seed the dice so every run rolls the same.
    #[arg(long)]
    seed: Option<u64>,
    /// Play these picks without waiting for input, for example 1,3,2.
    /// Picks are numbered from 1 and the run stops when they run out.
    #[arg(long, value_delimiter = ',', value_name = "N,N,...")]
    choices: Option<Vec<usize>>,
    /// Print the transcript instead of the full-screen player.
    #[arg(long)]
    plain: bool,
    /// How pictures draw in the full-screen player: auto probes the
    /// terminal and shows the alt text when it has no graphics protocol,
    /// text always shows the alt text, and halfblocks draws every picture
    /// as Unicode half blocks. The transcript never draws pictures.
    #[arg(long, value_enum, default_value_t = Images::Auto)]
    images: Images,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Run(args) => run(args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: RunArgs) -> Result<(), Box<dyn Error>> {
    let bundle = Bundle::open(&args.bundle)?;
    let choices = match args.choices {
        Some(numbers) => Some(
            numbers
                .into_iter()
                .map(|number| number.checked_sub(1).ok_or("choice numbers start at 1"))
                .collect::<Result<Vec<usize>, _>>()?,
        ),
        None => None,
    };
    let options = Options {
        seed: args.seed,
        choices,
        plain: args.plain,
        images: args.images,
    };
    player::play(&bundle, options, &mut std::io::stdout())
}
