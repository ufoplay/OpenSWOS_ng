//! `openswos_core::competition::team_pool`'s identities as a career loads a team file against
//! upstream's src/team_pool.c `TeamPool_ApplyToFile`: World 2026-27's pools (its install's
//! tables), random pools' states (each slot's identity: a slot's own, past the country's
//! records, of the second file, the pool's clubs and past them; a state of a country of no pool,
//! eight states and no room), a file loaded of each pooled country, its second (a test's,
//! `World_FileCountry`'s: World 2026-27's tables give its country none, so neither does ours) or
//! a country of no pool, of any count of records, in a career or another game. The identities'
//! sources are fixed by country (upstream keeps the last country's, `s_recordsOf`); a missing
//! one is the unit tests'. Without upstream's checkout the oracle is not built and these tests
//! are not either.
#![cfg(not(oracle_unavailable))]

use openswos_core::competition::team_pool::{PoolSources, PoolState, TeamPools};
use openswos_oracle::Oracle;
use openswos_oracle::career::POOL_TEAM_LEN;
use openswos_oracle::season_end::{ApplySetup, PoolSetup};
use openswos_world_rules_resource::TeamPool;
use proptest::collection::vec;
use proptest::prelude::*;

/// World 2026-27's pools.
const POOLS: usize = 6;

/// The career's game type (`_gameType` 4); a season's (3).
const GAMES: [u16; 2] = [4, 3];

/// A country's slots (`TEAM_POOL_SLOTS`).
const SLOTS: usize = 512;

/// The pooled countries a career keeps (`TEAM_POOL_FILES`).
const STATES: usize = 8;

/// A pool's queue at most (`TEAM_POOL_QUEUE`).
const QUEUE: usize = 64;

/// The test's second file of any country.
const SECOND_FILE: u8 = 197;

/// A country of no pool.
const UNPOOLED: u8 = 21;

/// The identities a slot may take: a country's slots and some past its pool's 64 clubs.
const IDENTITIES: u16 = 600;

/// A pooled country's file's records: three a country number.
const OWN_A_COUNTRY: usize = 3;

/// A pool's roster's records past the country's number (Brazil's 66: past the 64 held).
const ROSTER_PAST_COUNTRY: usize = 20;

/// The most records of the file loaded (past a file's 256 slots).
const LOADED_MOST: usize = 260;

/// A record of the identities' sources: its bytes by `seed` and their place.
fn source_record(seed: usize) -> [u8; POOL_TEAM_LEN] {
    std::array::from_fn(|byte| (seed.wrapping_mul(31).wrapping_add(byte)).to_le_bytes()[0])
}

/// The records of team file `number`: [`OWN_A_COUNTRY`] a number.
fn file_records(number: u8) -> Vec<[u8; POOL_TEAM_LEN]> {
    (0..usize::from(number) * OWN_A_COUNTRY)
        .map(|place| source_record(usize::from(number) * SLOTS + place))
        .collect()
}

/// The records of `pool`'s roster: [`ROSTER_PAST_COUNTRY`] past its country's number.
fn roster_records(pool: &TeamPool) -> Vec<[u8; POOL_TEAM_LEN]> {
    (0..usize::from(pool.country) + ROSTER_PAST_COUNTRY)
        .map(|place| source_record(usize::from(pool.country) * SLOTS * 2 + place))
        .collect()
}

/// The world's files and pool rosters, fixed by country.
struct Sources<'a> {
    /// The world's pools.
    pools: &'a [TeamPool],
}

impl PoolSources for Sources<'_> {
    fn file(&self, number: u8) -> Option<Vec<[u8; POOL_TEAM_LEN]>> {
        Some(file_records(number))
    }

    fn roster(&self, name: &str) -> Option<Vec<[u8; POOL_TEAM_LEN]>> {
        self.pools
            .iter()
            .find(|pool| pool.roster == name)
            .map(roster_records)
    }
}

/// A pool's state of the case: its country (a pool's, or one of none), its queue, each slot's
/// identity none (its own) three times in four.
#[derive(Debug, Clone)]
struct StateCase {
    /// The pool's index, or a country of none.
    country: Result<usize, u8>,
    /// The queue.
    queue: Vec<u16>,
    /// The map.
    map: Vec<Option<u16>>,
}

