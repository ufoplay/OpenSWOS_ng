//! The controlled player (upstream `UpdatePlayers`' `its_controlled_player` to
//! `compute_oob_dir_mask_and_block`): the computer's controls; out of play, his restart's team's
//! turn to an allowed direction and the break's fire; his destination by the held direction
//! (none off the pitch's edges); the ball his to keep, to win from an opponent, to pass or to
//! kick (the restart taken), to slide for or head.

use super::super::ai::set_controls_direction;
use super::super::ball_physics::update_player_with_ball;
use super::super::ball_possession::{
    BallDestTable, calculate_if_player_wins_ball, do_pass, player_kicking_ball,
};
use super::super::game_types::GameState;
use super::super::headers::{attempt_static_header, player_attempting_jump_header};
use super::super::portable::Pointer;
use super::super::sprites::SpriteId;
use super::super::tackle_foul::player_begin_tackling;
use super::{
    Frame, Label, PlayersError, SPIN_OFF, break_fire_gate, face_allowed, game_state, in_play,
    played_by, restart_taken, turn_allowed,
};

/// The pitch's edges past which the held direction does not take him further: the x of the
/// left and right touchlines, the y of the upper and lower goal lines.
const EDGES: (i16, i16, i16, i16) = (79, 592, 127, 771);

/// The directions blocked at each edge: left (down left, left, up left), right (up right,
/// right, down right), up (up left, up, up right), down (down right, down, down left).
const EDGE_BLOCKS: (u8, u8, u8, u8) = (0xE0, 0x0E, 0x83, 0x38);

/// The controlled player's section (upstream `its_controlled_player`).
pub(super) fn its_controlled_player(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if frame.state.penalties.playing_penalties != 0
        && game_state(frame.state) != Some(GameState::Penalties)
    {
        return Ok(Label::Finalize);
    }
    if frame.info().player_number == 0 {
        set_controls_direction(frame.state, frame.style, frame.rules, frame.team)?;
    }
    let held = frame.info_mut();
    held.allowed_directions = held.player_has_ball;
    held.player_has_ball = 0;
    if held.shooting != 0 && held.fire_pressed == 0 && held.fire_this_frame == 0 {
        held.shooting = 0;
    }
    if !in_play(frame.state) {
        if frame.state.ball.last_team_played_before_break != Pointer::To(frame.team) {
            return Ok(Label::Finalize);
        }
        face_allowed(frame);
        break_fire_gate(frame);
        let flags = frame.state.ball.player_turn_flags;
        let held = frame.info();
        let held_direction = held.current_allowed_direction;
        if held_direction < 0 || !turn_allowed(flags, held_direction) {
            let direction = frame.state.sprites[frame.player].direction;
            frame.info_mut().current_allowed_direction = direction;
        } else {
            frame.state.sprites[frame.player].direction = held_direction;
            update_player_with_ball(frame.state, frame.player)?;
        }
    }
    to_his_place(frame)
}

/// His destination where he is with no direction held, on the ground; the ball his when near
/// in play, nothing fired (upstream `ensure_dest_matches_pos_when_unset`).
fn to_his_place(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let sprite = &frame.state.sprites[frame.player];
    if sprite.z.whole() != 0 {
        return Ok(Label::Finalize);
    }
    let (x, y) = (sprite.x.whole(), sprite.y.whole());
    if frame.info().current_allowed_direction < 0 {
        let sprite = &mut frame.state.sprites[frame.player];
        sprite.dest_x = x;
        sprite.dest_y = y;
    }
    let held = frame.info();
    if !in_play(frame.state) || held.quick_fire != 0 || held.normal_fire != 0 || held.shooting != 0
    {
        return quick_pass(frame);
    }
    if held.pl_very_close_to_ball != 0 || held.pl_close_to_ball != 0 {
        let opponents = frame.opponents()?;
        let held = frame.info_mut();
        if held.allowed_directions == 0 {
            held.ball_control_turn_timer = 0;
        }
        held.player_has_ball = 1;
        frame.state.teams.info_mut(opponents).spin_timer = SPIN_OFF;
    }
    held_direction(frame)
}

