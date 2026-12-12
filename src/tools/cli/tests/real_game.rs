//! Your own copy of the PC game (`OPENSWOS_GAME_DIR`): World 1996-97 assembled from it as
//! `just world_extract_9697` assembles it, then a club's career played as the command line
//! plays it, reported, its save written and read back; its competitions played through; a
//! friendly played by the match engine, its highlights written and read back. Skipped without
//! the game.

use openswos_career_params_json_resource::{CareerParamsDocument, Member, UnsignedKnob};
use openswos_career_save_resource::CareerSaveFormat;
use openswos_cli::career::{CareerOptions, CareerStart, Ending, play, play_saving};
use openswos_cli::error::CliError;
use openswos_cli::friendly::{FriendlyPitch, MatchOptions, play_match, write_highlights};
use openswos_cli::game::Game;
use openswos_cli::manager::Manager;
use openswos_cli::report::report;
use openswos_cli::save::{read_save, save_bytes, write_save};
use openswos_cli::season::{Outcome, SeasonOptions, Standing, play_season};
use openswos_common::json::TrailingNewline;
use openswos_common::{BugFixes, Exporter, FixedName, Importer};
use openswos_core::career::chairman::ChairmanMessage;
use openswos_core::career::opening::template_contests;
use openswos_core::career::options::GameOptions;
use openswos_core::career::params::CareerParams;
use openswos_core::career::save::{LoadError, from_save};
use openswos_core::career::session::ThroughError;
use openswos_core::career::world_components::CareerSettings;
use openswos_core::data::CpuTactics;
use openswos_core::match_engine::rules::PitchSurface;
use openswos_game_style::{Amiga50Hz, Release};
use openswos_hil_resource::{JSON_GAME_NAME_LEN, JsonHilFormat};
use openswos_save_json_resource::SaveString;
use openswos_test_utils::data::game_dir;
use openswos_test_utils::{require, tactics_path};
use openswos_world_extract::commands::assemble_9697;

/// The game's clock the career runs on (any tick plays alike).
const TICK: u16 = 0x1996;

/// The managers' country, the game's default.
const ENGLAND: u8 = 8;

/// The save's country of no competition (upstream's writer's `0xFF`).
const NO_COUNTRY: u8 = 0xFF;

/// The Premier League's clubs in 1996-97, and the games each plays (twice against each other).
const PREMIER_LEAGUE: (usize, u16) = (20, 38);

/// The English league's fourth division's clubs, and the games each plays.
const FOURTH_DIVISION: (usize, u16) = (24, 46);

/// The English league's fourth division (0 its top).
const FOURTH: u8 = 3;

/// Albania's league's clubs, and the games each plays: its team file is file 0, its first
/// club's number a fresh state's club's (0).
const ALBANIAN_LEAGUE: (usize, u16) = (16, 30);

/// The English league's divisions: a fifth (index 4) is none.
const DIVISIONS: u8 = 4;

/// A friendly's substitutes a side may make, and its bench.
const SUBSTITUTES: (u16, u16) = (2, 5);

/// A friendly's name in its highlights (`_aFriendly_1`).
const FRIENDLY: &[u8] = b"FRIENDLY";

/// A seed other than the default 0.
const SEED: u16 = 0x1996;

/// World 1996-97 assembled from your copy of the game into a new folder, opened.
fn world_1996_97(game: &std::path::Path) -> (tempfile::TempDir, Game) {
    let out = tempfile::tempdir().expect("a folder");
    let dir = out.path().join("1996-97");
    assemble_9697(game, Some(&dir)).expect("World 1996-97 assembled");
    let opened = Game::open(&dir, &tactics_path(), BugFixes::default()).expect("the world opens");
    (out, opened)
}

