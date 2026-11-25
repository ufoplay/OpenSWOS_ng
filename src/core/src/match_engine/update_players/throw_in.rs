//! A throw-in's taker (upstream `UpdatePlayers`' `throw_in_state_handler` to
//! `throw_in_reset_to_idle`): the computer's controls, his turn to an allowed direction; his
//! throw's wind-up counted down, the ball thrown (passed or kicked, the restart taken) or held
//! while the bench's menu is up; the break's fire; his facing by the held direction, his throw
//! chosen by the fire.

use openswos_math::Fixed;

use super::super::ai::set_controls_direction;
use super::super::ball_physics::set_throw_in_player_destination;
use super::super::ball_possession::{do_pass, player_kicking_ball};
use super::super::game_types::PlayerState;
use super::super::ids::AnimTable;
use super::super::player_anim::set_player_animation_table;
use super::super::portable::Pointer;
use super::super::sprites::SpriteId;
use super::{
    Frame, Label, PlayersError, break_fire_gate, face_allowed, played_by, restart_taken,
    throw_in_state, turn_allowed,
};

/// The wind-up's frame left at which the ball leaves his hands.
const THROW_FRAME: u8 = 18;

/// The ball's height as it leaves his hands.
const THROW_HEIGHT: i16 = 12;

/// A pass's throw's wind-up, and a kick's.
const PASS_WIND_UP: i8 = 20;

/// See [`PASS_WIND_UP`].
const KICK_WIND_UP: i8 = 25;

/// A thrown pass's vertical speed (16.16): rising, barely.
const THROWN_RISE: i32 = 1;

/// The taker's section (upstream `throw_in_state_handler`).
pub(super) fn throw_in(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if frame.info().player_number == 0 {
        set_controls_direction(frame.state, frame.style, frame.rules, frame.team)?;
    }
    face_allowed(frame);
    let bench = &frame.state.bench;
    let substituted = bench.substitute_in_progress != 0 && frame.is(bench.substituted_pl_sprite);
    if substituted || !throw_in_state(frame.state) {
        frame.state.flow.hide_ball = 0;
        return idle(frame);
    }
    if frame.state.sprites[frame.player].player_down_timer != 0 {
        let sprite = &mut frame.state.sprites[frame.player];
        sprite.player_down_timer = sprite.player_down_timer.wrapping_sub(1);
        if sprite.player_down_timer == 0 {
            return idle(frame);
        }
        if sprite.player_down_timer.cast_unsigned() != THROW_FRAME {
            return Ok(Label::Finalize);
        }
        if frame.state.bench.in_substitutes_menu == 0 {
            let ball = &mut frame.state.sprites[SpriteId::Ball];
            ball.z = ball.z.with_whole(THROW_HEIGHT);
            frame.state.flow.hide_ball = 0;
            return thrown(frame, frame.state.flow.throw_in_pass_or_kick != 0);
        }
        wind_up_again(frame)?;
    }
    break_fire_gate(frame);
    aim(frame)
}

/// The taker back to the throw's start, facing his throw.
fn wind_up_again(frame: &mut Frame<'_>) -> Result<(), PlayersError> {
    set_player_animation_table(frame.state, AnimTable::AboutToThrowIn, frame.player)?;
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.player_state = u8::from(PlayerState::ThrowIn);
    sprite.player_down_timer = 0;
    Ok(())
}

/// His facing by the held direction (his own when it is not allowed or none is held), then his
/// throw by the fire (upstream `ensure_throw_in_dir`).
fn aim(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let flags = frame.state.ball.player_turn_flags;
    let facing = frame.state.sprites[frame.player].direction;
    let held = frame.info().current_allowed_direction;
    let direction = if held < 0 || !turn_allowed(flags, held) {
        frame.info_mut().current_allowed_direction = facing;
        facing
    } else {
        if held != facing {
            frame.state.sprites[frame.player].direction = held;
            set_throw_in_player_destination(frame.state, frame.player);
            wind_up_again(frame)?;
        }
        held
    };
    if !turn_allowed(flags, direction) {
        return Ok(Label::Finalize);
    }
    let held = frame.info();
    let (pass, table, wind_up) = if held.quick_fire != 0 {
        (1, AnimTable::ThrowInPass, PASS_WIND_UP)
    } else if held.normal_fire != 0 {
        (0, AnimTable::ThrowInKick, KICK_WIND_UP)
    } else {
        return Ok(Label::Finalize);
    };
    frame.state.flow.throw_in_pass_or_kick = pass;
    set_player_animation_table(frame.state, table, frame.player)?;
    frame.state.sprites[frame.player].player_down_timer = wind_up;
    Ok(Label::Finalize)
}

/// The ball thrown, passed (`pass`) or kicked: played by him, the restart taken (upstream
/// `throw_in_commit_pass`, `throw_in_commit_kick`).
fn thrown(frame: &mut Frame<'_>, pass: bool) -> Result<Label, PlayersError> {
    played_by(frame.state, frame.team, frame.player);
    frame.state.ball.player_had_ball = 1;
    if pass {
        do_pass(frame.state, frame.player, frame.team)?;
    } else {
        player_kicking_ball(frame.state, frame.player, frame.team)?;
    }
    let player = frame.player;
    frame.info_mut().last_heading_tackling_player = Pointer::To(player);
    if pass {
        frame.state.sprites[SpriteId::Ball].delta_z = Fixed::from_raw(THROWN_RISE);
    }
    restart_taken(frame)?;
    Ok(Label::Finalize)
}

/// The taker standing again (upstream `throw_in_reset_to_idle`).
fn idle(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    frame.state.sprites[frame.player].player_state = u8::from(PlayerState::Normal);
    set_player_animation_table(frame.state, AnimTable::PlayerNormalStanding, frame.player)?;
    Ok(Label::Finalize)
}
