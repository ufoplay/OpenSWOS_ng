//! A world's level cup (upstream src/world_cupd.c, M8 #6e1: World 2026-27's Coppa Italia
//! Serie D), compiled with its functions renamed `upstream_*`: the oracle's stubs of their names
//! answer the other units (1996-97's game: none); a test runs upstream's in World 2026-27
//! (`World_CupD` its baked table), the career around it its own: the world's seasons, the second
//! files, the country's first global number and the season's league offsets, the country's pool,
//! the career club, the slots (a world play-off, the play-offs' slot's holder, the league cup's
//! slot's), the contest under way in the play-offs' slot, the calendar's first entry and whether
//! the slot's game is in the season's list. The career's slot calls are recorded.

use crate::Oracle;
use crate::ffi;

/// The ties a season's cup holds (`WORLD_CUPD_TIES`).
pub const TIES: usize = 168;

/// The drawn rounds' sides (`2 * (WORLD_CUPD_PRE + WORLD_CUPD_R1)`).
pub const SIDES: usize = 210;

/// A country's slots (`SR_CLUB_SLOTS`).
pub const SLOTS: usize = 512;

/// The arrivals' flag bytes (`SR_CLUB_SLOTS / 8`).
pub const ARRIVAL_BYTES: usize = 64;

/// The league cup's slot's clubs (`cupTeamIds`, `teamGridPairings`).
pub const SLOT_CLUBS: usize = 64;

/// The cup's state (`WorldCupDState`), as upstream holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CupDRaw {
    /// `season`.
    pub season: u8,
    /// `round`.
    pub round: u8,
    /// `drawn`.
    pub drawn: u8,
    /// `res`, [`TIES`] of them.
    pub results: Vec<u8>,
    /// `home`, [`TIES`] of them.
    pub hosts: Vec<u8>,
    /// `sd`.
    pub drawn_ties: [u8; 4],
    /// `built`.
    pub built: u8,
    /// `bt`.
    pub built_tie: u8,
    /// `d1`, `d2`.
    pub weeks: [u8; 2],
    /// `legs`.
    pub legs: u8,
    /// `teamA`, `teamB`.
    pub teams: [u16; 2],
    /// `gen`.
    pub generated: u8,
    /// `np`.
    pub preliminary: u8,
    /// `side`, [`SIDES`] of them.
    pub sides: Vec<u16>,
    /// `slot2`.
    pub slot2: u8,
}

impl Default for CupDRaw {
    /// A new career's (`CupD_Reset`).
    fn default() -> Self {
        Self {
            season: 0,
            round: 0,
            drawn: 0,
            results: vec![0; TIES],
            hosts: vec![0; TIES],
            drawn_ties: [0; 4],
            built: 0,
            built_tie: 0,
            weeks: [0; 2],
            legs: 0,
            teams: [0; 2],
            generated: 0,
            preliminary: 0,
            sides: vec![0; SIDES],
            slot2: 0,
        }
    }
}

/// What the session kept of last season's end (`s_end`, `s_ranked`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CupDSession {
    /// `s_end.last_div`, [`SLOTS`] of them.
    pub last_division: Vec<u8>,
    /// `s_end.place`, [`SLOTS`] of them.
    pub place: Vec<u8>,
    /// `s_end.arrival`, [`ARRIVAL_BYTES`] of them.
    pub arrival: Vec<u8>,
    /// `s_ranked`.
    pub ranked: u8,
}

impl Default for CupDSession {
    /// A session's start: all 0.
    fn default() -> Self {
        Self {
            last_division: vec![0; SLOTS],
            place: vec![0; SLOTS],
            arrival: vec![0; ARRIVAL_BYTES],
            ranked: 0,
        }
    }
}

/// What the play-offs' slot holds (`_diyCompetitionPtr`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PlayOffsSlot {
    /// Nothing.
    #[default]
    Empty,
    /// The cup's own tie (`s_rec`).
    Own,
    /// Another world's tie, decided: it gives way (`SuperCup_InSlot4`, `Ic2026_InSlot4` 1).
    GivingWay,
    /// Another contest.
    Held,
}

/// What the league cup's slot holds (`_tertiaryCompetitionPtr`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LeagueCupSlot {
    /// Nothing.
    #[default]
    Empty,
    /// The cup's own rest from its round of 64 (`s_cup64`).
    Own,
    /// Another contest.
    Held,
}

