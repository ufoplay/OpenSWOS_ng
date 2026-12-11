//! A classic world's European cups played as knockouts (upstream src/world_europe.c,
//! M8 #7c): a cup's draw made (`WorldEurope_DrawMade`) or its next round arranged
//! (`WorldEurope_RoundPlayed`) in Europe 1984-85's knockouts (`WorldEurope_Active`), on a cup
//! under way the test's: its id, its round, its ties a round, its teams and grid, the game's
//! type, the second files.

use crate::Oracle;
use crate::ffi;

/// A cup's teams and grid places (`cupTeamIds[64]`, `teamGridPairings[64]`).
pub const PLACES: usize = 64;

/// The cup under way and the career around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnockoutCup {
    /// Its competition id (`field_2E`, the draw's `compId`).
    pub comp_id: u8,
    /// The game's type (`_gameType`).
    pub game_type: u16,
    /// Its round (`currentRoundIndex`).
    pub current_round: i16,
    /// Its ties a round (`matchPairsPerRound`).
    pub pairs: i16,
    /// Its teams, [`PLACES`] of them.
    pub cup_teams: Vec<u16>,
    /// Its grid, [`PLACES`] of them.
    pub grid: Vec<u8>,
    /// The second files, each its country's (`World_FileCountry`).
    pub second_files: Vec<(u8, u8)>,
}

/// Which of upstream's hooks runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnockoutHook {
    /// `WorldEurope_DrawMade(comp_id)`.
    DrawMade,
    /// `WorldEurope_RoundPlayed()`.
    RoundPlayed,
}

impl Oracle {
    /// Upstream's `hook` on the cup `cup` in Europe 1984-85's knockouts: its grid after.
    #[must_use]
    pub fn knockout_draw(&mut self, cup: &KnockoutCup, hook: KnockoutHook) -> Vec<u8> {
        ffi::classic_world::knockout_draw(cup, hook)
    }
}
