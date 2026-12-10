//! `openswos_core::competition::states`' season end against upstream's src/states.c
//! `States_SeasonEnd` (over src/state_sim.c `ss_season` and src/state_pool.c `ri_season`):
//! World 2026-27's Brazilian states (its install's tables, read as `world_rules`' decoder reads
//! them), a career's states fresh or of any reachable value (each file started or not, each
//! pool's queue's length, entries and overrides, each slot's identity), one season end to three
//! in a row, each of its season's offsets, a played ranking (none, the played state's current
//! words in any order, one not of them, or any words), the career club in Brazil or not, the
//! manager's club one of the states' or not, Brazil's team pool started (of any identities) or
//! not. Without upstream's checkout the oracle is not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use openswos_core::competition::states::{
    ENTRIES, FILES, POOLS, PoolsState, QUEUE, RANKING_BYTES, SeasonEnd, StatesState,
};
use openswos_core::competition::team_pool::{PoolState, TeamPools};
use openswos_oracle::Oracle;
use openswos_oracle::season_end::PoolSetup;
use openswos_oracle::states::{SeasonEndSetup, StatePoolsSetup, StatesSetup};
use openswos_oracle::tables::{BakedStateContest, BakedStates};
use openswos_world_rules_resource::state_championships::tables;
use openswos_world_rules_resource::{
    ContestCalendar, ContestStage, State, StateContest, StateCountry, StatePool, TeamPool,
};
use proptest::collection::vec;
use proptest::prelude::*;

/// Brazil's country (and team file) number.
const BRAZIL: u8 = 46;

/// A country of no states.
const ELSEWHERE: u8 = 21;

/// World 2026-27's first year: the first season end's season word.
const FIRST_YEAR: u16 = 2026;

/// The season's league offsets the pools' seed reads.
const OFFSETS: usize = 2000;

/// The most season ends in a row.
const ENDS: usize = 3;

/// A state's clubs at most (`STATE_SIM_N`).
const CLUBS: usize = 16;

/// A team pool's slots (`TEAM_POOL_SLOTS`).
const SLOTS: usize = 512;

/// A team pool's queue at most (`TEAM_POOL_QUEUE`).
const POOL_QUEUE: usize = 64;

/// The identities a team pool's slot may take: its slots and some past its pool's 64 clubs.
const POOL_IDENTITIES: u16 = 600;

/// A state pool's club's identity in a slot's map: this past its index (`RIS`).
const POOL_CLUB: u16 = 256;

/// A queue's marker of a league club waiting (`0x8000 | its entry`).
const LEAGUE_MARK: u16 = 0x8000;

/// A file's starts: none yet, starting, run.
const STARTS: u8 = 3;

/// A slot's identity's kinds by its seed: its own (two in four), a slot's, a pool club's.
const IDENTITY_KINDS: u32 = 4;

/// A queue's entry's kinds by its seed: a pool club's, a league club's marker, a slot's.
const QUEUE_KINDS: u32 = 3;

/// An override's kinds by its seed: none (three in four), a spare's word.
const OVERRIDE_KINDS: u32 = 4;

/// The state pools' slots' identities (`RI_MAP`).
const POOL_MAP: usize = 640;

/// The states a country simulates at most (`STATE_SIM_STATES`).
const STATES: usize = 13;

/// A played ranking's clubs' byte.
const RANKING_CLUBS: usize = 2;

/// A played ranking's words' first byte.
const RANKING_WORDS: usize = 4;

/// `g_stateCup`'s none.
const NO_STATE: u8 = 0xFF;

/// A team word's ordinal past its file's byte.
const ORDINAL_SHIFT: u32 = 8;

/// A played ranking: none, the played state's current words in the order of `order`'s keys
/// (one of them replaced by `stranger` when given), or `n` words of `words` under `key`.
#[derive(Debug, Clone)]
enum Played {
    /// None.
    None,
    /// The state of index `state` (modulo the states).
    Real {
        /// The state's index, modulo the states.
        state: usize,
        /// The sort keys of its words.
        order: [u32; CLUBS],
        /// A word in place of one (its index modulo its words).
        stranger: Option<(usize, u16)>,
    },
    /// Any words.
    Any {
        /// The key, or a state's index for its own.
        key: Result<u16, usize>,
        /// The clubs, 1 to 16.
        n: u8,
        /// The words.
        words: [u16; CLUBS],
    },
}

