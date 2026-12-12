//! `openswos`: the game's logic on the command line (docs/PLAN.md M8 #5), on any world package.
//! `openswos career --world target/cache/worlds/1996-97 --country ENGLAND --club ARSENAL`,
//! `openswos season --world target/cache/worlds/1996-97 --competition _englishLeague`,
//! `openswos match --world target/cache/worlds/1996-97 --home-country ENGLAND --home ARSENAL
//! --away-country ENGLAND --away CHELSEA`
//! (`just world_extract_9697` assembles World 1996-97 there from your copy of the game).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use openswos_cli::career::{CareerOptions, CareerStart, play_saving};
use openswos_cli::config::bug_fixes;
use openswos_cli::error::CliError;
use openswos_cli::friendly::{
    FriendlyPitch, MatchOptions, match_report, play_match, write_highlights,
};
use openswos_cli::game::Game;
use openswos_cli::manager::{DEFAULT_NAME, DEFAULT_SURNAME, Manager, Role, Title};
use openswos_cli::report::report;
use openswos_cli::save::{read_save, write_save, write_saving};
use openswos_cli::season::{SeasonOptions, play_season, season_report};
use openswos_core::career::options::GameOptions;
use openswos_core::career::save::world_career::{career_rules, loaded_rules};
use openswos_core::career::world_components::CareerSettings;
use openswos_core::data::CpuTactics;
use openswos_core::match_engine::rules::PitchSurface;
use openswos_core::world::REPLACEMENTS_SETTING;
use openswos_game_style::GameStyle;

/// The longest manager's name the game holds (`_managerNameBuffer[9]`, its last byte the
/// end), and surname (`_managerSurnameBuffer[13]`).
const NAME: usize = 8;

/// See [`NAME`].
const SURNAME: usize = 12;

/// A friendly's substitutes a side may make, the CLI's choice.
const SUBSTITUTES: u16 = 2;

/// A friendly's bench, the CLI's choice.
const BENCH: u16 = 5;

/// The months a pitch's odds are drawn by (0 January to 11).
const MONTHS: u16 = 12;

/// The surfaces by name, as the options' screen names them.
const SURFACES: [(&str, PitchSurface); 7] = [
    ("frozen", PitchSurface::Frozen),
    ("muddy", PitchSurface::Muddy),
    ("wet", PitchSurface::Wet),
    ("soft", PitchSurface::Soft),
    ("normal", PitchSurface::Normal),
    ("dry", PitchSurface::Dry),
    ("hard", PitchSurface::Hard),
];

/// A pitch drawn by a month's odds: `month:` and the month.
const MONTH_PREFIX: &str = "month:";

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
    /// A world's competition played through: its table or its winner reported.
    Season(SeasonArgs),
    /// A friendly between two clubs played by the match engine, the computer on both sides:
    /// its result reported, its highlights written.
    Match(MatchArgs),
}

