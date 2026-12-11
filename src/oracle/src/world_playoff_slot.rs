//! The career club's contest in the career's slot 4 (M8 #6i8; upstream src/world_playoff.c
//! `make_record`, `WorldPlayoff_RestoreSlot`, `WorldPlayoff_CareerLeagueEnded`): its record built
//! or restored over the state, the names and the header play-off a test writes; the league's end
//! over a division's final table, the career's slot calls recorded (the contest put into slot
//! 4, a group contest into slot 3). World 2026-27's tables answer the play-offs' specs, the
//! leagues' rules and levels.

use crate::Oracle;
use crate::conti_season::RecordBytes;
use crate::ffi;
use crate::play::Teams;
use crate::running::IMAGE_LEN;
use crate::world_playoff::{EarlySeason, EarlySetup};
use crate::world_playoff_hooks::PlayState;

/// A cup record's rounds' rules (`roundRuleFlags[6]`).
pub const ROUND_RULES: usize = 6;

/// A cup record's clubs (`teamSeedList[32]`).
pub const CLUBS: usize = 32;

/// The contests' names the records take (`s_tieName`, `s_pName`, `s_kName`, `s_kShort`).
pub type HeldNames = [Vec<u8>; 4];

/// The career club's contest's record (`s_rec`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotRecord {
    /// `compId`.
    pub comp_id: u8,
    /// `type`.
    pub kind: i8,
    /// `teamNumber`.
    pub team_number: i8,
    /// `beginMonth`, `endMonth`.
    pub weeks: [i8; 2],
    /// `reserved1`, `isPlayoff`, `reserved2`, `seedReorderFlag`.
    pub flags: [i8; 4],
    /// `numRoundsOverride`.
    pub rounds_override: i8,
    /// `teams`.
    pub teams: i8,
    /// `awayGoalsMode`.
    pub away_goals: i8,
    /// `subsAndPointsForWin`.
    pub substitutes: i8,
    /// `roundStringBase`.
    pub round_string_base: i8,
    /// `roundRuleFlags`.
    pub round_rules: [i8; ROUND_RULES],
    /// `name`, to their 0.
    pub names: [Vec<u8>; 2],
    /// `teamSeedList`, each `{country, ordinal}` a word, the country high.
    pub clubs: [u16; CLUBS],
}

/// What the record's build reads: the state, the names held, the header play-off's
/// (`_div1Playoffs`: `beginMonth`, `endMonth`, `subsAndMaxSubs`), the career club's file
/// (`_careerTeam`'s).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotSetup {
    /// `g_worldPlayoff` (its early tables zero).
    pub state: PlayState,
    /// The names held.
    pub names: HeldNames,
    /// The header play-off's weeks and substitutes.
    pub header: (i8, i8, i8),
    /// The career club's file.
    pub club_file: u8,
}

/// The record built (`make_record`) or restored (`WorldPlayoff_RestoreSlot`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotAfter {
    /// `s_rec` (zero before).
    pub record: SlotRecord,
    /// The names held after.
    pub names: HeldNames,
    /// `_diyCompetitionPtr` the record after (null before), `_diyCompetitionTablePtr` null.
    pub in_slot: (bool, bool),
}

/// The league's end's setup: the record's (the state, the names, the header, the career
/// club's file: its league's country), `_selTeamNumber` (`_careerTeam`'s word too) and its
/// global number, the world's seasons, the division (`_currentDivisionIndex`) and its
/// competition (`_diyCompetitionStart`: its teams the selected ones and the career club), the
/// other divisions' seasons simulated early, the league cup's winner before and after it is
/// played early, slot 4 holding another contest (`_diyCompetitionPtr`), the calendar's entry's
/// key now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeagueEndSetup {
    /// The record's setup.
    pub slot: SlotSetup,
    /// `_selTeamNumber`.
    pub club: u16,
    /// `g_worldCups.seasons`.
    pub seasons: u8,
    /// `_currentDivisionIndex`.
    pub division: u16,
    /// The division's competition.
    pub image: Box<[u8; IMAGE_LEN]>,
    /// Its teams (their names and global numbers; the career club's).
    pub teams: Teams,
    /// The selected teams' words.
    pub words: Vec<u16>,
    /// The other divisions' seasons.
    pub early_seasons: Vec<EarlySeason>,
    /// `WorldCups_LeagueCupWinner` before the cup is played early.
    pub cup_winner: u16,
    /// After (`WorldCups_PlayLeagueCupEarly`, the stub's: when none before).
    pub early_cup_winner: u16,
    /// `_diyCompetitionPtr` another contest's.
    pub slot_taken: bool,
    /// `_quaternaryCompetitionPtr` another contest's (the European cups' slot taken).
    pub euro_slot_taken: bool,
    /// The calendar's entry's `sortKey`.
    pub key: u8,
}

/// What the league's end left: its return, the state, its early tables, the names held, the
/// record set into slot 4 (none when none is), the slots retired and set, in turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeagueEndAfter {
    /// `WorldPlayoff_CareerLeagueEnded`'s return.
    pub result: i32,
    /// The state.
    pub state: PlayState,
    /// Its early tables.
    pub early: EarlySetup,
    /// The names held.
    pub names: HeldNames,
    /// `s_rec` when set into slot 4.
    pub record: Option<SlotRecord>,
    /// The slots retired.
    pub retired: Vec<u8>,
    /// The slots set.
    pub set: Vec<u16>,
    /// `s_groups` when set into the European cups' slot (`GROUPS_INDEX`).
    pub groups: Option<RecordBytes>,
    /// The indices the European cups' slot was asked to take contests at, in turn.
    pub selected: Vec<u16>,
}

/// What a loaded career's contest of groups gives back (`WorldPlayoff_GroupsRecord`): its
/// record, none for none; the names held after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupsAfter {
    /// The record answered.
    pub record: Option<RecordBytes>,
    /// The names held.
    pub names: HeldNames,
}

impl Oracle {
    /// Upstream's contest's record over `setup`: built (`make_record`) or a loaded career's
    /// (`restore`: `WorldPlayoff_RestoreSlot`); the globals put back after.
    #[must_use]
    pub fn world_playoff_slot_record(&mut self, setup: &SlotSetup, restore: bool) -> SlotAfter {
        ffi::world_playoff::slot::record(setup, restore)
    }

    /// Upstream's league's end over `setup` (`WorldPlayoff_CareerLeagueEnded`); the globals put
    /// back after.
    #[must_use]
    pub fn world_playoff_league_end(&mut self, setup: &LeagueEndSetup) -> LeagueEndAfter {
        ffi::world_playoff::slot::league_end(setup)
    }

    /// Upstream's loaded career's contest of groups over `setup` (`WorldPlayoff_GroupsRecord`);
    /// the globals put back after.
    #[must_use]
    pub fn world_playoff_groups_record(&mut self, setup: &SlotSetup) -> GroupsAfter {
        ffi::world_playoff::slot::groups_record(setup)
    }
}
