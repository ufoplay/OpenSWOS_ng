//! `openswos_core::played::long_bench` against upstream's src/long_bench.c: World 2026-27 (its
//! completed package's benches and numbering on our side; its compiled benches,
//! src/world_benches.c, on upstream's) or 1996-97's game; a career's match (the career club of
//! any country of the benches, a second file or none, any division, the side it plays or
//! neither, the competition's name one of the world's contests, another or none, a league's or a
//! cup's), a friendly's or a DIY competition's (any two clubs, the game's custom teams and the
//! national teams among them, teams made from a club), a preset competition's or a season's; a
//! training game, a national team's career; the competition's changes and bench. The pre-match
//! screen's substitutes, the kick-off's changes, substitutes, places and extra time's change
//! alike. Without the completed package (`just world_complete_2627`) the check is skipped;
//! without upstream's checkout the oracle is not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use std::sync::LazyLock;

use openswos_common::TeamFileNumber;
use openswos_core::World;
use openswos_core::played::long_bench::{
    BenchAsk, BenchClub, BenchGame, FriendlyTeam, LongBenches,
};
use openswos_oracle::Oracle;
use openswos_oracle::long_bench::{
    BenchNamed, BenchSetup, BenchSide, TEAM_FILE_BYTES, TITLE_BYTES,
};
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use proptest::prelude::*;

/// A team record's division (`league`).
const DIVISION_AT: usize = 25;

/// `_gameType`: a friendly (`GAME_TYPE_NO_GAME`), a DIY competition, a preset one, a season, a
/// career.
const GAME_TYPES: [u16; 5] = [0, 1, 2, 3, 4];

/// A career's game.
const CAREER: u16 = 4;

/// A friendly's and a DIY competition's games.
const FRIENDLY: [u16; 2] = [0, 1];

/// The game's custom teams' file and the national teams' first and last.
const KEPT_FILES: [u8; 3] = [72, 80, 85];

/// A division byte of the own benches (upstream's 0xFF).
const OWN_DIVISION: u8 = 0xFF;

/// The divisions drawn below it.
const DIVISIONS: u8 = 6;

/// World 2026-27, completed, none without the package.
static WORLD: LazyLock<Option<World>> = LazyLock::new(|| {
    let path = world_2026_27_completed_path().ok()?;
    let files = PackageFiles::read_dir(&path).expect("the completed package reads");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    Some(World::from_package(&opened.package).expect("a valid world"))
});

/// The world's countries with a bench, its second files and its contests' names.
fn world_draws(world: &World) -> (Vec<u8>, Vec<(u8, u8)>, Vec<String>) {
    let benches = world.benches().expect("World 2026-27's benches");
    let countries = benches
        .divisions
        .iter()
        .map(|bench| bench.country)
        .collect();
    let seconds = world
        .team_numbering()
        .second_files
        .iter()
        .map(|second| (second.country.0, second.file.0))
        .collect();
    let titles = benches
        .titles
        .iter()
        .map(|bench| bench.name.clone())
        .collect();
    (countries, seconds, titles)
}

/// A team file: a country with a bench, a second file (World 2026-27 has none), one the game
/// keeps, any.
fn file(countries: Vec<u8>, seconds: Vec<u8>) -> BoxedStrategy<u8> {
    let others = prop_oneof![
        6 => prop::sample::select(countries),
        1 => prop::sample::select(KEPT_FILES.to_vec()),
        1 => any::<u8>(),
    ];
    if seconds.is_empty() {
        others.boxed()
    } else {
        prop_oneof![4 => others, 1 => prop::sample::select(seconds)].boxed()
    }
}

/// A team record of a file of `files` and any division, its number's ordinal any.
fn record(files: impl Strategy<Value = u8>) -> impl Strategy<Value = [u8; TEAM_FILE_BYTES]> {
    (
        files,
        any::<u8>(),
        prop_oneof![6 => 0..DIVISIONS, 1 => Just(OWN_DIVISION), 1 => any::<u8>()],
        prop::collection::vec(any::<u8>(), TEAM_FILE_BYTES),
    )
        .prop_map(|(file, ordinal, division, bytes)| {
            let mut record: [u8; TEAM_FILE_BYTES] = bytes.try_into().expect("a record");
            record[0] = file;
            record[1] = ordinal;
            record[DIVISION_AT] = division;
            record
        })
}

