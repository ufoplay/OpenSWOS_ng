//! The ball's possession (upstream src/ball_possession.c): the ball's destinations by the
//! restart, a team's nearest player facing a direction; and its play (`play`): passes, kicks, a
//! contest for the ball, a player's speed, a team's shot-chance table.

use thiserror::Error;

mod play;

pub use play::*;

use super::game_types::{GameState, PlayerState};
use super::portable::{Pointer, TeamSide};
use super::records::TeamInfo;
use super::sprites::SpriteId;
use super::state::MatchState;
use super::team_control::nearest;

/// The directions a ball's destination table lists.
pub const DIRECTIONS: usize = 8;

/// A restart's x on the pitch's right half: past its middle.
const PITCH_MIDDLE_X: i16 = 336;

/// A corner's y on the pitch's lower half: past its middle.
const PITCH_MIDDLE_Y: i16 = 449;

/// A direction's eighth of a turn as a full direction's units (`<< 5`: 256 a turn).
const EIGHTH_SHIFT: u32 = 5;

/// How far a full direction may stray from the one asked for, either way.
const FACING_SLACK: u8 = 16;

/// Why a team's players cannot be scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PossessionError {
    /// The team's sprites' table holds no 11 sprites (upstream reads through it).
    #[error("the team's sprites' table holds no 11 sprites")]
    NoSprites,
    /// A team pointer (the opponents, a record) is no team (upstream reads through it).
    #[error("a team pointer is no team")]
    NoTeam,
    /// A player's ordinal is no place of his team's 16.
    #[error("player ordinal {0} is no place of a team's 16")]
    NoPlace(i16),
    /// A player pointer upstream reads through is the -1 sentinel.
    #[error("a player pointer is the -1 sentinel")]
    SentinelPlayer,
    /// A direction, a skill or a difference of skills is past its table.
    #[error("{0} is past its table")]
    PastTable(i32),
}

/// The table of where a kick sends the ball by its direction, by the restart (upstream
/// `GetBallDestCoordinatesTable`: the tables `_k*BallDestDelta`, `_kDefaultDestinations`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BallDestTable {
    /// In play (`_kDefaultDestinations`).
    Default,
    /// A throw-in on the left (`_kLeftThrowInBallDestDelta`).
    LeftThrowIn,
    /// A throw-in on the right (`_kRightThrowInBallDestDelta`).
    RightThrowIn,
    /// A penalty (`_kPenaltyBallDestDelta`).
    Penalty,
    /// The upper left corner (`_kUpperLeftCornerBallDestDelta`).
    UpperLeftCorner,
    /// The upper right corner (`_kUpperRightCornerBallDestDelta`).
    UpperRightCorner,
    /// The lower left corner (`_kLowerLeftCornerBallDestDelta`).
    LowerLeftCorner,
    /// The lower right corner (`_kLowerRightCornerBallDestDelta`).
    LowerRightCorner,
}

impl BallDestTable {
    /// The tables, in their order here.
    pub const ALL: [Self; 8] = [
        Self::Default,
        Self::LeftThrowIn,
        Self::RightThrowIn,
        Self::Penalty,
        Self::UpperLeftCorner,
        Self::UpperRightCorner,
        Self::LowerLeftCorner,
        Self::LowerRightCorner,
    ];

