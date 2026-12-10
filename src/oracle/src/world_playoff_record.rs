//! The contest's titles in the career's season record (M8 #6i7; upstream src/world_playoff.c
//! `WorldPlayoff_StageWins`, `WorldPlayoff_RecordLines`, `WorldPlayoff_TitleWon`,
//! `WorldPlayoff_IsTitleLine`): a function called over the contest's state, the stage titles,
//! the career club, the world's seasons, the Super Cups won, the season record's rows and the
//! seasons' extra lines the test writes, World 2026-27's tables answering the play-offs; the
//! rows and the extra lines read back.

use openswos_career_save_resource::SeasonInformation;

use crate::Oracle;
use crate::ffi;
use crate::first_season_cup::{EXTRA_LINES, ExtraLineRaw};
use crate::world_playoff::TitleAfter;
use crate::world_playoff_hooks::PlayState;

/// A function of the contest's titles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordOp {
    /// `WorldPlayoff_StageWins()`.
    StageWins,
    /// `WorldPlayoff_RecordLines()`.
    RecordLines,
    /// `WorldPlayoff_TitleWon()`.
    TitleWon,
    /// `WorldPlayoff_IsTitleLine(country, line)`.
    IsTitleLine(u8, Vec<u8>),
}

/// An extra line written before the call: its season, name, code, frozen or not
/// (`SeasonExtra_Freeze`, else `SeasonExtra_Add`).
pub type ExtraSet = (i32, Vec<u8>, i8, bool);

/// What a function is called over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordSetup {
    /// `g_worldPlayoff` (its early tables none).
    pub state: PlayState,
    /// `g_worldStageTitle`.
    pub titles: [TitleAfter; 3],
    /// `_selTeamNumber`, the career club.
    pub club: u16,
    /// `_careerTeam.team.countryNumber`, its team file.
    pub club_file: u8,
    /// `g_worldCups.seasons`, the world's seasons ended.
    pub seasons: u8,
    /// The Super Cups won this season, the national one and the UEFA one
    /// (`SuperCup_RecordLine`: their lines `SUPER CUP` and `UEFA SUPER CUP`).
    pub super_cups: [bool; 2],
    /// `_seasonInformationsArray`'s first rows (the rest none).
    pub rows: Vec<SeasonInformation>,
    /// `_currentSeasonShowing`.
    pub showing: u16,
    /// The seasons' extra lines, written in turn after none.
    pub extras: Vec<ExtraSet>,
}

/// What a function left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordAfter {
    /// Its return (0 for none).
    pub result: i32,
    /// `_seasonInformationsArray`'s rows, as many as the setup's.
    pub rows: Vec<SeasonInformation>,
    /// The seasons' extra lines.
    pub extras: Vec<[ExtraLineRaw; EXTRA_LINES]>,
}

impl Oracle {
    /// `op` over `setup`, World 2026-27's tables answering the play-offs' specs and names: what
    /// it left, the globals put back after.
    #[must_use]
    pub fn world_playoff_record(&mut self, setup: &RecordSetup, op: &RecordOp) -> RecordAfter {
        ffi::world_playoff::record::record(setup, op)
    }
}