#[derive(Debug, Args)]
struct CareerArgs {
    /// The world package's folder (e.g. target/cache/worlds/1996-97).
    #[arg(long)]
    world: PathBuf,
    /// The built-in tactics' folder.
    #[arg(long, default_value = "data/tactics")]
    tactics: PathBuf,
    /// The game's settings file (SWOS.ini), read for `[gameplay] fix_original_bugs`: false plays
    /// the original's bugs (and for upstream's own settings of some of them). Without it they
    /// are fixed.
    #[arg(long)]
    config: Option<PathBuf>,
    /// The club's country, as the world names it (e.g. ENGLAND).
    #[arg(long, required_unless_present = "load")]
    country: Option<String>,
    /// The club's name, or its start (e.g. ARSENAL).
    #[arg(long, required_unless_present = "load")]
    club: Option<String>,
    /// A career save of the world to resume instead (its club, manager and match rules its
    /// own).
    #[arg(long, conflicts_with_all = ["country", "club"])]
    load: Option<PathBuf>,
    /// Keep the career's random state and clocks in its save, and give a loaded save's back,
    /// so that a loaded career plays on exactly as it would have (upstream's
    /// `[career] exact_continuation`).
    #[arg(long)]
    exact: bool,
    /// The manager's own national team offers him its job as soon as offers come, and he takes
    /// it: the test switch of upstream's golden national coaches' careers
    /// (`SWOS_TEST_NATIONAL_JOB`).
    #[arg(long)]
    national_job: bool,
    /// The seasons to play: the career stops at the last one's end.
    #[arg(long, default_value_t = 1)]
    seasons: usize,
    /// The game's clock, the career's tick throughout.
    #[arg(long, default_value_t = 0)]
    tick: u16,
    /// The game style whose formations the teams use (amiga, dos, …; the game's default).
    #[arg(long)]
    style: Option<String>,
    /// The manager's name (8 letters at most; the first of the game's defaults).
    #[arg(long, default_value = DEFAULT_NAME)]
    name: String,
    /// The manager's surname (12 letters at most; the first of the game's defaults).
    #[arg(long, default_value = DEFAULT_SURNAME)]
    surname: String,
    /// The manager's nationality, a country as the world names it (the game's default).
    #[arg(long, default_value = "ENGLAND")]
    nationality: String,
    /// The manager a MS (the game's default: a MR).
    #[arg(long)]
    ms: bool,
    /// The manager his club's coach alone (the game's default: its player-coach).
    #[arg(long)]
    coach: bool,
    /// Where to write the career's save at its last hub.
    #[arg(long)]
    save: Option<PathBuf>,
    /// An existing folder to write a save in at every season's end, SEASON00.CAR the first's,
    /// as upstream's golden careers write theirs (--golden-out).
    #[arg(long)]
    save_seasons: Option<PathBuf>,
    /// A world's setting changed from its default: KEY=on or KEY=off (stoppage_time,
    /// cpu_red_cards, cpu_injuries, goalkeeper_injuries, uefa_prizes, financial_fair_play),
    /// or cpu_replacements=invented or cpu_replacements=from_squad; repeated for more.
    #[arg(long = "setting", value_parser = setting)]
    settings: Vec<(String, bool)>,
}

#[derive(Debug, Args)]
struct SeasonArgs {
    /// The world package's folder (e.g. target/cache/worlds/1996-97).
    #[arg(long)]
    world: PathBuf,
    /// The built-in tactics' folder.
    #[arg(long, default_value = "data/tactics")]
    tactics: PathBuf,
    /// The game's settings file (SWOS.ini), read for `[gameplay] fix_original_bugs`: false plays
    /// the original's bugs (and for upstream's own settings of some of them). Without it they
    /// are fixed.
    #[arg(long)]
    config: Option<PathBuf>,
    /// The competition's id in the world (e.g. _englishLeague, _englishCup).
    #[arg(long)]
    competition: String,
    /// A league's division (0 its top).
    #[arg(long, default_value_t = 0)]
    division: u8,
    /// The session's seed, which the competition's draws take.
    #[arg(long, default_value_t = 0)]
    seed: u16,
    /// The game style whose formations the teams use (amiga, dos, …; the game's default).
    #[arg(long)]
    style: Option<String>,
    /// A world's setting changed from its default: KEY=on or KEY=off (stoppage_time,
    /// cpu_red_cards, cpu_injuries, goalkeeper_injuries); repeated for more.
    #[arg(long = "setting", value_parser = setting)]
    settings: Vec<(String, bool)>,
}