    /// Where a kick of each direction sends the ball from it: x, y.
    #[must_use]
    pub const fn deltas(self) -> [(i16, i16); DIRECTIONS] {
        match self {
            Self::Default => [
                (0, -1000),
                (1000, -1000),
                (1000, 0),
                (1000, 1000),
                (0, 1000),
                (-1000, 1000),
                (-1000, 0),
                (-1000, -1000),
            ],
            Self::LeftThrowIn => [
                (250, -1000),
                (1000, -1000),
                (1000, 0),
                (1000, 1000),
                (250, 1000),
                (-1000, 1000),
                (-1000, 0),
                (-1000, -1000),
            ],
            Self::RightThrowIn => [
                (-250, -1000),
                (1000, -1000),
                (1000, 0),
                (1000, 1000),
                (-250, 1000),
                (-1000, 1000),
                (-1000, 0),
                (-1000, -1000),
            ],
            Self::Penalty => [
                (0, -1000),
                (500, -1000),
                (1000, 0),
                (500, 1000),
                (0, 1000),
                (-500, 1000),
                (-1000, 0),
                (-500, -1000),
            ],
            Self::UpperLeftCorner => [
                (0, -1000),
                (1000, -1000),
                (1000, 150),
                (1000, 300),
                (250, 1000),
                (-1000, 1000),
                (-1000, 0),
                (-1000, -1000),
            ],
            Self::UpperRightCorner => [
                (0, -1000),
                (1000, -1000),
                (1000, 0),
                (1000, 1000),
                (-250, 1000),
                (-1000, 350),
                (-1000, 150),
                (-1000, -1000),
            ],
            Self::LowerLeftCorner => [
                (250, -1000),
                (1000, -350),
                (1000, -150),
                (1000, 1000),
                (0, 1000),
                (-1000, 1000),
                (-1000, 0),
                (-1000, -1000),
            ],
            Self::LowerRightCorner => [
                (-250, -1000),
                (1000, -1000),
                (1000, 0),
                (1000, 1000),
                (0, 1000),
                (-1000, 1000),
                (-1000, -150),
                (-1000, -350),
            ],
        }
    }
}

/// The table of the ball's destinations for the restart under way (upstream
/// `GetBallDestCoordinatesTable`): a throw-in's by its side, a penalty's, a corner's by its
/// corner (the foul's place, signed), else play's.
#[must_use]
pub fn ball_dest_table(state: &MatchState) -> BallDestTable {
    let foul_x = state.flow.foul_xcoordinate.cast_signed();
    let foul_y = state.flow.foul_ycoordinate.cast_signed();
    let right = foul_x > PITCH_MIDDLE_X;
    let restart = GameState::of_word(state.flow.game_state);
    if matches!(
        restart,
        Some(
            GameState::ThrowInForwardRight
                | GameState::ThrowInCenterRight
                | GameState::ThrowInBackRight
                | GameState::ThrowInForwardLeft
                | GameState::ThrowInCenterLeft
                | GameState::ThrowInBackLeft
        )
    ) {
        if right {
            BallDestTable::RightThrowIn
        } else {
            BallDestTable::LeftThrowIn
        }
    } else if matches!(restart, Some(GameState::Penalty | GameState::Penalties)) {
        BallDestTable::Penalty
    } else if matches!(
        restart,
        Some(GameState::CornerLeft | GameState::CornerRight)
    ) {
        match (foul_y > PITCH_MIDDLE_Y, right) {
            (true, true) => BallDestTable::LowerRightCorner,
            (true, false) => BallDestTable::LowerLeftCorner,
            (false, true) => BallDestTable::UpperRightCorner,
            (false, false) => BallDestTable::UpperLeftCorner,
        }
    } else {
        BallDestTable::Default
    }
}

/// The match info of `team`.
fn info(state: &MatchState, team: TeamSide) -> &TeamInfo {
    match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    }
}

/// A team's 11 sprites, by its sprites' table.
fn players(team: &TeamInfo) -> Result<Vec<SpriteId>, PossessionError> {
    let Pointer::To(first) = team.sprites_table else {
        return Err(PossessionError::NoSprites);
    };
    first.players().ok_or(PossessionError::NoSprites)
}

/// Whether `player` may be passed to or chosen, his full direction within 16 of `facing`: not
/// `controlled`, not sent away, in his normal state.
pub(crate) fn faces(
    state: &MatchState,
    player: SpriteId,
    controlled: Pointer<SpriteId>,
    facing: u8,
) -> bool {
    let sprite = &state.sprites[player];
    let [direction, ..] = sprite.full_direction.to_le_bytes();
    let stray = direction.wrapping_sub(facing);
    Pointer::To(player) != controlled
        && sprite.sent_away == 0
        && PlayerState::try_from(sprite.player_state) == Ok(PlayerState::Normal)
        && (stray <= FACING_SLACK || stray >= FACING_SLACK.wrapping_neg())
}

