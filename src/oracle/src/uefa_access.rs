//! A world's UEFA qualifying rounds (upstream src/uefa_access.c, the SWOS 96/97 Mod's uefaq.c):
//! a season played over the input a test sets (`uq_season`), the career club's next tie or the
//! final lists (`uq_resolve`), the ties' coefficient points (`uq_coef`), each over the state
//! the test gives (`UQ_S`), the state after it read back; a league table's European places'
//! colours (`UefaAccess_PlaceColours`).

use crate::Oracle;
use crate::ffi;

/// The association ranks' slots (`NA`).
pub const RANK_SLOTS: usize = 56;

/// An association's league places kept (`NLP`): its top 9 and deeper ones.
pub const LEAGUE_PLACES: usize = 16;

/// The clubs' slots (`NC`).
pub const CLUB_SLOTS: usize = 600;

/// The bracket's ties at most (`NBR`).
pub const BRACKET: usize = 320;

/// A league phase's clubs.
pub const PHASE_CLUBS: usize = 36;

/// A list's room (`ls[3][40]`, `gl[3][40]`).
pub const LIST_ROOM: usize = 40;

/// A club seen (`UQ_IN.club`): its team word, its association's rank, its coefficient, its
/// strength.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QualClub {
    /// `id`.
    pub id: u16,
    /// `rank`.
    pub rank: u8,
    /// `coef`.
    pub coef: u32,
    /// `str`.
    pub strength: u32,
}

/// A season's input (`UQ_IN`, `UQ_CUPONLY_FILE`): clubs as indices + 1, 0 none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualSetup {
    /// `seed`.
    pub seed: u32,
    /// `present`.
    pub present: [u8; RANK_SLOTS],
    /// `eps`.
    pub eps: [u8; 2],
    /// `hold`.
    pub hold: [u16; 3],
    /// `club`, `nclub` of them.
    pub clubs: Vec<QualClub>,
    /// `league`.
    pub league: [[u16; LEAGUE_PLACES]; RANK_SLOTS],
    /// `cup`.
    pub cup: [u16; RANK_SLOTS],
    /// `manager`.
    pub manager: u16,
    /// `force`.
    pub force: u8,
    /// `lcup`.
    pub lcup: [u16; RANK_SLOTS],
    /// `eplay`: each rank with one, its spec's bytes.
    pub eplay: Vec<(usize, Vec<u8>)>,
    /// `UQ_CUPONLY_FILE[0]`.
    pub cup_only_file: u8,
}

/// A tie of the bracket (`br`): `r`, `aw`, `a`, `b`.
pub type QualTie = (u8, u8, u16, u16);

/// The qualifying state (`struct uq_state`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualState {
    /// `mark`.
    pub mark: u16,
    /// `m`.
    pub m: u16,
    /// `s`.
    pub s: u16,
    /// `sc`.
    pub sc: u8,
    /// `k`.
    pub k: u8,
    /// `res`.
    pub res: u8,
    /// `gn`.
    pub gn: [u8; 3],
    /// `gl`.
    pub gl: [[u16; PHASE_CLUBS]; 3],
    /// `br`, `nbr` of them.
    pub br: Vec<QualTie>,
}

impl Default for QualState {
    fn default() -> Self {
        Self {
            mark: 0,
            m: 0,
            s: 0,
            sc: 0,
            k: 0,
            res: 0,
            gn: [0; 3],
            gl: [[0; PHASE_CLUBS]; 3],
            br: Vec::new(),
        }
    }
}

/// A season's output (`UQ_OUT`): its counted parts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QualOut {
    /// `ls`, `n` each.
    pub ls: [Vec<u16>; 3],
    /// `status`.
    pub status: [u8; 3],
    /// `nent`.
    pub nent: u8,
    /// `round_of`, `nclub` of them.
    pub round_of: Vec<u8>,
    /// `last`, `nclub` of them.
    pub last: Vec<u8>,
    /// `mt_round`, `mt_opp`, `mt_win`, `mt_n` of them.
    pub manager_ties: Vec<(u8, u16, u8)>,
    /// `standin`.
    pub standin: u16,
    /// `gl`, `gn` each.
    pub gl: [Vec<u16>; 3],
    /// `hkeep`.
    pub hkeep: [u8; 3],
}

/// `uq_resolve`'s answer (`UQ_R`): its next tie, or its final lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QualResolved {
    /// `done` 0: `r`, `opp`.
    Next(u8, u16),
    /// `done` 1: `dest`, `gl`.
    Done(u8, Box<[[u16; PHASE_CLUBS]; 3]>),
}

/// A season played: its output, its possible opponents (`UQ_R.pot`, `npot` of them), the state
/// after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualSeason {
    /// `UQ_OUT`.
    pub out: QualOut,
    /// `UQ_R.pot`.
    pub pot: Vec<u16>,
    /// `*UQ_S`.
    pub state: QualState,
}

impl Oracle {
    /// `setup`'s season over `state` (`uq_season`).
    #[must_use]
    pub fn uq_season(&mut self, setup: &QualSetup, state: &QualState) -> QualSeason {
        ffi::uefa_access::season(setup, state)
    }

    /// The career club's next tie or the final lists of `state` (`uq_resolve`).
    #[must_use]
    pub fn uq_resolve(&mut self, state: &QualState) -> QualResolved {
        ffi::uefa_access::resolve(state)
    }

    /// The coefficient points of `state`'s ties (`uq_coef`): each club's team word, units,
    /// count; the state after.
    #[must_use]
    pub fn uq_coef(&mut self, state: &QualState) -> (Vec<(u16, u8, u8)>, QualState) {
        ffi::uefa_access::coef(state)
    }

    /// The colours of places 1 to `places` of association rank `rank`
    /// (`UefaAccess_PlaceColours`), none when it has no row.
    #[must_use]
    pub fn uefa_place_colours(&mut self, rank: i32, places: usize) -> (i32, Vec<u8>) {
        ffi::uefa_access::place_colours(rank, places)
    }

    /// World 2026-27's leagues' play-off specs (`WorldData2627_LeaguePlayoffs`' `spec`): each
    /// league's file and bytes, those with one.
    #[must_use]
    pub fn world_2627_playoff_specs(&mut self) -> Vec<(u8, Vec<u8>)> {
        ffi::uefa_access::playoff_specs()
    }
}
