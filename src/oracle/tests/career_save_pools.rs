//! The career save's pools' sections (M8 #6k3a; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `team_pools`, `state_pools`): ours' writer
//! against upstream's over the same pools, ours' loader against upstream's of the same sections
//! in upstream's save.
#![cfg(not(oracle_unavailable))]

use openswos_career_save_resource::{CareerSaveFormat, StatePools, TeamPool};
use openswos_common::{Exporter, Importer};
use openswos_core::career::save::pools::{
    load_state_pools, load_team_pools, state_pools, team_pools,
};
use openswos_core::competition::states::{
    ENTRIES, FILES, POOLS, PoolsState, QUEUE, RANKING_BYTES, StatesState,
};
use openswos_core::competition::team_pool::{
    POOL_COUNTRIES, POOL_QUEUE, POOL_SLOTS, PoolState, TeamPools,
};
use openswos_oracle::Oracle;
use openswos_oracle::pools_save::PoolsParts;
use openswos_oracle::season_end::PoolSetup;
use openswos_oracle::states::{StatePoolsSetup, StatesSetup};
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::subsequence;

/// The cases each property runs: each a whole save written or loaded.
const CASES: u32 = 64;

/// A world's states (`g_stateChampions[13]`).
const STATES: usize = 13;

/// The state pools' identities (`STATE_POOL_MAP`).
const POOL_MAP: usize = 640;

/// No state played (`g_stateCup`'s none).
const NO_STATE: u8 = 0xFF;

// --- Ours as upstream's -------------------------------------------------------------------

/// Our team pools as upstream keeps them.
fn pool_setups(pools: &TeamPools) -> Vec<PoolSetup> {
    pools
        .states()
        .iter()
        .map(|state| PoolSetup {
            country: state.country,
            queue: state.queue.clone(),
            map: state
                .map
                .iter()
                .map(|identity| identity.map_or(0, |identity| identity.wrapping_add(1)))
                .collect(),
        })
        .collect()
}

/// Our states as upstream keeps them.
fn states_setup(states: &StatesState) -> StatesSetup {
    let pools = &states.pools;
    StatesSetup {
        pools: StatePoolsSetup {
            started: pools.started.map(u8::from),
            queued: pools.queued,
            queues: pools.queues,
            overrides: pools.overrides,
            identities: pools.identities,
        },
        champions: states.champions,
        seasons: states.seasons,
        played: states.played.unwrap_or(NO_STATE),
        played_ranking: states.played_ranking,
    }
}

/// Our pools as upstream's.
fn setup(pools: &TeamPools, states: &StatesState) -> PoolsParts {
    PoolsParts {
        team_pools: pool_setups(pools),
        states: states_setup(states),
    }
}

// --- Our pools ----------------------------------------------------------------------------

/// Distinct countries, at most `count`.
fn countries(count: usize) -> impl Strategy<Value = Vec<u8>> {
    subsequence((0..=u8::MAX).collect::<Vec<_>>(), 0..=count).prop_shuffle()
}

/// A pooled country's state: its map's identities now and then, the rest its slots' own.
fn pool_state(country: u8) -> impl Strategy<Value = PoolState> {
    (
        vec(any::<u16>(), 0..=POOL_QUEUE),
        vec(
            proptest::option::weighted(0.2, any::<u16>()),
            0..=POOL_SLOTS,
        ),
    )
        .prop_map(move |(queue, held)| {
            let mut map = vec![None; POOL_SLOTS];
            map[..held.len()].copy_from_slice(&held);
            PoolState {
                country,
                queue,
                map,
            }
        })
}

/// The team pools: anything of distinct countries.
fn our_pools() -> impl Strategy<Value = TeamPools> {
    countries(POOL_COUNTRIES)
        .prop_flat_map(|countries| countries.into_iter().map(pool_state).collect::<Vec<_>>())
        .prop_map(|states| TeamPools::from_states(states).expect("valid states"))
}

/// `N` values of `value`, as an array.
fn array<T: std::fmt::Debug, const N: usize>(
    value: impl Strategy<Value = T>,
) -> impl Strategy<Value = [T; N]> {
    vec(value, N).prop_map(|values| values.try_into().expect("its length"))
}