/// One season end: the offsets, the played ranking, the career club's country (Brazil or
/// not), its global number (one of the states' slots or any), the career's played state.
#[derive(Debug, Clone)]
struct End {
    /// The season's league offsets.
    offsets: Vec<u8>,
    /// The played ranking.
    played: Played,
    /// Whether the career club is Brazil's.
    brazilian: bool,
    /// The career club's ordinal in its file.
    ordinal: u8,
    /// Its global number: a states' slot's (modulo the first file's map) or any.
    global: Result<u8, u16>,
    /// `g_stateCup`.
    played_state: u8,
}

/// A team pool's state: the queue, the map.
#[derive(Debug, Clone)]
struct TeamPoolCase {
    /// The queue.
    queue: Vec<u16>,
    /// The map.
    map: Vec<Option<u16>>,
}

/// The career's states before the first end: fresh, or of the seeds (each reduced to a
/// reachable value).
#[derive(Debug, Clone)]
struct Start {
    /// Each file's start, modulo 3.
    started: [u8; FILES],
    /// Each pool's queue's length, modulo its clubs + 1.
    queued: [u8; POOLS],
    /// The queues' entries' seeds.
    queues: Vec<u32>,
    /// The overrides' seeds.
    overrides: Vec<u32>,
    /// The identities' seeds.
    identities: Vec<u32>,
    /// The champions.
    champions: [u16; STATES],
    /// The season ends so far.
    seasons: u16,
}

/// A case: the start (none fresh), Brazil's team pool (none not started), the ends.
#[derive(Debug, Clone)]
struct Case {
    /// The start.
    start: Option<Start>,
    /// Brazil's team pool.
    team_pool: Option<TeamPoolCase>,
    /// The ends.
    ends: Vec<End>,
}

fn played() -> impl Strategy<Value = Played> {
    prop_oneof![
        1 => Just(Played::None),
        3 => (any::<usize>(), any::<[u32; CLUBS]>(), prop::option::weighted(0.25, any::<(usize, u16)>()))
            .prop_map(|(state, order, stranger)| Played::Real { state, order, stranger }),
        1 => (
            prop_oneof![1 => any::<u16>().prop_map(Ok), 3 => any::<usize>().prop_map(Err)],
            1..=u8::try_from(CLUBS).expect("16 clubs"),
            any::<[u16; CLUBS]>(),
        )
            .prop_map(|(key, n, words)| Played::Any { key, n, words }),
    ]
}

fn end() -> impl Strategy<Value = End> {
    (
        vec(any::<u8>(), OFFSETS),
        played(),
        prop::bool::weighted(0.8),
        any::<u8>(),
        prop_oneof![3 => any::<u8>().prop_map(Ok), 1 => any::<u16>().prop_map(Err)],
        prop_oneof![1 => Just(NO_STATE), 1 => any::<u8>()],
    )
        .prop_map(
            |(offsets, played, brazilian, ordinal, global, played_state)| End {
                offsets,
                played,
                brazilian,
                ordinal,
                global,
                played_state,
            },
        )
}

fn start() -> impl Strategy<Value = Start> {
    (
        any::<[u8; FILES]>(),
        any::<[u8; POOLS]>(),
        vec(any::<u32>(), QUEUE),
        vec(any::<u32>(), POOLS * ENTRIES),
        vec(any::<u32>(), POOL_MAP),
        any::<[u16; STATES]>(),
        any::<u16>(),
    )
        .prop_map(
            |(started, queued, queues, overrides, identities, champions, seasons)| Start {
                started,
                queued,
                queues,
                overrides,
                identities,
                champions,
                seasons,
            },
        )
}

fn team_pool() -> impl Strategy<Value = TeamPoolCase> {
    let identity = prop_oneof![3 => Just(None), 1 => (0..POOL_IDENTITIES).prop_map(Some)];
    (
        vec(0..POOL_IDENTITIES, 0..=POOL_QUEUE),
        vec(identity, SLOTS),
    )
        .prop_map(|(queue, map)| TeamPoolCase { queue, map })
}

fn case() -> impl Strategy<Value = Case> {
    (
        prop::option::weighted(0.6, start()),
        prop::option::weighted(0.5, team_pool()),
        vec(end(), 1..=ENDS),
    )
        .prop_map(|(start, team_pool, ends)| Case {
            start,
            team_pool,
            ends,
        })
}

