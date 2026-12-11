//! The career save's play-off sections (M8 #6k1; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `world_playoff`, `stage_titles`,
//! `season_winners`, `league_stages`, `promedio`): upstream's writer over the oracle's career
//! globals with the play-off parts a test writes, and the parts its loader leaves.

use crate::Oracle;
use crate::ffi;
use crate::knockouts::{BankSetup, PromedioSetup, WinnersSetup};
use crate::world_playoff::{EarlySetup, TitleAfter};
use crate::world_playoff_hooks::PlayState;

/// The state the sections hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayOffParts {
    /// `g_worldPlayoff` but its early tables.
    pub state: PlayState,
    /// Its early tables.
    pub early: EarlySetup,
    /// `g_worldStageTitle`.
    pub titles: [TitleAfter; 3],
    /// `g_leagueStages`, bank by bank (those past the list's free).
    pub banks: Vec<BankSetup>,
    /// `g_promedio`.
    pub promedio: PromedioSetup,
    /// `g_leagueWinners`.
    pub winners: WinnersSetup,
}

impl Oracle {
    /// Upstream's career save (`SaveJson_WriteCareer`) of the career's globals with the
    /// play-off parts `parts`: the save's bytes.
    ///
    /// # Errors
    ///
    /// The writer's failure.
    pub fn write_play_off_save(&mut self, parts: &PlayOffParts) -> Result<Vec<u8>, i16> {
        ffi::world_playoff::saved::write(parts)
    }

    /// Upstream's career loader (`SaveJson_LoadCareer`) of the save `bytes` on the career's
    /// globals, the play-off parts zero before: its result (0 loaded, 1 refused) and the parts
    /// it left.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn load_play_off_save(&mut self, bytes: &[u8]) -> Result<(i16, PlayOffParts), u16> {
        ffi::world_playoff::saved::load(bytes)
    }
}
