//! `oink`: play a game bundle in the terminal.

mod extension;
mod picture;
mod player;
mod saves;
mod tui;
mod wrap;

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use oink_bundle::{Archive, Bundle};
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
    /// Pack a game bundle into one .oink archive for device players.
    ///
    /// The archive holds the two YAML documents, the story compiled to
    /// JSON, and every referenced picture. The device never compiles Ink.
    Pack(PackArgs),
    /// Show the page of an extension and send actions to it, to test a script.
    ///
    /// Each step prints the parts of the page, its actions, and the saved
    /// state. The command fails when the script fails.
    Extension(ExtensionArgs),
}

#[derive(Args)]
struct ExtensionArgs {
    /// Directory with config.yaml, rulebook.yaml, and story.ink.
    bundle: PathBuf,
    /// The id of the extension. Leave it out for the one that the story opens.
    id: Option<String>,
    /// Seed the dice so every run rolls the same.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Play these picks of the story first, for example 1,3,2. Picks are
    /// numbered from 1.
    #[arg(long, value_delimiter = ',', value_name = "N,N,...")]
    choices: Vec<usize>,
    /// Send these actions to the page, for example take:rod,wear:hand.
    #[arg(long, value_delimiter = ',', value_name = "ACTION,...")]
    actions: Vec<String>,
    /// Then take this many random actions, and count the outcomes.
    #[arg(long, default_value_t = 0, value_name = "STEPS")]
    explore: usize,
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
    /// Show check calculations and internal state changes: on hover in the
    /// full-screen player, and as detail lines in the transcript.
    #[arg(long)]
    debug: bool,
    /// How pictures draw in the full-screen player: auto probes the
    /// terminal and shows the alt text when it has no graphics protocol,
    /// text always shows the alt text, and halfblocks draws every picture
    /// as Unicode half blocks. The transcript never draws pictures.
    #[arg(long, value_enum, default_value_t = Images::Auto)]
    images: Images,
}

#[derive(Args)]
struct PackArgs {
    /// Directory with config.yaml, rulebook.yaml, and story.ink.
    bundle: PathBuf,
    /// Output file. Defaults to <bundle name>.oink beside the bundle.
    #[arg(short, long, value_name = "FILE")]
    out: Option<PathBuf>,
    /// Leave the pictures out of the archive. The tags still reference
    /// them, and the pack still checks that every referenced picture
    /// exists, but the archive carries no bytes: for a player that ships
    /// the art beside the story, as a folder of converted textures.
    #[arg(long)]
    no_images: bool,
}

/// Counts the memory, so a script of a game cannot take all of it.
#[global_allocator]
static MEMORY: oink_core::memory::Counted = oink_core::memory::Counted;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Run(args) => run(args),
        Command::Pack(args) => pack(args),
        Command::Extension(args) => try_extension(args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Turns picks that count from 1 into indexes.
fn indexes(numbers: Vec<usize>) -> Result<Vec<usize>, &'static str> {
    numbers
        .into_iter()
        .map(|number| number.checked_sub(1).ok_or("choice numbers start at 1"))
        .collect()
}

fn try_extension(args: ExtensionArgs) -> Result<(), Box<dyn Error>> {
    let options = extension::Options {
        id: args.id,
        seed: args.seed,
        choices: indexes(args.choices)?,
        actions: args.actions,
        explore: args.explore,
    };
    extension::run(&args.bundle, options, &mut std::io::stdout())
}

fn run(args: RunArgs) -> Result<(), Box<dyn Error>> {
    let bundle = Bundle::open(&args.bundle)?;
    let choices = args.choices.map(indexes).transpose()?;
    let options = Options {
        seed: args.seed,
        choices,
        plain: args.plain,
        images: args.images,
        debug: args.debug,
    };
    player::play(&bundle, options, &mut std::io::stdout())
}

fn pack(args: PackArgs) -> Result<(), Box<dyn Error>> {
    let mut archive = Archive::pack(&args.bundle)?;
    // --no-images keeps the existence checks on the writer side (the pack
    // read and validated every referenced picture) and drops the bytes, so
    // the archive carries the story without the weight the player stores
    // somewhere else.
    if args.no_images {
        archive.images.clear();
    }
    let text = archive.encode()?;
    let out = args.out.unwrap_or_else(|| {
        let name = args
            .bundle
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "bundle".into());
        args.bundle.with_file_name(format!("{name}.oink"))
    });
    std::fs::write(&out, text)?;
    println!(
        "packed {} ({} bytes, {} pictures) to {}",
        archive.title,
        archive.content_bytes(),
        archive.images.len(),
        out.display()
    );
    Ok(())
}
