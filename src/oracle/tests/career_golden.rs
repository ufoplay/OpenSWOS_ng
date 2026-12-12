//! The golden careers (docs/PLAN.md M7 #10c, M8 #2; upstream tests/career_golden_careers.txt):
//! World 1996-97's careers of upstream's golden clubs on your copy of the game's data
//! (`OPENSWOS_GAME_DIR`: its team files, its European cups' first season's clubs, its foreign
//! players' pool), on ours and on upstream's, compared at every step ([`golden_harness`]).
//! Skipped without the game.
//!
//! A career begins: each golden club's new career (`InitCareer`), its competitions, its
//! slots, its calendar, its markets and its save alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod golden_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;

use golden_harness::career::{Run, Went, golden_career};
use golden_harness::{Golden, Lockstep, TICK, begin_on_ours, empty_lists, prepare, reset_primary};
use openswos_common::{BugFixes, TeamFileNumber};
use openswos_core::career::job_offers::generate::TestNationalJob;
use openswos_core::career::national_data::NationalData;
use openswos_core::career::state::{CareerState, CupPick};
use openswos_core::data::{CpuTactics, PresetTactics};
use openswos_core::sim::user_tactics::user_tactics;
use openswos_core::world::TableContent;
use openswos_game_style::Release;
use openswos_oracle::Oracle;
use openswos_oracle::career::NationalSwitch;
use openswos_oracle::rng::RandState;
use openswos_tactics_json_resource::read_folder;
use openswos_test_utils::data::game_dir;
use openswos_test_utils::{require, tactics_path};
use season_harness::{WORLD, compare, play_prepared};
use sim_setup::core_tactics;

/// Upstream's golden careers of World 1996-97 (tests/career_golden_careers.txt): each club's
/// country and the label upstream's picker finds it by (its name, or the first starting so).
const GOLDEN: [(&str, &[u8]); 7] = [
    ("ENGLAND", b"ARSENAL"),
    ("ENGLAND", b"WOLVERHAMPTON W."),
    ("ITALY", b"JUVENTUS"),
    ("GERMANY", b"BAYERN"),
    ("SPAIN", b"BARCELONA"),
    ("SCOTLAND", b"CELTIC"),
    ("BRAZIL", b"FLAMENGO"),
];

/// Upstream's golden national coach's career (tests/career_golden_careers.txt `ENG-NATIONAL`,
/// `SWOS_TEST_NATIONAL_JOB`): the club whose manager his nation's job is offered.
const NATIONAL: (&str, &[u8]) = ("ENGLAND", b"ARSENAL");

/// The national teams' files (upstream 0x50 to 0x55).
const NATIONAL_FILES: std::ops::RangeInclusive<u8> = 0x50..=0x55;

#[test]
fn the_golden_careers_begin_as_upstream_s() {
    let game = require!(game_dir());
    let golden = Golden::of(&game);
    let mut oracle = Oracle::lock();
    let empty = empty_lists(&mut oracle);
    for (index, golden_club) in GOLDEN.into_iter().enumerate() {
        let club = golden.club(golden_club);
        let setting = golden.setting(club, index, &empty);
        oracle.set_career_contests(&(empty.clone(), [0; 2], [CupPick::Empty.id(); 5]));
        let mut tactics = core_tactics(&oracle.compiled_tactics());
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(&mut oracle, &setting, prepare, |ours| {
            begin_on_ours(ours, &golden, (club, &mut tactics))
        });
        let id = format!(
            "{} {}",
            golden_club.0,
            String::from_utf8_lossy(golden_club.1)
        );
        let begun = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        oracle.set_loaded_files(golden.loaded.clone());
        let (advanced, shown) = oracle
            .career_init(club, TICK)
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        oracle.set_loaded_files(Vec::new());
        assert_eq!(
            shown,
            vec![(begun.message.code(), Vec::new())],
            "{id}: the chairman's message"
        );
        let primary = played.rng.primary;
        compare(&mut oracle, &id, played, advanced);
        assert_eq!(
            oracle.rand_state(),
            RandState {
                seed: primary.seed,
                xor_index: primary.xor_index,
                xor_key: primary.xor_key,
            },
            "{id}: the first generator"
        );
    }
}

#[test]
fn a_new_career_s_storage_is_upstream_s_as_a_process_starts_it() {
    let mut oracle = Oracle::lock();
    let fields = oracle.career_scalar_fields();
    let mut fresh = CareerState::fresh();
    // The contests' copies' room is upstream's (ours makes them its templates as a career begins).
    fresh.contests.team_lists = empty_lists(&mut oracle).into();
    career_harness::load(&mut oracle, &fields, &fresh).expect("the storage fits upstream's");
    let read = career_harness::read(&mut oracle, &fields).expect("the storage read");
    assert_eq!(read, fresh);
}

