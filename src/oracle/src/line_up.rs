//! Who plays each side of a game (upstream src/game_init.c `SetupPlayers`): the line-up's menu
//! (`ShowPlayMatchMenu`) answered from a script, each prompt recorded, the globals the line-up
//! writes read back.

use crate::Oracle;
use crate::ffi;
use crate::match_call::TEAM_RECORD;

/// What `SetupPlayers` writes, as upstream's words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineUpWords {
    /// The top side's player, coach and coach flag (`_topTeamPlayerNo`, `_topTeamCoachNo`,
    /// `_pl1Coach`).
    pub top: (u16, u16, u16),
    /// The bottom side's (`_bottomTeamPlayerNo`, `_bottomTeamCoachNo`, `_pl2Coach`).
    pub bottom: (u16, u16, u16),
    /// `_twoPlayers`.
    pub two_players: u16,
    /// `_pl1Tactics`, `_pl2Tactics`.
    pub tactics: [u16; 2],
    /// `_aiInjurySubsTeam1Allowed`, `_aiInjurySubsTeam2Allowed`.
    pub ai_injury_subs: [u8; 2],
    /// `_careerTeamCoachOnly`.
    pub coach_only: u16,
    /// `_isCareer`.
    pub is_career: u16,
    /// `_exitGameFlag`.
    pub exit: u16,
    /// `_gameCanceled`.
    pub canceled: u16,
    /// `_team1SelectedPlayerIndex`, `_team2SelectedPlayerIndex`.
    pub picked: [u16; 2],
}

/// A scripted answer of the line-up's menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuReply {
    /// The game left (`_exitGameFlag` set).
    Left,
    /// The player who takes the side (the menu's answer) and the career's club coached only
    /// (`_careerTeamCoachOnly`).
    Taken(u16, bool),
}

/// A prompt of the line-up's menu: its controls' flags, bench, excluded entries, first player's
/// flag, squad changes, and the side asked about (0 the game's first, by its record).
pub type MenuPrompt = (i16, i16, i16, i16, i16, usize);

/// What `SetupPlayers` is called with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineUpSetup {
    /// The sides' team files' records, the game's first's first.
    pub records: [[u8; TEAM_RECORD]; 2],
    /// The side played from the career's club (`_careerTeam`), if one.
    pub career_club: Option<usize>,
    /// A career's game (`_gameType` 4, not a national selector's), else a DIY competition's.
    pub career_game: bool,
    /// `_selTeamNumber`.
    pub sel_team_number: u16,
    /// `maxSubs`, `excludeFlags`, `allowSquadChanges`, `mode`.
    pub params: (i16, i16, i16, i16),
    /// The globals before.
    pub before: LineUpWords,
    /// The menu's answers, in turn.
    pub replies: Vec<MenuReply>,
}

impl Oracle {
    /// `SetupPlayers` of `setup`: the globals after and the prompts the menu was asked.
    pub fn set_up_players(&mut self, setup: &LineUpSetup) -> (LineUpWords, Vec<MenuPrompt>) {
        ffi::line_up::set_up_players(setup)
    }
}
