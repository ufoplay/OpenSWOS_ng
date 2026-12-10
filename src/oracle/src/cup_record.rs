//! A world's cups' summary (upstream src/cup_record.c: `CupRecord_Reset`,
//! `CupRecord_SeasonStart`, `CupRecord_LeaguePhaseEnd`, `CupRecord_Match`, `CupRecord_Euro`,
//! `CupRecord_Conti`): a run of calls from a summary the test writes, in a world the test sets
//! (the world played, whether a contest is a league phase's cup, the career club, the seasons,
//! the other confederations' engine's edition and next game); after each call, the summary and
//! whether each of its records is this season's.

use crate::Oracle;
use crate::ffi;

/// The league phase's rows kept at most (`CUP_RECORD_TABLE`).
pub const TABLE_ROWS: usize = 36;

/// The European matches kept at most (`CUP_RECORD_GAMES`).
pub const EURO_GAMES: usize = 96;

/// The confederations' matches kept at most (`CUP_RECORD_CONTI`).
pub const CONTI_GAMES: usize = 160;

/// A match kept (`CupRecGame`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CupGame {
    /// `round`.
    pub round: u8,
    /// `flags`.
    pub flags: u8,
    /// `g1`, `g2`.
    pub goals: [u8; 2],
    /// `p1`, `p2`.
    pub penalties: [u8; 2],
    /// `t1`, `t2`.
    pub teams: [u16; 2],
}

/// The summary (`CupRecordState`): each count its list's length, past it the bytes zero.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CupRecordState {
    /// `euroSeason`.
    pub euro_season: u8,
    /// `euroComp`.
    pub euro_comp: u8,
    /// `table`, `points` (`nTable`).
    pub table: Vec<(u16, u8)>,
    /// `games` (`nGames`).
    pub games: Vec<CupGame>,
    /// `contiEdition`.
    pub conti_edition: u8,
    /// `conti` (`nConti`).
    pub conti: Vec<CupGame>,
}

/// The world a run's calls see.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CupRecordWorld {
    /// World 2026-27 played (`World_Current`), else World 1996-97.
    pub world_2627: bool,
    /// Every contest a league phase's cup (`LeaguePhase_IsCup`), else none.
    pub phases: bool,
    /// The career club (`_selTeamNumber`).
    pub club: u16,
    /// A national team's manager (`_isNationalSelector`).
    pub national: bool,
    /// The world's seasons ended (`g_worldCups.seasons`).
    pub seasons: u8,
    /// The confederations' editions built (`CT_ST.season`).
    pub conti_season: u16,
    /// The edition's mark (`CT_ED.mark`).
    pub mark: u16,
    /// The career club's next game: its kind, cup and round (`CT_SEG.kind`, `.cup`, `.round`).
    pub segment: (u8, u8, u8),
}

/// A call of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CupRecordCall {
    /// `CupRecord_Reset`.
    Reset,
    /// `CupRecord_SeasonStart`.
    SeasonStart,
    /// `CupRecord_LeaguePhaseEnd`: the contest's id, its order, their points (`n` their
    /// length).
    PhaseEnd {
        /// `compId`.
        comp_id: u8,
        /// `teams`.
        teams: Vec<u16>,
        /// `points`.
        points: Vec<u16>,
    },
    /// `CupRecord_Match` in contest `comp_id` (`_diyCompetitionStart`'s `field_2E`): its sides'
    /// team words (their team files' `countryNumber`, `teamOrdinal`), goals, flags, penalties,
    /// whether a league's.
    Match {
        /// The contest under way's id.
        comp_id: u8,
        /// `t1`, `t2`'s team words.
        teams: [u16; 2],
        /// `g1`, `g2`.
        goals: [u16; 2],
        /// `flags`.
        flags: u16,
        /// `p1`, `p2`.
        penalties: [u16; 2],
        /// `league`.
        league: bool,
    },
}

/// What upstream holds after a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CupRecordAfter {
    /// `g_cupRecord`.
    pub state: CupRecordState,
    /// Whether `CupRecord_Euro` answers it.
    pub euro: bool,
    /// Whether `CupRecord_Conti` answers it.
    pub conti: bool,
}

impl Oracle {
    /// `calls` in a row in `world`, from the summary `state`: what upstream holds after each.
    #[must_use]
    pub fn cup_record(
        &mut self,
        world: &CupRecordWorld,
        state: &CupRecordState,
        calls: &[CupRecordCall],
    ) -> Vec<CupRecordAfter> {
        ffi::cup_record::run(world, state, calls)
    }
}
