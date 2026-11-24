//! A world's national and league cups (upstream src/world_cups.c), World 2026-27's tables
//! answering: their clubs each season, the kept places, their winners, the engine's hooks, on
//! the cups' state, their real lists, the season's table and the career club a test sets.

use crate::Oracle;
use crate::ffi;
use crate::running::IMAGE_LEN;

/// The cups' state (`WorldCupsState`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CupsStateBytes {
    /// `seasons`.
    pub seasons: u8,
    /// `leagueCupSeason`.
    pub league_cup_season: u8,
    /// `leagueCupWinner`.
    pub league_cup_winner: u16,
    /// `placesSeason`.
    pub places_season: u8,
    /// `placesCountry`.
    pub places_country: u8,
    /// `place`: each slot's (512).
    pub places: Vec<u8>,
}

/// A world of World 2026-27's cups: their state, each one's real list (`s_real`) and its list as
/// its record holds it now (none its install's), the season's offsets by global number
/// (`_diyLeagueSeasonStateTable`), the career club (its team word, its league's division, the
/// game type).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CupsSetup {
    /// The cups' state.
    pub state: CupsStateBytes,
    /// Each cup's real list.
    pub real: Vec<Vec<u16>>,
    /// Each cup's list as its record holds it, none its install's.
    pub listed: Vec<Option<Vec<u16>>>,
    /// The season's offsets.
    pub table: Vec<i8>,
    /// The career club: its team word, `_currentDivisionIndex`, `_gameType`.
    pub career: (u16, u16, u16),
}

impl Oracle {
    /// `WorldCups_Entrants` of the world's cup `index`: its clubs this season (their count, and
    /// the list it writes), the cups' state after.
    #[must_use]
    pub fn world_cup_entrants(
        &mut self,
        setup: &CupsSetup,
        index: usize,
    ) -> ((u16, Vec<u16>), CupsStateBytes) {
        ffi::national_cups::entrants(setup, index)
    }

    /// `WorldCups_Plays` of the world's cup `index`.
    #[must_use]
    pub fn cup_plays(&mut self, setup: &CupsSetup, index: usize) -> bool {
        ffi::national_cups::plays(setup, index)
    }

    /// `WorldCups_KeepPlace` of `(country, division, team, place)`: the cups' state after.
    #[must_use]
    pub fn cup_keep_place(
        &mut self,
        setup: &CupsSetup,
        kept: (u8, u16, u16, u8),
    ) -> CupsStateBytes {
        ffi::national_cups::keep_place(setup, kept)
    }

    /// `WorldCups_LeagueCupWinner` of `country`, `WorldCups_RoundStringIndex` of `round`, and
    /// `WorldCups_LeagueCupEurope` of each cup.
    #[must_use]
    pub fn cup_answers(
        &mut self,
        setup: &CupsSetup,
        country: u8,
        round: (u8, u16, u16),
    ) -> (u16, i32, Vec<bool>) {
        ffi::national_cups::answers(setup, country, round)
    }

    /// In `image`: `WorldCups_Padded` and `WorldCups_CupMade` of the world's cup `made`, or
    /// `WorldCups_ArrangeNextRound` (none), then `WorldCups_TieDecided` of `tie` when given:
    /// the image after, the cups' state.
    #[must_use]
    pub fn in_world_cup(
        &mut self,
        setup: &CupsSetup,
        image: &[u8; IMAGE_LEN],
        made: Option<usize>,
        tie: Option<(u16, u16, bool)>,
    ) -> (Box<[u8; IMAGE_LEN]>, CupsStateBytes) {
        ffi::national_cups::in_cup(setup, image, made, tie)
    }
}
