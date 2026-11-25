//! The computer's play (upstream src/ai.c): a computer side's direction towards the goal it
//! attacks, its tackle when an opponent turns, its shot, the nearest player facing a direction,
//! and each frame its controls (`controls`). What upstream writes outside the match state there
//! (`_aiCounterWriteOnly`, `_findClosestBallDist`) nothing reads.

use thiserror::Error;

mod controls;

pub use controls::*;

use super::ball_possession::faces;
use super::portable::{Pointer, TeamSide};
use super::records::TeamInfo;
use super::sprites::SpriteId;
use super::state::MatchState;
use super::team_control::nearest;

/// The ball's x left of which an attack aims right of the goal.
const AIM_LEFT_OF: i16 = 300;

/// The ball's x right of which an attack aims left of the goal.
const AIM_RIGHT_OF: i16 = 371;

/// `_aiAttackHalf` while the bottom team attacks (upwards).
const BOTTOM_ATTACKS: u16 = 1;

/// `_aiAttackHalf` while the top team attacks (downwards).
const TOP_ATTACKS: u16 = 2;

/// The bottom team's directions up the pitch: right of the goal, at it, left of it.
const UP_THE_PITCH: [i16; 3] = [1, 0, 7];

/// The top team's directions down the pitch: as [`UP_THE_PITCH`].
const DOWN_THE_PITCH: [i16; 3] = [3, 4, 5];

/// The ball distance (squared) within which a computer player tackles.
const TACKLE_DISTANCE: i32 = 200;

/// The ball distance (squared) within which he shoots: 18² + 18².
const SHOT_DISTANCE: i32 = 648;

/// A direction's eighth of a turn as a full direction's units (`* 32`).
const EIGHTH: i16 = 32;

/// The turn, in full direction's units, within which a computer player does not tackle: an
/// eighth either way.
const TACKLE_SLACK: i8 = 32;

/// A full direction's half turn.
const HALF_TURN: u16 = 128;

/// Half an eighth of a turn, which rounds a full direction to the nearest eighth.
const HALF_EIGHTH: u16 = 16;

/// The shift of a full direction to its eighth.
const EIGHTH_SHIFT: u32 = 5;

/// The heights (whole) at which a falling ball is shot.
const FALLING_SHOT: std::ops::RangeInclusive<i16> = 12..=20;

/// The heights at which a rising or still ball is shot.
const RISING_SHOT: std::ops::RangeInclusive<i16> = 8..=14;

/// The frames the computer keeps attacking after a shot (`_aiCounter`).
const ATTACK_FRAMES: u16 = 15;

/// The goalkeeper's ordinal.
const GOALKEEPER_ORDINAL: i16 = 1;

/// Why the computer's play cannot be decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AiError {
    /// A team pointer (the opponents) is not a team (upstream reads through it).
    #[error("a team pointer is not a team")]
    NoTeam,
    /// A sprite pointer upstream reads through is the -1 sentinel.
    #[error("a sprite pointer is the -1 sentinel")]
    SentinelPlayer,
    /// A team's sprites' table holds no 11 sprites (upstream reads through it).
    #[error("a team's sprites' table holds no 11 sprites")]
    NoSprites,
    /// The controlled player is none where his direction is read (upstream reads through it).
    #[error("the controlled player is none where his direction is read")]
    NoPlayer,
    /// The aftertouch's strength is negative: upstream reads before the spin tables.
    #[error("the aftertouch's strength {0} is before the spin tables")]
    TouchPastTables(i16),
}

/// The match info of `team`.
fn info(state: &MatchState, team: TeamSide) -> &TeamInfo {
    match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    }
}

/// The match info of `team`, to change.
fn info_mut(state: &mut MatchState, team: TeamSide) -> &mut TeamInfo {
    match team {
        TeamSide::Top => &mut state.teams.top_team_data,
        TeamSide::Bottom => &mut state.teams.bottom_team_data,
    }
}

/// The low byte of `value`.
const fn low_byte(value: i16) -> u8 {
    value.to_le_bytes()[0]
}

