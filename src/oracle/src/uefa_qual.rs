//! A world's UEFA qualifying rounds' season end in the career (upstream src/uefa_coef.c
//! `UefaQual_KeepTable`, `UefaQual_Country`, `UefaQual_Fill`, `UefaQual_Post`) and the career club's ties
//! (`UefaQual_SeasonTie`, `UefaQual_RestoreTie`, `UefaQual_TieDecided`, `UefaQual_Daily`,
//! `UefaQual_RoundStringIndex`): a run of calls from a process's start (its statics zero but the
//! coefficients, the bracket and the ranking the test gives), on a world a test sets (the
//! coefficients' seeds, league phases and second files; its leagues' play-off specs); after each
//! call, what upstream holds, answered, appended and set into the European cups' slot.

use crate::Oracle;
use crate::ffi;
use crate::level_cup::CupDRecord;
use crate::uefa_access::{QualSetup, QualState};
use crate::uefa_coef::{CoefSetup, CoefState};

/// A team's record (`sizeof(TeamFileEx)`).
pub const RECORD_LEN: usize = 684;

/// A country's records the season end gives (its top 9, its cup winner's).
pub const COUNTRY_RECORDS: usize = 10;

/// The world around the qualifying.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QualWorld {
    /// The coefficients' world.
    pub coef: CoefSetup,
    /// The leagues' play-off specs (`World_LeaguePlayoffs`): each league's file and spec.
    pub play_offs: Vec<(u8, Vec<u8>)>,
}

/// What a process holds before the run: the coefficients (`g_uefaCoef`), the bracket
/// (`g_uqState`), the ranking (`s_rankC`, `s_rankN` of them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualProcess {
    /// `g_uefaCoef`.
    pub coef: CoefState,
    /// `g_uqState`.
    pub state: QualState,
    /// `s_rankC`, `s_rankN` of them.
    pub ranking: Vec<u8>,
}

/// A call of the season end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QualCall {
    /// `UefaQual_KeepTable` over a league's table whose places from the 9th are these teams'
    /// records, in order (`_diyCompetitionStart`'s teams, order and team words; the records
    /// `VerifyTeamLoaded` gives).
    KeepTable(Vec<Box<[u8; RECORD_LEN]>>),
    /// `UefaQual_Country`: the country's records into `_primaryQualifiedTeamGrids`, the
    /// cups' title holders.
    Country(Box<[[u8; RECORD_LEN]; COUNTRY_RECORDS]>, [u16; 3]),
    /// `UefaQual_Fill`: the cups' title holders, the career club (`_selTeamNumber`), whether a
    /// national coach's career (`_isNationalSelector`).
    Fill([u16; 3], u16, bool),
    /// `UefaQual_Post`.
    Post,
    /// A season played between two season ends: the career club's ties played and their
    /// results (`g_uqState.k`, `res`), whether its league phases were drawn (`g_uefaCoef.done`
    /// cleared).
    Season(u8, u8, bool),
    /// `UefaQual_SeasonTie` for the career club (`_selTeamNumber`).
    SeasonTie(u16),
    /// `UefaQual_RestoreTie` of the European cups' slot's index, for the career club.
    RestoreTie(u16, u16),
    /// `UefaQual_TieDecided`: the contest under way's competition id (`_diyCompetitionStart`'s
    /// `field_2E`), its two clubs and whether the second won, the career club.
    TieDecided(u8, (u16, u16, bool), u16),
    /// `UefaQual_Daily`: the career club, whether a national coach's career.
    Daily(u16, bool),
    /// `UefaQual_RoundStringIndex` of the competition id.
    RoundName(u8),
}

/// What a call answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualAnswer {
    /// Nothing.
    None,
    /// A tie contest's record (`s_tie`'s, none a null pointer) and the slot's index given
    /// (`UefaQual_SeasonTie`'s; 0 for `UefaQual_RestoreTie`).
    Tie(Option<usize>, u16),
    /// A number.
    Number(i32),
}

/// A contest the European cups' slot was asked to take
/// (`Career_SelectEuroCupSlotIfTeamParticipates`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualSelected {
    /// A tie contest's record (`s_tie`'s).
    Tie(usize),
    /// A European cup's copy (`_euroCupCopy`, `_cupWinnersCupCopy`, `_uefaCupCopy`).
    Copy(usize),
    /// Another record.
    Other,
}

/// What upstream holds after a call, and what the call appended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualAfter {
    /// `g_uefaCoef`.
    pub coef: CoefState,
    /// `g_uqState`.
    pub state: QualState,
    /// `s_rankC`, `s_rankN` of them.
    pub ranking: Vec<u8>,
    /// `UQ_IN`, its clubs the 553 and the places past 9th seen (`s_deep`).
    pub input: QualSetup,
    /// `UefaQual_Listed`.
    pub listed: u16,
    /// `UefaQual_KeepsUeclHolder`.
    pub keeps_conference_holder: i32,
    /// `s_on`, `s_pend`.
    pub on_pending: (u8, u8),
    /// Each `Career_AppendTeamToEuroCupListN`: its cup and record.
    pub listed_records: Vec<(i32, Box<[u8; RECORD_LEN]>)>,
    /// Each `Career_AppendTeamToTmdTeamPool`: its record.
    pub pooled: Vec<Box<[u8; RECORD_LEN]>>,
    /// Each tie contest's record (`s_tie`).
    pub ties: [CupDRecord; 3],
    /// Each one's substitutes and a win's points (`subsAndPointsForWin`).
    pub tie_substitutes: [u8; 3],
    /// What the call answered.
    pub answer: QualAnswer,
    /// The career club's tie decided today (`s_tieWinner`).
    pub tie_winner: u16,
    /// The slots whose entries were retired (`Career_RetireSlotCalendarEntries`), in turn.
    pub retired: Vec<u8>,
    /// The contests the European cups' slot was asked to take, each with its index.
    pub selected: Vec<(QualSelected, u16)>,
    /// The European cups' copies' lists (36 team words each, as upstream's league phases'
    /// `teamSeedList`).
    pub copies: [[u16; 36]; 3],
}

impl Oracle {
    /// `calls` in a row in `world`, from `process` (`UefaQual_*`): what upstream holds after
    /// each.
    #[must_use]
    pub fn uefa_qual(
        &mut self,
        world: &QualWorld,
        process: &QualProcess,
        calls: &[QualCall],
    ) -> Vec<QualAfter> {
        ffi::uefa_qual::run(world, process, calls)
    }
}
