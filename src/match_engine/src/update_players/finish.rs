//! A player's update's end (upstream `UpdatePlayers`' `snap_dest` and `finalize`): his speed,
//! his step to his destination and his facing (the way he goes; standing, his own kept by the
//! controlled player and the kicker, a goalkeeper in play facing the ball in a box), his full
//! direction from the ball (out of play before the halves' ends, from the foul), his animation
//! when he starts or stops or turns.

use openswos_math::{Fixed, Point, calculate_delta};

use super::super::ball_possession::update_player_speed;
use super::super::game_types::{GameState, PlayerState};
use super::super::ids::AnimTable;
use super::super::player_anim::set_player_animation_table;
use super::super::sprites::SpriteId;
use super::{Frame, PlayersError, in_play};

/// A half turn of the full direction.
const HALF_TURN: u16 = 128;

/// A full direction's byte.
const FULL_TURN_MASK: u16 = 0xFF;

/// Half an eighth of a turn, which rounds a full direction to the nearest eighth.
const HALF_EIGHTH: u16 = 16;

/// The shift of a full direction to its eighth.
const EIGHTH_SHIFT: u32 = 5;

/// The speed the full direction is measured at (its step unused).
const MEASURING_SPEED: i16 = 256;

/// The player stopped where he is (upstream `snap_dest`).
pub(super) fn snap_dest(frame: &mut Frame<'_>) {
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.dest_x = sprite.x.whole();
    sprite.dest_y = sprite.y.whole();
}

/// His speed, step, facing, full direction and animation (upstream `finalize`).
pub(super) fn finalize(frame: &mut Frame<'_>) -> Result<(), PlayersError> {
    update_player_speed(frame.state, frame.player, frame.team)?;
    let sprite = &frame.state.sprites[frame.player];
    let here = Point {
        x: sprite.x.whole(),
        y: sprite.y.whole(),
    };
    let there = Point {
        x: sprite.dest_x,
        y: sprite.dest_y,
    };
    let delta = calculate_delta(here, there, sprite.speed, frame.style.delta_scale());
    let book = &frame.state.ball;
    let faces_ball = frame.is_keeper()
        && in_play(frame.state)
        && frame.info().goalkeeper_playing == 0
        && (book.ball_in_upper_penalty_area != 0 || book.ball_in_lower_penalty_area != 0);
    let held = frame.info();
    let keeps_facing = frame.is(held.controlled_player) || frame.is(held.passing_kicking_player);
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.delta_x = Fixed::from_raw(delta.x);
    sprite.delta_y = Fixed::from_raw(delta.y);
    let facing = match delta.direction {
        _ if faces_ball => Some(back_to(sprite.full_direction)),
        Some(direction) => Some(u16::from(direction)),
        None if keeps_facing => None,
        None => Some(back_to(sprite.full_direction)),
    };
    if let Some(facing) = facing {
        sprite.direction =
            (((facing + HALF_EIGHTH) & FULL_TURN_MASK) >> EIGHTH_SHIFT).cast_signed();
    }
    let to_ball = in_play(frame.state)
        || frame.state.flow.game_state.cast_signed()
            > i16::from(u8::from(GameState::ThrowInBackLeft));
    let target = if to_ball {
        let ball = &frame.state.sprites[SpriteId::Ball];
        Point {
            x: ball.x.whole(),
            y: ball.y.whole(),
        }
    } else {
        Point {
            x: frame.state.flow.foul_xcoordinate.cast_signed(),
            y: frame.state.flow.foul_ycoordinate.cast_signed(),
        }
    };
    let sprite = &mut frame.state.sprites[frame.player];
    let at = Point {
        x: sprite.x.whole(),
        y: sprite.y.whole(),
    };
    let full = calculate_delta(target, at, MEASURING_SPEED, frame.style.delta_scale());
    sprite.full_direction = full.direction.map_or(0, i16::from);
    if sprite.player_state != u8::from(PlayerState::Normal) {
        return Ok(());
    }
    let moving = (sprite.delta_x.raw() | sprite.delta_y.raw()) != 0;
    let was_moving = sprite.is_moving != 0;
    if moving == was_moving && sprite.player_direction == sprite.direction {
        return Ok(());
    }
    let table = if moving {
        AnimTable::PlayerRunning
    } else {
        AnimTable::PlayerNormalStanding
    };
    set_player_animation_table(frame.state, table, frame.player)?;
    Ok(())
}

/// The full direction `full` turned about: the way back.
fn back_to(full: i16) -> u16 {
    full.cast_unsigned().wrapping_add(HALF_TURN) & FULL_TURN_MASK
}
