//! A golden career of upstream's (tests/career_golden_careers.txt): the club's new career played
//! by the autopilot, its save at each season's end compared with upstream's own ([`digests`]),
//! the last one read back against the world and played on for a season.

pub(crate) mod digests;

use std::path::Path;

use openswos_cli::career::{CareerOptions, CareerStart, Ending, play, play_saving};
use openswos_cli::game::Game;
use openswos_cli::manager::Manager;
use openswos_cli::save::{read_save, save_bytes, write_save};
use openswos_common::BugFixes;
use openswos_core::career::options::GameOptions;
use openswos_core::career::world_components::CareerSettings;
use openswos_game_style::Release;
use openswos_test_utils::tactics_path;

/// The game's clock the career runs on: upstream's autopilot's pinned start
/// (src/career_autopilot.c `pin_random`).
const TICK: u16 = 0;

/// The manager's country (src/menus.c `InitMainMenuStuff`: `CN_ENGLAND`).
const ENGLAND: u8 = 8;

/// The test switch a golden career is played with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Switch {
    /// None.
    None,
    /// The national coach's (`SWOS_TEST_NATIONAL_JOB`).
    NationalJob,
}

/// The golden career `name`: club `club` of country `country` (as the world names them) of the
/// world at `world` played with `switch` for the seasons whose saves are known, each save
/// upstream's; the last one read back and played on for a season.
pub(crate) fn golden_career(
    world: &Path,
    name: &str,
    (country, club): (&str, &str),
    switch: Switch,
) {
    let known = digests::digests();
    let known = known
        .get(name)
        .unwrap_or_else(|| panic!("{name}: no saves known"));
    let game =
        Game::open(world, &tactics_path(), BugFixes::UPSTREAM_RIGS).expect("the world opens");
    let number = game
        .club(country, club)
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    let options = CareerOptions {
        start: CareerStart::New(number),
        seasons: known.len(),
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
        national_job: switch == Switch::NationalJob,
    };
    let mut career = play_saving(&game, &options, &mut |ended, saving| {
        let save = save_bytes(saving, &game)?;
        assert_eq!(
            digests::digest(&save),
            known[ended],
            "{name}: SEASON{ended:02}.CAR is not upstream's"
        );
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_eq!(
        (career.ending, career.seasons),
        (Ending::Seasons, known.len()),
        "{name}: its seasons played"
    );
    let saved = tempfile::tempdir().expect("a folder");
    let path = saved.path().join("CAREER.json");
    write_save(&mut career, &game, &path).unwrap_or_else(|error| panic!("{name}: {error}"));
    let save = read_save(&game, &path).unwrap_or_else(|error| panic!("{name}: {error}"));
    let resumed = CareerOptions {
        start: CareerStart::Load(Box::new(save)),
        seasons: 1,
        ..options
    };
    let next = play(&game, &resumed).unwrap_or_else(|error| panic!("{name}: resumed: {error}"));
    assert_eq!(
        (next.ending, next.seasons),
        (Ending::Seasons, 1),
        "{name}: a season on"
    );
}

/// The golden career the test `test` plays: its name in upstream's list (`ENG2627-ARSENAL` for
/// `eng2627_arsenal`).
pub(crate) fn career_name(test: &str) -> String {
    test.to_uppercase().replace('_', "-")
}

/// A test a golden career of the world `world` gives the path of (a skip without it), played with
/// the switch `switch`: its name, its club's country and its club.
macro_rules! golden {
    (
        world: $world:expr, switch: $switch:ident;
        $($name:ident: $country:literal, $club:literal;)*
    ) => {
        $(
            #[test]
            fn $name() {
                let world = openswos_test_utils::require!($world());
                let name = golden::career_name(stringify!($name));
                let switch = golden::Switch::$switch;
                golden::golden_career(world.as_ref(), &name, ($country, $club), switch);
            }
        )*
    };
}

pub(crate) use golden;
