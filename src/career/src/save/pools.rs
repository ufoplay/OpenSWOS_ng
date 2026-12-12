//! A career save's pools' sections (docs/PLAN.md M8 #6k3a; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`'s and `SaveJson_LoadCareer`'s `team_pools`, `state_pools`): the
//! world's team pools (each pooled country's slots' identities and its queue below the league)
//! and its state championships' pools and results, to and from the save's model. Each is loaded
//! over its reset state (upstream's `TeamPool_Reset`, `States_Reset`), its lists as far as they
//! reach within their storage.

use openswos_career_save_resource::{StatePools, TeamPool};

use super::LoadError;
use openswos_competition::states::StatesState;
use openswos_competition::team_pool::{
    POOL_COUNTRIES, POOL_QUEUE, POOL_SLOTS, PoolState, TeamPools,
};

/// The identities' scheme the writer writes (`"ids"`): a pool club's identity [`POOL_SLOTS`] +
/// its index.
const IDS: u8 = 2;

/// A team file's slots: a pool's map keeps them whatever their identities (upstream's trailing
/// zeros dropped down to `256`). Before the scheme [`IDS`], a map's slots were one file's.
const FILE_SLOTS: usize = POOL_SLOTS / 2;

/// A pool club's identity before the scheme [`IDS`]: `256` + its index.
const OLD_POOL_BASE: u16 = 256;

/// No state the career club plays (`g_stateCup`'s `0xFF`).
const NOT_PLAYED: u8 = 0xFF;

/// The world's team pools `pools` as the save's `team_pools`, none without a pooled country: each
/// state's map of its identities + 1 (0 a slot's own) without its trailing zeros past the first
/// file's slots.
#[must_use]
pub fn team_pools(pools: &TeamPools) -> Option<Vec<TeamPool>> {
    let states = pools.states();
    (!states.is_empty()).then(|| states.iter().map(team_pool).collect())
}

/// A pooled country's state as the save's.
fn team_pool(state: &PoolState) -> TeamPool {
    // Faithful to the original: an identity + 1 a word (`uint16_t`).
    let mut map: Vec<u16> = state
        .map
        .iter()
        .map(|identity| identity.map_or(0, |identity| identity.wrapping_add(1)))
        .collect();
    while map.len() > FILE_SLOTS && map.last() == Some(&0) {
        map.pop();
    }
    TeamPool {
        country: state.country,
        ids: Some(IDS),
        queue: state.queue.clone(),
        map,
    }
}

/// The world's team pools of the save's `team_pools` (none: none pooled yet): the first
/// [`POOL_COUNTRIES`] states, each queue's first [`POOL_QUEUE`] clubs and map's first
/// [`POOL_SLOTS`] slots (the rest a slot's own), a save before the scheme `IDS`'s pool clubs
/// renumbered.
///
/// # Errors
///
/// [`LoadError::PoolTwice`] for a country's state saved twice.
pub fn load_team_pools(saved: Option<&[TeamPool]>) -> Result<TeamPools, LoadError> {
    let states = saved
        .unwrap_or_default()
        .iter()
        .take(POOL_COUNTRIES)
        .map(load_team_pool)
        .collect();
    // (each state's queue and map within their storage: only a country twice is refused)
    TeamPools::from_states(states).ok_or(LoadError::PoolTwice)
}

/// A pooled country's state of the save's (upstream `load_team_pool`).
fn load_team_pool(saved: &TeamPool) -> PoolState {
    let mut queue: Vec<u16> = saved.queue.iter().copied().take(POOL_QUEUE).collect();
    let mut map = vec![0; POOL_SLOTS];
    for (slot, &held) in map.iter_mut().zip(&saved.map) {
        *slot = held;
    }
    if saved.ids.is_none_or(|ids| ids < IDS) {
        // Faithful to the original: the renumbering a word's (`uint16_t`), a map's beyond the
        // first file's slots left as read.
        let shift = u16::try_from(POOL_SLOTS).expect("512") - OLD_POOL_BASE;
        for identity in queue
            .iter_mut()
            .filter(|identity| **identity >= OLD_POOL_BASE)
        {
            *identity = identity.wrapping_add(shift);
        }
        for identity in map[..FILE_SLOTS]
            .iter_mut()
            .filter(|identity| **identity > OLD_POOL_BASE)
        {
            *identity = identity.wrapping_add(shift);
        }
    }
    PoolState {
        country: saved.country,
        queue,
        map: map
            .into_iter()
            .map(|identity| identity.checked_sub(1))
            .collect(),
    }
}

/// The world's state championships `states` as the save's `state_pools`; none while the first
/// file's pools have not started and the career club plays no state.
#[must_use]
pub fn state_pools(states: &StatesState) -> Option<StatePools> {
    let pools = &states.pools;
    (pools.started[0] != 0 || states.played.is_some()).then(|| StatePools {
        seasons: states.seasons,
        started: pools.started.to_vec(),
        queued: pools.queued.to_vec(),
        queues: pools.queues.to_vec(),
        overrides: pools.overrides.to_vec(),
        identities: pools.identities.to_vec(),
        champions: states.champions.to_vec(),
        played_state: states.played.unwrap_or(NOT_PLAYED),
        played_ranking: states.played_ranking.to_vec(),
    })
}