/// The attacking computer side's direction towards the goal it attacks, right of it, at it or
/// left of it by the ball's x (upstream `AI_SetDirectionTowardOpponentsGoal`), while it keeps
/// attacking after a shot.
pub fn set_direction_toward_opponents_goal(state: &mut MatchState, team: TeamSide) {
    if state.ai.ai_counter == 0 {
        return;
    }
    let (attacker, [right, at, left]) = if state.ai.ai_attack_half == BOTTOM_ATTACKS {
        (TeamSide::Bottom, UP_THE_PITCH)
    } else {
        (TeamSide::Top, DOWN_THE_PITCH)
    };
    if team != attacker {
        return;
    }
    let ball_x = state.sprites[SpriteId::Ball].x.whole();
    info_mut(state, team).current_allowed_direction = if ball_x < AIM_LEFT_OF {
        right
    } else if ball_x > AIM_RIGHT_OF {
        left
    } else {
        at
    };
}

/// A computer `player` of `team` tackles (upstream `AI_Kick`): near the ball, the opponents on
/// it, their controlled player facing more than an eighth of a turn from him; his direction
/// held, fire pressed. Faithful to the original: the check of the kicker's team behind a
/// variable that is always 0 is left out.
///
/// # Errors
///
/// [`AiError`] when the opponents are no team or their controlled player is the -1 sentinel
/// (nothing changed).
pub fn kick(state: &mut MatchState, player: SpriteId, team: TeamSide) -> Result<(), AiError> {
    let sprite = &state.sprites[player];
    if sprite.ball_distance > TACKLE_DISTANCE {
        return Ok(());
    }
    let direction = sprite.direction;
    let Pointer::To(opponents) = info(state, team).opponents_team else {
        return Err(AiError::NoTeam);
    };
    let opponents = info(state, opponents);
    if opponents.player_has_ball == 0 {
        return Ok(());
    }
    let opponent = match opponents.controlled_player {
        Pointer::Null => return Ok(()),
        Pointer::Sentinel => return Err(AiError::SentinelPlayer),
        Pointer::To(opponent) => opponent,
    };
    let theirs = low_byte(state.sprites[opponent].direction.wrapping_mul(EIGHTH));
    let ours = low_byte(direction.wrapping_mul(EIGHTH));
    let turned = theirs.wrapping_sub(ours).cast_signed();
    if (-TACKLE_SLACK..=TACKLE_SLACK).contains(&turned) {
        return Ok(());
    }
    let held = info_mut(state, team);
    held.current_allowed_direction = direction;
    held.fire_pressed = 1;
    held.fire_this_frame = 1;
    held.normal_fire = 1;
    Ok(())
}

/// Whether computer `player` of `team`, facing `direction`, shoots (upstream
/// `AI_DecideWhetherToTriggerFire`, which answers 0 when he does): not the goalkeeper, facing
/// the goal he attacks, near the ball, the ball at a height to be struck (higher as it falls).
/// Fire is armed and his direction held the half turn from his full direction; he shoots when
/// it rounds to `direction`, and his side keeps attacking.
pub fn decide_whether_to_trigger_fire(
    state: &mut MatchState,
    player: SpriteId,
    team: TeamSide,
    direction: i16,
) -> bool {
    let sprite = &state.sprites[player];
    let goal_ward = match team {
        TeamSide::Top => DOWN_THE_PITCH,
        TeamSide::Bottom => UP_THE_PITCH,
    };
    let ball = &state.sprites[SpriteId::Ball];
    let heights = if ball.delta_z.raw() < 0 {
        FALLING_SHOT
    } else {
        RISING_SHOT
    };
    if sprite.player_ordinal == GOALKEEPER_ORDINAL
        || !goal_ward.contains(&direction)
        || sprite.ball_distance > SHOT_DISTANCE
        || !heights.contains(&ball.z.whole())
    {
        return false;
    }
    let full = sprite
        .full_direction
        .cast_unsigned()
        .wrapping_add(HALF_TURN);
    let eighth = |full: u16| (u16::from(full.to_le_bytes()[0]) >> EIGHTH_SHIFT).cast_signed();
    let (reverse, rounded) = (eighth(full), eighth(full.wrapping_add(HALF_EIGHTH)));
    let held = info_mut(state, team);
    held.fire_this_frame = 1;
    held.current_allowed_direction = reverse;
    if rounded != direction {
        return false;
    }
    held.current_allowed_direction = rounded;
    state.ai.ai_counter = ATTACK_FRAMES;
    state.ai.ai_attack_half = match team {
        TeamSide::Top => TOP_ATTACKS,
        TeamSide::Bottom => BOTTOM_ATTACKS,
    };
    true
}