/// A baked country's state championships, as the extractor reads them.
fn country(baked: &BakedStates) -> StateCountry {
    let simulations = tables::simulations(&baked.sim).expect("World 2026-27's table");
    StateCountry {
        country: baked.country,
        states_file: baked.states_file,
        first_state: baked.first_state,
        states: simulations
            .into_iter()
            .zip(&baked.contests)
            .map(|(state, contest)| State {
                key: state.key,
                contest: contest_of(contest),
                simulation: state.simulation,
            })
            .collect(),
        pool_files: tables::pool_files(&baked.pools, baked.world).expect("World 2026-27's pools"),
    }
}

/// A baked contest, as the extractor reads it.
fn contest_of(baked: &BakedStateContest) -> StateContest {
    StateContest {
        names: baked.names.clone(),
        begin_month: baked.begin_month,
        end_month: baked.end_month,
        win_points: baked.win_points,
        meetings: baked.meetings,
        stages: baked
            .stage
            .iter()
            .zip(baked.stage_bytes)
            .take(usize::from(baked.stages))
            .map(|(&[groups, clubs, qualifiers], round)| ContestStage {
                groups,
                clubs,
                qualifiers,
                round,
            })
            .collect(),
        teams: baked.teams.clone(),
        calendar: baked.cal.as_ref().map(|matches| ContestCalendar {
            days: baked.cal_days,
            matches: matches.clone(),
        }),
        draws: tables::draws(&baked.draw, baked.draws).expect("World 2026-27's draws"),
    }
}

/// `seed` below `n` (0 for 0).
fn below(seed: u32, n: usize) -> usize {
    usize::try_from(seed)
        .expect("a u32")
        .checked_rem(n)
        .unwrap_or_default()
}

/// `seed` below `n`, as a word.
fn word_below(seed: u32, n: usize) -> u16 {
    u16::try_from(below(seed, n)).expect("below a word")
}

/// The career's states of `start` over `states`' pools, each value one a season end leaves.
fn started(start: &Start, states: &StateCountry) -> StatesState {
    let mut pools = PoolsState::default();
    for (file, &seed) in pools.started.iter_mut().zip(&start.started) {
        *file = seed % STARTS;
    }
    let (mut queue_at, mut pool_at) = (0, 0);
    for file in &states.pool_files {
        let map_len = usize::from(file.map_len);
        let most_clubs = file
            .pools
            .iter()
            .map(|pool| match pool {
                StatePool::League { .. } => 0,
                StatePool::State { clubs, .. } => clubs.len(),
            })
            .max()
            .unwrap_or_default();
        for at in 0..map_len {
            let place = usize::from(file.map_at) + at;
            let seed = start.identities[place];
            let pick = seed / IDENTITY_KINDS;
            pools.identities[place] = match seed % IDENTITY_KINDS {
                0 | 1 => 0,
                2 => word_below(pick, map_len) + 1,
                _ => POOL_CLUB + word_below(pick, most_clubs) + 1,
            };
        }
        for pool in &file.pools {
            match pool {
                StatePool::League { queue } => queue_at += usize::from(*queue),
                StatePool::State { clubs, .. } => {
                    let n = clubs.len();
                    if pool_at < POOLS && queue_at + n <= QUEUE {
                        pools.queued[pool_at] =
                            u8::try_from(below(u32::from(start.queued[pool_at]), n + 1))
                                .expect("a pool's clubs");
                        for at in 0..n {
                            let seed = start.queues[queue_at + at];
                            let pick = seed / QUEUE_KINDS;
                            pools.queues[queue_at + at] = match seed % QUEUE_KINDS {
                                0 => POOL_CLUB + word_below(pick, n),
                                1 => LEAGUE_MARK | word_below(pick, ENTRIES),
                                _ => word_below(pick, map_len),
                            };
                        }
                        for (entry, over) in pools.overrides[pool_at].iter_mut().enumerate() {
                            let seed = start.overrides[pool_at * ENTRIES + entry];
                            let pick = seed / OVERRIDE_KINDS;
                            *over = if seed % OVERRIDE_KINDS < OVERRIDE_KINDS - 1
                                || file.spares.is_empty()
                            {
                                0
                            } else {
                                let spare = file.spares[below(pick, file.spares.len())];
                                u16::from(file.file) | u16::from(spare) << ORDINAL_SHIFT
                            };
                        }
                    }
                    queue_at += n;
                }
            }
            pool_at += 1;
        }
    }
    StatesState {
        pools,
        champions: start.champions,
        seasons: start.seasons,
        played: None,
        played_ranking: [0; RANKING_BYTES],
    }
}

