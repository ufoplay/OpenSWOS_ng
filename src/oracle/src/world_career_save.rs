//! The career save's world career sections (M8 #6k3d; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `uefa_prizes`, `ffp`, `cpu_replacements`,
//! `squad_extras`, `b_team`, `world_rules`): upstream's writer over the oracle's career globals
//! with the parts a test writes, in World 2026-27, and the parts its loader leaves.

use crate::Oracle;
use crate::b_team::CallRaw;
use crate::ffi;
use crate::squad_extras::DepartedRaw;
use crate::world_finance::{FairPlayRaw, PrizeRaw};

/// The state the sections hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldCareerParts {
    /// `g_uefaPrize`.
    pub prizes: PrizeRaw,
    /// `g_ffp`.
    pub fair_play: FairPlayRaw,
    /// `g_cpuRepl.fromSquad`.
    pub from_squad: bool,
    /// `g_cpuRepl.used`, `n` of them.
    pub used: Vec<(u16, u16)>,
    /// `g_sqx`.
    pub departed: DepartedRaw,
    /// `g_bteam`.
    pub calls: Vec<CallRaw>,
    /// The match rules' bits: `WorldRules_CareerBits`' answer (none 0) as written;
    /// `WorldRules_CareerLoaded`'s, none for a save without them, as loaded.
    pub rules: Option<u32>,
    /// `g_gkInjurySeed`.
    pub keeper_seed: u32,
}

impl Oracle {
    /// Upstream's career save (`SaveJson_WriteCareer`) of the career's globals with the world
    /// career parts `parts`, in World 2026-27: the save's bytes.
    ///
    /// # Errors
    ///
    /// The writer's failure.
    pub fn write_world_career_save(&mut self, parts: &WorldCareerParts) -> Result<Vec<u8>, i16> {
        ffi::world_career_save::write(parts)
    }

    /// Upstream's career loader (`SaveJson_LoadCareer`) of the save `bytes` on the career's
    /// globals, the parts zero before: its result (0 loaded, 1 refused) and the parts it left.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn load_world_career_save(&mut self, bytes: &[u8]) -> Result<(i16, WorldCareerParts), u16> {
        ffi::world_career_save::load(bytes)
    }
}
