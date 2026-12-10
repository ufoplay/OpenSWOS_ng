//! The career club's contest played as the game's cup (M8 #6i6a; upstream src/world_playoff.c
//! `WorldPlayoff_LevelWinner`, `WorldPlayoff_TieDecided`, `WorldPlayoff_RoundStringIndex`,
//! `WorldPlayoff_ArrangeNextRound`, `WorldPlayoff_RoundName`, `WorldPlayoff_RoundSize` and the
//! static `first_round`): a hook called over the state, the competition under way, the
//! tournament's copy's id, the calendar and the round's places (`s_pairs`) the test writes,
//! World 2026-27's tables answering the play-offs' specs and their rounds' names; everything it
//! wrote read back.

use crate::Oracle;
use crate::ffi;
use crate::running::IMAGE_LEN;
use crate::world_playoff::{ENTRANTS, TitleAfter};

/// The round under way's ties at most (`tieA[16]`).
pub const ROUND_TIES: usize = 16;

/// The contest's state as its play reads and writes it (`WorldPlayoffState` but its early
/// tables, which the hooks leave).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayState {
    /// `kind`.
    pub kind: u8,
    /// `n`.
    pub count: u8,
    /// `etp`.
    pub penalties: u8,
    /// `rules`.
    pub rules: u8,
    /// `rules2`.
    pub final_rules: u8,
    /// `team`.
    pub teams: [u16; ENTRANTS],
    /// `prio`.
    pub priorities: [u8; ENTRANTS],
    /// `pts`.
    pub points: [u16; ENTRANTS],
    /// `won`.
    pub won: [u16; ENTRANTS],
    /// `gf`.
    pub scored: [u16; ENTRANTS],
    /// `place`.
    pub places: [u8; ENTRANTS],
    /// `group`.
    pub groups: [u8; ENTRANTS],
    /// `cup`.
    pub cup: u8,
    /// `ties`.
    pub ties: u8,
    /// `tieA`, `tieB`, `tieT`.
    pub round: [[u8; 3]; ROUND_TIES],
    /// `winner`.
    pub winner: u16,
    /// `country`.
    pub country: u8,
    /// `pidx`.
    pub play_off: u8,
    /// `stage`.
    pub stage: u8,
    /// `season`.
    pub season: u8,
    /// `week`.
    pub week: u8,
    /// `tw`.
    pub winners: [u8; ENTRANTS],
    /// `tl`.
    pub losers: [u8; ENTRANTS],
    /// `glob`.
    pub globals: [u16; ENTRANTS],
    /// `g0`.
    pub first_game: u8,
    /// `skip`.
    pub skipped: u8,
    /// `gend`.
    pub part_end: u8,
    /// `more`.
    pub more: u8,
    /// `sw`.
    pub series: [u8; ENTRANTS],
}

/// A hook of the contest's play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayOp {
    /// `WorldPlayoff_LevelWinner(team1, team2)`.
    LevelWinner(u16, u16),
    /// `WorldPlayoff_TieDecided(team1, team2, team2Won)`.
    TieDecided(u16, u16, bool),
    /// `WorldPlayoff_RoundStringIndex(compId, round)`.
    RoundStringIndex(u8, u16),
    /// `WorldPlayoff_RoundName(round, rounds)`.
    RoundName(u16, u16),
    /// `WorldPlayoff_RoundSize()`.
    RoundSize,
    /// `first_round()`.
    FirstRound,
    /// `WorldPlayoff_ArrangeNextRound()`.
    ArrangeNextRound,
}

/// What a hook is called over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaySetup {
    /// `g_worldPlayoff` (its early tables none).
    pub state: PlayState,
    /// `_diyCompetitionStart`'s image.
    pub image: Box<[u8; IMAGE_LEN]>,
    /// `_diyFileBufferCopy.header.field_2E`, the tournament's copy's competition id.
    pub copy_id: u8,
    /// `_selTeamNumber`, the career club.
    pub club: u16,
    /// The stage knockout kept (`s_pendStage.n` not 0): its `on` and its play-off, none for
    /// none (both 0).
    pub kept: Option<(u8, u8)>,
    /// `g_worldStageTitle`.
    pub titles: [TitleAfter; 3],
    /// `s_pairs`.
    pub pairs: i32,
    /// `_teamSelectionKeyCache`'s first bytes (the rest zeros).
    pub cache: Vec<u8>,
    /// `_teamSelectionKeyCacheCount`, `…Index`, `…Offset`.
    pub cache_position: (u16, u16, u16),
}

/// What a hook left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayAfter {
    /// Its return (0 for none; a name's: 1 for one, 0 for none).
    pub result: i32,
    /// The name it answered, its bytes.
    pub name: Option<Vec<u8>>,
    /// `g_worldPlayoff`.
    pub state: PlayState,
    /// `_diyCompetitionStart`'s image.
    pub image: Box<[u8; IMAGE_LEN]>,
    /// `s_pairs`.
    pub pairs: i32,
    /// `g_worldStageTitle`.
    pub titles: [TitleAfter; 3],
    /// `s_pendStage.on`, `.pidx`.
    pub pending: (u8, u8),
    /// `_teamSelectionKeyCache`, as long as the setup's.
    pub cache: Vec<u8>,
}

impl Oracle {
    /// `op` over `setup`, World 2026-27's tables answering the play-offs' specs and names: what
    /// it left, the globals put back after.
    #[must_use]
    pub fn world_playoff_play(&mut self, setup: &PlaySetup, op: PlayOp) -> PlayAfter {
        ffi::world_playoff::hooks::play(setup, op)
    }
}
