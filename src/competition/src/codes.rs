//! The codes of a competition's fields: how far its menus are; and the game's kind.

use openswos_common::{code_enum, code_field};

/// The legs of a tie of two legs, in the rules' and the records' counts (a byte).
pub(crate) const TWO_LEGS: u8 = 2;

code_enum! {
    /// The groups a competition is (`hasGroups`): a tournament's stage, or none's.
    pub enum Groups: i16 {
        /// No stage: a league or a cup of its own.
        None = 0,
        /// A stage of a tournament, another to follow.
        Stage = 1,
        /// A tournament's last stage.
        LastStage = 2,
        /// A stage done, not to advance again (`0xFFFF`).
        NotAdvancing = -1,
    }
}

code_field!(Groups: i16);

code_enum! {
    /// What a cup's menu offers next (`menuState`).
    pub enum CupMenuStep: i16 {
        /// The round's matches.
        Matches = 0,
        /// The round's second legs, to arrange.
        SecondLegs = 1,
        /// The next round's draw.
        Draw = 2,
        /// The round's replays.
        Replays = 3,
        /// The next round.
        NextRound = 4,
        /// The tournament's stage's end.
        StageEnd = 5,
        /// The cup's end.
        CupEnd = 6,
    }
}

code_field!(CupMenuStep: i16);

code_enum! {
    /// Whether a competition is in play (`isActive`; a slot's `competitionOver`).
    pub enum Activity: u16 {
        /// Not begun, or left.
        Idle = 0,
        /// In play.
        InPlay = 1,
        /// Over.
        Over = 2,
    }
}

code_field!(Activity: u16);

code_enum! {
    /// The kind of game played (`_gameType`, include/game_types.h's `GAME_TYPE_*`).
    pub enum GameKind: u16 {
        /// None: a friendly, a training match, the menus (`GAME_TYPE_NO_GAME`).
        None = 0,
        /// A competition of the player's own (`GAME_TYPE_DIY_COMPETITION`).
        Diy = 1,
        /// A preset competition (`GAME_TYPE_PRESET_COMPETITION`).
        Preset = 2,
        /// A season (`GAME_TYPE_SEASON`).
        Season = 3,
        /// A career (`GAME_TYPE_CAREER`).
        Career = 4,
    }
}

code_enum! {
    /// How far a file's run is (`started`).
    pub enum FileRun: u8 {
        /// Not started: a new career, an older save.
        None = 0,
        /// Its pools' first order set this season end.
        Starting = 1,
        /// Run.
        Run = 2,
    }
}

/// The career club's identity in a competition: a standings row's, a cup fixture's
/// (`&_careerTeam`).
pub const CAREER_CLUB: i32 = -1;
