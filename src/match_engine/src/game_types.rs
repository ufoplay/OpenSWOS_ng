//! The match's codes (upstream include/game_types.h): its states, a player's states.

/// The match's state (`_gameState`, `_gameStatePl`; `ST_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GameState {
    /// `ST_PLAYERS_TO_INITIAL_POSITIONS`.
    PlayersToInitialPositions = 0,
    /// `ST_GOAL_OUT_LEFT`.
    GoalOutLeft = 1,
    /// `ST_GOAL_OUT_RIGHT`.
    GoalOutRight = 2,
    /// `ST_KEEPER_HOLDS_BALL`.
    KeeperHoldsBall = 3,
    /// `ST_CORNER_LEFT`.
    CornerLeft = 4,
    /// `ST_CORNER_RIGHT`.
    CornerRight = 5,
    /// `ST_FREE_KICK_LEFT1`.
    FreeKickLeft1 = 6,
    /// `ST_FREE_KICK_LEFT2`.
    FreeKickLeft2 = 7,
    /// `ST_FREE_KICK_LEFT3`.
    FreeKickLeft3 = 8,
    /// `ST_FREE_KICK_CENTER`.
    FreeKickCenter = 9,
    /// `ST_FREE_KICK_RIGHT1`.
    FreeKickRight1 = 10,
    /// `ST_FREE_KICK_RIGHT2`.
    FreeKickRight2 = 11,
    /// `ST_FREE_KICK_RIGHT3`.
    FreeKickRight3 = 12,
    /// `ST_FOUL`.
    Foul = 13,
    /// `ST_PENALTY`.
    Penalty = 14,
    /// `ST_THROW_IN_FORWARD_RIGHT`.
    ThrowInForwardRight = 15,
    /// `ST_THROW_IN_CENTER_RIGHT`.
    ThrowInCenterRight = 16,
    /// `ST_THROW_IN_BACK_RIGHT`.
    ThrowInBackRight = 17,
    /// `ST_THROW_IN_FORWARD_LEFT`.
    ThrowInForwardLeft = 18,
    /// `ST_THROW_IN_CENTER_LEFT`.
    ThrowInCenterLeft = 19,
    /// `ST_THROW_IN_BACK_LEFT`.
    ThrowInBackLeft = 20,
    /// `ST_STARTING_GAME`.
    StartingGame = 21,
    /// `ST_CAMERA_GOING_TO_SHOWERS`.
    CameraGoingToShowers = 22,
    /// `ST_GOING_TO_HALFTIME`.
    GoingToHalftime = 23,
    /// `ST_PLAYERS_GOING_TO_SHOWER`.
    PlayersGoingToShower = 24,
    /// `ST_RESULT_ON_HALFTIME`.
    ResultOnHalftime = 25,
    /// `ST_RESULT_AFTER_THE_GAME`.
    ResultAfterTheGame = 26,
    /// `ST_FIRST_EXTRA_STARTING`.
    FirstExtraStarting = 27,
    /// `ST_FIRST_EXTRA_ENDED`.
    FirstExtraEnded = 28,
    /// `ST_FIRST_HALF_ENDED`.
    FirstHalfEnded = 29,
    /// `ST_GAME_ENDED`.
    GameEnded = 30,
    /// `ST_PENALTIES`.
    Penalties = 31,
}

/// A game state code that is none of the match's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidGameState(pub u8);

openswos_common::byte_enum!(
    GameState,
    InvalidGameState,
    [
        PlayersToInitialPositions,
        GoalOutLeft,
        GoalOutRight,
        KeeperHoldsBall,
        CornerLeft,
        CornerRight,
        FreeKickLeft1,
        FreeKickLeft2,
        FreeKickLeft3,
        FreeKickCenter,
        FreeKickRight1,
        FreeKickRight2,
        FreeKickRight3,
        Foul,
        Penalty,
        ThrowInForwardRight,
        ThrowInCenterRight,
        ThrowInBackRight,
        ThrowInForwardLeft,
        ThrowInCenterLeft,
        ThrowInBackLeft,
        StartingGame,
        CameraGoingToShowers,
        GoingToHalftime,
        PlayersGoingToShower,
        ResultOnHalftime,
        ResultAfterTheGame,
        FirstExtraStarting,
        FirstExtraEnded,
        FirstHalfEnded,
        GameEnded,
        Penalties,
    ]
);

