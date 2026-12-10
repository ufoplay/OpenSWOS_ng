//! The career club's own play-off as the season end reads it (upstream src/world_playoff.c:
//! `WorldPlayoff_WinnerOf`, `WorldPlayoff_ItalianResult`, `WorldPlayoff_StageTitle`,
//! `WorldPlayoff_PlayedTie`, `WorldPlayoff_PlayedTitle`, `WorldPlayoff_RestoreEarlyTable`): the
//! questions asked of a state the test writes, World 2026-27's tables answering the play-offs'
//! specs; an early table restored into a competition the test writes.

use crate::Oracle;
use crate::ffi;
use crate::play::Teams;
use crate::running::IMAGE_LEN;

/// A contest's entrants and ties at most (`WORLD_PLAYOFF_MAX`).
pub const ENTRANTS: usize = 32;

/// The other divisions simulated early at most (`WORLD_PLAYOFF_EARLY`).
pub const EARLY_DIVISIONS: usize = 9;

/// An early table's rows at most (`WORLD_PLAYOFF_EARLY_ROWS`).
pub const EARLY_ROWS: usize = 24;

/// A stage title (`WorldStageTitle`; its club result and play-off zero).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StageTitleSetup {
    /// `season`.
    pub season: u8,
    /// `done`.
    pub done: u8,
    /// `team`.
    pub teams: [u16; 2],
    /// `glob`.
    pub globals: [u16; 2],
}

/// The state the questions read (`g_worldPlayoff`'s, the rest zero; `g_worldStageTitle`;
/// `g_worldCups.seasons`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryState {
    /// `kind`.
    pub kind: u8,
    /// `n`.
    pub count: u8,
    /// `country`.
    pub country: u8,
    /// `pidx`.
    pub play_off: u8,
    /// `season`.
    pub season: u8,
    /// `winner`.
    pub winner: u16,
    /// `team`.
    pub teams: [u16; ENTRANTS],
    /// `tw`.
    pub winners: [u8; ENTRANTS],
    /// `tl`.
    pub losers: [u8; ENTRANTS],
    /// `g_worldStageTitle`.
    pub titles: [StageTitleSetup; 3],
    /// `g_worldCups.seasons`.
    pub seasons: u8,
}

/// A question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query {
    /// `WorldPlayoff_WinnerOf(play_off, tie)`.
    WinnerOf {
        /// `pidx`.
        play_off: i32,
        /// `tie`.
        tie: i32,
    },
    /// `WorldPlayoff_ItalianResult(k)`.
    Italian(i32),
    /// `WorldPlayoff_StageTitle(stage)`.
    StageTitle(i32),
    /// `WorldPlayoff_PlayedTie(play_off, a, b)`.
    PlayedTie {
        /// `pidx`.
        play_off: i32,
        /// `a`.
        a: u16,
        /// `b`.
        b: u16,
    },
    /// `WorldPlayoff_PlayedTitle(play_off)`.
    PlayedTitle(i32),
}

/// An answer: the function's result (a title's: 1 found, 0 none) and the words it wrote (a
/// winner's first; a title's champion, runner-up; a stage title's teams, then its globals),
/// zero where it wrote none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Answer {
    /// The result.
    pub result: i32,
    /// The words written.
    pub words: [u16; 4],
}

/// An early row (`WorldPlayoffRow`): team, played, won, drawn, lost, gf, ga, pts.
pub type EarlyRowSetup = [u16; 8];

/// The early tables (`early`, `earlyDiv`, `earlyN`, `earlyRow`; the rest of the state zero).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlySetup {
    /// `early`.
    pub early: u8,
    /// `earlyDiv`.
    pub divisions: [u8; EARLY_DIVISIONS],
    /// `earlyN`.
    pub counts: [u8; EARLY_DIVISIONS],
    /// `earlyRow`.
    pub rows: Box<[[EarlyRowSetup; EARLY_ROWS]; EARLY_DIVISIONS]>,
}

impl Oracle {
    /// `queries` asked of `state`, in a row: upstream's answers.
    #[must_use]
    pub fn world_playoff_queries(&mut self, state: &QueryState, queries: &[Query]) -> Vec<Answer> {
        ffi::world_playoff::queries(state, queries)
    }

    /// `WorldPlayoff_RestoreEarlyTable(division)` of `early` over the competition `image`, its
    /// teams `teams` (their team words `words`): the image after.
    #[must_use]
    pub fn world_playoff_restore(
        &mut self,
        early: &EarlySetup,
        image: &[u8; IMAGE_LEN],
        teams: &Teams,
        words: &[u16],
        division: u16,
    ) -> Box<[u8; IMAGE_LEN]> {
        ffi::world_playoff::restore(early, image, teams, words, division)
    }
}