/// `team`'s nearest player to the ball facing within 16 of `direction`'s eighth of a turn, other
/// than the one it controls, not sent away, in his normal state (upstream
/// `GetClosestNonControlledPlayerInDirection`: upstream's unsigned compare, the first of equal
/// ones); none (upstream's `0xFFFFFFFF`).
///
/// # Errors
///
/// [`PossessionError`] when the team's sprites' table holds no 11 sprites.
pub fn closest_non_controlled_in_direction(
    state: &MatchState,
    direction: u16,
    team: TeamSide,
) -> Result<Option<SpriteId>, PossessionError> {
    let held = info(state, team);
    let squad = players(held)?;
    let [facing, ..] = direction.wrapping_shl(EIGHTH_SHIFT).to_le_bytes();
    let controlled = held.controlled_player;
    Ok(nearest(
        &squad,
        |player| state.sprites[player].ball_distance,
        |player| faces(state, player, controlled, facing),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_engine::portable::SpritesTableSlot;
    use crate::match_engine::sprites::TEAM_PLAYERS;

    #[test]
    fn a_restart_picks_its_table() {
        let mut state = MatchState::default();
        assert_eq!(ball_dest_table(&state), BallDestTable::Default);
        state.flow.game_state = u16::from(u8::from(GameState::ThrowInBackLeft));
        state.flow.foul_xcoordinate = 337;
        assert_eq!(ball_dest_table(&state), BallDestTable::RightThrowIn);
        state.flow.foul_xcoordinate = 0xFFFF;
        assert_eq!(
            ball_dest_table(&state),
            BallDestTable::LeftThrowIn,
            "signed: -1"
        );
        state.flow.game_state = u16::from(u8::from(GameState::Penalties));
        assert_eq!(ball_dest_table(&state), BallDestTable::Penalty);
        state.flow.game_state = u16::from(u8::from(GameState::CornerRight));
        state.flow.foul_ycoordinate = 450;
        assert_eq!(ball_dest_table(&state), BallDestTable::LowerLeftCorner);
        state.flow.foul_xcoordinate = 600;
        assert_eq!(ball_dest_table(&state), BallDestTable::LowerRightCorner);
        state.flow.foul_ycoordinate = 449;
        assert_eq!(ball_dest_table(&state), BallDestTable::UpperRightCorner);
        assert_eq!(BallDestTable::UpperRightCorner.deltas()[5], (-1000, 350));
    }

    #[test]
    fn the_nearest_player_facing_a_direction_is_found() {
        let mut state = MatchState::default();
        assert_eq!(
            closest_non_controlled_in_direction(&state, 0, TeamSide::Bottom),
            Err(PossessionError::NoSprites)
        );
        state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        for slot in TEAM_PLAYERS..TEAM_PLAYERS * 2 {
            let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
            sprite.ball_distance = 100;
        }
        assert_eq!(
            closest_non_controlled_in_direction(&state, 4, TeamSide::Bottom),
            Ok(None),
            "all facing away"
        );
        state.sprites[SpriteId::Team2Player3].full_direction = 0x6F;
        state.sprites[SpriteId::Team2Player4].full_direction = 0x70;
        state.sprites[SpriteId::Team2Player5].full_direction = 0x90;
        state.sprites[SpriteId::Team2Player5].ball_distance = 99;
        state.sprites[SpriteId::Team2Player6].full_direction = 0x91;
        state.sprites[SpriteId::Team2Player6].ball_distance = 1;
        assert_eq!(
            closest_non_controlled_in_direction(&state, 4 + 8, TeamSide::Bottom),
            Ok(Some(SpriteId::Team2Player5)),
            "within 16 either way, the direction's eighths wrapping"
        );
        state.teams.bottom_team_data.controlled_player = Pointer::To(SpriteId::Team2Player5);
        assert_eq!(
            closest_non_controlled_in_direction(&state, 4, TeamSide::Bottom),
            Ok(Some(SpriteId::Team2Player4)),
            "the first of the rest"
        );
    }
}