#[derive(Debug, Args)]
struct MatchArgs {
    /// The world package's folder (e.g. target/cache/worlds/1996-97).
    #[arg(long)]
    world: PathBuf,
    /// The built-in tactics' folder.
    #[arg(long, default_value = "data/tactics")]
    tactics: PathBuf,
    /// The game's settings file (SWOS.ini), read for `[gameplay] fix_original_bugs`: false plays
    /// the original's bugs (and for upstream's own settings of some of them). Without it they
    /// are fixed.
    #[arg(long)]
    config: Option<PathBuf>,
    /// The home club's country, as the world names it (e.g. ENGLAND).
    #[arg(long)]
    home_country: String,
    /// The home club's name, or its start (e.g. ARSENAL).
    #[arg(long)]
    home: String,
    /// The away club's country.
    #[arg(long)]
    away_country: String,
    /// The away club's name, or its start.
    #[arg(long)]
    away: String,
    /// The pitch: random, a surface (frozen, muddy, wet, soft, normal, dry, hard), or a month's
    /// odds (month:0 for January to month:11).
    #[arg(long, default_value = "random", value_parser = pitch)]
    pitch: FriendlyPitch,
    /// The substitutes a side may make.
    #[arg(long, default_value_t = SUBSTITUTES)]
    substitutes: u16,
    /// The bench's size.
    #[arg(long, default_value_t = BENCH)]
    bench: u16,
    /// The game's length: 0 (3 minutes) to 3 (10 minutes).
    #[arg(long, default_value_t = 0)]
    length: u16,
    /// The session's seed, which the match's draws take.
    #[arg(long, default_value_t = 0)]
    seed: u16,
    /// The game style (amiga, dos, …; the game's default).
    #[arg(long)]
    style: Option<String>,
    /// Where to write the match's highlights (upstream's JSON).
    #[arg(long)]
    highlights: Option<PathBuf>,
    /// The built-in formations the teams play: normal (the game's own) or expert (SWOS 2020's
    /// improved set, upstream's `[gameplay] cpu_tactics`).
    #[arg(long, default_value = "normal", value_parser = cpu_tactics)]
    cpu_tactics: CpuTactics,
    /// A world's setting changed from its default: KEY=on or KEY=off (stoppage_time,
    /// cpu_red_cards, cpu_injuries, goalkeeper_injuries); repeated for more.
    #[arg(long = "setting", value_parser = setting)]
    settings: Vec<(String, bool)>,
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
    /// A career of no club to take on nor save to load (clap asks for one).
    #[error("a career needs --country and --club, or --load")]
    NoClub,
    /// The CLI's refusal.
    #[error(transparent)]
    Cli(#[from] CliError),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let outcome = match cli.command {
        Command::Career(args) => career(&args),
        Command::Season(args) => season(&args),
        Command::Match(args) => friendly(&args),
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
    let style = style(args.style.as_deref())?;
    let game = game(&args.world, &args.tactics, args.config.as_deref())?;
    let manager = Manager {
        name: name(&args.name, NAME)?,
        surname: name(&args.surname, SURNAME)?,
        title: if args.ms { Title::Ms } else { Title::Mr },
        nationality: game.country(&args.nationality)?,
        role: if args.coach {
            Role::Coach
        } else {
            Role::PlayerCoach
        },
    };
    let world = game.data.world();
    let rules = world.mod_rules(&args.settings).map_err(CliError::from)?;
    let (start, mod_rules) = match (&args.load, &args.country, &args.club) {
        (Some(path), _, _) => {
            let save = read_save(&game, path)?;
            let saved = career_rules(save.world_rules.as_ref());
            let plays = world.match_rules().is_some();
            (
                CareerStart::Load(Box::new(save)),
                loaded_rules(rules, saved, plays),
            )
        }
        (None, Some(country), Some(club)) => (CareerStart::New(game.club(country, club)?), rules),
        (None, None, _) | (None, _, None) => return Err(ArgsError::NoClub),
    };
    let options = CareerOptions {
        start,
        seasons: args.seasons,
        tick: args.tick,
        formations: style.formations(),
        manager,
        game: GameOptions::default(),
        mod_rules,
        settings: CareerSettings::changed(world, &args.settings).map_err(CliError::from)?,
        exact: args.exact,
        national_job: args.national_job,
    };
    let mut career = play_saving(&game, &options, &mut |ended, saving| {
        args.save_seasons.as_ref().map_or(Ok(()), |folder| {
            write_saving(saving, &game, &folder.join(season_file(ended)))
        })
    })?;
    print!("{}", report(&career, game.data.world().first_year()));
    if let Some(path) = &args.save {
        write_save(&mut career, &game, path)?;
        println!("the career's save: {}", path.display());
    }
    Ok(())
}

/// The name of the save of the season's end after `ended` seasons of a run (upstream
/// src/career_autopilot.c `at_hub`'s).
fn season_file(ended: usize) -> String {
    format!("SEASON{ended:02}.CAR")
}

/// `openswos season`.
fn season(args: &SeasonArgs) -> Result<(), ArgsError> {
    let style = style(args.style.as_deref())?;
    let game = game(&args.world, &args.tactics, args.config.as_deref())?;
    let options = SeasonOptions {
        competition: args.competition.clone(),
        division: args.division,
        seed: args.seed,
        formations: style.formations(),
        game: GameOptions::default(),
        mod_rules: game
            .data
            .world()
            .mod_rules(&args.settings)
            .map_err(CliError::from)?,
    };
    let outcome = play_season(&game, &options)?;
    print!("{}", season_report(&args.competition, &outcome));
    Ok(())
}

/// `openswos match`.
fn friendly(args: &MatchArgs) -> Result<(), ArgsError> {
    let style = style(args.style.as_deref())?;
    let game = game(&args.world, &args.tactics, args.config.as_deref())?;
    let options = GameOptions {
        game_length: args.length,
        ..GameOptions::default()
    };
    let options = MatchOptions {
        teams: [
            (args.home_country.clone(), args.home.clone()),
            (args.away_country.clone(), args.away.clone()),
        ],
        pitch: args.pitch,
        substitutes: (args.substitutes, args.bench),
        seed: args.seed,
        style,
        game: options,
        mod_rules: game
            .data
            .world()
            .mod_rules(&args.settings)
            .map_err(CliError::from)?,
        cpu_tactics: args.cpu_tactics,
    };
    let played = play_match(&game, &options)?;
    print!("{}", match_report(&played.names, played.result));
    if let Some(path) = &args.highlights {
        write_highlights(&played, path)?;
        println!("the highlights: {}", path.display());
    }
    Ok(())
}

/// The pitch `text` names: `random`, a surface's name, or `month:` and a month (0 to 11).
fn pitch(text: &str) -> Result<FriendlyPitch, String> {
    let text = text.to_ascii_lowercase();
    if text == "random" {
        return Ok(FriendlyPitch::Drawn);
    }
    if let Some(month) = text.strip_prefix(MONTH_PREFIX) {
        return month
            .parse::<u16>()
            .ok()
            .filter(|&month| month < MONTHS)
            .map(FriendlyPitch::Month)
            .ok_or_else(|| format!("{text}: no month (0 to 11)"));
    }
    SURFACES
        .iter()
        .find(|(name, _)| *name == text)
        .map(|&(_, surface)| FriendlyPitch::Surface(surface))
        .ok_or_else(|| format!("{text}: no pitch"))
}

/// The built-in formations `text` names: `normal` or `expert` (case ignored, as upstream's
/// SWOS.ini reads them).
fn cpu_tactics(text: &str) -> Result<CpuTactics, String> {
    match text.to_ascii_lowercase().as_str() {
        "normal" => Ok(CpuTactics::Normal),
        "expert" => Ok(CpuTactics::Expert),
        _ => Err(format!("{text}: not normal or expert")),
    }
}

/// The world's setting `text` names: its key, `=`, then `on` or `off` (case ignored, as
/// upstream's `ModApi_SettingInt` reads them); the computer clubs' replacements'
/// ([`REPLACEMENTS_SETTING`]) `from_squad` (on) or `invented` (off).
fn setting(text: &str) -> Result<(String, bool), String> {
    let (key, value) = text
        .split_once('=')
        .ok_or_else(|| format!("{text}: not KEY=on or KEY=off"))?;
    let on = match (
        key == REPLACEMENTS_SETTING,
        value.to_ascii_lowercase().as_str(),
    ) {
        (false, "on") | (true, "from_squad") => true,
        (false, "off") | (true, "invented") => false,
        (false, _) => return Err(format!("{text}: not on or off")),
        (true, _) => return Err(format!("{text}: not from_squad or invented")),
    };
    Ok((key.to_owned(), on))
}

/// The game of the world in folder `world`, with the tactics of folder `tactics`, played as the
/// settings file `config` says.
fn game(world: &Path, tactics: &Path, config: Option<&Path>) -> Result<Game, CliError> {
    Game::open(world, tactics, bug_fixes(config)?)
}

/// The game style of id `id`; the game's default for none.
fn style(id: Option<&str>) -> Result<&'static dyn GameStyle, ArgsError> {
    match id {
        Some(id) => openswos_game_style::by_id(id).ok_or_else(|| ArgsError::Style(id.to_owned())),
        None => Ok(openswos_game_style::DEFAULT),
    }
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
    fn a_world_setting_is_a_key_on_or_off() {
        assert_eq!(
            setting("cpu_injuries=on"),
            Ok(("cpu_injuries".to_owned(), true))
        );
        assert_eq!(
            setting("stoppage_time=OFF"),
            Ok(("stoppage_time".to_owned(), false))
        );
        assert!(setting("cpu_injuries").is_err(), "no value");
        assert!(setting("cpu_injuries=yes").is_err(), "neither on nor off");
        assert_eq!(
            setting("cpu_replacements=FROM_SQUAD"),
            Ok((REPLACEMENTS_SETTING.to_owned(), true))
        );
        assert_eq!(
            setting("cpu_replacements=invented"),
            Ok((REPLACEMENTS_SETTING.to_owned(), false))
        );
        assert!(
            setting("cpu_replacements=on").is_err(),
            "a choice of its own"
        );
        assert!(setting("cpu_injuries=from_squad").is_err(), "on or off");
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
        let Command::Career(args) = cli.command else {
            panic!("a career's command");
        };
        assert_eq!(args.seasons, 1);
        assert_eq!(args.tactics, PathBuf::from("data/tactics"));
        assert_eq!(
            (args.name.as_str(), args.surname.as_str()),
            (DEFAULT_NAME, DEFAULT_SURNAME)
        );
        assert_eq!(args.nationality, "ENGLAND");
        assert!(!args.ms && !args.coach);
        assert_eq!((args.save, args.save_seasons), (None, None));
        assert_eq!(args.config, None);
    }

