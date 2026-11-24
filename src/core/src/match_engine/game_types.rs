//! The match's codes (upstream include/game_types.h): its states.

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
    pub fn of_word(code: u16) -> Option<Self> {
        u8::try_from(code)
            .ok()
            .and_then(|code| Self::try_from(code).ok())
    }
}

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
}
