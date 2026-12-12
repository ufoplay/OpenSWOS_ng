//! `openswos_core::competition::states`' career club's state contest against upstream's
//! src/states.c `States_SlotContest` and `States_RestoreContest` (`make_contest`): World
//! 2026-27's Brazilian states (its install's tables) in World 1996-97 (its `_euroCup` the
//! template, as upstream's is), the state pools' overrides any (none, a spare of the pools'
//! files, any word), the state the career plays any, the career club a contest's club, a
//! spare's or any, a national coach's career or not. The state found and the record written
//! over the template (its header's bytes, round rules, names and seeds) are upstream's. Without
//! upstream's checkout the oracle is not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

mod states_harness;

use std::sync::LazyLock;

use openswos_common::BugFixes;
use openswos_competitions_json_resource::SymbolId;
use openswos_core::competition::states::{ENTRIES, POOLS, PoolsState, StatesState};
use openswos_core::world::{ContestSlot, World};
use openswos_oracle::Oracle;
use openswos_oracle::states::{ContestRecord, ContestSetup};
use openswos_test_utils::world_1996_97_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use openswos_world_rules_resource::{StateChampionships, StateCountry};
use proptest::collection::vec;
use proptest::prelude::*;
use states_harness::{BRAZIL, brazil};

/// The world's description, its tag World 1996-97's.
const WORLD_INI: &str = "tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n";

/// The competition id of the career club's state contest (`COMPID_stateContest`).
const COMP_ID: u8 = 247;

/// `g_stateCup`'s none.
const NO_STATE: u8 = 0xFF;

/// A team word's ordinal past its file's byte.
const ORDINAL_SHIFT: u32 = 8;

/// The states the tests draw at most (past Brazil's 13).
const STATES_DRAWN: u8 = 16;

/// The header's bytes the engine reads past its competition's: its seeding, menu state,
/// meetings, a win's points, substitutes, stages and their bytes.
const HEADER_COMP_ID: usize = 0;

/// See [`HEADER_COMP_ID`]: the template's team file.
const HEADER_TEAM_NUMBER: usize = 2;

/// See [`HEADER_COMP_ID`]: the months.
const HEADER_MONTHS: usize = 3;

/// See [`HEADER_COMP_ID`]: the template's teams' list.
const HEADER_LIST: usize = 7;

/// See [`HEADER_COMP_ID`]: from the seeds' order to the stages' bytes' end.
const HEADER_READ: std::ops::Range<usize> = 8..34;

/// A career club drawn: a contest's club, a spare's, any.
#[derive(Debug, Clone)]
enum Club {
    /// A contest's club: the state's and the entry's indices (modulo theirs).
    Contest(usize, usize),
    /// The state-only club of a pool file's spare (modulo theirs).
    Spare(usize),
    /// Any word.
    Any(u16),
}

/// A case: the overrides' seeds, the state played, the career club, whether its file is
/// Brazil's, a national coach's, a load's restore.
#[derive(Debug, Clone)]
struct Case {
    /// Each override: none, a spare's (its seed), any word.
    overrides: Vec<Option<Result<usize, u16>>>,
    /// `g_stateCup`.
    played: u8,
    /// The career club.
    club: Club,
    /// A national coach's career.
    national: bool,
    /// A loaded career's contest.
    restore: bool,
}

fn case() -> impl Strategy<Value = Case> {
    let over = prop_oneof![
        6 => Just(None),
        2 => any::<usize>().prop_map(|spare| Some(Ok(spare))),
        1 => any::<u16>().prop_map(|word| Some(Err(word))),
    ];
    let club = prop_oneof![
        4 => (any::<usize>(), any::<usize>()).prop_map(|(state, entry)| Club::Contest(state, entry)),
        2 => any::<usize>().prop_map(Club::Spare),
        1 => any::<u16>().prop_map(Club::Any),
    ];
    (
        vec(over, POOLS * ENTRIES),
        prop_oneof![1 => Just(NO_STATE), 3 => 0..STATES_DRAWN],
        club,
        prop::bool::weighted(0.1),
        any::<bool>(),
    )
        .prop_map(|(overrides, played, club, national, restore)| Case {
            overrides,
            played,
            club,
            national,
            restore,
        })
}

/// World 1996-97 and Brazil's state championships in it.
static WORLD: LazyLock<(World, StateCountry)> = LazyLock::new(|| {
    let states = brazil(&Oracle::lock().world_2627_states());
    let mut files = PackageFiles::read_dir(&world_1996_97_path()).expect("the committed package");
    files
        .insert("WORLD.ini", WORLD_INI.as_bytes().to_vec())
        .expect("a safe path");
    let mut opened = WorldPackage::from_files(&files).expect("the package opens");
    opened.package.rules.state_championships = Some(StateChampionships {
        comp_id: COMP_ID,
        template: SymbolId("_euroCup".to_owned()),
        countries: vec![states.clone()],
    });
    let world = World::with_fixes(&opened.package, BugFixes::UPSTREAM_RIGS).expect("a valid world");
    (world, states)
});

