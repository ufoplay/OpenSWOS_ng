//! src/states.c's season end (`upstream_States_SeasonEnd`) under the states a test writes,
//! World 2026-27's tables answering (`World_States`, `World_TeamPools`).

use super::bindings::competition_data_c as record;
use super::bindings::diy_competition_c as diy;
use super::bindings::state_pool_c as pools;
use super::bindings::states_c;
use super::bindings::team_pool_c as pool;
use super::{stubs, tables};
use crate::season_end::PoolSetup;
use crate::states::{
    ContestRead, ContestRecord, ContestSetup, SeasonEndSetup, SeasonEnded, StatePoolsSetup,
    StatesSetup,
};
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

/// See [`crate::Oracle::states_contest`].
pub(crate) fn contest(setup: &ContestSetup) -> ContestRead {
    // SAFETY: plain writes to globals the lock's holder owns, then the function over them; the
    // record it answers is `s_state`, a `CompetitionTournament`.
    unsafe {
        let state = (&raw mut pools::upstream_RI_STATE)
            .as_mut()
            .expect("a global");
        state.ovr = setup.overrides;
        states_c::upstream_g_stateCup = setup.played;
        stubs::set_second_files(&[]);
        stubs::_selTeamNumber = setup.career_team;
        stubs::_isNationalSelector = u16::from(setup.national);
        stubs::WORLD_2627_TABLES = true;
        let record = if setup.restore {
            states_c::upstream_States_RestoreContest()
        } else {
            states_c::upstream_States_SlotContest()
        };
        stubs::WORLD_2627_TABLES = false;
        ContestRead {
            record: record
                .cast::<record::CompetitionTournament>()
                .as_ref()
                .map(|record| contest_record(record)),
            played: states_c::upstream_g_stateCup,
        }
    }
}

/// `record`'s bytes as the engine reads them.
///
/// # Safety
///
/// `record`'s names are null or strings.
unsafe fn contest_record(record: &record::CompetitionTournament) -> ContestRecord {
    let tournament = *record;
    // SAFETY: a packed plain-old-data struct, read as its bytes.
    let header: [u8; size_of::<record::CompTournamentHeader>()] =
        unsafe { std::mem::transmute(tournament.header) };
    let names = tournament.name.map(|name| {
        if name.is_null() {
            String::new()
        } else {
            // SAFETY: the caller's.
            unsafe { std::ffi::CStr::from_ptr(name) }
                .to_string_lossy()
                .into_owned()
        }
    });
    ContestRecord {
        header: header.to_vec(),
        round_rules: tournament.roundRuleFlags.map(i8::cast_unsigned),
        names,
        seeds: tournament
            .teamSeedList
            .iter()
            .map(|seed| [seed.countryNumber, seed.teamOrdinal])
            .collect(),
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