#[test]
fn a_club_s_season_is_played_reported_and_saved() {
    let game_dir = require!(game_dir());
    let (_out, game) = world_1996_97(&game_dir);
    let club = game.club("england", "arsenal").expect("Arsenal");
    let options = CareerOptions {
        start: CareerStart::New(club),
        seasons: 1,
        tick: TICK,
        formations: Release::Amiga,
        manager: Manager::of_country(ENGLAND),
        game: GameOptions::default(),
        mod_rules: game
            .data
            .world()
            .mod_rules(&[])
            .expect("no setting changed"),
        settings: CareerSettings::of_world(game.data.world()),
        exact: false,
        national_job: false,
    };
    let mut career = play(&game, &options).expect("a season played");
    assert_eq!(career.ending, Ending::Seasons);
    assert_eq!(career.seasons, 1);
    assert_eq!(career.state.scalars.sel_team_number, club);
    let [england, _] = club.to_be_bytes();
    assert_eq!(career.country, Some(england), "the Premier League's");
    let text = report(&career, game.data.world().first_year());
    assert!(text.starts_with("1996-97  ARSENAL  "), "{text}");
    assert!(text.ends_with("1 season(s) ended, 0 sacking(s): the seasons asked played\n"));
    let saved = tempfile::tempdir().expect("a folder");
    let path = saved.path().join("CAREER.json");
    write_save(&mut career, &game, &path).expect("the save written");
    let bytes = std::fs::read(&path).expect("the save");
    assert_eq!(
        save_bytes(career.saving(), &game).expect("the save again"),
        bytes
    );
    let nowhere = saved.path().join("none").join("CAREER.json");
    assert!(matches!(
        write_save(&mut career, &game, &nowhere),
        Err(CliError::Write { path, .. }) if path == nowhere
    ));
    let save = CareerSaveFormat::import(&bytes).expect("the save reads back");
    assert_eq!(save.world, Some(SaveString(b"9697".to_vec())));
    assert_eq!(
        save.career_scalars.pitch_type,
        GameOptions::default().pitch.code(),
        "the game's options"
    );
    assert_eq!(
        save.primary_country_code,
        career.country.unwrap_or(NO_COUNTRY)
    );
    let world = game.data.world();
    let loaded =
        from_save(&save, template_contests(world).expect("the templates")).expect("the save loads");
    assert_eq!(loaded.club, career.state.club);
    assert_eq!(loaded.seasons, career.state.seasons);
    assert_eq!(loaded.teams.selected, career.state.teams.selected);
    assert_eq!(loaded.contests, career.state.contests);
    let resumed = CareerOptions {
        start: CareerStart::Load(Box::new(read_save(&game, &path).expect("the save checked"))),
        ..options
    };
    let next = play(&game, &resumed).expect("the next season played");
    assert_eq!(next.seasons, 1, "the save's season not counted");
    assert_eq!(next.state.scalars.sel_team_number, club);
    assert_eq!(
        next.state.scalars.current_season_showing,
        career.state.scalars.current_season_showing + 1
    );
    let text = report(&next, game.data.world().first_year());
    assert!(text.contains("\n1997-98  ARSENAL  "), "{text}");
    let mut other = save.clone();
    other.world = Some(SaveString(b"2627".to_vec()));
    std::fs::write(&path, CareerSaveFormat::export(&other).expect("a save")).expect("written");
    assert!(matches!(
        read_save(&game, &path),
        Err(CliError::Load(LoadError::OtherWorld))
    ));
}

#[test]
fn a_career_loaded_exactly_plays_on_as_it_would_have() {
    let game_dir = require!(game_dir());
    let (_out, game) = world_1996_97(&game_dir);
    let options = CareerOptions {
        start: CareerStart::New(game.club("england", "arsenal").expect("Arsenal")),
        seasons: 2,
        tick: TICK,
        formations: Release::Amiga,
        manager: Manager::of_country(ENGLAND),
        game: GameOptions::default(),
        mod_rules: game
            .data
            .world()
            .mod_rules(&[])
            .expect("no setting changed"),
        settings: CareerSettings::of_world(game.data.world()),
        exact: true,
        national_job: false,
    };
    let mut ends = Vec::new();
    let mut straight = play_saving(&game, &options, &mut |ended, saving| {
        ends.push((ended, save_bytes(saving, &game)?));
        Ok(())
    })
    .expect("two seasons played");
    let first = CareerOptions {
        seasons: 1,
        ..options.clone()
    };
    let mut halfway = play(&game, &first).expect("a season played");
    let saved = tempfile::tempdir().expect("a folder");
    let path = saved.path().join("CAREER.json");
    write_save(&mut halfway, &game, &path).expect("the save written");
    let [(0, season), (1, last)] = ends.as_slice() else {
        panic!("a save at each season's end");
    };
    assert!(
        *season == std::fs::read(&path).expect("the save"),
        "the first season's end's save a career's of one season"
    );
    assert!(
        *last == save_bytes(straight.saving(), &game).expect("the last one's"),
        "the last season's end's save the career's"
    );
    let resumed = CareerOptions {
        start: CareerStart::Load(Box::new(read_save(&game, &path).expect("the save checked"))),
        seasons: 1,
        ..options
    };
    let mut next = play(&game, &resumed).expect("the second season played");
    assert_eq!(
        save_bytes(next.saving(), &game).expect("its save"),
        save_bytes(straight.saving(), &game).expect("the straight one's"),
        "the loaded career's save the straight one's"
    );
}