impl GameState {
    /// The state of word `code` (the state's registers are words), none for a code of no state.
    #[must_use]
    pub(crate) fn of_word(code: u16) -> Option<Self> {
        u8::try_from(code)
            .ok()
            .and_then(|code| Self::try_from(code).ok())
    }
}

/// Whether the ball is in play (`_gameStatePl`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayState {
    /// `ST_GAME_IN_PROGRESS`.
    InProgress,
    /// `ST_STOPPED`.
    Stopped,
    /// `ST_WAITING_ON_PLAYER`: a restart's taker awaited.
    WaitingOnPlayer,
}

/// `ST_GAME_IN_PROGRESS`'s code.
const IN_PROGRESS: u16 = 100;

/// `ST_STOPPED`'s code.
const STOPPED: u16 = 101;

/// `ST_WAITING_ON_PLAYER`'s code.
const WAITING_ON_PLAYER: u16 = 102;

impl PlayState {
    /// The play state of word `code`, none for another code.
    #[must_use]
    pub(crate) const fn of_word(code: u16) -> Option<Self> {
        match code {
            IN_PROGRESS => Some(Self::InProgress),
            STOPPED => Some(Self::Stopped),
            WAITING_ON_PLAYER => Some(Self::WaitingOnPlayer),
            _ => None,
        }
    }

    /// Its word.
    #[must_use]
    pub const fn word(self) -> u16 {
        match self {
            Self::InProgress => IN_PROGRESS,
            Self::Stopped => STOPPED,
            Self::WaitingOnPlayer => WAITING_ON_PLAYER,
        }
    }
}

/// A player's state (`Sprite.playerState`; `PL_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PlayerState {
    /// `PL_NORMAL`.
    Normal = 0,
    /// `PL_TACKLING`.
    Tackling = 1,
    /// `PL_TACKLED`.
    Tackled = 3,
    /// `PL_GOALIE_CATCHING_BALL`.
    GoalieCatchingBall = 4,
    /// `PL_THROW_IN`.
    ThrowIn = 5,
    /// `PL_GOALIE_DIVING_HIGH`.
    GoalieDivingHigh = 6,
    /// `PL_GOALIE_DIVING_LOW`.
    GoalieDivingLow = 7,
    /// `PL_STATIC_HEADING`.
    StaticHeading = 8,
    /// `PL_JUMP_HEADING`.
    JumpHeading = 9,
    /// `PL_DOWN`.
    Down = 10,
    /// `PL_GOALIE_CLAIMED`.
    GoalieClaimed = 11,
    /// `PL_BOOKED`.
    Booked = 12,
    /// `PL_ROLLING_INJURED`.
    RollingInjured = 13,
    /// `PL_SAD`.
    Sad = 14,
    /// `PL_HAPPY`.
    Happy = 15,
}

/// A player state code that is none of a player's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPlayerState(pub u8);

openswos_common::byte_enum!(
    PlayerState,
    InvalidPlayerState,
    [
        Normal,
        Tackling,
        Tackled,
        GoalieCatchingBall,
        ThrowIn,
        GoalieDivingHigh,
        GoalieDivingLow,
        StaticHeading,
        JumpHeading,
        Down,
        GoalieClaimed,
        Booked,
        RollingInjured,
        Sad,
        Happy,
    ]
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_is_its_code() {
        assert_eq!(
            GameState::of_word(0),
            Some(GameState::PlayersToInitialPositions)
        );
        assert_eq!(GameState::of_word(31), Some(GameState::Penalties));
        assert_eq!(GameState::of_word(32), None);
        assert_eq!(GameState::of_word(0x100), None);
        assert_eq!(u8::from(GameState::ResultOnHalftime), 25);
    }

    #[test]
    fn a_play_state_is_its_code() {
        assert_eq!(PlayState::of_word(100), Some(PlayState::InProgress));
        assert_eq!(PlayState::of_word(101), Some(PlayState::Stopped));
        assert_eq!(PlayState::of_word(0), None);
        assert_eq!(PlayState::Stopped.word(), STOPPED);
    }

    #[test]
    fn a_player_s_state_is_its_code() {
        assert_eq!(PlayerState::try_from(15), Ok(PlayerState::Happy));
        assert_eq!(PlayerState::try_from(2), Err(InvalidPlayerState(2)));
        assert_eq!(u8::from(PlayerState::Tackled), 3);
    }
}
