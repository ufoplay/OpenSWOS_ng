//! Where each player goes for a restart (upstream src/swos_data_typed_stubs.c's
//! `_topBallOutOfPlayPositions`, `_bottomBallOutOfPlayPositions` and the tables they point
//! at, generated from upstream's C): by the game's state, the place of each ordinal, 1 to 11,
//! as offsets on the top team's side. An x of [`FROM_BALL`] or more away from 0 is from the
//! ball (the rest of it, signed), [`BY_TACTICS`] leaves him to his tactics.

use super::super::game_types::GameState;

/// The game's states, each a table's entry.
const GAME_STATES: usize = 32;

/// A table's places: x and y of each ordinal.
pub(super) type Positions = [(i16, i16); 11];

/// A place's x from which it is from the ball (and minus it, to it).
pub(super) const FROM_BALL: i16 = 1000;

/// A place's x that leaves the player to his tactics.
pub(super) const BY_TACTICS: i16 = 22222;

/// The places of `state` for the top team's table (`top`) or the bottom's, none for a state
/// without one.
pub(super) fn positions(top: bool, state: GameState) -> Option<&'static Positions> {
    let table = if top { &TOP } else { &BOTTOM };
    table[usize::from(u8::from(state))]
}

/// `_bottomCornerLeftPositions`.
const BOTTOM_CORNER_LEFT: Positions = [
    (250, 5),
    (100, 600),
    (200, 277),
    (300, 277),
    (490, 600),
    (150, 500),
    (250, 600),
    (350, 500),
    (450, 555),
    (210, 611),
    (290, 611),
];

/// `_topCornerLeftPositions`.
const TOP_CORNER_LEFT: Positions = [
    (250, 2),
    (175, 38),
    (225, 22),
    (275, 22),
    (325, 38),
    (150, 111),
    (200, 55),
    (300, 83),
    (400, 166),
    (200, 300),
    (300, 300),
];

/// `_bottomCornerRightPositions`.
const BOTTOM_CORNER_RIGHT: Positions = [
    (250, 5),
    (10, 600),
    (200, 277),
    (300, 277),
    (400, 277),
    (50, 555),
    (150, 500),
    (250, 600),
    (350, 500),
    (210, 611),
    (290, 611),
];

/// `_topCornerRightPositions`.
const TOP_CORNER_RIGHT: Positions = [
    (250, 2),
    (175, 38),
    (225, 22),
    (275, 22),
    (325, 38),
    (100, 166),
    (200, 83),
    (300, 55),
    (350, 111),
    (200, 300),
    (300, 300),
];

/// `_bottomGoalOutLeftPositions`.
const BOTTOM_GOAL_OUT_LEFT: Positions = [
    (290, 10),
    (100, 166),
    (200, 133),
    (300, 133),
    (400, 166),
    (100, 355),
    (200, 277),
    (300, 277),
    (400, 355),
    (200, 444),
    (300, 444),
];

/// `_topGoalOutLeftPositions`.
const TOP_GOAL_OUT_LEFT: Positions = [
    (250, 11),
    (100, 144),
    (200, 144),
    (300, 144),
    (400, 144),
    (100, 244),
    (200, 277),
    (300, 277),
    (400, 244),
    (200, 444),
    (300, 444),
];

/// `_bottomGoalOutRightPositions`.
const BOTTOM_GOAL_OUT_RIGHT: Positions = [
    (210, 10),
    (100, 166),
    (200, 133),
    (300, 133),
    (400, 166),
    (100, 355),
    (200, 277),
    (300, 277),
    (400, 355),
    (200, 444),
    (300, 444),
];

/// `_topGoalOutRightPositions`.
const TOP_GOAL_OUT_RIGHT: Positions = [
    (250, 11),
    (100, 144),
    (200, 144),
    (300, 144),
    (400, 144),
    (100, 244),
    (200, 277),
    (300, 277),
    (400, 244),
    (200, 444),
    (300, 444),
];

/// `_bottomKeeperHoldsBallPositions`.
const BOTTOM_KEEPER_HOLDS_BALL: Positions = [
    (1000, 0),
    (100, 166),
    (200, 133),
    (300, 133),
    (400, 166),
    (100, 355),
    (200, 277),
    (300, 277),
    (400, 355),
    (200, 444),
    (300, 444),
];

/// `_topKeeperHoldsBallPositions`.
const TOP_KEEPER_HOLDS_BALL: Positions = [
    (250, 11),
    (100, 144),
    (200, 144),
    (300, 144),
    (400, 144),
    (100, 244),
    (200, 277),
    (300, 277),
    (400, 244),
    (200, 444),
    (300, 444),
];

/// `_bottomStartingPositions`.
const BOTTOM_STARTING: Positions = [
    (250, 1),
    (100, 155),
    (200, 133),
    (300, 133),
    (400, 155),
    (60, 320),
    (190, 244),
    (310, 244),
    (355, 320),
    (220, 320),
    (260, 316),
];

