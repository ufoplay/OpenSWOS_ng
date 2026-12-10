//! The season end's glue of a world's other confederations' cups (upstream src/conti_season.c):
//! the countries and the next editions (`Conti_Country`, `Conti_SeasonEnd`), the career club's
//! games as contests of the game's (`Conti_SeasonTie`, `Conti_RestoreTie`), its days
//! (`Conti_TieDecided`, `Conti_GroupsEnd`, `Conti_Daily`), the round names and the trophies; over
//! the engine's state a test sets ([`crate::conti`]), the glue's statics as a process starts.
//! The engine's state, the glue's and each call's answer read back after each.

use crate::Oracle;
use crate::conti::{ContiCall, ContiState, TOP_RECORDS};
use crate::ffi;

/// The records a country gives the season end: its top division's, then its cup winner's
/// (`_primaryQualifiedTeamGrids`' run).
pub const COUNTRY_RECORDS: usize = TOP_RECORDS + 1;

/// A call of the glue's, its globals set first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeasonCall {
    /// One of the engine's (`ct_*`).
    Engine(ContiCall),
    /// `Conti_Reset`.
    Reset,
    /// `Conti_Country`, the top table (`LeaguePlayoffs_TopTable`) and the records
    /// (`_primaryQualifiedTeamGrids`, [`COUNTRY_RECORDS`] of [`crate::conti::RECORD`] bytes) the call's.
    Country {
        /// The top division's final table, our team numbers.
        table: Vec<u16>,
        /// The records.
        records: Vec<u8>,
    },
    /// `Conti_SeasonEnd`.
    SeasonEnd {
        /// The career club (`_selTeamNumber`), none for a national coach's career
        /// (`_isNationalSelector`).
        club: Option<u16>,
        /// The qualified teams' first four bytes (the season's seed).
        seed: u32,
        /// `_euroCupTitleHolderTeamId`.
        uefa_holder: u16,
        /// `Ic2026_Winner`'s answer.
        first_season_winner: u16,
    },
    /// `Conti_SeasonTie`.
    SeasonTie {
        /// The career club, as [`SeasonCall::SeasonEnd`]'s.
        club: Option<u16>,
    },
    /// `Conti_RestoreTie(index)`, the slot's contest's competition id `slot_comp_id`
    /// (`_careerCompetitionSlotPtrTable[3]`'s `field_2E`), the calendar's.
    RestoreTie {
        /// `index`.
        index: u16,
        /// The career club.
        club: Option<u16>,
        /// The slot's contest's id.
        slot_comp_id: u8,
        /// The calendar.
        calendar: Calendar,
    },
    /// `Conti_TieDecided(team1, team2, team2Won)`, the contest under way's id
    /// (`_diyCompetitionStart`'s) and its copy's (`_diyFileBufferCopy`'s).
    TieDecided {
        /// `team1`, `team2`, `team2Won`.
        teams: (u16, u16, bool),
        /// The contest's id, its copy's.
        ids: (u8, u8),
        /// The career club (`_selTeamNumber`).
        club: u16,
    },
    /// `Conti_GroupsEnd(diy, 0)`: the contest under way (`_diyCompetitionStart`) of id `comp_id`,
    /// `groups` groups of `size`; each place's standings row, team (ours), matches played and
    /// points.
    GroupsEnding {
        /// The career club.
        club: Option<u16>,
        /// The contest's id.
        comp_id: u8,
        /// Its groups, their size.
        shape: (u8, u8),
        /// Each place's standings row.
        rows: Vec<u8>,
        /// Each place's team.
        teams: Vec<u16>,
        /// Each place's matches played.
        played: Vec<u16>,
        /// Each place's points.
        points: Vec<u16>,
    },
    /// `Conti_GroupsEnd(diy, 1)`: the next stage's order (`teamIndexOrder`), [`crate::conti::GROUP_LIST`]
    /// bytes, written over.
    GroupsEnded {
        /// The contest's id.
        comp_id: u8,
        /// The order before.
        order: Vec<u8>,
    },
    /// `Conti_Daily`: the slot's contest (`_careerCompetitionSlotPtrTable[3]`: its id and
    /// winner), none for none; the calendar's.
    Daily {
        /// The career club.
        club: Option<u16>,
        /// The slot's contest.
        slot: Option<(u8, u16)>,
        /// The calendar.
        calendar: Calendar,
    },
    /// `Conti_RoundStringIndex(compId)`.
    RoundName(u8),
    /// `Conti_TieIsFinal`, `Conti_TrophyTier`, `Conti_TrophyBit` with the slot's index
    /// `_euroCupSlotIndex`.
    Trophy(u16),
}