/// The played ranking of `played` over `states` and the career's overrides.
fn played_ranking(
    played: &Played,
    states: &StateCountry,
    overrides: &[[u16; ENTRIES]; POOLS],
) -> [u8; RANKING_BYTES] {
    let mut ranking = [0; RANKING_BYTES];
    let (key, words): (u16, Vec<u16>) = match played {
        Played::None => return ranking,
        Played::Real {
            state,
            order,
            stranger,
        } => {
            let index = state % states.states.len();
            let state = &states.states[index];
            let mut words: Vec<u16> = state
                .simulation
                .clubs
                .iter()
                .zip(&overrides[index])
                .map(|(club, &over)| if over != 0 { over } else { club.word })
                .collect();
            let mut keyed: Vec<(u32, u16)> = order.iter().copied().zip(words).collect();
            keyed.sort_by_key(|&(key, _)| key);
            words = keyed.into_iter().map(|(_, word)| word).collect();
            if let Some((at, word)) = stranger {
                let len = words.len();
                words[at % len] = *word;
            }
            (state.key, words)
        }
        Played::Any { key, n, words } => (
            key.unwrap_or_else(|index| states.states[index % states.states.len()].key),
            words[..usize::from(*n)].to_vec(),
        ),
    };
    ranking[..RANKING_CLUBS].copy_from_slice(&key.to_le_bytes());
    ranking[RANKING_CLUBS] = u8::try_from(words.len()).expect("16 clubs");
    for (place, word) in ranking[RANKING_WORDS..]
        .as_chunks_mut::<{ size_of::<u16>() }>()
        .0
        .iter_mut()
        .zip(words)
    {
        place.copy_from_slice(&word.to_le_bytes());
    }
    ranking
}

/// Our states as upstream keeps them.
fn setup(states: &StatesState) -> StatesSetup {
    let pools = &states.pools;
    StatesSetup {
        pools: StatePoolsSetup {
            started: pools.started,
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
                .map(|identity| identity.map_or(0, |identity| identity + 1))
                .collect(),
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_season_end_simulates_and_swaps_the_states_as_upstream_s(case in case()) {
        let mut oracle = Oracle::lock();
        let baked = oracle.world_2627_states();
        let brazil = baked.iter().find(|states| states.country == BRAZIL).expect("Brazil's states");
        let states = country(brazil);
        let team_pools: Vec<TeamPool> = oracle
            .world_2627_season_tables()
            .pools
            .iter()
            .map(|pool| TeamPool {
                country: pool.country,
                file: pool.file,
                roster: pool.roster.clone(),
                areas: pool.areas.clone(),
            })
            .collect();
        let base = oracle.team_file_base(BRAZIL);
        let mut ours = case
            .start
            .as_ref()
            .map_or_else(StatesState::default, |start| started(start, &states));
        let mut pools = TeamPools::from_states(
            case.team_pool
                .iter()
                .map(|pool| PoolState {
                    country: BRAZIL,
                    queue: pool.queue.clone(),
                    map: pool.map.clone(),
                })
                .collect(),
        )
        .expect("valid states");
        let map_len = states.pool_files.first().map_or(1, |file| usize::from(file.map_len));
        for end in &case.ends {
            ours.played = (end.played_state != NO_STATE).then_some(end.played_state);
            ours.played_ranking = played_ranking(&end.played, &states, &ours.pools.overrides);
            let file = if end.brazilian { BRAZIL } else { ELSEWHERE };
            let global = end.global.map_or_else(
                |any| any,
                |slot| base + u16::from(states.first_state) + word_below(u32::from(slot), map_len),
            );
            let ended = oracle.states_season_end(&SeasonEndSetup {
                states: setup(&ours),
                team_pools: pool_setups(&pools),
                offsets: end.offsets.clone(),
                career_team: u16::from(file) << ORDINAL_SHIFT | u16::from(end.ordinal),
                career_global: global,
                country: BRAZIL,
            });
            let _ = ours.season_end(
                &mut pools,
                &SeasonEnd {
                    states: &states,
                    team_pools: &team_pools,
                    base,
                    first_year: FIRST_YEAR,
                    career_country: file,
                    career_global: global,
                    offsets: &end.offsets,
                },
            );
            prop_assert_eq!(setup(&ours), ended.states);
            prop_assert_eq!(pool_setups(&pools), ended.team_pools);
        }
    }
}
