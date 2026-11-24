//! A world's UEFA coefficients (upstream src/uefa_coef.c's `UefaCoef_*` and its season's close)
//! on a world a test sets: its seeds (`World_UefaSeeds`), whether it plays league phases
//! (`World_LeaguePhaseCups`), its second team files (`World_FileCountry`); each operation on a
//! state the test gives, the state after it read back.

use crate::Oracle;
use crate::ffi;

/// The seasons of the ring.
pub const SEASONS: usize = 5;

/// The associations, by team file.
pub const ASSOCIATIONS: usize = 256;

/// The league-phase cups.
pub const CUPS: usize = 3;

/// A knockout round's clubs kept.
pub const KNOCKOUT_CLUBS: usize = 16;

/// A league phase's clubs.
pub const PHASE_CLUBS: usize = 36;

/// A world's seeds (`WorldUefaSeeds`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeedsSetup {
    /// `countries`: each association's team file and 5 seasons.
    pub associations: Vec<(u8, [u32; SEASONS])>,
    /// `clubs`: each club's team word and units.
    pub clubs: Vec<(u16, u16)>,
    /// `cupOnly`.
    pub cup_only: u8,
}

/// The world around the coefficients.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoefSetup {
    /// Its seeds, none for none.
    pub seeds: Option<SeedsSetup>,
    /// Whether it plays league phases.
    pub phases: bool,
    /// Its second team files: each one's country and file.
    pub second_files: Vec<(u8, u8)>,
}

/// The coefficients' state (`UefaCoefState`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoefState {
    /// `init`.
    pub init: u8,
    /// `ring`.
    pub ring: u8,
    /// `done`.
    pub done: u8,
    /// `teams`.
    pub teams: [u8; ASSOCIATIONS],
    /// `pts`.
    pub points: [u32; ASSOCIATIONS],
    /// `hist`.
    pub seasons: [[u32; ASSOCIATIONS]; SEASONS],
    /// `club`, `nClubs` of them: each one's `team`, `pts` and `hist`.
    pub clubs: Vec<(u16, u16, [u16; SEASONS])>,
    /// `prevN`.
    pub previous_counts: [u8; CUPS],
    /// `prev`.
    pub previous: [[u16; KNOCKOUT_CLUBS]; CUPS],
    /// `fin`.
    pub finals: [[u16; 2]; CUPS],
    /// `phaseEnded`.
    pub phase_ended: [u8; CUPS],
}

impl Default for CoefState {
    fn default() -> Self {
        Self {
            init: 0,
            ring: 0,
            done: 0,
            teams: [0; ASSOCIATIONS],
            points: [0; ASSOCIATIONS],
            seasons: [[0; ASSOCIATIONS]; SEASONS],
            clubs: Vec::new(),
            previous_counts: [0; CUPS],
            previous: [[0; KNOCKOUT_CLUBS]; CUPS],
            finals: [[0; 2]; CUPS],
            phase_ended: [0; CUPS],
        }
    }
}

/// An operation on the coefficients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoefOp {
    /// `UefaCoef_Reset`.
    Reset,
    /// `UefaCoef_StageStart(compId, teams, n)`.
    StageStart(u8, Vec<u16>),
    /// `UefaCoef_Result(compId, home, away, g1, g2)`.
    Result(u8, u16, u16, u16, u16),
    /// `UefaCoef_PhaseEnd(compId, order)`.
    PhaseEnd(u8, [u16; PHASE_CLUBS]),
    /// `UefaCoef_Draw(compId, stage, teams, n)`.
    Draw(u8, i32, Vec<u16>),
    /// `UefaCoef_PotKey(compId, team, value)`, the Champions League holder
    /// (`_euroCupTitleHolderTeamId`) the last.
    PotKey(u8, u16, u32, u16),
    /// `UefaCoef_Club(team)`.
    Club(u16),
    /// `UefaCoef_AssociationRank(country)`.
    AssociationRank(u8),
    /// `close_season`: the three cups' holders, the qualifying ties' points (each club's team
    /// word, units and whether its association counts it).
    Close([u16; CUPS], Vec<(u16, u8, bool)>),
}

/// What an operation answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoefAnswer {
    /// Nothing.
    None,
    /// A number (a pot key, a coefficient).
    Number(u32),
    /// A rank.
    Rank(i32),
    /// The season closed and the ranking it took (`s_rankC`, `s_rankN` of them), or not.
    Closed(Option<Vec<u8>>),
}

impl Oracle {
    /// `op` on the coefficients `state` in the world `setup`: its answer, the state after.
    #[must_use]
    pub fn uefa_coef(
        &mut self,
        setup: &CoefSetup,
        state: &CoefState,
        op: &CoefOp,
    ) -> (CoefAnswer, CoefState) {
        ffi::uefa_coef::apply(setup, state, op)
    }
}
