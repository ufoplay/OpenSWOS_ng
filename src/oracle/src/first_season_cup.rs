//! A world's first season's cup (upstream src/ic2026.c, M8 #6e2: World 2026-27's 2026 FIFA
//! Intercontinental Cup) and a season's lines past the record's four (src/season_extra.c),
//! compiled with their functions and the cup's state renamed `upstream_*`: the oracle's stubs of
//! their names answer the other units (none kept). A test runs upstream's in World 2026-27, the
//! career around it its own: the game, the world's seasons, the career club, the play-offs'
//! slot's holder, the season's record's row, the contest of a tie decided. The career's slot
//! calls are recorded. The cup's state and the seasons' lines are upstream's own between calls
//! (a test's case resets them, or loads a state).

use crate::Oracle;
use crate::ffi;
use crate::level_cup::{CupDRecord, PlayOffsSlot};

/// A season's lines past the record's four (`SEASON_EXTRA_LINES`).
pub const EXTRA_LINES: usize = 2;

/// The seasons the lines are kept for (`CAREER_MAX_SEASONS`).
pub const EXTRA_SEASONS: usize = 40;

/// The cup's state (`Ic2026State`), as upstream holds it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ic2026Raw {
    /// `stage`.
    pub stage: u8,
    /// `built`.
    pub built: u8,
    /// `linesDone`.
    pub lines_done: u8,
    /// `season`.
    pub season: u8,
    /// `teamA`, `teamB`.
    pub teams: [u16; 2],
    /// `winner`.
    pub winners: [u16; 3],
    /// `week`.
    pub week: u8,
}

/// A season's line (`SeasonExtraLine`): its name to its first zero byte, its code, frozen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtraLineRaw {
    /// `name`, to its first zero byte.
    pub name: Vec<u8>,
    /// `code`.
    pub code: i8,
    /// `frozen`.
    pub frozen: u8,
}

/// The career around the cup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ic2026Setup {
    /// A club's career (`_gameType` 4), else another game (0).
    pub career_game: bool,
    /// A national team's manager (`_isNationalSelector`).
    pub national_selector: bool,
    /// The world's seasons played (`g_worldCups.seasons`).
    pub seasons: u8,
    /// The career club's team word, the file high (`_selTeamNumber`).
    pub club: u16,
    /// The play-offs' slot's holder (`_diyCompetitionPtr`): none, the cup's record, another
    /// contest's (a decided tie of another cup giving way, `SuperCup_InSlot4` 1, or not).
    pub slot: PlayOffsSlot,
    /// The season's record's row (`GetCurrentSeasonPointer`), past the rows either way.
    pub season_row: i32,
    /// The contest of a tie decided (`_diyCompetitionStart`'s `field_2E`).
    pub comp_id: u8,
}

/// An upstream function of the cup's or the lines'.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ic2026Op {
    /// `Ic2026_Reset`.
    Reset,
    /// `Ic2026_Step(week)`.
    Step(u16),
    /// `Ic2026_TieDecided(team1, team2, team2Won)`.
    TieDecided(u16, u16, i32),
    /// `Ic2026_InSlot4`.
    InSlot4,
    /// `Ic2026_RestoreSlot`.
    RestoreSlot,
    /// `Ic2026_RoundStringIndex(compId)`.
    RoundStringIndex(u8),
    /// `Ic2026_Winner`.
    Winner,
    /// The cup's state written (a loaded save's).
    Load(Ic2026Raw),
    /// `SeasonExtra_Reset`.
    ExtraReset,
    /// `SeasonExtra_Clear(season)`.
    ExtraClear(i32),
    /// `SeasonExtra_Has(season, name)`.
    ExtraHas(i32, Vec<u8>),
    /// `SeasonExtra_Add(season, name, code)`.
    ExtraAdd(i32, Vec<u8>, i8),
    /// `SeasonExtra_Freeze(season, name, code)`.
    ExtraFreeze(i32, Vec<u8>, i8),
    /// `SeasonExtra_Count(season)`.
    ExtraCount(i32),
    /// `SeasonExtra_Get(season, i)`.
    ExtraGet(i32, i32),
}

/// What upstream's call did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ic2026Answer {
    /// Its number: the slot's tie, a round's name, the winner, a line's count or presence, an
    /// add's; 0 for none.
    pub number: i32,
    /// `SeasonExtra_Get`'s line, none for none.
    pub line: Option<ExtraLineRaw>,
    /// The slots set, with their records, in turn.
    pub set: Vec<(u16, CupDRecord)>,
    /// The slots retired, in turn.
    pub retired: Vec<u8>,
    /// The record a restore put in the play-offs' slot, none.
    pub restored: Option<CupDRecord>,
    /// The cup's state after.
    pub state: Ic2026Raw,
    /// The seasons' lines after, [`EXTRA_SEASONS`] of [`EXTRA_LINES`].
    pub lines: Vec<[ExtraLineRaw; EXTRA_LINES]>,
}

impl Oracle {
    /// `op` in the career `setup`, on upstream's own cup's state and seasons' lines.
    #[must_use]
    pub fn first_season_cup(&mut self, setup: &Ic2026Setup, op: &Ic2026Op) -> Ic2026Answer {
        ffi::first_season_cup::apply(setup, op)
    }
}