/// `_topStartingPositions`.
const TOP_STARTING: Positions = [
    (250, 11),
    (120, 133),
    (210, 133),
    (290, 133),
    (380, 133),
    (90, 244),
    (220, 200),
    (280, 200),
    (410, 244),
    (200, 277),
    (300, 277),
];

/// `_topFreeKickCenterPositions`.
const TOP_FREE_KICK_CENTER: Positions = [
    (250, 2),
    (-1015, -54),
    (-1005, -55),
    (1005, -55),
    (1015, -54),
    (-1080, 20),
    (-1050, -55),
    (1060, -45),
    (1070, 40),
    (22222, 22222),
    (22222, 22222),
];

/// `_bottomFreeKickCenterPositions`.
const BOTTOM_FREE_KICK_CENTER: Positions = [
    (250, 5),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (-1090, 20),
    (-1035, -35),
    (1020, -60),
    (1120, 30),
    (-1020, -10),
    (1040, -15),
];

/// `_topFreeKickRight3Positions`.
const TOP_FREE_KICK_RIGHT3: Positions = [
    (250, 2),
    (290, 22),
    (220, 27),
    (-1048, -29),
    (-1043, -37),
    (160, 88),
    (160, 50),
    (250, 27),
    (310, 22),
    (22222, 22222),
    (22222, 22222),
];

/// `_bottomFreeKickRight3Positions`.
const BOTTOM_FREE_KICK_RIGHT3: Positions = [
    (250, 5),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (-1000, -15),
    (1030, -25),
    (200, 500),
    (340, 522),
    (220, 605),
    (260, 611),
];

/// `_topFreeKickLeft1Positions`.
const TOP_FREE_KICK_LEFT1: Positions = [
    (250, 2),
    (1043, -37),
    (1048, -29),
    (280, 27),
    (210, 22),
    (190, 22),
    (250, 27),
    (340, 50),
    (340, 88),
    (22222, 22222),
    (22222, 22222),
];

/// `_bottomFreeKickLeft1Positions`.
const BOTTOM_FREE_KICK_LEFT1: Positions = [
    (250, 5),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (160, 522),
    (300, 500),
    (-1030, -25),
    (1000, -15),
    (240, 611),
    (280, 605),
];

/// `_topFreeKickRight2Positions`.
const TOP_FREE_KICK_RIGHT2: Positions = [
    (250, 2),
    (-1048, -26),
    (-1043, -31),
    (-1037, -36),
    (-1030, -41),
    (190, 11),
    (220, 38),
    (250, 33),
    (300, 22),
    (22222, 22222),
    (22222, 22222),
];

/// `_bottomFreeKickRight2Positions`.
const BOTTOM_FREE_KICK_RIGHT2: Positions = [
    (250, 5),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (-1000, -15),
    (1030, -25),
    (250, 411),
    (340, 522),
    (220, 611),
    (260, 611),
];

/// `_topFreeKickLeft2Positions`.
const TOP_FREE_KICK_LEFT2: Positions = [
    (250, 2),
    (1030, -41),
    (1037, -36),
    (1043, -31),
    (1048, -26),
    (200, 22),
    (250, 33),
    (280, 38),
    (310, 11),
    (22222, 22222),
    (22222, 22222),
];

/// `_bottomFreeKickLeft2Positions`.
const BOTTOM_FREE_KICK_LEFT2: Positions = [
    (250, 5),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (160, 522),
    (250, 411),
    (-1030, -25),
    (1000, -15),
    (240, 611),
    (280, 611),
];

/// `_topFreeKickRight1Positions`.
const TOP_FREE_KICK_RIGHT1: Positions = [
    (250, 2),
    (-1038, -44),
    (-1031, -47),
    (-1023, -50),
    (-1014, -53),
    (190, 11),
    (220, 38),
    (250, 33),
    (300, 22),
    (22222, 22222),
    (22222, 22222),
];

/// `_bottomFreeKickRight1Positions`.
const BOTTOM_FREE_KICK_RIGHT1: Positions = [
    (250, 5),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (-1000, -15),
    (1030, -25),
    (250, 411),
    (340, 522),
    (220, 611),
    (260, 611),
];

/// `_topFreeKickLeft3Positions`.
const TOP_FREE_KICK_LEFT3: Positions = [
    (250, 2),
    (1014, -53),
    (1023, -50),
    (1031, -47),
    (1038, -44),
    (200, 22),
    (250, 33),
    (280, 38),
    (310, 11),
    (22222, 22222),
    (22222, 22222),
];

/// `_bottomFreeKickLeft3Positions`.
const BOTTOM_FREE_KICK_LEFT3: Positions = [
    (250, 5),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (160, 522),
    (250, 411),
    (-1030, -25),
    (1000, -15),
    (240, 611),
    (280, 611),
];

