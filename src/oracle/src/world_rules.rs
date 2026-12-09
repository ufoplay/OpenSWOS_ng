//! The SWOS 96/97 Mod's rules in a world (upstream src/world_rules.c, M8 #6b): the world a test
//! plays ([`KeeperWorld`]: its rules' bits, its keepers' generator), in which a simulated result
//! ([`crate::sim_result::ResultSetup`]) and a match's end ([`crate::match_call::EndBuild`]) run
//! upstream's hooks; a calendar day's countdowns of the computer's selected clubs
//! (`WorldRules_CpuDay`, renamed `upstream_WorldRules_CpuDay`).

use crate::Oracle;
use crate::ffi;
use crate::match_call::TEAM_RECORD;

/// STOPPAGE TIME's bit of a world's rules (`1 << WRULE_STOPPAGE`).
pub const STOPPAGE: u32 = 1;

/// CPU RED CARDS's (`1 << WRULE_CPU_CARDS`).
pub const CPU_CARDS: u32 = 1 << 1;

/// CPU INJURIES's (`1 << WRULE_CPU_INJURIES`).
pub const CPU_INJURIES: u32 = 1 << 2;

/// GOALKEEPER INJURIES's (`1 << WRULE_GK_INJURIES`).
pub const KEEPER_INJURIES: u32 = 1 << 3;

/// A world a test plays: its rules on, its keepers' generator's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeeperWorld {
    /// Its rules on (`WRULE_*` bits: [`STOPPAGE`], [`CPU_CARDS`], [`CPU_INJURIES`],
    /// [`KEEPER_INJURIES`]).
    pub rules: u32,
    /// Its keepers' generator's state (`g_gkInjurySeed`): 0 not seeded yet.
    pub seed: u32,
}

/// What a calendar day's countdowns read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaySetup {
    /// The selected teams' records (`_selectedTeams`' first).
    pub selected: Vec<[u8; TEAM_RECORD]>,
    /// `_numSelectedTeams`.
    pub count: u16,
    /// The cards' track (`_plgD3Param`).
    pub mode: u16,
    /// `_trainingGame`.
    pub training: bool,
    /// The world's rules on (`WRULE_*` bits).
    pub rules: u32,
}

impl Oracle {
    /// `WorldRules_CpuDay` in a world of `setup`'s rules over its selected teams: their records
    /// after.
    #[must_use]
    pub fn computer_day(&mut self, setup: &DaySetup) -> Vec<[u8; TEAM_RECORD]> {
        ffi::world_rules::computer_day(setup)
    }

    /// The keepers' generator's state the last world a test played left.
    #[must_use]
    pub fn keepers_seed(&mut self) -> u32 {
        ffi::world_rules::left_seed()
    }
}