/// The world's state championships of the save's `state_pools` (none: none started), each list
/// as far as it reaches within its storage (the rest zero); a played state of `0xFF` none.
#[must_use]
pub fn load_state_pools(saved: Option<&StatePools>) -> StatesState {
    let mut states = StatesState::default();
    let Some(saved) = saved else {
        return states;
    };
    let pools = &mut states.pools;
    prefix(&mut pools.started, &saved.started);
    prefix(&mut pools.queued, &saved.queued);
    prefix(&mut pools.queues, &saved.queues);
    prefix(&mut pools.overrides, &saved.overrides);
    prefix(&mut pools.identities, &saved.identities);
    prefix(&mut states.champions, &saved.champions);
    prefix(&mut states.played_ranking, &saved.played_ranking);
    states.seasons = saved.seasons;
    states.played = (saved.played_state != NOT_PLAYED).then_some(saved.played_state);
    states
}

/// `storage` from `saved`, as far as either reaches.
fn prefix<T: Copy>(storage: &mut [T], saved: &[T]) {
    for (value, &held) in storage.iter_mut().zip(saved) {
        *value = held;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_competition::states::{FILES, POOLS, RANKING_BYTES};
    use openswos_competition::states::{POOL_MAP, STATES};

    /// A pooled country.
    const COUNTRY: u8 = 20;

    /// A state of `country` whose first slot holds the pool's second club and whose
    /// 300th the country's 7th slot, `queue` queued.
    fn state(country: u8, queue: Vec<u16>) -> PoolState {
        let mut map = vec![None; POOL_SLOTS];
        map[0] = Some(513);
        map[299] = Some(6);
        PoolState {
            country,
            queue,
            map,
        }
    }

    #[test]
    fn the_team_pools_round_trip_their_maps_trimmed_past_a_file() {
        let pools = TeamPools::from_states(vec![state(COUNTRY, vec![512, 3])]).expect("valid");
        let saved = team_pools(&pools).expect("a pooled country");
        assert_eq!(saved[0].ids, Some(2));
        assert_eq!(saved[0].map.len(), 300);
        assert_eq!(saved[0].map[0], 514);
        assert_eq!(saved[0].map[299], 7);
        assert_eq!(load_team_pools(Some(&saved)).ok(), Some(pools));
        let first = TeamPools::from_states(vec![PoolState {
            country: COUNTRY,
            queue: Vec::new(),
            map: vec![None; POOL_SLOTS],
        }])
        .expect("valid");
        let saved = team_pools(&first).expect("a pooled country");
        assert_eq!(saved[0].map.len(), FILE_SLOTS);
        assert_eq!(team_pools(&TeamPools::new()), None);
        assert_eq!(load_team_pools(None).ok(), Some(TeamPools::new()));
    }

    #[test]
    fn an_older_saves_pool_clubs_are_renumbered() {
        let mut map = vec![0; FILE_SLOTS + 1];
        map[0] = 258;
        map[1] = 256;
        map[FILE_SLOTS] = 300;
        let saved = TeamPool {
            country: COUNTRY,
            ids: None,
            queue: vec![256, 255, 0xFFFF],
            map,
        };
        let pools = load_team_pools(Some(&[saved])).expect("loads");
        let state = &pools.states()[0];
        assert_eq!(state.queue, vec![512, 255, 255]);
        assert_eq!(state.map[0], Some(513));
        assert_eq!(state.map[1], Some(255));
        assert_eq!(state.map[FILE_SLOTS], Some(299));
    }

    #[test]
    fn the_team_pools_keep_what_their_storage_holds() {
        let saved: Vec<TeamPool> = (0..=POOL_COUNTRIES)
            .map(|country| TeamPool {
                country: u8::try_from(country).expect("a country"),
                ids: Some(IDS),
                queue: vec![1; POOL_QUEUE + 1],
                map: vec![1; POOL_SLOTS + 1],
            })
            .collect();
        let pools = load_team_pools(Some(&saved)).expect("loads");
        assert_eq!(pools.states().len(), POOL_COUNTRIES);
        assert_eq!(pools.states()[0].queue.len(), POOL_QUEUE);
        assert_eq!(pools.states()[0].map, vec![Some(0); POOL_SLOTS]);
        let twice = [saved[0].clone(), saved[0].clone()];
        assert!(matches!(
            load_team_pools(Some(&twice)),
            Err(LoadError::PoolTwice)
        ));
    }

    #[test]
    fn the_state_pools_are_saved_once_started_or_played() {
        let mut states = StatesState::default();
        assert_eq!(state_pools(&states), None);
        states.played = Some(3);
        assert_eq!(
            state_pools(&states).map(|saved| saved.played_state),
            Some(3)
        );
        states.played = None;
        states.pools.started[0] = 1;
        states.pools.overrides[1][2] = 9;
        states.champions[12] = 77;
        states.seasons = 4;
        states.played_ranking[2] = 5;
        let saved = state_pools(&states).expect("started");
        assert_eq!(saved.played_state, NOT_PLAYED);
        assert_eq!(load_state_pools(Some(&saved)), states);
        assert_eq!(load_state_pools(None), StatesState::default());
    }

    #[test]
    fn the_state_pools_keep_what_their_storage_holds() {
        let saved = StatePools {
            seasons: 1,
            started: vec![2; FILES + 1],
            queued: vec![3],
            queues: Vec::new(),
            overrides: vec![[4; 16]; POOLS + 1],
            identities: vec![5; POOL_MAP + 1],
            champions: vec![6; STATES + 1],
            played_state: 0,
            played_ranking: vec![7; RANKING_BYTES + 1],
        };
        let states = load_state_pools(Some(&saved));
        assert_eq!(states.pools.started, [2; FILES]);
        assert_eq!(states.pools.queued[..2], [3, 0]);
        assert_eq!(states.pools.overrides[POOLS - 1], [4; 16]);
        assert_eq!(states.champions, [6; STATES]);
        assert_eq!(states.played, Some(0));
        assert_eq!(states.played_ranking, [7; RANKING_BYTES]);
    }
}
