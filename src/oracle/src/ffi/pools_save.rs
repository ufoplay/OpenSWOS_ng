//! src/save_format_json.c's pools' sections (M8 #6k3a: `team_pools`, `state_pools`): upstream's
//! career save writer over the oracle's career globals with the pools a test writes
//! (src/team_pool.c's `g_teamPool`; the oracle's `RI_STATE`, `g_stateSeasons`,
//! `g_stateChampions`, `g_stateCup` and `g_stateRank0`), and its loader's pools read back; the
//! pools reset before and after (the loader's `TeamPool_Reset`; its `States_Reset`, stubbed,
//! leaves them as they are).

use super::bindings::state_pool_c as state_pool;
use super::bindings::states_c;
use super::{save, states, team_pool};
use crate::pools_save::PoolsParts;

/// The pools reset, upstream's own copies of the states' too.
fn clear() {
    // SAFETY: plain writes of globals the lock's holder owns; integers-only records, all 0 a
    // valid value of each.
    unsafe {
        team_pool::write_pools(&[]);
        for pools in [
            &raw mut save::RI_STATE,
            &raw mut state_pool::upstream_RI_STATE,
        ] {
            pools.write(std::mem::zeroed());
        }
        save::g_stateSeasons = 0;
        save::g_stateChampions = [0; _];
        save::g_stateCup = save::NO_STATE;
        save::g_stateRank0 = [0; _];
        states_c::upstream_g_stateSeasons = 0;
        states_c::upstream_g_stateChampions = [0; _];
        states_c::upstream_g_stateCup = save::NO_STATE;
        states_c::upstream_g_stateRank0 = [0; _];
    }
}

/// `parts` written: the team pools', the states' through their writer into upstream's own copies,
/// then into the save's.
fn set(parts: &PoolsParts) {
    // SAFETY: plain writes and copies of globals the lock's holder owns.
    unsafe {
        team_pool::write_pools(&parts.team_pools);
        states::write_states(&parts.states);
        save::RI_STATE = state_pool::upstream_RI_STATE;
        save::g_stateSeasons = states_c::upstream_g_stateSeasons;
        save::g_stateChampions = states_c::upstream_g_stateChampions;
        save::g_stateCup = states_c::upstream_g_stateCup;
        save::g_stateRank0 = states_c::upstream_g_stateRank0;
    }
}

/// The pools now: the states' save's copies through upstream's own into their reader.
fn read() -> PoolsParts {
    // SAFETY: plain copies and reads of globals the lock's holder owns.
    unsafe {
        state_pool::upstream_RI_STATE = save::RI_STATE;
        states_c::upstream_g_stateSeasons = save::g_stateSeasons;
        states_c::upstream_g_stateChampions = save::g_stateChampions;
        states_c::upstream_g_stateCup = save::g_stateCup;
        states_c::upstream_g_stateRank0 = save::g_stateRank0;
        PoolsParts {
            team_pools: team_pool::read_pools(),
            states: states::read_states(),
        }
    }
}

/// See [`crate::Oracle::write_pools_save`].
pub(crate) fn write(parts: &PoolsParts) -> Result<Vec<u8>, i16> {
    clear();
    set(parts);
    let bytes = save::write_career();
    clear();
    bytes
}

/// See [`crate::Oracle::load_pools_save`].
pub(crate) fn load(bytes: &[u8]) -> Result<(i16, PoolsParts), u16> {
    clear();
    let result = save::load_career(bytes);
    let parts = read();
    clear();
    result.map(|result| (result, parts))
}
