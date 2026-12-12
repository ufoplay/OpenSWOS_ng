//! A golden career of upstream's (tests/career_golden_careers.txt) on a world's completed
//! package: the club's new career played by the autopilot for upstream's five seasons, its save
//! written, read back against the world and played on for a season.
//!
//! Their saves are not compared with upstream's hashes (tests/career_golden.txt): upstream's
//! autopilot ticks the game's clock once a menu frame, which a new career's manager's name and
//! the chairman's chances read, so its saves are its menus' frames' as much as the career's.
//! The careers that set upstream's test switches (`SWOS_TEST_*`: a league place forced, the
//! national team's job taken, B-team call-ups, the UEFA Super Cup forced) are not played.

use std::path::Path;

use openswos_cli::career::{CareerOptions, CareerStart, Ending, play};
use openswos_cli::game::Game;
use openswos_cli::manager::Manager;
use openswos_cli::save::{read_save, write_save};
use openswos_core::career::options::GameOptions;
use openswos_core::career::world_components::CareerSettings;
use openswos_game_style::Release;
use openswos_test_utils::tactics_path;

/// The seasons upstream's golden careers play (scripts/career_golden_test.sh `SEASONS`).
const SEASONS: usize = 5;

/// The game's clock the career runs on: upstream's autopilot's pinned start
/// (src/career_autopilot.c `pin_random`).
const TICK: u16 = 0;

/// The manager's country (src/menus.c `InitMainMenuStuff`: `CN_ENGLAND`).
const ENGLAND: u8 = 8;

/// Club `club` of country `country` (as the world names them) of the world at `world` played
/// as upstream's golden career is, saved, its save read back and played on for a season.
pub fn golden_career(world: &Path, country: &str, club: &str) {
    let game = Game::open(world, &tactics_path()).expect("the world opens");
    let id = format!("{country} {club}");
    let number = game
        .club(country, club)
        .unwrap_or_else(|error| panic!("{id}: {error}"));
    let options = CareerOptions {
        start: CareerStart::New(number),
        seasons: SEASONS,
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
    let mut career = play(&game, &options).unwrap_or_else(|error| panic!("{id}: {error}"));
    assert_eq!(
        (career.ending, career.seasons),
        (Ending::Seasons, SEASONS),
        "{id}: its seasons played"
    );
    let saved = tempfile::tempdir().expect("a folder");
    let path = saved.path().join("CAREER.json");
    write_save(&mut career, &game, &path).unwrap_or_else(|error| panic!("{id}: {error}"));
    let save = read_save(&game, &path).unwrap_or_else(|error| panic!("{id}: {error}"));
    let resumed = CareerOptions {
        start: CareerStart::Load(Box::new(save)),
        seasons: 1,
        ..options
    };
    let next = play(&game, &resumed).unwrap_or_else(|error| panic!("{id}: resumed: {error}"));
    assert_eq!(
        (next.ending, next.seasons),
        (Ending::Seasons, 1),
        "{id}: a season on"
    );
}

/// A test a golden career of the world `world` gives the path of (a skip without it): its name,
/// its club's country and its club.
macro_rules! golden {
    (world: $world:path; $($name:ident: $country:literal, $club:literal;)*) => {
        $(
            #[test]
            fn $name() {
                let world = openswos_test_utils::require!($world());
                golden::golden_career(&world, $country, $club);
            }
        )*
    };
}

pub(crate) use golden;
