//! `openswos`: the game's logic on the command line (docs/PLAN.md M8 #5), on any world package.
//! `openswos career --world target/cache/worlds/1996-97 --country ENGLAND --club ARSENAL`
//! (`just world_extract_9697` assembles World 1996-97 there from your copy of the game).

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use openswos_cli::career::{CareerOptions, play};
use openswos_cli::error::CliError;
use openswos_cli::game::Game;
use openswos_cli::report::report;
use openswos_cli::save::write_save;
use openswos_core::career::options::GameOptions;

/// The longest manager's name the game holds (`_managerNameBuffer[9]`, its last byte the
/// end), and surname (`_managerSurnameBuffer[13]`).
const NAME: usize = 8;

/// See [`NAME`].
const SURNAME: usize = 12;

#[derive(Debug, Parser)]
#[command(
    name = "openswos",
    about = "The game's logic on the command line (docs/PLAN.md M8 #5)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// A club's career under the autopilot: its seasons reported, its save written.
    Career(CareerArgs),
}

#[derive(Debug, Args)]
struct CareerArgs {
    /// The world package's folder (e.g. target/cache/worlds/1996-97).
    #[arg(long)]
    world: PathBuf,
    /// The built-in tactics' folder.
    #[arg(long, default_value = "data/tactics")]
    tactics: PathBuf,
    /// The club's country, as the world names it (e.g. ENGLAND).
    #[arg(long)]
    country: String,
    /// The club's name, or its start (e.g. ARSENAL).
    #[arg(long)]
    club: String,
    /// The seasons to play: the career stops at the last one's end.
    #[arg(long, default_value_t = 1)]
    seasons: usize,
    /// The game's clock, the career's tick throughout.
    #[arg(long, default_value_t = 0)]
    tick: u16,
    /// The game style whose formations the teams use (amiga, dos, …; the game's default).
    #[arg(long)]
    style: Option<String>,
    /// The manager's name (8 letters at most).
    #[arg(long, default_value = "ALEX")]
    name: String,
    /// The manager's surname (12 letters at most).
    #[arg(long, default_value = "BROWN")]
    surname: String,
    /// Where to write the career's save at its last hub.
    #[arg(long)]
    save: Option<PathBuf>,
}

/// Why the command line is refused.
#[derive(Debug, thiserror::Error)]
enum ArgsError {
    /// No game style of the id.
    #[error("no game style {0}")]
    Style(String),
    /// A name longer than the game holds.
    #[error("{0}: longer than {1} letters")]
    TooLong(String, usize),
    /// The CLI's refusal.
    #[error(transparent)]
    Cli(#[from] CliError),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let outcome = match cli.command {
        Command::Career(args) => career(&args),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("openswos: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `openswos career`.
fn career(args: &CareerArgs) -> Result<(), ArgsError> {
    let style = match &args.style {
        Some(id) => openswos_game_style::by_id(id).ok_or_else(|| ArgsError::Style(id.clone()))?,
        None => openswos_game_style::DEFAULT,
    };
    let manager = (name(&args.name, NAME)?, name(&args.surname, SURNAME)?);
    let game = Game::open(&args.world, &args.tactics)?;
    let options = CareerOptions {
        club: game.club(&args.country, &args.club)?,
        seasons: args.seasons,
        tick: args.tick,
        formations: style.formations(),
        manager,
        game: GameOptions::default(),
    };
    let mut career = play(&game, &options)?;
    print!("{}", report(&career, game.data.world().first_year()));
    if let Some(path) = &args.save {
        write_save(&mut career, &game, path)?;
        println!("the career's save: {}", path.display());
    }
    Ok(())
}

/// A manager's name `text` as the game holds it (upper case), at most `most` letters.
fn name(text: &str, most: usize) -> Result<Vec<u8>, ArgsError> {
    if text.len() > most {
        return Err(ArgsError::TooLong(text.to_owned(), most));
    }
    Ok(text.to_ascii_uppercase().into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manager_s_name_is_the_game_s_upper_case_and_no_longer_than_it_holds() {
        assert_eq!(name("alex", NAME).expect("short"), b"ALEX".to_vec());
        assert_eq!(name("ABCDEFGH", NAME).expect("as long as held").len(), NAME);
        assert!(matches!(
            name("ALEXANDER", NAME),
            Err(ArgsError::TooLong(_, NAME))
        ));
    }

    #[test]
    fn a_career_s_command_line_gives_its_defaults() {
        let cli = Cli::try_parse_from([
            "openswos",
            "career",
            "--world",
            "w",
            "--country",
            "ENGLAND",
            "--club",
            "ARSENAL",
        ])
        .expect("a career's command line");
        let Command::Career(args) = cli.command;
        assert_eq!(args.seasons, 1);
        assert_eq!(args.tactics, PathBuf::from("data/tactics"));
        assert_eq!(
            (args.name.as_str(), args.surname.as_str()),
            ("ALEX", "BROWN")
        );
        assert_eq!(args.save, None);
    }

    #[test]
    fn a_game_style_of_no_id_is_refused() {
        let cli = Cli::try_parse_from([
            "openswos",
            "career",
            "--world",
            "w",
            "--country",
            "ENGLAND",
            "--club",
            "ARSENAL",
            "--style",
            "atari",
        ])
        .expect("a career's command line");
        let Command::Career(args) = cli.command;
        assert!(matches!(career(&args), Err(ArgsError::Style(id)) if id == "atari"));
    }
}