/// The states: anything, their first file's pools not started and no state played now and then.
fn our_states() -> impl Strategy<Value = StatesState> {
    (
        (
            array::<u8, FILES>(any::<u8>()),
            any::<bool>(),
            array::<u8, POOLS>(any::<u8>()),
            array::<u16, QUEUE>(any::<u16>()),
            array::<[u16; ENTRIES], POOLS>(any::<[u16; ENTRIES]>()),
            array::<u16, POOL_MAP>(any::<u16>()),
        ),
        array::<u16, STATES>(any::<u16>()),
        any::<u16>(),
        proptest::option::of(0..NO_STATE),
        array::<u8, RANKING_BYTES>(any::<u8>()),
    )
        .prop_map(
            |(
                (mut started, unstarted, queued, queues, overrides, identities),
                champions,
                seasons,
                played,
                played_ranking,
            )| {
                if unstarted {
                    started[0] = 0;
                }
                StatesState {
                    pools: PoolsState {
                        started: started.map(Into::into),
                        queued,
                        queues,
                        overrides,
                        identities,
                    },
                    champions,
                    seasons,
                    played,
                    played_ranking,
                    ..StatesState::default()
                }
            },
        )
}

// --- The sections ---------------------------------------------------------------------------

/// A pool's section: either scheme, its lists past their storage now and then.
fn pool_section(country: u8) -> impl Strategy<Value = TeamPool> {
    (
        proptest::option::of(0..=3u8),
        vec(any::<u16>(), 0..=POOL_QUEUE + 4),
        vec(any::<u16>(), 0..=POOL_SLOTS + 4),
    )
        .prop_map(move |(ids, queue, map)| TeamPool {
            country,
            ids,
            queue,
            map,
        })
}

/// The team pools' section: distinct countries, past the storage's now and then.
fn pools_section() -> impl Strategy<Value = Vec<TeamPool>> {
    countries(POOL_COUNTRIES + 1)
        .prop_flat_map(|countries| countries.into_iter().map(pool_section).collect::<Vec<_>>())
}

/// The state pools' section: its lists of any length.
fn states_section() -> impl Strategy<Value = StatePools> {
    (
        (
            vec(any::<u8>(), 0..=FILES + 2),
            vec(any::<u8>(), 0..=POOLS + 2),
            vec(any::<u16>(), 0..=QUEUE + 4),
            vec(any::<[u16; ENTRIES]>(), 0..=POOLS + 2),
            vec(any::<u16>(), 0..=POOL_MAP + 4),
        ),
        vec(any::<u16>(), 0..=STATES + 2),
        any::<u16>(),
        prop_oneof![Just(NO_STATE), any::<u8>()],
        vec(any::<u8>(), 0..=RANKING_BYTES + 2),
    )
        .prop_map(
            |(
                (started, queued, queues, overrides, identities),
                champions,
                seasons,
                played_state,
                played_ranking,
            )| StatePools {
                seasons,
                started,
                queued,
                queues,
                overrides,
                identities,
                champions,
                played_state,
                played_ranking,
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES))]

    #[test]
    fn ours_saves_the_pools_as_upstream(pools in our_pools(), states in our_states()) {
        let mut oracle = Oracle::lock();
        let bytes = oracle
            .write_pools_save(&setup(&pools, &states))
            .expect("written");
        let save = CareerSaveFormat::import(&bytes).expect("a career save");
        prop_assert_eq!(
            (save.team_pools, save.state_pools),
            (team_pools(&pools), state_pools(&states))
        );
    }

    #[test]
    fn ours_loads_the_pools_as_upstream(
        pools in proptest::option::of(pools_section()),
        states in proptest::option::of(states_section()),
    ) {
        let mut oracle = Oracle::lock();
        let written = oracle.write_career_save().expect("written");
        let mut save = CareerSaveFormat::import(&written).expect("a career save");
        save.team_pools = pools.clone();
        save.state_pools = states.clone();
        let bytes = CareerSaveFormat::export(&save).expect("written back");
        let (result, theirs) = oracle.load_pools_save(&bytes).expect("loaded");
        prop_assert_eq!(result, 0, "upstream's load");
        let ours = setup(
            &load_team_pools(pools.as_deref()).expect("distinct countries"),
            &load_state_pools(states.as_ref()),
        );
        prop_assert_eq!(theirs, ours);
    }
}