/// With a direction held, the ball to win; without, a human's fire near a high ball his
/// standing header (upstream `unset_dir_header_tackle_gate`).
fn held_direction(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let held = frame.info();
    if held.current_allowed_direction >= 0 {
        return win_the_ball(frame);
    }
    let near = held.pl_very_close_to_ball != 0
        || held.pl_close_to_ball != 0
        || held.pl_not_far_from_ball != 0;
    let high = held.ball8_to12 != 0 || held.ball12_to17 != 0 || held.ball_above17 != 0;
    if held.player_number == 0 || frame.is_keeper() || held.fire_this_frame == 0 || !near || !high {
        return Ok(Label::Finalize);
    }
    frame.info_mut().header_or_tackle = 1;
    let direction = frame.state.sprites[frame.player].direction;
    attempt_static_header(frame.state, frame.player, direction.cast_unsigned())?;
    let player = frame.player;
    let held = frame.info_mut();
    held.last_heading_tackling_player = Pointer::To(player);
    held.ball_can_be_controlled = 0;
    Ok(Label::Finalize)
}

/// The ball to win (upstream `start_win_ball_sequence`): not while it was just won from him;
/// very close and not high, his control counted by his direction kept, the contest played, the
/// opponents' pass forgotten.
fn win_the_ball(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let direction = frame.info().current_allowed_direction;
    let opponents = frame.opponents()?;
    if frame.state.teams.info(opponents).player_has_ball == 0 {
        frame.info_mut().won_the_ball_timer = 0;
    }
    let held = frame.info();
    if held.won_the_ball_timer != 0 {
        return edge_blocked(frame);
    }
    if held.pl_very_close_to_ball == 0 || held.ball_above17 != 0 || held.ball12_to17 != 0 {
        return quick_pass(frame);
    }
    let held = frame.info_mut();
    if held.prev_pl_very_close_to_ball == 0 || direction != held.ball_controlling_player_direction {
        held.ball_can_be_controlled = 0;
    }
    held.ball_can_be_controlled = held.ball_can_be_controlled.wrapping_add(1);
    held.ball_controlling_player_direction = direction;
    played_by(frame.state, frame.team, frame.player);
    frame.state.bench.penalty = 0;
    let had = frame.state.teams.info(opponents).player_has_ball != 0;
    frame.state.ball.player_had_ball = u16::from(had);
    calculate_if_player_wins_ball(
        frame.state,
        frame.rules,
        direction.cast_unsigned(),
        frame.player,
        frame.team,
    )?;
    let them = frame.state.teams.info_mut(opponents);
    them.spin_timer = SPIN_OFF;
    them.passing_to_player = 0;
    them.passing_kicking_player = Pointer::Null;
    edge_blocked(frame)
}

/// Whether the player may play the ball with fire `fired`: a direction held (out of play, an
/// allowed one), near it, a goalkeeper or the ball on the ground.
fn may_play(frame: &Frame<'_>, fired: bool) -> bool {
    let held = frame.info();
    let direction = held.current_allowed_direction;
    fired
        && direction >= 0
        && (held.pl_very_close_to_ball != 0 || held.pl_close_to_ball != 0)
        && (in_play(frame.state) || turn_allowed(frame.state.ball.player_turn_flags, direction))
        && (frame.is_keeper() || held.ball_less_equal4 != 0)
}

/// The ball passed or kicked by him: played by him, from the ground; a penalty's kick still a
/// penalty; the restart taken.
fn pass_or_kick(frame: &mut Frame<'_>, kick: bool) -> Result<Label, PlayersError> {
    played_by(frame.state, frame.team, frame.player);
    frame.state.bench.penalty = 0;
    frame.state.ball.player_had_ball = 0;
    if kick {
        player_kicking_ball(frame.state, frame.player, frame.team)?;
    } else {
        let ball = &mut frame.state.sprites[SpriteId::Ball];
        ball.z = ball.z.with_whole(0);
        do_pass(frame.state, frame.player, frame.team)?;
    }
    let player = frame.player;
    frame.info_mut().last_heading_tackling_player = Pointer::To(player);
    if game_state(frame.state) == Some(GameState::Penalty) {
        frame.state.bench.penalty = 1;
    }
    restart_taken(frame)?;
    if kick {
        frame.info_mut().shooting = 1;
    }
    Ok(Label::SnapDest)
}