#[test]
fn the_session_s_tactics_are_upstream_s_as_the_game_starts_them() {
    let mut oracle = Oracle::lock();
    let presets = PresetTactics::new(read_folder(&tactics_path()).expect("the built-in tactics"))
        .expect("every preset");
    let ours = presets.session_table(Release::Amiga, CpuTactics::Normal, BugFixes::UPSTREAM_RIGS);
    let mut theirs = core_tactics(&oracle.compiled_tactics());
    theirs.truncate(ours.len());
    // Upstream's start's `InitUserTactics` (a retired career's tactics begin them again).
    user_tactics(&mut theirs).expect("the user slots");
    assert_eq!(ours, theirs);
}

#[test]
fn the_world_s_national_teams_files_are_upstream_s() {
    let national = NationalData::of_world(&WORLD).expect("the national teams' data");
    for file in 0..=u8::MAX {
        assert_eq!(
            national.is_national_file(file),
            NATIONAL_FILES.contains(&file),
            "file {file:#04x}"
        );
    }
}

/// The divisions the world's outside-league test is checked over (past every league's).
const DIVISIONS_CHECKED: u8 = 8;

#[test]
fn a_club_outside_its_country_s_league_is_upstream_s() {
    let mut oracle = Oracle::lock();
    // The world's countries (upstream's table holds none past them) but a region's, whose
    // table upstream reads as no competition's (the national teams' files: no club's).
    let regions: Vec<TeamFileNumber> = WORLD
        .country_tables()
        .iter()
        .filter(|table| matches!(table.content, TableContent::Region(_)))
        .map(|table| table.number)
        .collect();
    let countries = WORLD
        .countries()
        .iter()
        .map(|country| country.number)
        .filter(|number| !regions.contains(number));
    for country in countries {
        for division in 0..DIVISIONS_CHECKED {
            assert_eq!(
                WORLD.outside_league(country, division),
                oracle.outside_league(country.0, division),
                "country {}, division {division}",
                country.0
            );
        }
    }
}

/// The golden careers whose first season is played as the career's last (Arsenal's, Wolves').
const RETIRING: usize = 2;

/// The seasons each golden career plays.
const SEASONS: usize = 3;

/// The match day a golden manager is sacked after, in the sacked season's test (every golden
/// club's league's season longer).
const SACKED_DAY: usize = 10;

#[test]
fn a_golden_career_s_seasons_are_upstream_s() {
    let game = require!(game_dir());
    let golden = Golden::of(&game);
    let mut oracle = Oracle::lock();
    let mut oracle = Lockstep::of(&mut oracle);
    let empty = empty_lists(&mut oracle);
    let run = Run {
        sack: None,
        seasons: SEASONS,
        retiring: false,
        national: false,
    };
    for (index, golden_club) in GOLDEN.into_iter().enumerate() {
        let went = golden_career(&mut oracle, &golden, (golden_club, index), (&empty, &run));
        assert_eq!(went.seasons, SEASONS, "{golden_club:?}: its seasons ended");
    }
}

#[test]
fn a_sacked_golden_manager_s_season_and_his_next_job_are_upstream_s() {
    let game = require!(game_dir());
    let golden = Golden::of(&game);
    let mut oracle = Oracle::lock();
    let mut oracle = Lockstep::of(&mut oracle);
    let empty = empty_lists(&mut oracle);
    let run = Run {
        sack: Some(SACKED_DAY),
        seasons: 2,
        retiring: false,
        national: false,
    };
    for (index, golden_club) in GOLDEN.into_iter().enumerate() {
        let went = golden_career(&mut oracle, &golden, (golden_club, index), (&empty, &run));
        assert!(went.sackings > 0, "{golden_club:?}: sacked on {SACKED_DAY}");
        assert_eq!(
            (went.seasons, went.retired),
            (2, false),
            "{golden_club:?}: his next job's season ended"
        );
    }
}

#[test]
fn a_golden_manager_retires_after_the_career_s_last_season_as_upstream_s() {
    let game = require!(game_dir());
    let golden = Golden::of(&game);
    let mut oracle = Oracle::lock();
    let mut oracle = Lockstep::of(&mut oracle);
    let empty = empty_lists(&mut oracle);
    let run = Run {
        sack: None,
        seasons: 1,
        retiring: true,
        national: false,
    };
    // Two clubs: a league's and a league of play-offs'.
    for (index, golden_club) in GOLDEN.into_iter().enumerate().take(RETIRING) {
        let went = golden_career(&mut oracle, &golden, (golden_club, index), (&empty, &run));
        assert!(went.retired, "{golden_club:?}: retired");
    }
}

#[test]
fn the_golden_national_coach_s_career_is_upstream_s() {
    let game = require!(game_dir());
    let mut golden = Golden::of(&game);
    golden.national_job = Some(TestNationalJob::default());
    let mut oracle = Oracle::lock();
    let mut oracle = Lockstep::of(&mut oracle);
    oracle.set_national_switch(NationalSwitch::Waiting);
    let empty = empty_lists(&mut oracle);
    let run = Run {
        sack: None,
        seasons: SEASONS,
        retiring: false,
        national: true,
    };
    let went = golden_career(&mut oracle, &golden, (NATIONAL, 0), (&empty, &run));
    assert_eq!(
        went,
        Went {
            seasons: SEASONS,
            sackings: 0,
            retired: false,
            national: true,
        },
        "{NATIONAL:?}: his nation's coach from the second season, its seasons ended"
    );
}
