//! A world's state championships at the season end (upstream src/states.c `States_SeasonEnd`
//! over src/state_sim.c and src/state_pool.c): a country's states simulated and its state pools
//! run, World 2026-27's tables answering (`World_States`, `World_TeamPools`: its tables,
//! `World_Current` answering it for each call alone); what the season end leaves read back.

use crate::Oracle;
use crate::ffi;
use crate::season_end::PoolSetup;
use crate::tables::BakedStates;

/// The state pools' state as upstream keeps it (include/state_pool.h `StatePoolState`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatePoolsSetup {
    /// `init`.
    pub started: [u8; 8],
    /// `qn`.
    pub queued: [u8; 20],
    /// `q`.
    pub queues: [u16; 192],
    /// `ovr`.
    pub overrides: [[u16; 16]; 20],
    /// `maps`.
    pub identities: [u16; 640],
}

/// A career's state championships as upstream keeps them: the pools, `g_stateChampions`,
/// `g_stateSeasons`, `g_stateCup`, `g_stateRank0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatesSetup {
    /// `RI_STATE`.
    pub pools: StatePoolsSetup,
    /// `g_stateChampions`.
    pub champions: [u16; 13],
    /// `g_stateSeasons`.
    pub seasons: u16,
    /// `g_stateCup`.
    pub played: u8,
    /// `g_stateRank0`.
    pub played_ranking: [u8; 36],
}

/// A country's season end of the state championships: the career's states, the team pools'
/// states (`g_teamPool`'s, each started), the season's league offsets
/// (`_diyLeagueSeasonStateTable`), the career club's team word (`_selTeamNumber`) and global
/// number (`_careerTeam`'s), the country.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonEndSetup {
    /// The career's states.
    pub states: StatesSetup,
    /// The team pools' states.
    pub team_pools: Vec<PoolSetup>,
    /// The season's league offsets.
    pub offsets: Vec<u8>,
    /// The career club's team word.
    pub career_team: u16,
    /// Its global number.
    pub career_global: u16,
    /// The country.
    pub country: u8,
}

/// What a season end of the state championships left: the career's states, the team pools'
/// started states, the rankings (`s_rank`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonEnded {
    /// The career's states.
    pub states: StatesSetup,
    /// The team pools' started states.
    pub team_pools: Vec<PoolSetup>,
    /// The rankings' bytes.
    pub rankings: Vec<u8>,
}

impl Oracle {
    /// World 2026-27's state championships as compiled, by country (`World_Current` answering
    /// it for the read alone: nothing installed).
    #[must_use]
    pub fn world_2627_states(&mut self) -> Vec<BakedStates> {
        ffi::states::world_2627_states()
    }

    /// `setup`'s season end of the state championships (`States_SeasonEnd`), World 2026-27's
    /// tables answering.
    #[must_use]
    pub fn states_season_end(&mut self, setup: &SeasonEndSetup) -> SeasonEnded {
        ffi::states::season_end(setup)
    }
}
