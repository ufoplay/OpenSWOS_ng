//! A world's UEFA qualifying rounds' season end in the career (upstream src/uefa_coef.c
//! `UefaQual_Country`, `UefaQual_Fill`, `UefaQual_Post`): a run of calls from a process's start
//! (its statics zero but the coefficients, the bracket and the ranking the test gives), on a
//! world a test sets (the coefficients' seeds, league phases and second files; its leagues'
//! play-off specs); after each call, what upstream holds and what it appended.

use crate::Oracle;
use crate::ffi;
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
    /// `UQ_IN`, its clubs `nclub` (553 after a fill) or all 553.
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
    /// Each tie contest (`s_tie`): its teams, its competition id, its first week, its second
    /// team.
    pub ties: [(i8, u8, i8, u16); 3],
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