/// The nearest player of both teams to the ball facing within 16 of full direction `full`, other
/// than the one `team` controls, not sent away, in his normal state (upstream
/// `FindClosestPlayerToBallFacing`: the top team's then the bottom's, the first of equal
/// ones); none (upstream's `0xFFFFFFFF`).
///
/// # Errors
///
/// [`AiError::NoSprites`] when a team's sprites' table holds no 11 sprites.
pub fn find_closest_player_to_ball_facing(
    state: &MatchState,
    full: u16,
    team: TeamSide,
) -> Result<Option<SpriteId>, AiError> {
    let squad = |side: TeamSide| match info(state, side).sprites_table {
        Pointer::To(first) => first.players().ok_or(AiError::NoSprites),
        Pointer::Null | Pointer::Sentinel => Err(AiError::NoSprites),
    };
    let both = [squad(TeamSide::Top)?, squad(TeamSide::Bottom)?].concat();
    let controlled = info(state, team).controlled_player;
    let [facing, ..] = full.to_le_bytes();
    Ok(nearest(
        &both,
        |player| state.sprites[player].ball_distance,
        |player| faces(state, player, controlled, facing),
    ))
}

#[cfg(test)]
mod tests {
    use openswos_math::Fixed;

    use super::*;
    use crate::match_engine::game_types::PlayerState;
    use crate::match_engine::portable::SpritesTableSlot;
    use crate::match_engine::sprites::TEAM_PLAYERS;

    #[test]
    fn the_attacking_side_aims_by_the_ball_s_x() {
        let mut state = MatchState::default();
        state.teams.top_team_data.current_allowed_direction = -1;
        set_direction_toward_opponents_goal(&mut state, TeamSide::Top);
        assert_eq!(
            state.teams.top_team_data.current_allowed_direction, -1,
            "not attacking"
        );
        state.ai.ai_counter = 3;
        for (x, aim) in [(299, 3), (300, 4), (371, 4), (372, 5)] {
            state.sprites[SpriteId::Ball].x = Fixed::from_parts(x, 0);
            set_direction_toward_opponents_goal(&mut state, TeamSide::Top);
            assert_eq!(state.teams.top_team_data.current_allowed_direction, aim);
        }
        state.ai.ai_attack_half = BOTTOM_ATTACKS;
        set_direction_toward_opponents_goal(&mut state, TeamSide::Bottom);
        assert_eq!(state.teams.bottom_team_data.current_allowed_direction, 7);
        state.teams.top_team_data.current_allowed_direction = -1;
        set_direction_toward_opponents_goal(&mut state, TeamSide::Top);
        assert_eq!(state.teams.top_team_data.current_allowed_direction, -1);
    }