    #[test]
    fn a_season_s_save_is_named_as_upstream_s() {
        assert_eq!(season_file(0), "SEASON00.CAR");
        assert_eq!(season_file(12), "SEASON12.CAR");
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
        let Command::Career(args) = cli.command else {
            panic!("a career's command");
        };
        assert!(matches!(career(&args), Err(ArgsError::Style(id)) if id == "atari"));
    }

    #[test]
    fn a_season_s_command_line_gives_its_defaults() {
        let cli = Cli::try_parse_from([
            "openswos",
            "season",
            "--world",
            "w",
            "--competition",
            "_englishLeague",
        ])
        .expect("a season's command line");
        let Command::Season(args) = cli.command else {
            panic!("a season's command");
        };
        assert_eq!(args.competition, "_englishLeague");
        assert_eq!((args.division, args.seed), (0, 0));
        assert_eq!(args.tactics, PathBuf::from("data/tactics"));
        assert_eq!(args.style, None);
    }

    #[test]
    fn a_season_s_game_style_of_no_id_is_refused() {
        let cli = Cli::try_parse_from([
            "openswos",
            "season",
            "--world",
            "w",
            "--competition",
            "_englishCup",
            "--style",
            "atari",
        ])
        .expect("a season's command line");
        let Command::Season(args) = cli.command else {
            panic!("a season's command");
        };
        assert!(matches!(season(&args), Err(ArgsError::Style(id)) if id == "atari"));
    }

