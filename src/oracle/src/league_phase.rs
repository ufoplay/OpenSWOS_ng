//! A world's league phase (upstream src/league_phase.c): the pots, the draw, its rules and the
//! table of the 36, called as they are.

use crate::Oracle;
use crate::ffi;

/// The clubs of a league phase.
pub const CLUBS: usize = 36;

/// Its matches at most (four pots).
pub const MATCHES: usize = 144;

/// A club's figures for the table (upstream `LeaguePhaseRow`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PhaseRowSetup {
    /// Its points.
    pub points: u16,
    /// Its goals scored.
    pub goals_for: u16,
    /// Its goals conceded.
    pub goals_against: u16,
    /// Its wins.
    pub wins: u16,
    /// Its goals away.
    pub away_goals: u8,
    /// Its wins away.
    pub away_wins: u8,
    /// Its disciplinary points.
    pub discipline: u8,
    /// How many sort before it by name.
    pub name_rank: u8,
    /// Its club coefficient.
    pub coefficient: u32,
}

/// A draw as upstream returns it: 1 plus how far it relaxed, 0 none; the 144 matches' slots as
/// the call left them; `LeaguePhase_Relaxed` after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawResult {
    /// `LeaguePhase_Draw`'s return.
    pub drawn: i32,
    /// The calendar's slots.
    pub calendar: Vec<[u8; 2]>,
    /// `LeaguePhase_Relaxed`.
    pub relaxed: i32,
}

impl Oracle {
    /// `LeaguePhase_Pots`: each position's club, the 36 by `keys` (`six`: six pots).
    #[must_use]
    pub fn league_phase_pots(
        &mut self,
        keys: &[u32; CLUBS],
        countries: &[u8; CLUBS],
        six: bool,
    ) -> [u8; CLUBS] {
        ffi::league_phase::pots(keys, countries, six)
    }

    /// `LeaguePhase_Draw` of `countries` (in pot order) from `seed`.
    #[must_use]
    pub fn league_phase_draw(
        &mut self,
        countries: &[u8; CLUBS],
        six: bool,
        seed: u32,
    ) -> DrawResult {
        let (drawn, calendar, relaxed) = ffi::league_phase::draw(countries, six, seed);
        DrawResult {
            drawn,
            calendar,
            relaxed,
        }
    }

    /// `LeaguePhase_Check` of `calendar`: 0 every rule held, else the first broken.
    ///
    /// # Panics
    ///
    /// When `calendar` is shorter than the format's matches, or holds a club past the 36.
    #[must_use]
    pub fn league_phase_check(
        &mut self,
        countries: &[u8; CLUBS],
        six: bool,
        calendar: &[[u8; 2]],
    ) -> i32 {
        ffi::league_phase::check(countries, six, calendar)
    }

    /// `LeaguePhase_Rank` of `rows` over `calendar`'s matches: each place's row.
    ///
    /// # Panics
    ///
    /// When `calendar` holds a club past the 36, or more than 144 matches.
    #[must_use]
    pub fn league_phase_rank(
        &mut self,
        rows: &[PhaseRowSetup; CLUBS],
        calendar: &[[u8; 2]],
        finished: bool,
    ) -> [u8; CLUBS] {
        ffi::league_phase::rank(rows, calendar, finished)
    }
}