/// The career calendar (`_teamSelectionKeyCache`): its entries' weeks, the current one's index.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Calendar {
    /// Each entry's week (`sortKey`), none for an empty calendar.
    pub weeks: Vec<u8>,
    /// The current entry.
    pub current: usize,
}

/// The glue's statics.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeasonStatics {
    /// `s_on`.
    pub on: u8,
    /// `s_tieWinner`.
    pub tie_winner: u16,
    /// `s_mainTie`.
    pub main_tie: u8,
    /// `s_final`.
    pub final_tie: u8,
    /// `s_tieRank`.
    pub tie_rank: u8,
    /// `s_tieFifa`.
    pub tie_fifa: u8,
    /// `s_gplace`.
    pub group_place: u8,
    /// `s_list`.
    pub list: Vec<u8>,
    /// `s_listOk`.
    pub list_ok: u8,
    /// `s_rank`.
    pub rank: u8,
    /// `s_outCode`.
    pub out_code: i8,
    /// `g_contiMainCup`.
    pub main_cup: u8,
}

/// A contest's record as upstream lays it out: its header's bytes (a cup's `CompCupHeader`, 14;
/// a tournament's `CompTournamentHeader`, 34), its round rules, names and seeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordBytes {
    /// The header.
    pub header: Vec<u8>,
    /// `roundRuleFlags`.
    pub round_rules: [u8; 6],
    /// `name`, empty for a null pointer.
    pub names: [Vec<u8>; 2],
    /// `teamSeedList`: each its country's byte, its ordinal.
    pub seeds: Vec<[u8; 2]>,
}

/// What a call answered and did besides the state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeasonReply {
    /// `Conti_RoundStringIndex`'s answer.
    pub value: i32,
    /// The contest the call answered (`Conti_SeasonTie`, `Conti_RestoreTie`) or set into the
    /// slot (`Career_SelectEuroCupSlotIfTeamParticipates`): its index, its record.
    pub contest: Option<(u16, RecordBytes)>,
    /// The slots whose calendar entries were retired.
    pub retired: Vec<u8>,
    /// The codes the leaving contest's line was kept with (`SeasonExtra_Freeze`).
    pub frozen: Vec<i8>,
    /// `Conti_GroupsEnd(diy, 1)`'s order after.
    pub order: Vec<u8>,
    /// `Conti_TieIsFinal`, `Conti_TrophyTier`, `Conti_TrophyBit`.
    pub trophy: [i32; 3],
}

/// The state after a call: the engine's, the glue's, the call's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonAfter {
    /// The engine's.
    pub engine: ContiState,
    /// The glue's statics.
    pub statics: SeasonStatics,
    /// The answer.
    pub reply: SeasonReply,
}

impl Oracle {
    /// The game's templates of the main rounds' contests: the European Cup's
    /// (`_euroCup`, a tournament) and the Cup Winners' Cup's (`_cupWinnersCup`, a cup).
    #[must_use]
    pub fn conti_templates(&mut self) -> (RecordBytes, RecordBytes) {
        ffi::conti_season::templates()
    }

    /// `state` set as [`Oracle::conti`] sets it, its lists the glue's (`s_lp`), its other
    /// statics as a process starts, `spec` the spec; each of `calls` made, the states after
    /// each.
    #[must_use]
    pub fn conti_season(
        &mut self,
        spec: &[u8],
        state: &ContiState,
        calls: &[SeasonCall],
    ) -> Vec<SeasonAfter> {
        ffi::conti_season::run(spec, state, calls)
    }
}