/// The career around the cup.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CupDSetup {
    /// The world's seasons ended (`g_worldCups.seasons`).
    pub seasons: u8,
    /// The second team files: a country, its second file.
    pub second_files: Vec<(u8, u8)>,
    /// The cup's country's first global number (`_teamsCountryNumbers`).
    pub country_base: u16,
    /// The season's league offsets by global number (`_diyLeagueSeasonStateTable`), the rest 0.
    pub offsets: Vec<i8>,
    /// The country's pool's map (`TeamPoolState.map`: an identity plus 1, 0 its own), none
    /// without a state.
    pub pool_map: Option<Vec<u16>>,
    /// The career club (`_careerTeam.team`: `{file, ordinal}`, the file high).
    pub career: u16,
    /// A world play-off holds the play-offs' slot (`g_worldPlayoff.kind`).
    pub world_playoff: bool,
    /// What the play-offs' slot holds.
    pub play_offs_slot: PlayOffsSlot,
    /// What the league cup's slot holds (`_tertiaryCompetitionPtr`).
    pub league_cup_slot: LeagueCupSlot,
    /// The contest under way's competition id (`_diyCompetitionStart.base.field_2E`).
    pub comp_id: u8,
    /// Its round under way (`currentRoundIndex`).
    pub current_round: i16,
    /// Its clubs (`cupTeamIds`, as read: `{file, ordinal}`), [`SLOT_CLUBS`] at most.
    pub cup_teams: Vec<u16>,
    /// Its pairings (`teamGridPairings`), [`SLOT_CLUBS`] at most.
    pub pairings: Vec<u8>,
    /// The calendar's first entry's key, none without entries (`_teamSelectionKeyCache`).
    pub first_key: Option<u8>,
    /// The play-offs' slot's game is in the season's list (`Career_SlotInCalendar(4)`).
    pub slot_in_calendar: bool,
}

/// An operation of the cup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CupDOp {
    /// `CupD_Reset`.
    Reset,
    /// `CupD_Step(week)`.
    Step(u16),
    /// `CupD_SeasonStart`.
    SeasonStart,
    /// `CupD_TieDecided(team1, team2, team2Won)`.
    TieDecided(u16, u16, i32),
    /// `CupD_InSlot4`.
    InSlot4,
    /// `CupD_RestoreSlot`.
    RestoreSlot,
    /// `CupD_DecidedWeek`.
    DecidedWeek,
    /// `CupD_RoundStringIndex(compId, round)`.
    RoundStringIndex(u8, u16),
    /// `CupD_ArrangeNextRound`.
    ArrangeNextRound,
    /// `CupD_KeepPlace(country, division, team, place, clubs)`.
    KeepPlace(u8, u16, u16, i32, i32),
    /// `CupD_NoteArrival(country, slot)`.
    NoteArrival(u8, u16),
    /// `CupD_Member(file, ordinal)`.
    Member(u8, u8),
}

/// A cup's record the cup made (`CompetitionCup`, its clubs past its 32 for the round of 64's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CupDRecord {
    /// `compId`.
    pub comp_id: u8,
    /// `teamNumber`.
    pub team_number: i8,
    /// `beginMonth`, `endMonth`.
    pub weeks: [i8; 2],
    /// `isPlayoff`, `reserved1`, `reserved2`, `seedReorderFlag`.
    pub flags: [i8; 4],
    /// `teams`, `awayGoalsMode`, `roundStringBase`.
    pub header: [i8; 3],
    /// `roundRuleFlags`.
    pub round_rules: [i8; 6],
    /// Its names' texts.
    pub names: [Vec<u8>; 2],
    /// Its clubs (`{file, ordinal}` words, the file high), its `teams` of them.
    pub clubs: Vec<u16>,
}

/// What an operation did besides the state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CupDAnswer {
    /// The function's answer (0 for none).
    pub number: i32,
    /// The slots set (`Career_SetCurrentCompetitionSlot`): each slot and its record.
    pub set: Vec<(u16, CupDRecord)>,
    /// The slots whose calendar entries were retired.
    pub retired: Vec<u8>,
    /// The contest under way's pairings after.
    pub pairings: Vec<u8>,
    /// The league cup's slot's record after, when the cup's own (`s_cup64`).
    pub league_cup: Option<CupDRecord>,
    /// The play-offs' slot's after, when the cup's own (`s_rec`).
    pub play_offs: Option<CupDRecord>,
}

impl Oracle {
    /// `op` on the cup's `state` and the session's `session` in the career `setup`: its answer,
    /// the state and the session after.
    #[must_use]
    pub fn level_cup(
        &mut self,
        setup: &CupDSetup,
        (state, session): (&CupDRaw, &CupDSession),
        op: CupDOp,
    ) -> (CupDAnswer, CupDRaw, CupDSession) {
        ffi::level_cup::apply(setup, (state, session), op)
    }
}
