//! A world's squads of 30 (upstream src/squad_extras.c, M8 #6d1), compiled with its functions
//! renamed `upstream_*`: the oracle's stubs of their names answer the other units (1996-97's
//! game: none); a test runs upstream's in World 2026-27 (`World_Current` answering it, the game a
//! career), the clubs' players past their 16, the B team's call-ups and the computer clubs'
//! replacements its own, the career's globals the unit reads and writes set and read back.

use crate::Oracle;
use crate::career::CLUB_RECORD;
use crate::ffi;

/// The bytes of a player's record (`sizeof(PlayerFile)`).
pub const PLAYER_BYTES: usize = 38;

/// The bytes of a departed player's name (`SqxLeft.name`).
pub const NAME_BYTES: usize = 23;

/// The places of the career club's line-up and of the menus' positions (`_currentMatchPlayers`,
/// `_playerPositions`).
pub const PLACES: usize = 32;

/// The world around the squads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SquadSetup {
    /// Each club's players past its 16 (`DataJson_LoadTeamExtras`'s answers): its number
    /// (`file << 8 | ordinal`), their records.
    pub extras: Vec<(u16, Vec<[u8; PLAYER_BYTES]>)>,
    /// The B team's call-ups (`BTeam_Holds`): each club and place.
    pub holds: Vec<(u16, u16)>,
    /// The computer clubs' replacements' players used (`g_cpuRepl.used`): each club and its
    /// mask.
    pub used: Vec<(u16, u16)>,
}

/// The career's globals the unit reads and writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SquadCareer {
    /// `_isNationalSelector`.
    pub national: u16,
    /// `_selTeamNumber`.
    pub club_team: u16,
    /// `_currentTeamNumber`.
    pub current_team: u16,
    /// `_careerNumPlayers`.
    pub players: u16,
    /// `_careerTeam`.
    pub club: Box<[u8; CLUB_RECORD]>,
    /// `_currentTeam`.
    pub current: Box<[u8; CLUB_RECORD]>,
    /// `_currentMatchPlayers`.
    pub line_up: [u8; PLACES],
    /// `_playerPositions`.
    pub positions: [u8; PLACES],
}

/// The departed list (`g_sqx`): the entry the next overwrites, each entry's club, place - 1 and
/// name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DepartedRaw {
    /// `ring`.
    pub ring: u16,
    /// `left[n]`.
    pub left: Vec<(u16, u8, [u8; NAME_BYTES])>,
}

/// A call of upstream's squads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SquadOp {
    /// `SquadExtras_On`.
    On,
    /// `SquadExtras_Reset`.
    Reset,
    /// `SquadExtras_Changed`.
    Changed,
    /// `SquadExtras_ClubLoaded`.
    ClubLoaded,
    /// `SquadExtras_TakeAdded`.
    TakeAdded,
    /// `SquadExtras_IsOwnExtra` of the club's (`_careerTeam`'s) record of this slot.
    IsOwnExtra(u16),
    /// `SquadExtras_Count`.
    Count(u16),
    /// `SquadExtras_Player`.
    Player(u16, u16),
    /// `SquadExtras_GetPlayer` (the record past the 76 bytes it backs off).
    GetPlayer(u16, u16),
    /// `SquadExtras_Nth`.
    Nth(u16, i32),
    /// `SquadExtras_BenchPlayer`.
    BenchPlayer(u16, i32),
    /// `SquadExtras_BenchRecord`.
    BenchRecord(u16, u16),
    /// A long bench's write-back: byte `.2` of `SquadExtras_BenchRecord`'s record set to `.3`
    /// when there is one.
    Write(u16, u16, u8, u8),
    /// `SquadExtras_MarketPick`.
    MarketPick(u16, u16),
    /// `SquadExtras_Left`, the name's bytes.
    Left(u16, u16, [u8; NAME_BYTES]),
    /// `SquadExtras_OwnLeaving`.
    OwnLeaving(u16),
    /// `SquadExtras_JobChange`.
    JobChange,
    /// `SquadExtras_Bought`, the name's bytes.
    Bought(u16, u16, [u8; NAME_BYTES]),
}

/// What a call answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SquadAnswer {
    /// Nothing.
    None,
    /// A number.
    Number(i32),
    /// A record, none for `NULL`.
    Record(Option<[u8; PLAYER_BYTES]>),
    /// A long bench's player: his index and record, none for `NULL`.
    Bench(Option<(u16, [u8; PLAYER_BYTES])>),
}

impl Oracle {
    /// `ops` in turn on the career `career` and the departed list `departed` in the world
    /// `setup`, the session's copies of the clubs' players past their 16 none: each answer, the
    /// career and the list after.
    #[must_use]
    pub fn squad_extras(
        &mut self,
        setup: &SquadSetup,
        (career, departed): (&SquadCareer, &DepartedRaw),
        ops: &[SquadOp],
    ) -> (Vec<SquadAnswer>, SquadCareer, DepartedRaw) {
        ffi::squad_extras::apply(setup, (career, departed), ops)
    }

    /// Upstream's `CpuRepl_AfterSale(team, slot)` (src/cpu_repl.c, M8 #6d2) on the career's
    /// globals as they are, a season's game or a career's, FROM SQUAD or not, in the world
    /// `setup` and the departed list `departed`, the session's copies of the clubs' players past
    /// their 16 none, its teams upstream's `GetTeamPointer`'s: what the computer clubs'
    /// replacements and the departed list are after; or its halt.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn replace_sold(
        &mut self,
        setup: &SquadSetup,
        (from_squad, departed): (bool, &DepartedRaw),
        (team, slot): (u16, u16),
        season: bool,
    ) -> Result<Replaced, u16> {
        ffi::squad_extras::replace_sold(setup, (from_squad, departed), (team, slot), season)
    }
}

/// What a sale's replacement left (`CpuRepl_AfterSale`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replaced {
    /// Whether a club's player past its 16 took the hole.
    pub replaced: bool,
    /// The computer clubs' replacements' players used: each club and its mask.
    pub used: Vec<(u16, u16)>,
    /// The departed list.
    pub departed: DepartedRaw,
}