    #[test]
    fn a_computer_player_tackles_an_opponent_turned_away() {
        let mut state = MatchState::default();
        state.sprites[SpriteId::Team1Player2].direction = 2;
        state.teams.top_team_data.opponents_team = Pointer::To(TeamSide::Bottom);
        let opponents = &mut state.teams.bottom_team_data;
        opponents.player_has_ball = 1;
        opponents.controlled_player = Pointer::To(SpriteId::Team2Player2);
        state.sprites[SpriteId::Team2Player2].direction = 3;
        assert_eq!(
            kick(&mut state, SpriteId::Team1Player2, TeamSide::Top),
            Ok(())
        );
        assert_eq!(state.teams.top_team_data.fire_pressed, 0, "an eighth apart");
        state.sprites[SpriteId::Team2Player2].direction = 4;
        assert_eq!(
            kick(&mut state, SpriteId::Team1Player2, TeamSide::Top),
            Ok(())
        );
        let team = &state.teams.top_team_data;
        assert_eq!(
            (
                team.current_allowed_direction,
                team.fire_pressed,
                team.normal_fire
            ),
            (2, 1, 1)
        );
        state.teams.bottom_team_data.controlled_player = Pointer::Sentinel;
        assert_eq!(
            kick(&mut state, SpriteId::Team1Player2, TeamSide::Top),
            Err(AiError::SentinelPlayer)
        );
        state.sprites[SpriteId::Team1Player2].ball_distance = TACKLE_DISTANCE + 1;
        assert_eq!(
            kick(&mut state, SpriteId::Team1Player2, TeamSide::Top),
            Ok(()),
            "too far"
        );
    }

    #[test]
    fn a_computer_player_shoots_facing_the_goal_at_the_ball_s_height() {
        let mut state = MatchState::default();
        state.sprites[SpriteId::Ball].z = Fixed::from_parts(10, 0);
        let shooter = &mut state.sprites[SpriteId::Team2Player9];
        shooter.full_direction = 0x80;
        assert!(decide_whether_to_trigger_fire(
            &mut state,
            SpriteId::Team2Player9,
            TeamSide::Bottom,
            0
        ));
        assert_eq!(
            (state.ai.ai_counter, state.ai.ai_attack_half),
            (ATTACK_FRAMES, BOTTOM_ATTACKS)
        );
        let mut state = MatchState::default();
        state.sprites[SpriteId::Ball].z = Fixed::from_parts(10, 0);
        state.sprites[SpriteId::Team2Player9].full_direction = 0x90;
        assert!(
            !decide_whether_to_trigger_fire(
                &mut state,
                SpriteId::Team2Player9,
                TeamSide::Bottom,
                0
            ),
            "rounded to the next eighth"
        );
        let team = &state.teams.bottom_team_data;
        assert_eq!(
            (team.fire_this_frame, team.current_allowed_direction),
            (1, 0),
            "armed, held the half turn round"
        );
        assert!(!decide_whether_to_trigger_fire(
            &mut state,
            SpriteId::Team2Player9,
            TeamSide::Bottom,
            4
        ));
        state.sprites[SpriteId::Ball].delta_z = Fixed::from_raw(-1);
        assert!(
            !decide_whether_to_trigger_fire(
                &mut state,
                SpriteId::Team2Player9,
                TeamSide::Bottom,
                1
            ),
            "a falling ball higher"
        );
    }

    #[test]
    fn the_nearest_player_of_both_teams_facing_is_found() {
        let mut state = MatchState::default();
        assert_eq!(
            find_closest_player_to_ball_facing(&state, 0, TeamSide::Top),
            Err(AiError::NoSprites)
        );
        state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        for slot in 0..TEAM_PLAYERS * 2 {
            let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
            sprite.ball_distance = 50;
            sprite.full_direction = 0x40;
            sprite.player_state = u8::from(PlayerState::Down);
        }
        state.sprites[SpriteId::Team2Player7].player_state = u8::from(PlayerState::Normal);
        state.sprites[SpriteId::Team2Player7].full_direction = 0x50;
        assert_eq!(
            find_closest_player_to_ball_facing(&state, 0x40, TeamSide::Top),
            Ok(Some(SpriteId::Team2Player7)),
            "the other team's too"
        );
        state.teams.top_team_data.controlled_player = Pointer::To(SpriteId::Team2Player7);
        assert_eq!(
            find_closest_player_to_ball_facing(&state, 0x40, TeamSide::Top),
            Ok(None),
            "the controlled one left out"
        );
    }
}