/// A competition's name: a contest of the world's, another, none.
fn title(titles: Vec<String>) -> impl Strategy<Value = [u8; TITLE_BYTES]> {
    prop_oneof![
        6 => prop::sample::select(titles),
        1 => "[A-Z ]{1,20}",
        1 => Just(String::new()),
    ]
    .prop_map(|name| {
        let mut bytes = [0; TITLE_BYTES];
        bytes[..name.len()].copy_from_slice(name.as_bytes());
        bytes
    })
}

/// The name's bytes up to its end.
fn name_of(title: &[u8; TITLE_BYTES]) -> &[u8] {
    let end = title
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(TITLE_BYTES);
    &title[..end]
}

/// The club of a record.
fn club_of(record: &[u8; TEAM_FILE_BYTES]) -> BenchClub {
    BenchClub {
        file: TeamFileNumber(record[0]),
        division: record[DIVISION_AT],
    }
}

/// A record's number.
fn number_of(record: &[u8; TEAM_FILE_BYTES]) -> u16 {
    u16::from_be_bytes([record[0], record[1]])
}

/// Our bench of the match `setup` in `world`, as upstream answers.
fn ours(world: &World, setup: &BenchSetup) -> BenchNamed {
    let benches = LongBenches {
        benches: if setup.world_2627 {
            world.benches()
        } else {
            None
        },
        numbering: world.team_numbering(),
    };
    let record = |side: &BenchSide| match side {
        BenchSide::Career => setup.career,
        BenchSide::Own(bytes) => *bytes,
    };
    let game = if setup.game_type == CAREER {
        BenchGame::Career {
            club: club_of(&setup.career),
            title: name_of(&setup.title),
            league: setup.league_match,
        }
    } else if FRIENDLY.contains(&setup.game_type) {
        BenchGame::Friendly(setup.teams.each_ref().map(|side| {
            let record = record(side);
            FriendlyTeam {
                club: club_of(&record),
                edited: setup.edited.contains(&number_of(&record)),
            }
        }))
    } else {
        BenchGame::Other
    };
    let bench = benches.match_bench(&BenchAsk {
        game,
        training: setup.training,
        national_selector: setup.national_selector,
    });
    let (changes, named) = setup.game_subs;
    let start = bench.start((changes.cast_unsigned(), named.cast_unsigned()));
    BenchNamed {
        shown: bench.shown(),
        subs: (start.changes.cast_signed(), start.named.cast_signed()),
        places: start.places.0,
        extra_time_sub: u8::from(start.extra_time_sub),
    }
}

/// A match's set-up drawn in `world`.
fn setup(world: &World) -> impl Strategy<Value = BenchSetup> {
    let (countries, seconds, titles) = world_draws(world);
    let second_files: Vec<u8> = seconds.iter().map(|&(_, file)| file).collect();
    let files = file(countries, second_files);
    let side = prop_oneof![
        1 => Just(BenchSide::Career),
        4 => record(files.clone()).prop_map(BenchSide::Own),
    ];
    (
        (
            prop::bool::weighted(0.9),
            prop_oneof![4 => Just(CAREER), 4 => prop::sample::select(GAME_TYPES.to_vec())],
            prop::bool::weighted(0.08),
            prop::bool::weighted(0.08),
        ),
        (record(files), title(titles), any::<bool>()),
        ([side.clone(), side], any::<[bool; 2]>()),
        (0..6i16, 0..6i16),
    )
        .prop_map(
            move |(
                (world_2627, game_type, training, national_selector),
                (career, title, league_match),
                (teams, edited),
                game_subs,
            )| {
                let edited = teams
                    .iter()
                    .zip(edited)
                    .filter(|&(_, edited)| edited)
                    .map(|(side, _)| match side {
                        BenchSide::Career => number_of(&career),
                        BenchSide::Own(bytes) => number_of(bytes),
                    })
                    .collect();
                BenchSetup {
                    world_2627,
                    second_files: seconds.clone(),
                    game_type,
                    training,
                    national_selector,
                    career,
                    title,
                    league_match,
                    teams,
                    edited,
                    game_subs,
                }
            },
        )
}

#[test]
fn a_match_s_bench_is_upstream_s() {
    let Some(world) = WORLD.as_ref() else {
        eprintln!("skipped: no completed World 2026-27 (just world_complete_2627)");
        return;
    };
    let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig::with_cases(4096));
    runner
        .run(&setup(world), |setup| {
            let mut oracle = Oracle::lock();
            let theirs = oracle.match_bench(&setup);
            prop_assert_eq!(ours(world, &setup), theirs);
            Ok(())
        })
        .expect("our benches are upstream's");
}