/// A case: the states, the pool of the file loaded (or a country of none), whether it is its
/// second, the game, the file's records.
#[derive(Debug, Clone)]
struct Case {
    /// The states.
    states: Vec<StateCase>,
    /// The file's pool's index, or none.
    pool: Option<usize>,
    /// Whether the file is its country's second.
    second: bool,
    /// The game's type.
    game: u16,
    /// The file's records.
    records: Vec<[u8; POOL_TEAM_LEN]>,
}

fn state_case(pools: usize) -> impl Strategy<Value = StateCase> {
    let identity = prop_oneof![3 => Just(None), 1 => (0..IDENTITIES).prop_map(Some)];
    (
        prop_oneof![
            4 => (0..pools).prop_map(Ok),
            1 => Just(Err(UNPOOLED)),
        ],
        vec(0..IDENTITIES, 0..=QUEUE),
        vec(identity, SLOTS),
    )
        .prop_map(|(country, queue, map)| StateCase {
            country,
            queue,
            map,
        })
}

fn case(pools: usize) -> impl Strategy<Value = Case> {
    (
        vec(state_case(pools), 0..=STATES),
        prop_oneof![4 => (0..pools).prop_map(Some), 1 => Just(None)],
        any::<bool>(),
        prop::sample::select(GAMES.to_vec()),
        vec(any::<[u8; 8]>(), 0..=LOADED_MOST),
    )
        .prop_map(|(states, pool, second, game, records)| Case {
            states,
            pool,
            second,
            game,
            records: records
                .iter()
                .map(|seed| source_record(usize::from_le_bytes(*seed)))
                .collect(),
        })
}

/// `case`'s states, a country once (its first).
fn states(case: &Case, pools: &[TeamPool]) -> Vec<PoolState> {
    let mut states: Vec<PoolState> = Vec::new();
    for state in &case.states {
        let country = state
            .country
            .map_or_else(|none| none, |pool| pools[pool].country);
        if states.iter().any(|earlier| earlier.country == country) {
            continue;
        }
        states.push(PoolState {
            country,
            queue: state.queue.clone(),
            map: state.map.clone(),
        });
    }
    states
}

/// Our states as upstream keeps them.
fn setups(states: &[PoolState]) -> Vec<PoolSetup> {
    states
        .iter()
        .map(|state| PoolSetup {
            country: state.country,
            queue: state.queue.clone(),
            map: state
                .map
                .iter()
                .map(|identity| identity.map_or(0, |identity| identity + 1))
                .collect(),
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_loaded_file_takes_its_slots_identities_as_upstream_s(case in case(POOLS)) {
        let mut oracle = Oracle::lock();
        let tables = oracle.world_2627_season_tables();
        let pools: Vec<TeamPool> = tables
            .pools
            .iter()
            .map(|pool| TeamPool {
                country: pool.country,
                file: pool.file,
                roster: pool.roster.clone(),
                areas: pool.areas.clone(),
            })
            .collect();
        prop_assert_eq!(pools.len(), POOLS);
        let states = states(&case, &pools);
        let country = case.pool.map_or(UNPOOLED, |pool| pools[pool].country);
        let file = if case.second { SECOND_FILE } else { country };
        let sources = Sources { pools: &pools };
        let mut files: Vec<(u8, Vec<[u8; POOL_TEAM_LEN]>)> = pools
            .iter()
            .map(|pool| (pool.country, file_records(pool.country)))
            .collect();
        files.push((SECOND_FILE, file_records(SECOND_FILE)));
        let applied = oracle.apply_to_file(&ApplySetup {
            pools: setups(&states),
            files,
            rosters: pools
                .iter()
                .map(|pool| (pool.roster.clone(), roster_records(pool)))
                .collect(),
            second_files: if case.second {
                vec![(country, SECOND_FILE)]
            } else {
                Vec::new()
            },
            game: case.game,
            file,
            records: case.records.clone(),
        });
        let mut ours = TeamPools::from_states(states).expect("valid states");
        let mut records = case.records.clone();
        if case.game == GAMES[0] {
            ours.apply_to_file(&pools, file, (country, None), &mut records, &sources);
        }
        prop_assert_eq!(records, applied.records);
        prop_assert_eq!(setups(ours.states()), applied.pools);
    }
}