/// `_bottomPenaltyPositions`.
const BOTTOM_PENALTY: Positions = [
    (250, 5),
    (100, 277),
    (200, 277),
    (300, 277),
    (400, 277),
    (100, 500),
    (200, 500),
    (300, 500),
    (400, 500),
    (220, 555),
    (250, 522),
];

/// `_topPenaltyPositions`.
const TOP_PENALTY: Positions = [
    (250, 2),
    (175, 88),
    (225, 122),
    (275, 122),
    (325, 88),
    (70, 155),
    (200, 166),
    (300, 166),
    (430, 155),
    (150, 300),
    (300, 300),
];

/// `_bottomThrowInForwardRightPositions`.
const BOTTOM_THROW_IN_FORWARD_RIGHT: Positions = [
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (-1075, 0),
    (-1025, 0),
    (22222, 22222),
    (22222, 22222),
    (-1075, 50),
    (-1050, 75),
    (22222, 22222),
    (22222, 22222),
];

/// `_bottomThrowInCenterRightPositions`.
const BOTTOM_THROW_IN_CENTER_RIGHT: Positions = [
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (-1100, 25),
    (-1075, -20),
    (-1025, -25),
    (22222, 22222),
    (-1075, 75),
];

/// `_bottomThrowInBackRightPositions`.
const BOTTOM_THROW_IN_BACK_RIGHT: Positions = [
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (-1075, -50),
    (-1075, 0),
    (-1025, 0),
    (22222, 22222),
    (22222, 22222),
];

/// `_bottomThrowInForwardLeftPositions`.
const BOTTOM_THROW_IN_FORWARD_LEFT: Positions = [
    (22222, 22222),
    (1025, 0),
    (1075, 0),
    (22222, 22222),
    (22222, 22222),
    (1075, 50),
    (1050, 75),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
];

/// `_bottomThrowInCenterLeftPositions`.
const BOTTOM_THROW_IN_CENTER_LEFT: Positions = [
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (1025, -25),
    (1075, -20),
    (1100, 25),
    (22222, 22222),
    (22222, 22222),
    (1075, 75),
];

/// `_bottomThrowInBackLeftPositions`.
const BOTTOM_THROW_IN_BACK_LEFT: Positions = [
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
    (1025, 0),
    (1075, 0),
    (1075, -50),
    (22222, 22222),
    (22222, 22222),
    (22222, 22222),
];

/// `_bottomStartingGamePositions`.
const BOTTOM_STARTING_GAME: Positions = [
    (380, 255),
    (365, 261),
    (350, 266),
    (335, 272),
    (320, 277),
    (305, 283),
    (290, 288),
    (275, 294),
    (260, 300),
    (245, 305),
    (230, 311),
];

/// `_topStartingGamePositions`.
const TOP_STARTING_GAME: Positions = [
    (120, 255),
    (135, 261),
    (150, 266),
    (165, 272),
    (180, 277),
    (195, 283),
    (210, 288),
    (225, 294),
    (240, 300),
    (255, 305),
    (270, 311),
];

/// `_bottomLeavingPitchPositions`.
const BOTTOM_LEAVING_PITCH: Positions = [
    (550, 277),
    (550, 277),
    (550, 277),
    (550, 277),
    (550, 277),
    (550, 277),
    (550, 277),
    (550, 277),
    (550, 277),
    (550, 277),
    (550, 277),
];

/// `_topLeavingPitchPositions`.
const TOP_LEAVING_PITCH: Positions = [
    (-50, 377),
    (-50, 377),
    (-50, 377),
    (-50, 377),
    (-50, 377),
    (-50, 377),
    (-50, 377),
    (-50, 377),
    (-50, 377),
    (-50, 377),
    (-50, 377),
];

/// `_bottomFirstExtraStartingPositions`.
const BOTTOM_FIRST_EXTRA_STARTING: Positions = [
    (250, 1),
    (100, 155),
    (200, 133),
    (300, 133),
    (400, 155),
    (60, 320),
    (190, 244),
    (310, 244),
    (355, 320),
    (220, 320),
    (260, 316),
];

/// `_topFirstExtraStartingPositions`.
const TOP_FIRST_EXTRA_STARTING: Positions = [
    (250, 11),
    (120, 133),
    (210, 133),
    (290, 133),
    (380, 133),
    (90, 244),
    (220, 200),
    (280, 200),
    (410, 244),
    (200, 277),
    (300, 277),
];

/// `_bottomPenaltiesPositions`.
const BOTTOM_PENALTIES: Positions = [
    (200, 522),
    (260, 344),
    (280, 333),
    (300, 333),
    (320, 344),
    (260, 366),
    (280, 355),
    (300, 355),
    (320, 366),
    (280, 377),
    (300, 377),
];

