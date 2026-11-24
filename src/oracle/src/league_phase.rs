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

/// A league-phase world for upstream's hooks to run in (src/league_phase.c's engine part): the
/// season, the coefficients (`UefaCoef_On`, `UefaCoef_Club`: none, none kept), each club's pot
/// key (`UefaCoef_PotKey`: else its squad's value), the career club the prizes are paid to
/// (`UefaPrize_On`, `_selTeamNumber`: none, none paid).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhaseWorld {
    /// The season (`_seasonPlaying`).
    pub season: u8,
    /// Each club's coefficient by team word, none while none are kept.
    pub coefficients: Option<Vec<(u16, u32)>>,
    /// Each club's pot key by team word (the others' their squad's value).
    pub pot_keys: Vec<(u16, u32)>,
    /// The career club's team word, while the prizes are paid.
    pub prized_club: Option<u16>,
}

/// A call out of the league phase's hooks, as upstream makes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhaseCall {
    /// `UefaCoef_PotKey`: the competition, the team word, the squad's value.
    PotKey(u8, u16, u32),
    /// `UefaCoef_StageStart`: the competition, its clubs in the contest's order.
    StageStarted(u8, Vec<u16>),
    /// `UefaCoef_Result`: the competition, the home side, the away side, their goals.
    Result(u8, u16, u16, u16, u16),
    /// `UefaPrize_Result`: the career club's result.
    PrizeResult {
        /// The competition.
        comp_id: u8,
        /// Its row.
        row: i32,
        /// Its games, wins and draws.
        line: [u16; 3],
        /// Whether it won, whether it drew.
        outcome: [i32; 2],
        /// Every row's team word.
        teams: Vec<u16>,
    },
    /// `UefaCoef_PhaseEnd`: the competition, the final table's team words.
    CoefficientsPhaseEnd(u8, Vec<u16>),
    /// `UefaPrize_PhaseEnd`: the same.
    PrizesPhaseEnd(u8, Vec<u16>),
    /// `CupRecord_LeaguePhaseEnd`: the competition, the team words and their points.
    RecordPhaseEnd(u8, Vec<u16>, Vec<u16>),
    /// `UefaCoef_Draw`: the competition, the stage, its clubs.
    CoefficientsDraw(u8, i32, Vec<u16>),
    /// `UefaPrize_Stage`: the same.
    PrizesStage(u8, i32, Vec<u16>),
}

impl Oracle {
    /// Sets the league-phase world `world`: upstream's hooks run (each European cup's league
    /// phase played, its calls out recorded); none after the lock.
    pub fn set_phase_world(&mut self, world: &PhaseWorld) {
        ffi::league_phase::set_world(world);
    }

    /// The calls out of the league phase's hooks since the world was set or last read.
    #[must_use]
    pub fn phase_calls(&mut self) -> Vec<PhaseCall> {
        ffi::league_phase::calls()
    }
}
