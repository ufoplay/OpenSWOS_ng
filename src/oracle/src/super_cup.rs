//! A world's Super Cups (upstream src/world_supercup.c, M8 #6e3b: World 2026-27's ten), compiled
//! with its functions and its state renamed `upstream_*`: the oracle's stubs of their names
//! answer the other units (the save's state none). A test runs upstream's in World 2026-27
//! (`World_SuperCups` its baked table), the career around it its own: the game, the world's
//! seasons, the career club, the play-offs' slot's holder, a world play-off, the contest of a
//! tie decided, the calendar's first key, the season end's top table, the SEASON WINNERS page.
//! The career's slot calls are recorded. The cups' state is upstream's own between calls (a
//! test's case resets it, or loads a state).

use crate::Oracle;
use crate::ffi;
use crate::level_cup::CupDRecord;

/// The Super Cups the state keeps clubs for (`WORLD_SUPERCUPS_MAX`).
pub const SUPER_CUPS: usize = 16;

/// A top division's places kept (`WORLD_SUPERCUP_TABLE`).
pub const TABLE: usize = 24;

/// The SEASON WINNERS page's entries (`SR_WINNERS_MAX`).
pub const WINNERS: usize = 40;

/// What a season end kept for a Super Cup (`WorldSuperCupKept`), as upstream holds it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeptRaw {
    /// `season`.
    pub season: u8,
    /// `n`.
    pub clubs: u8,
    /// `table`.
    pub table: [u16; TABLE],
    /// `cupSeason`.
    pub cup_season: u8,
    /// `cup`.
    pub cup: [u16; 2],
}

/// The Super Cups' state (`WorldSuperCupState`), as upstream holds it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SuperCupRaw {
    /// `kept`, [`SUPER_CUPS`] of them.
    pub kept: Vec<KeptRaw>,
    /// `holdSeason`.
    pub hold_season: u8,
    /// `hold`.
    pub hold: [u16; 3],
    /// `season`.
    pub season: u8,
    /// `entry`.
    pub entry: u8,
    /// `round`.
    pub round: u8,
    /// `won`.
    pub won: u8,
    /// `other`.
    pub other: u16,
    /// `winner`.
    pub winner: u16,
    /// `uSeason`.
    pub u_season: u8,
    /// `uState`.
    pub u_state: u8,
    /// `uWon`.
    pub u_won: u8,
    /// `uWinner`.
    pub u_winner: u16,
    /// `built`.
    pub built: u8,
    /// `final`.
    pub is_final: u8,
    /// `week`.
    pub week: u8,
    /// `teamA`, `teamB`.
    pub teams: [u16; 2],
    /// `last`.
    pub last: u8,
}

/// The SEASON WINNERS page (`g_leagueWinners`): its season, its entries' type, index and team.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WinnersRaw {
    /// `season`.
    pub season: u8,
    /// `e`, `n` of them: `type`, `idx`, `team`.
    pub entries: Vec<(u8, u8, u16)>,
}

/// What the play-offs' slot holds (`_diyCompetitionPtr`) and the other world cups' answers about
/// it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SuperCupSlot {
    /// Nothing.
    #[default]
    Empty,
    /// The Super Cups' record (`s_rec`).
    Own,
    /// The level cup's tie: decided (`CupD_InSlot4` 1) or to play (2), its decided week
    /// (`CupD_DecidedWeek`).
    LevelCup {
        /// Decided.
        decided: bool,
        /// `CupD_DecidedWeek`.
        week: i32,
    },
    /// The first season's cup's tie: decided (`Ic2026_InSlot4` 1) or to play (2).
    FirstSeasonCup {
        /// Decided.
        decided: bool,
    },
    /// Another contest.
    Held,
}

/// The career around the cups.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SuperCupSetup {
    /// A club's career (`_gameType` 4), else another game (0).
    pub career_game: bool,
    /// A national team's manager (`_isNationalSelector`).
    pub national_selector: bool,
    /// The world's seasons played (`g_worldCups.seasons`).
    pub seasons: u8,
    /// The career club's team word, the file high (`_careerTeam`'s `countryNumber`,
    /// `teamOrdinal`).
    pub club: u16,
    /// A world play-off holds the play-offs' slot (`g_worldPlayoff.kind`).
    pub world_playoff: bool,
    /// The play-offs' slot's holder.
    pub slot: SuperCupSlot,
    /// The contest of a tie decided (`_diyCompetitionStart`'s `field_2E`).
    pub comp_id: u8,
    /// The calendar's first entry's key, none without entries (`_teamSelectionKeyCache`).
    pub first_key: Option<u8>,
    /// The season end's top division's table (`LeaguePlayoffs_TopTable`'s).
    pub top_table: Vec<u16>,
    /// The SEASON WINNERS page.
    pub winners: WinnersRaw,
}

/// An upstream function of the Super Cups'.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuperCupOp {
    /// `SuperCup_Reset`.
    Reset,
    /// `SuperCup_TableEnded(country)`.
    TableEnded(u8),
    /// `SuperCup_CupEnded(country, winner, finalist)`.
    CupEnded(u8, u16, u16),
    /// `SuperCup_HoldersEnded(cl, el, ecl)`.
    HoldersEnded(u16, u16, u16),
    /// `SuperCup_SeasonStart`.
    SeasonStart,
    /// `SuperCup_Step(week)`.
    Step(u16),
    /// `SuperCup_TieDecided(team1, team2, team2Won)`.
    TieDecided(u16, u16, i32),
    /// `SuperCup_UefaTie`.
    UefaTie,
    /// `SuperCup_InSlot4`.
    InSlot4,
    /// `SuperCup_RestoreSlot`.
    RestoreSlot,
    /// `SuperCup_RowNames(top, bottom)`.
    RowNames(u16, u16),
    /// `SuperCup_RoundStringIndex(compId)`.
    RoundStringIndex(u8),
    /// `SuperCup_RecordLine(uefa)`.
    RecordLine(i32),
    /// `SuperCup_RecordKind(line)`.
    RecordKind(Vec<u8>),
    /// `SuperCup_WinnersLine(&winner)`.
    WinnersLine,
    /// The state written (a loaded save's).
    Load(SuperCupRaw),
}

/// What upstream's call did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuperCupAnswer {
    /// Its number: the slot's tie, the UEFA tie, a round's name, a line's kind; 0 for none.
    pub number: i32,
    /// The text answered (a record's or the winners' line), none for none.
    pub text: Option<Vec<u8>>,
    /// The names answered (`SuperCup_RowNames`), none for none.
    pub names: Option<[Vec<u8>; 2]>,
    /// `SuperCup_WinnersLine`'s winner written, none when it wrote none.
    pub winner: Option<u16>,
    /// The slots set, with their records, in turn.
    pub set: Vec<(u16, CupDRecord)>,
    /// The slots retired, in turn.
    pub retired: Vec<u8>,
    /// The record a restore put in the play-offs' slot, none.
    pub restored: Option<CupDRecord>,
    /// The state after.
    pub state: SuperCupRaw,
}

impl Oracle {
    /// `op` in the career `setup`, on upstream's own Super Cups' state.
    #[must_use]
    pub fn super_cup(&mut self, setup: &SuperCupSetup, op: &SuperCupOp) -> SuperCupAnswer {
        ffi::super_cup::apply(setup, op)
    }
}