/// The spares of `states`' pool files, as the Mod's words.
fn spares(states: &StateCountry) -> Vec<u16> {
    states
        .pool_files
        .iter()
        .flat_map(|file| {
            file.spares
                .iter()
                .map(|&spare| u16::from(file.file) | u16::from(spare) << ORDINAL_SHIFT)
        })
        .collect()
}

/// The overrides of `case`.
fn overrides(case: &Case, states: &StateCountry) -> [[u16; ENTRIES]; POOLS] {
    let spares = spares(states);
    let mut overrides = [[0; ENTRIES]; POOLS];
    for (over, seed) in overrides.as_flattened_mut().iter_mut().zip(&case.overrides) {
        *over = match seed {
            None => 0,
            Some(Ok(spare)) => spares[spare % spares.len()],
            Some(Err(word)) => *word,
        };
    }
    overrides
}

/// The career club's word of `case`.
fn career_team(case: &Case, states: &StateCountry) -> u16 {
    match case.club {
        Club::Contest(state, entry) => {
            let teams = &states.states[state % states.states.len()].contest.teams;
            teams[entry % teams.len()]
        }
        Club::Spare(spare) => {
            let spares = spares(states);
            let [ordinal, _] = spares[spare % spares.len()].to_be_bytes();
            u16::from(BRAZIL) << ORDINAL_SHIFT
                | (u16::from(states.first_state) + u16::from(ordinal))
        }
        Club::Any(word) => word,
    }
}

/// Our record of the contest of state `state`, as upstream's bytes.
fn ours(world: &World, states: &StateCountry, career: &StatesState, state: u8) -> ContestRecord {
    let slot = ContestSlot::resolve(world, career, states, state)
        .expect("the template's record")
        .expect("the world's state contests");
    let record = slot.tournament.record();
    let mut header = vec![0; HEADER_READ.end];
    header[HEADER_COMP_ID] = record.comp_id;
    header[HEADER_TEAM_NUMBER] = slot.file;
    header[HEADER_MONTHS] = record.begin_month.cast_unsigned();
    header[HEADER_MONTHS + 1] = record.end_month.cast_unsigned();
    header[HEADER_LIST] = u8::from(slot.listed);
    let read = [
        record.seed_reorder,
        record.seeding_type,
        record.menu_state,
        record.play_each_team,
        record.away_goals_mode,
    ];
    let mut at = HEADER_READ.start;
    for byte in read {
        header[at] = byte.cast_unsigned();
        at += 1;
    }
    header[at] = record.substitutes;
    header[at + 1] = record.stage_count.cast_unsigned();
    header[at + 2..].copy_from_slice(&record.stages);
    let contest = &states.states[usize::from(state)].contest;
    let clubs = contest.teams.len();
    let listed: Vec<u16> = record
        .seeds
        .iter()
        .take(clubs)
        .map(|&seed| u16::from_be_bytes(seed))
        .collect();
    assert_eq!(slot.teams, listed, "its clubs as listed");
    ContestRecord {
        header,
        round_rules: record.round_rules,
        names: contest.names.clone(),
        seeds: record.seeds.clone(),
    }
}

/// Upstream's `record` as ours compares: the header's bytes the engine reads, its teams'
/// list's none or not.
fn compared(mut record: ContestRecord) -> ContestRecord {
    let list = record.header[HEADER_LIST] != 0;
    for (at, byte) in record.header.iter_mut().enumerate() {
        let read = at == HEADER_COMP_ID
            || at == HEADER_TEAM_NUMBER
            || at == HEADER_MONTHS
            || at == HEADER_MONTHS + 1
            || HEADER_READ.contains(&at);
        if !read {
            *byte = 0;
        }
    }
    record.header[HEADER_LIST] = u8::from(list);
    record
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn the_career_clubs_state_contest_is_upstream_s(case in case()) {
        let (world, states) = &*WORLD;
        let mut oracle = Oracle::lock();
        let overrides = overrides(&case, states);
        let career_team = career_team(&case, states);
        let read = oracle.states_contest(&ContestSetup {
            overrides,
            played: case.played,
            career_team,
            national: case.national,
            restore: case.restore,
        });
        let mut career = StatesState {
            pools: PoolsState {
                overrides,
                ..PoolsState::default()
            },
            played: (case.played != NO_STATE).then_some(case.played),
            ..StatesState::default()
        };
        // The career's country's states (`career_states`): none for a national coach's or
        // another country's club.
        let own = !case.national && career_team >> ORDINAL_SHIFT == u16::from(BRAZIL);
        let found = if !own {
            None
        } else if case.restore {
            career.restore_contest(states)
        } else {
            career.slot_contest(states, career_team)
        };
        prop_assert_eq!(career.played.unwrap_or(NO_STATE), read.played);
        prop_assert_eq!(found.is_some(), read.record.is_some());
        if let (Some(state), Some(record)) = (found, read.record) {
            prop_assert_eq!(ours(world, states, &career, state), compared(record));
        }
    }
}
