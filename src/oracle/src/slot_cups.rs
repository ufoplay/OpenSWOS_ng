//! A world's cups of the play-offs' slot together (M8 #6e4a: World 2026-27's level cup, Super
//! Cups and first season's cup): upstream's src/world_cupd.c, src/world_supercup.c and src/ic2026.c
//! run at once, in the career's order (the calendar's day, the season's start, a load's restore, a
//! decided tie, a round's name). While a test plays, the cups' questions about the play-offs' slot
//! (`CupD_InSlot4`, `CupD_DecidedWeek`, `SuperCup_InSlot4`, `Ic2026_InSlot4`) are upstream's own,
//! and the slots' setter puts the record it sets into its slot (the play-offs', the league cup's),
//! as upstream's `Career_SetCurrentCompetitionSlot`. The level cup's state is the test's each
//! call; the Super Cups', the first season's cup's and the seasons' lines are upstream's own
//! between calls (a case resets them, or loads them).

use crate::Oracle;
use crate::ffi;
use crate::first_season_cup::{EXTRA_LINES, ExtraLineRaw, Ic2026Raw};
use crate::level_cup::{CupDRaw, CupDRecord, CupDSession, CupDSetup};
use crate::super_cup::{SuperCupRaw, WinnersRaw};

/// What holds the play-offs' slot (`_diyCompetitionPtr`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PlayOffsHolder {
    /// Nothing.
    #[default]
    Empty,
    /// The level cup's record.
    LevelCup,
    /// The Super Cups' record.
    SuperCup,
    /// The first season's cup's record.
    FirstSeasonCup,
    /// Another contest's.
    Other,
}

/// What holds the league cup's slot (`_tertiaryCompetitionPtr`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LeagueCupHolder {
    /// Nothing.
    #[default]
    Empty,
    /// The level cup's round of 64's record.
    LevelCup,
    /// Another contest's.
    Other,
}

/// The career around the cups.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotCupsSetup {
    /// The level cup's setup: the world's numbering, the season's offsets, the pools, the
    /// world's seasons, the career club (its word, the file high), a world play-off, the contest
    /// under way, the calendar's first key, whether the slot's game is in the season's list (its
    /// slots' holders not read: [`Self::play_offs`], [`Self::league_cup`]).
    pub level_cup: CupDSetup,
    /// A club's career (`_gameType` 4).
    pub career_game: bool,
    /// A national team's manager (`_isNationalSelector`).
    pub national_selector: bool,
    /// The season's record's row.
    pub season_row: i32,
    /// The SEASON WINNERS page (`g_leagueWinners`).
    pub winners: WinnersRaw,
    /// The play-offs' slot's holder.
    pub play_offs: PlayOffsHolder,
    /// The league cup's slot's holder.
    pub league_cup: LeagueCupHolder,
}

/// A call into the cups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotCupsOp {
    /// The Super Cups', the first season's cup's and the seasons' lines reset.
    Reset,
    /// The calendar's day of key `key` played: `CupD_Step`, `SuperCup_Step`, `Ic2026_Step`.
    Day(u8),
    /// The season's start: `CupD_SeasonStart`, `SuperCup_SeasonStart`.
    SeasonStart,
    /// A load's restore: `CupD_RestoreSlot`, `SuperCup_RestoreSlot`, `Ic2026_RestoreSlot`.
    Restore,
    /// A tie decided: its clubs, the second won (`CupD_TieDecided`, `SuperCup_TieDecided`,
    /// `Ic2026_TieDecided`).
    TieDecided(u16, u16, i32),
    /// A round's name: the contest, its round (`CupD_RoundStringIndex`, then
    /// `SuperCup_RoundStringIndex`, then `Ic2026_RoundStringIndex`, the first not -1).
    RoundName(u8, u16),
    /// The Super Cups' state and the first season's cup's written.
    Load(Box<SuperCupRaw>, Ic2026Raw),
}

/// What upstream answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotCupsAnswer {
    /// The round's name's index (-1 none), else 0.
    pub number: i32,
    /// After the call: `CupD_InSlot4`, `SuperCup_InSlot4`, `Ic2026_InSlot4`.
    pub in_slot: [i32; 3],
    /// The slots set, in turn: the slot, its record.
    pub set: Vec<(u16, CupDRecord)>,
    /// The slots whose calendar's entries were retired, in turn.
    pub retired: Vec<u8>,
    /// The play-offs' slot's holder after.
    pub play_offs: PlayOffsHolder,
    /// The league cup's slot's after.
    pub league_cup: LeagueCupHolder,
    /// The play-offs' slot's record after, one of the cups'.
    pub play_offs_record: Option<CupDRecord>,
    /// The league cup's slot's record after, the level cup's.
    pub league_cup_record: Option<CupDRecord>,
    /// The level cup's state after, and its session.
    pub level_cup: (CupDRaw, CupDSession),
    /// The Super Cups' state after.
    pub super_cup: SuperCupRaw,
    /// The first season's cup's state after.
    pub first_season_cup: Ic2026Raw,
    /// The seasons' lines after.
    pub lines: Vec<[ExtraLineRaw; EXTRA_LINES]>,
}

impl Oracle {
    /// Upstream's world cups of the play-offs' slot, together: the career `setup`, the level
    /// cup's state and session `level_cup`, the call `op`.
    #[must_use]
    pub fn slot_cups(
        &mut self,
        setup: &SlotCupsSetup,
        level_cup: (&CupDRaw, &CupDSession),
        op: &SlotCupsOp,
    ) -> SlotCupsAnswer {
        ffi::slot_cups::apply(setup, level_cup, op)
    }
}