/// His quick fire's pass (upstream `attempt_quick_pass`), else his fire's kick
/// (`abort_quick_pass`), else his slide or his jump header.
fn quick_pass(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let held = frame.info();
    if may_play(frame, held.quick_fire != 0) {
        return pass_or_kick(frame, false);
    }
    if may_play(frame, held.normal_fire != 0) {
        return pass_or_kick(frame, true);
    }
    slide_or_header(frame)
}

/// His fire with a direction held near the ball (upstream `handle_fire_for_tackle_or_header`):
/// on the ground his slide, unless a receiver is nearer (but with the tackle controlled player
/// tweak on a human's team); in the air his jump header; else, in play, his run.
fn slide_or_header(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let held = frame.info();
    let direction = held.current_allowed_direction;
    let fired = !frame.is_keeper() && held.fire_this_frame != 0 && direction >= 0;
    if fired
        && held.pl_not_far_from_ball != 0
        && (held.ball_less_equal4 != 0 || held.ball4_to8 != 0)
    {
        let mine = frame.state.sprites[frame.player].ball_distance;
        let receiver_farther = match held.pass_to_player {
            Pointer::Null => true,
            Pointer::Sentinel => return Err(PlayersError::SentinelPlayer),
            Pointer::To(receiver) => frame.state.sprites[receiver].ball_distance >= mine,
        };
        let controlled = held.player_number != 0 && frame.rules.tackle_controlled_player;
        if receiver_farther || controlled {
            frame.info_mut().header_or_tackle = 1;
            player_begin_tackling(frame.state, direction, frame.player, frame.team)?;
            frame.info_mut().ball_can_be_controlled = 0;
            return Ok(Label::Finalize);
        }
    }
    let held = frame.info();
    let near = held.pl_very_close_to_ball != 0
        || held.pl_close_to_ball != 0
        || held.pl_not_far_from_ball != 0;
    let high = held.ball8_to12 != 0 || held.ball12_to17 != 0 || held.ball_above17 != 0;
    if fired && near && high {
        frame.info_mut().header_or_tackle = 1;
        player_attempting_jump_header(
            frame.state,
            frame.style,
            direction.cast_unsigned(),
            frame.player,
        )?;
        let player = frame.player;
        let held = frame.info_mut();
        held.last_heading_tackling_player = Pointer::To(player);
        held.ball_can_be_controlled = 0;
        return Ok(Label::Finalize);
    }
    if !in_play(frame.state) || direction < 0 {
        return Ok(Label::Finalize);
    }
    edge_blocked(frame)
}

/// His run the way he holds (upstream `compute_oob_dir_mask_and_block`): none past the pitch's
/// edges.
fn edge_blocked(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let direction = frame.info().current_allowed_direction;
    let sprite = &mut frame.state.sprites[frame.player];
    let (x, y) = (sprite.x.whole(), sprite.y.whole());
    let (left, right, top, bottom) = EDGES;
    let blocks = [
        (x < left, EDGE_BLOCKS.0),
        (x > right, EDGE_BLOCKS.1),
        (y < top, EDGE_BLOCKS.2),
        (y > bottom, EDGE_BLOCKS.3),
    ];
    let mask = blocks
        .into_iter()
        .filter(|&(at, _)| at)
        .fold(0, |mask, (_, block)| mask | block);
    if turn_allowed(mask, direction) {
        sprite.dest_x = x;
        sprite.dest_y = y;
        return Ok(Label::Finalize);
    }
    let (dx, dy) = usize::try_from(direction)
        .ok()
        .and_then(|direction| BallDestTable::Default.deltas().get(direction).copied())
        .ok_or(PlayersError::PastTable(i32::from(direction)))?;
    sprite.dest_x = x.wrapping_add(dx);
    sprite.dest_y = y.wrapping_add(dy);
    Ok(Label::Finalize)
}
