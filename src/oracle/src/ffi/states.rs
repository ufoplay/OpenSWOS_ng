//! src/states.c's season end (`upstream_States_SeasonEnd`), its contest and the contest's hooks
//! under the states a test writes, World 2026-27's tables answering (`World_States`,
//! `World_TeamPools`).

use super::bindings::competition_data_c as record;
use super::bindings::diy_competition_c as diy;
use super::bindings::state_pool_c as pools;
use super::bindings::states_c;
use super::bindings::team_pool_c as pool;
use super::{league, play, stubs, tables, tournament};
use crate::season_end::PoolSetup;
use crate::states::{
    ContestHook, ContestLists, ContestRead, ContestRecord, ContestSetup, EngineSetup, HookRead,
    HookSetup, MERIT_LEN, RANKING_LEN, ROUND_LEN, SeasonEndSetup, SeasonEnded, StatePoolsSetup,
    StatesSetup,
};

/// A list's place of no club (`s_sb`'s 0xFF).
const NONE: u8 = 0xFF;
use crate::tables::BakedStates;

unsafe extern "C" {
    /// The address of `s_rank` (`uint8_t[]`).
    #[link_name = "oracle_static_states_s_rank"]
    fn rankings() -> *mut u8;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_states_s_rank"]
    fn rankings_size() -> usize;
    /// The address of `s_merit` (`uint8_t[64]`).
    #[link_name = "oracle_static_states_s_merit"]
    fn merit() -> *mut [u8; MERIT_LEN];
    /// The address of `s_meritN` (`uint8_t`).
    #[link_name = "oracle_static_states_s_meritN"]
    fn merit_count() -> *mut u8;
    /// The address of `s_sb` (`uint8_t[48]`).
    #[link_name = "oracle_static_states_s_sb"]
    fn round() -> *mut [u8; ROUND_LEN];
}

/// The career club's team word while the engine's state-contest hooks are upstream's (none:
/// they are none).
static mut ENGINE: Option<u16> = None;

/// See [`crate::Oracle::set_state_contest`].
pub(crate) fn set_engine(setup: &EngineSetup) {
    // SAFETY: plain writes to globals and statics the lock's holder owns, each static its
    // declared size.
    unsafe {
        let state = (&raw mut pools::upstream_RI_STATE)
            .as_mut()
            .expect("a global");
        state.ovr = setup.overrides;
        states_c::upstream_g_stateCup = setup.played;
        states_c::upstream_g_stateRank0 = [0; RANKING_LEN];
        *merit() = [0; MERIT_LEN];
        *merit_count() = 0;
        *round() = [NONE; ROUND_LEN];
        stubs::set_second_files(&[]);
        ENGINE = Some(setup.career_team);
    }
}

/// No state contest in the engine (the lock's reset).
pub(crate) fn reset() {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { ENGINE = None };
}

/// `call` under the career club's state contest's globals (its team word the selected team's,
/// no national coach, World 2026-27's tables answering), put back after; `none` while no test
/// plays one.
pub(crate) fn engine<T>(call: impl FnOnce() -> T, none: T) -> T {
    // SAFETY: plain reads and writes of globals the lock's holder owns, put back after.
    unsafe {
        let Some(career_team) = ENGINE else {
            return none;
        };
        let held = (
            stubs::_selTeamNumber,
            stubs::_isNationalSelector,
            stubs::WORLD_2627_TABLES,
        );
        stubs::_selTeamNumber = career_team;
        stubs::_isNationalSelector = 0;
        stubs::WORLD_2627_TABLES = true;
        let answer = call();
        (
            stubs::_selTeamNumber,
            stubs::_isNationalSelector,
            stubs::WORLD_2627_TABLES,
        ) = held;
        answer
    }
}

/// See [`crate::Oracle::state_contest_lists`].
pub(crate) fn lists() -> ContestLists {
    // SAFETY: plain reads of a global and statics the lock's holder owns, each static its
    // declared size.
    unsafe {
        ContestLists {
            ranking: states_c::upstream_g_stateRank0,
            merit: *merit(),
            merit_count: *merit_count(),
            round: *round(),
        }
    }
}

/// See [`crate::Oracle::states_hook`].
pub(crate) fn hook(setup: &HookSetup) -> HookRead {
    // SAFETY: plain writes to globals and statics the lock's holder owns (each static its
    // declared size), then the hook over them; `States_Pair`'s rows are records of
    // `_diyCompetitionStart`.
    unsafe {
        let state = (&raw mut pools::upstream_RI_STATE)
            .as_mut()
            .expect("a global");
        state.ovr = setup.overrides;
        states_c::upstream_g_stateCup = setup.played;
        states_c::upstream_g_stateRank0 = setup.lists.ranking;
        *merit() = setup.lists.merit;
        *merit_count() = setup.lists.merit_count;
        *round() = setup.lists.round;
        stubs::set_second_files(&[]);
        stubs::_selTeamNumber = setup.career_team;
        stubs::_isNationalSelector = u16::from(setup.national);
        tournament::write(&setup.tournament);
        play::write_competition(&setup.competition);
        stubs::WORLD_2627_TABLES = true;
        let (answer, rows) = match setup.hook {
            ContestHook::StageDays { groups, per_group } => {
                let id = diy::_diyFileBufferCopy.header.field_2E;
                (
                    states_c::upstream_States_StageDays(id, groups, per_group),
                    None,
                )
            }
            ContestHook::StageStart => {
                states_c::upstream_States_StageStart();
                (0, None)
            }
            ContestHook::Pair => {
                let (mut home, mut away) = (std::ptr::null_mut(), std::ptr::null_mut());
                let answer = states_c::upstream_States_Pair(&raw mut home, &raw mut away);
                let rows = (answer != 0).then(|| (play::row_of(home), play::row_of(away)));
                (answer, rows)
            }
            ContestHook::GroupsEnd => {
                states_c::upstream_States_GroupsEnd((&raw mut diy::_diyFileBufferCopy).cast(), 1);
                (0, None)
            }
            ContestHook::KnockoutStart => {
                states_c::upstream_States_KnockoutStart();
                (0, None)
            }
            ContestHook::KnockoutEnd => {
                states_c::upstream_States_KnockoutEnd();
                (0, None)
            }
        };
        stubs::WORLD_2627_TABLES = false;
        HookRead {
            answer,
            rows,
            lists: ContestLists {
                ranking: states_c::upstream_g_stateRank0,
                merit: *merit(),
                merit_count: *merit_count(),
                round: *round(),
            },
            competition: league::image(),
        }
    }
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
