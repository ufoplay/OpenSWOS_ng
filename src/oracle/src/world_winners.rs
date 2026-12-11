//! The SEASON WINNERS page's game side (upstream src/world_winners.c, M8 #6j2): a title's winner
//! this season (`this_season`) of a game the test writes (the contest viewed and its teams, the
//! career club, a league's stage tables, the career club's play-off and its stage titles, World
//! 2026-27's tables answering the play-offs' specs, the clubs `GetTeamPointer` gives); last
//! season's (`last_season`) of a record the test writes, and whether it is last season's
//! (`last_known`); the record's season once decided (`WorldWinners_SeasonDecided`) and its reset
//! (`WorldWinners_Reset`).

use crate::Oracle;
use crate::ffi;
use crate::knockouts::{BankSetup, WinnersSetup};
use crate::play::Teams;
use crate::running::IMAGE_LEN;
use crate::world_playoff::QueryState;

/// A title's line this season as upstream answers it (`this_season`'s text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinnerLine {
    /// No line (none).
    None,
    /// A team's name of the contest viewed: its identity (-1 the career club's record).
    Selected(i32),
    /// A club's name of the test's clubs: its team word.
    Club(u16),
    /// `IN PROGRESS`.
    InProgress,
    /// `TO BE PLAYED`.
    ToBePlayed,
}

/// The game a title's winner this season is read of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThisSeasonSetup {
    /// The contest viewed (`_diyCompetitionStart`).
    pub viewed: Box<[u8; IMAGE_LEN]>,
    /// Its selected teams.
    pub teams: Teams,
    /// Their team words, in their order.
    pub words: Vec<u16>,
    /// The career club's record's team word (`_careerTeam`'s).
    pub career_word: u16,
    /// The career club's team word (`_selTeamNumber`).
    pub manager: u16,
    /// The first stage bank (`g_leagueStages[0]`, the others free).
    pub bank: BankSetup,
    /// The career club's play-off, its stage titles, the world's seasons.
    pub contest: QueryState,
    /// The clubs whose records `GetTeamPointer` gives, by team word (none another's).
    pub clubs: Vec<u16>,
}

/// A record's season decided or reset: the record after, and whether it was last season's
/// before and after (`last_known`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonAfter {
    /// The record (`g_leagueWinners`).
    pub record: WinnersSetup,
    /// `last_known()` before.
    pub known_before: bool,
    /// `last_known()` after.
    pub known_after: bool,
}

impl Oracle {
    /// `this_season(country, source)` of each of `sources` (their text) in the game `setup`.
    #[must_use]
    pub fn world_winners_this_season(
        &self,
        setup: &ThisSeasonSetup,
        country: u8,
        sources: &[String],
    ) -> Vec<WinnerLine> {
        ffi::world_winners::this_season(setup, country, sources)
    }

    /// `last_season(source)` of each of `sources` (their text) of record `record`: the club's
    /// team word, none for no line (`GetTeamPointer` giving `clubs`' records).
    #[must_use]
    pub fn world_winners_last_season(
        &self,
        record: &WinnersSetup,
        clubs: &[u16],
        sources: &[String],
    ) -> Vec<Option<u16>> {
        ffi::world_winners::last_season(record, clubs, sources)
    }

    /// `WorldWinners_SeasonDecided()`, or `WorldWinners_Reset()` when `reset`, of record
    /// `record`, the world's seasons ended `seasons`.
    #[must_use]
    pub fn world_winners_season(
        &self,
        record: &WinnersSetup,
        seasons: u8,
        reset: bool,
    ) -> SeasonAfter {
        ffi::world_winners::season(record, seasons, reset)
    }
}
