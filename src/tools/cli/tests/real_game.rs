//! Your own copy of the PC game (`OPENSWOS_GAME_DIR`): World 1996-97 assembled from it as
//! `just world_extract_9697` assembles it, then a club's career played as the command line
//! plays it, reported, its save written and read back. Skipped without the game.

use openswos_career_params_json_resource::{CareerParamsDocument, Member, UnsignedKnob};
use openswos_career_save_resource::CareerSaveFormat;
use openswos_cli::career::{CareerOptions, Ending, play};
use openswos_cli::error::CliError;
use openswos_cli::game::Game;
use openswos_cli::report::report;
use openswos_cli::save::{save_bytes, write_save};
use openswos_common::Importer;
use openswos_common::json::TrailingNewline;
use openswos_core::career::chairman::ChairmanMessage;
use openswos_core::career::opening::template_contests;
use openswos_core::career::options::GameOptions;
use openswos_core::career::params::CareerParams;
use openswos_core::career::save::from_save;
use openswos_game_style::Release;
use openswos_save_json_resource::SaveString;
use openswos_test_utils::data::game_dir;
use openswos_test_utils::{require, tactics_path};
use openswos_world_extract::commands::assemble_9697;

/// The game's clock the career runs on (any tick plays alike).
const TICK: u16 = 0x1996;

/// The save's country of no competition (upstream's writer's `0xFF`).
const NO_COUNTRY: u8 = 0xFF;

/// World 1996-97 assembled from your copy of the game into a new folder, opened.
fn world_1996_97(game: &std::path::Path) -> (tempfile::TempDir, Game) {
    let out = tempfile::tempdir().expect("a folder");
    let dir = out.path().join("1996-97");
    assemble_9697(game, Some(&dir)).expect("World 1996-97 assembled");
    let opened = Game::open(&dir, &tactics_path()).expect("the world opens");
    (out, opened)
}

#[test]
fn a_club_s_season_is_played_reported_and_saved() {
    let game_dir = require!(game_dir());
    let (_out, game) = world_1996_97(&game_dir);
    let club = game.club("england", "arsenal").expect("Arsenal");
    let options = CareerOptions {
        club,
        seasons: 1,
        tick: TICK,
        formations: Release::Amiga,
        manager: (b"ALEX".to_vec(), b"BROWN".to_vec()),
        game: GameOptions::default(),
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
        save_bytes(&mut career, &game).expect("the save again"),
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
        club: game.club("SCOTLAND", "CELTIC").expect("Celtic"),
        seasons: 2,
        tick: TICK,
        formations: Release::Amiga,
        manager: (b"ALEX".to_vec(), b"BROWN".to_vec()),
        game: GameOptions::default(),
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