#[test]
fn a_club_is_found_by_its_name_or_its_start_and_refused_otherwise() {
    let game_dir = require!(game_dir());
    let (_out, game) = world_1996_97(&game_dir);
    let wolves = game.club("ENGLAND", "wolverhampton").expect("Wolves");
    assert_eq!(game.club("england", "WOLVERHAMPTON W.").ok(), Some(wolves));
    assert!(matches!(
        game.club("ATLANTIS", "ARSENAL"),
        Err(CliError::NoCountry(country)) if country == "ATLANTIS"
    ));
    assert!(matches!(
        game.club("ENGLAND", "JUVENTUS"),
        Err(CliError::NoClub { .. })
    ));
}

#[test]
fn a_career_s_last_season_retires_its_manager() {
    let game_dir = require!(game_dir());
    let (_out, mut game) = world_1996_97(&game_dir);
    let one_season = CareerParamsDocument {
        members: vec![Member::Unsigned(UnsignedKnob::NumSeasons, 1)],
        trailing_newline: TrailingNewline::Absent,
    };
    game.params = CareerParams::of(Some(&one_season));
    let options = CareerOptions {
        start: CareerStart::New(game.club("SCOTLAND", "CELTIC").expect("Celtic")),
        seasons: 2,
        tick: TICK,
        formations: Release::Amiga,
        manager: Manager::of_country(ENGLAND),
        game: GameOptions::default(),
        mod_rules: game
            .data
            .world()
            .mod_rules(&[])
            .expect("no setting changed"),
        settings: CareerSettings::of_world(game.data.world()),
        exact: false,
        national_job: false,
    };
    let career = play(&game, &options).expect("a career played");
    assert_eq!(career.ending, Ending::Retired);
    assert_eq!(career.seasons, 1);
    let last = career.said.last().expect("the chairman's messages");
    assert_eq!(
        last.message,
        ChairmanMessage::Retirement { national: false }
    );
    let text = report(&career, game.data.world().first_year());
    assert!(
        text.ends_with("1 season(s) ended, 0 sacking(s): the manager retired\n"),
        "{text}"
    );
}

/// Competition `id`'s (a league's division `division`) of `game`, played through with seed
/// `seed`.
fn season(game: &Game, id: &str, division: u8, seed: u16) -> Result<Outcome, CliError> {
    let options = SeasonOptions {
        competition: id.to_owned(),
        division,
        seed,
        formations: Release::Amiga,
        game: GameOptions::default(),
        mod_rules: game
            .data
            .world()
            .mod_rules(&[])
            .expect("no setting changed"),
    };
    play_season(game, &options)
}

/// The table of an outcome; panics for a winner's.
fn table(outcome: Outcome) -> Vec<Standing> {
    match outcome {
        Outcome::Table(table) => table,
        Outcome::Winner(winner) => panic!("a table, not the winner {winner:?}"),
    }
}

/// A league's `table` of `clubs` each played `games`, its places by points, its games' wins and
/// losses, goals for and against, alike.
fn assert_played_through(table: &[Standing], (clubs, games): (usize, u16)) {
    assert_eq!(table.len(), clubs);
    assert!(table.iter().all(|standing| standing.line.played == games));
    let points: Vec<u16> = table.iter().map(|standing| standing.line.points).collect();
    assert!(
        points.is_sorted_by(|above, below| above >= below),
        "{points:?}"
    );
    let sum = |field: fn(&Standing) -> u16| table.iter().map(field).map(u32::from).sum::<u32>();
    assert_eq!(sum(|s| s.line.won), sum(|s| s.line.lost));
    assert_eq!(sum(|s| s.line.goals_for), sum(|s| s.line.goals_against));
}