/// `_topPenaltiesPositions`.
const TOP_PENALTIES: Positions = [
    (250, 2),
    (260, 277),
    (280, 266),
    (300, 266),
    (320, 277),
    (260, 300),
    (280, 288),
    (300, 288),
    (320, 300),
    (280, 311),
    (300, 311),
];

/// `_topBallOutOfPlayPositions`: each game state's places, none for some.
const TOP: [Option<&Positions>; GAME_STATES] = [
    Some(&TOP_STARTING),
    Some(&TOP_GOAL_OUT_LEFT),
    Some(&TOP_GOAL_OUT_RIGHT),
    Some(&TOP_KEEPER_HOLDS_BALL),
    Some(&TOP_CORNER_LEFT),
    Some(&TOP_CORNER_RIGHT),
    Some(&TOP_FREE_KICK_LEFT1),
    Some(&TOP_FREE_KICK_LEFT2),
    Some(&TOP_FREE_KICK_LEFT3),
    Some(&TOP_FREE_KICK_CENTER),
    Some(&TOP_FREE_KICK_RIGHT1),
    Some(&TOP_FREE_KICK_RIGHT2),
    Some(&TOP_FREE_KICK_RIGHT3),
    None,
    Some(&TOP_PENALTY),
    None,
    None,
    None,
    None,
    None,
    None,
    Some(&TOP_STARTING_GAME),
    Some(&TOP_STARTING_GAME),
    Some(&TOP_LEAVING_PITCH),
    Some(&TOP_LEAVING_PITCH),
    Some(&TOP_LEAVING_PITCH),
    Some(&TOP_LEAVING_PITCH),
    Some(&TOP_FIRST_EXTRA_STARTING),
    Some(&TOP_FIRST_EXTRA_STARTING),
    None,
    None,
    Some(&TOP_PENALTIES),
];

/// `_bottomBallOutOfPlayPositions`: each game state's places, none for some.
const BOTTOM: [Option<&Positions>; GAME_STATES] = [
    Some(&BOTTOM_STARTING),
    Some(&BOTTOM_GOAL_OUT_LEFT),
    Some(&BOTTOM_GOAL_OUT_RIGHT),
    Some(&BOTTOM_KEEPER_HOLDS_BALL),
    Some(&BOTTOM_CORNER_LEFT),
    Some(&BOTTOM_CORNER_RIGHT),
    Some(&BOTTOM_FREE_KICK_LEFT1),
    Some(&BOTTOM_FREE_KICK_LEFT2),
    Some(&BOTTOM_FREE_KICK_LEFT3),
    Some(&BOTTOM_FREE_KICK_CENTER),
    Some(&BOTTOM_FREE_KICK_RIGHT1),
    Some(&BOTTOM_FREE_KICK_RIGHT2),
    Some(&BOTTOM_FREE_KICK_RIGHT3),
    None,
    Some(&BOTTOM_PENALTY),
    Some(&BOTTOM_THROW_IN_FORWARD_RIGHT),
    Some(&BOTTOM_THROW_IN_CENTER_RIGHT),
    Some(&BOTTOM_THROW_IN_BACK_RIGHT),
    Some(&BOTTOM_THROW_IN_FORWARD_LEFT),
    Some(&BOTTOM_THROW_IN_CENTER_LEFT),
    Some(&BOTTOM_THROW_IN_BACK_LEFT),
    Some(&BOTTOM_STARTING_GAME),
    Some(&BOTTOM_STARTING_GAME),
    Some(&BOTTOM_LEAVING_PITCH),
    Some(&BOTTOM_LEAVING_PITCH),
    Some(&BOTTOM_LEAVING_PITCH),
    Some(&BOTTOM_LEAVING_PITCH),
    Some(&BOTTOM_FIRST_EXTRA_STARTING),
    Some(&BOTTOM_FIRST_EXTRA_STARTING),
    None,
    None,
    Some(&BOTTOM_PENALTIES),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_has_its_table() {
        assert_eq!(
            positions(true, GameState::KeeperHoldsBall),
            Some(&TOP_KEEPER_HOLDS_BALL)
        );
        assert_eq!(positions(true, GameState::ThrowInBackLeft), None);
        assert_eq!(
            positions(false, GameState::ThrowInBackLeft),
            Some(&BOTTOM_THROW_IN_BACK_LEFT)
        );
        assert_eq!(positions(false, GameState::Foul), None);
        assert_eq!(
            positions(false, GameState::Penalties),
            Some(&BOTTOM_PENALTIES)
        );
        assert_eq!(BOTTOM_KEEPER_HOLDS_BALL[0], (FROM_BALL, 0));
        assert_eq!(BOTTOM_FREE_KICK_CENTER[1], (BY_TACTICS, BY_TACTICS));
    }
}
