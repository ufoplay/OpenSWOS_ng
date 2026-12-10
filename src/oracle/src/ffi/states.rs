//! src/states.c's season end (`upstream_States_SeasonEnd`) under the states a test writes,
//! World 2026-27's tables answering (`World_States`, `World_TeamPools`).

use super::bindings::diy_competition_c as diy;
use super::bindings::state_pool_c as pools;
use super::bindings::states_c;
use super::bindings::team_pool_c as pool;
use super::{stubs, tables};
use crate::season_end::PoolSetup;
use crate::states::{SeasonEndSetup, SeasonEnded, StatePoolsSetup, StatesSetup};
use crate::tables::BakedStates;

unsafe extern "C" {
    /// The address of `s_rank` (`uint8_t[]`).
    #[link_name = "oracle_static_states_s_rank"]
    fn rankings() -> *mut u8;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_states_s_rank"]
    fn rankings_size() -> usize;
}

/// See [`crate::Oracle::world_2627_states`].
pub(crate) fn world_2627_states() -> Vec<BakedStates> {
    // SAFETY: a plain read and write of a global the lock's holder owns, put back after.
    let world = unsafe { stubs::WORLD };
    // SAFETY: as above.
    unsafe { stubs::WORLD = stubs::WORLD_2627 };
    let states = tables::states();
    // SAFETY: the world it had put back.
    unsafe { stubs::WORLD = world };
    states
}

/// See [`crate::Oracle::states_season_end`].
pub(crate) fn season_end(setup: &SeasonEndSetup) -> SeasonEnded {
    // SAFETY: plain writes to globals the lock's holder owns, then the function over them: the
    // offsets fit their table, the pools' states theirs.
    unsafe {
        write_states(&setup.states);
        let offsets = (&raw mut stubs::_diyLeagueSeasonStateTable)
            .as_mut()
            .expect("a global");
        offsets.fill(0);
        for (offset, &byte) in offsets.iter_mut().zip(&setup.offsets) {
            *offset = byte;
        }
        stubs::set_second_files(&[]);
        stubs::_selTeamNumber = setup.career_team;
        stubs::_isNationalSelector = 0;
        diy::_careerTeam.team.globalTeamNumber =
            i16::from_le_bytes(setup.career_global.to_le_bytes());
        pool::TeamPool_Reset();
        let states = (&raw mut pool::g_teamPool).as_mut().expect("a global");
        for (state, set) in states.iter_mut().zip(&setup.team_pools) {
            state.init = 1;
            state.country = set.country;
            state.queued = u8::try_from(set.queue.len()).expect("a queue");
            state.queue[..set.queue.len()].copy_from_slice(&set.queue);
            state.map.copy_from_slice(&set.map);
        }
        stubs::WORLD_2627_TABLES = true;
        states_c::upstream_States_SeasonEnd(setup.country);
        stubs::WORLD_2627_TABLES = false;
        let team_pools = (&raw const pool::g_teamPool)
            .as_ref()
            .expect("a global")
            .iter()
            .filter(|state| state.init != 0)
            .map(|state| PoolSetup {
                country: state.country,
                queue: state.queue[..usize::from(state.queued)].to_vec(),
                map: state.map.to_vec(),
            })
            .collect();
        SeasonEnded {
            states: read_states(),
            team_pools,
            rankings: std::slice::from_raw_parts(rankings(), rankings_size()).to_vec(),
        }
    }
}

/// Upstream's states set to `states`.
///
/// # Safety
///
/// The lock's holder owns the globals.
unsafe fn write_states(states: &StatesSetup) {
    // SAFETY: the caller's.
    unsafe {
        let state = (&raw mut pools::upstream_RI_STATE)
            .as_mut()
            .expect("a global");
        state.init = states.pools.started;
        state.qn = states.pools.queued;
        state.q = states.pools.queues;
        state.ovr = states.pools.overrides;
        state.maps = states.pools.identities;
        states_c::upstream_g_stateChampions = states.champions;
        states_c::upstream_g_stateSeasons = states.seasons;
        states_c::upstream_g_stateCup = states.played;
        states_c::upstream_g_stateRank0 = states.played_ranking;
    }
}

/// Upstream's states.
///
/// # Safety
///
/// The lock's holder owns the globals.
unsafe fn read_states() -> StatesSetup {
    // SAFETY: the caller's.
    unsafe {
        let state = (&raw const pools::upstream_RI_STATE)
            .as_ref()
            .expect("a global");
        StatesSetup {
            pools: StatePoolsSetup {
                started: state.init,
                queued: state.qn,
                queues: state.q,
                overrides: state.ovr,
                identities: state.maps,
            },
            champions: states_c::upstream_g_stateChampions,
            seasons: states_c::upstream_g_stateSeasons,
            played: states_c::upstream_g_stateCup,
            played_ranking: states_c::upstream_g_stateRank0,
        }
    }
}