    /// A month's index.
    const MARCH: u16 = 2;

    #[test]
    fn the_cpu_tactics_are_normal_or_expert() {
        assert_eq!(cpu_tactics("normal"), Ok(CpuTactics::Normal));
        assert_eq!(cpu_tactics("EXPERT"), Ok(CpuTactics::Expert));
        assert!(cpu_tactics("improved").is_err());
    }

    #[test]
    fn a_pitch_is_random_a_surface_or_a_month_s_odds() {
        assert_eq!(pitch("random"), Ok(FriendlyPitch::Drawn));
        assert_eq!(
            pitch("Hard"),
            Ok(FriendlyPitch::Surface(PitchSurface::Hard))
        );
        assert_eq!(pitch("month:2"), Ok(FriendlyPitch::Month(MARCH)));
        assert!(pitch("month:12").is_err(), "past the months");
        assert!(pitch("month:x").is_err());
        assert!(pitch("grass").is_err());
    }

    #[test]
    fn a_match_s_command_line_gives_its_defaults() {
        let cli = Cli::try_parse_from([
            "openswos",
            "match",
            "--world",
            "w",
            "--home-country",
            "ENGLAND",
            "--home",
            "ARSENAL",
            "--away-country",
            "ENGLAND",
            "--away",
            "CHELSEA",
        ])
        .expect("a match's command line");
        let Command::Match(args) = cli.command else {
            panic!("a match's command");
        };
        assert_eq!(
            (args.home.as_str(), args.away.as_str()),
            ("ARSENAL", "CHELSEA")
        );
        assert_eq!(args.pitch, FriendlyPitch::Drawn);
        assert_eq!((args.substitutes, args.bench), (SUBSTITUTES, BENCH));
        assert_eq!((args.length, args.seed), (0, 0));
        assert_eq!(args.highlights, None);
    }
}