#[test]
fn a_world_s_competitions_are_played_through() {
    let game_dir = require!(game_dir());
    let (_out, game) = world_1996_97(&game_dir);
    let premier = table(season(&game, "_englishLeague", 0, 0).expect("the Premier League"));
    assert_played_through(&premier, PREMIER_LEAGUE);
    assert_eq!(
        table(season(&game, "_englishLeague", 0, 0).expect("again")),
        premier,
        "the same seed plays alike"
    );
    assert_ne!(
        table(season(&game, "_englishLeague", 0, SEED).expect("another seed")),
        premier,
        "the seed is the draws'"
    );
    let fourth = table(season(&game, "_englishLeague", FOURTH, 0).expect("the fourth"));
    assert_played_through(&fourth, FOURTH_DIVISION);
    let albania = table(season(&game, "_albanianLeague", 0, 0).expect("Albania's"));
    assert_played_through(&albania, ALBANIAN_LEAGUE);
    assert!(
        albania.iter().all(|standing| !standing.team.is_empty()),
        "no club taken for a career's"
    );
    // A knockout drawn from its file, a listed tournament, a tournament drawn from its file.
    for id in ["_englishCup", "_worldCup", "_africanNationsCup"] {
        let outcome = season(&game, id, 0, 0).expect("played through");
        assert!(
            matches!(outcome, Outcome::Winner(Some(_))),
            "{id}: {outcome:?}"
        );
    }
    assert!(matches!(
        season(&game, "_div1Playoffs", 0, 0),
        Err(CliError::Through(ThroughError::PlayOff(id))) if id == "_div1Playoffs"
    ));
    assert!(matches!(
        season(&game, "_englishLeague", DIVISIONS, 0),
        Err(CliError::Through(ThroughError::Division(_)))
    ));
    assert!(matches!(
        season(&game, "_atlantisLeague", 0, 0),
        Err(CliError::NoCompetition(id)) if id == "_atlantisLeague"
    ));
}

#[test]
fn a_friendly_is_played_reported_and_its_highlights_written() {
    let game_dir = require!(game_dir());
    let (_out, game) = world_1996_97(&game_dir);
    let options = MatchOptions {
        teams: [
            ("ENGLAND".to_owned(), "ARSENAL".to_owned()),
            ("england".to_owned(), "chelsea".to_owned()),
        ],
        pitch: FriendlyPitch::Surface(PitchSurface::Normal),
        substitutes: SUBSTITUTES,
        seed: 0,
        style: &Amiga50Hz,
        game: GameOptions::default(),
        mod_rules: game
            .data
            .world()
            .mod_rules(&[])
            .expect("no setting changed"),
        cpu_tactics: CpuTactics::Normal,
    };
    let played = play_match(&game, &options).expect("a friendly played");
    assert_eq!(played.names, ["ARSENAL".to_owned(), "CHELSEA".to_owned()]);
    let result = played.result.expect("not cancelled");
    let again = play_match(&game, &options).expect("again");
    assert_eq!(
        (again.result, again.frames),
        (played.result, played.frames),
        "the same seed plays alike"
    );
    let mut expert = options.clone();
    expert.cpu_tactics = CpuTactics::Expert;
    let improved = play_match(&game, &expert).expect("SWOS 2020's formations");
    assert_ne!(
        improved.frames, played.frames,
        "the teams play SWOS 2020's formations"
    );
    let mut seeded = options.clone();
    seeded.seed = SEED;
    let other = play_match(&game, &seeded).expect("another seed");
    assert_ne!(
        (other.result, other.frames),
        (played.result, played.frames),
        "the seed is the draws'"
    );
    let kept = &played.highlights;
    let goals = [kept.team_1_goals, kept.team_2_goals];
    assert_eq!(goals, [result.normal_time.home, result.normal_time.away]);
    assert_eq!(usize::from(kept.num_goals), kept.scenes.len());
    let mut name = [0; JSON_GAME_NAME_LEN];
    name[..FRIENDLY.len()].copy_from_slice(FRIENDLY);
    assert_eq!(kept.game_name, FixedName::from_bytes(name));
    let (_, bench) = SUBSTITUTES;
    assert_eq!(kept.max_substitutes, bench);
    let out = tempfile::tempdir().expect("a folder");
    let path = out.path().join("FRIENDLY.json");
    write_highlights(&played, &path).expect("the highlights written");
    let bytes = std::fs::read(&path).expect("the highlights");
    assert_eq!(
        &JsonHilFormat::import(&bytes).expect("they read back"),
        kept
    );
    let mut unknown = options.clone();
    unknown.teams[1].1 = "JUVENTUS".to_owned();
    assert!(matches!(
        play_match(&game, &unknown),
        Err(CliError::NoClub { .. })
    ));
}
