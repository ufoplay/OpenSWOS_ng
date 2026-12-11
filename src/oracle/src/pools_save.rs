//! The career save's pools' sections (M8 #6k3a; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `team_pools`, `state_pools`): upstream's
//! writer over the oracle's career globals with the pools a test writes, and the pools its
//! loader leaves.

use crate::Oracle;
use crate::ffi;
use crate::season_end::PoolSetup;
use crate::states::StatesSetup;

/// The state the sections hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolsParts {
    /// `g_teamPool`'s started states, in their order.
    pub team_pools: Vec<PoolSetup>,
    /// `RI_STATE`, `g_stateChampions`, `g_stateSeasons`, `g_stateCup`, `g_stateRank0`.
    pub states: StatesSetup,
}

impl Oracle {
    /// Upstream's career save (`SaveJson_WriteCareer`) of the career's globals with the pools
    /// `parts`: the save's bytes.
    ///
    /// # Errors
    ///
    /// The writer's failure.
    pub fn write_pools_save(&mut self, parts: &PoolsParts) -> Result<Vec<u8>, i16> {
        ffi::pools_save::write(parts)
    }

    /// Upstream's career loader (`SaveJson_LoadCareer`) of the save `bytes` on the career's
    /// globals, the pools reset before: its result (0 loaded, 1 refused) and the pools it left.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn load_pools_save(&mut self, bytes: &[u8]) -> Result<(i16, PoolsParts), u16> {
        ffi::pools_save::load(bytes)
    }
}
