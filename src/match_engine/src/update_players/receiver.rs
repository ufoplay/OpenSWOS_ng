//! The pass's receiver (upstream `UpdatePlayers`' `receiver_expect_pass_tick` to
//! `pass_follow_abort`): off the pitch the pass forgotten; a human's long or spun pass met ahead
//! of him, or forgotten when it goes away from him; the computer's kick; out of play his
//! restart's team's controls his; in play his slide (but by the tackle tweaks), the ball his
//! once near it, else his run to it (not into a goalkeeper's area while his keeper does not
//! play, nor into a box at a goal kick).

use super::super::ai::kick;
use super::super::ball_physics::{
    set_throw_in_player_destination, update_ball_with_controlling_goalkeeper,
    update_controlling_player, update_player_with_ball,
};
use super::super::game_types::{GameState, PlayerState};
use super::super::goalkeeper::goalkeeper_claimed_the_ball;
use super::super::ids::AnimTable;
use super::super::player_anim::set_player_animation_table;
use super::super::portable::{Pointer, TeamSide};
use super::super::sprites::SpriteId;
use super::super::tackle_foul::player_begin_tackling;
use super::{
    DIRECTIONS, Frame, Label, PlayersError, game_state, in_play, info_mut, played_by,
    throw_in_state,
};

/// The pitch's x and y within which a receiver waits for the pass.
const PITCH_X: std::ops::RangeInclusive<i16> = 81..=590;

/// See [`PITCH_X`].
const PITCH_Y: std::ops::RangeInclusive<i16> = 129..=769;

/// The ball's speed from which a human's pass is met ahead, and from which a close receiver
/// takes it.
const MEET_SPEED: i16 = 512;

/// See [`MEET_SPEED`].
const FAST_PASS: i16 = 1536;

/// The pass's angle off the receiver's facing beyond which it goes away from him (a quarter
/// turn each way), and within which he meets it where he is.
const AWAY: std::ops::RangeInclusive<u8> = 65..=191;

/// See [`AWAY`].
const STRAIGHT: u8 = 4;

/// The lead of a long pass's meeting point off the ball's direction, and a short one's.
const LONG_LEAD: i16 = 32;

/// See [`LONG_LEAD`].
const SHORT_LEAD: i16 = 64;

/// Half a meeting direction's step, which rounds the direction to the nearest of 32.
const HALF_STEP: i16 = 4;

/// The shift of a direction to its meeting offset's.
const STEP_SHIFT: u32 = 3;

/// A byte's bits.
const BYTE: i16 = 0xFF;

/// The meeting point's offsets from the receiver by the pass's direction in 32 steps (upstream
/// `_kBallFriction`).
const MEETING_OFFSETS: [(i16, i16); 32] = [
    (0, -1000),
    (199, -1000),
    (414, -1000),
    (668, -1000),
    (1000, -1000),
    (1000, -668),
    (1000, -414),
    (1000, -199),
    (1000, 0),
    (1000, 199),
    (1000, 414),
    (1000, 668),
    (1000, 1000),
    (668, 1000),
    (414, 1000),
    (199, 1000),
    (0, 1000),
    (-199, 1000),
    (-414, 1000),
    (-668, 1000),
    (-1000, 1000),
    (-1000, 668),
    (-1000, 414),
    (-1000, 199),
    (-1000, 0),
    (-1000, -199),
    (-1000, -414),
    (-1000, -668),
    (-1000, -1000),
    (-668, -1000),
    (-414, -1000),
    (-199, -1000),
];

/// The frames the controls stay with him after he takes the ball.
const SWITCH_FRAMES: i16 = 25;

/// The ball distance (squared) within which a team-mate has the ball (`teammate_has_ball`), and
/// within which a receiver supports from where he is.
const ON_THE_BALL: u32 = 72;

/// See [`ON_THE_BALL`].
const SUPPORT: u32 = 3200;

/// A goalkeeper's area a receiving keeper keeps to while not playing: its x, the lower one's
/// y from, the upper one's y to.
const KEEPER_AREA_X: std::ops::RangeInclusive<i16> = 203..=468;

/// See [`KEEPER_AREA_X`].
const LOWER_KEEPER_AREA: i16 = 692;

/// See [`KEEPER_AREA_X`].
const UPPER_KEEPER_AREA: i16 = 206;

/// The boxes a receiver stops at the edge of at a goal kick: their x, the upper one's y to,
/// the lower one's y from.
const GOAL_KICK_BOX_X: std::ops::RangeInclusive<i16> = 183..=488;

/// See [`GOAL_KICK_BOX_X`].
const UPPER_GOAL_KICK_BOX: i16 = 226;

/// See [`GOAL_KICK_BOX_X`].
const LOWER_GOAL_KICK_BOX: i16 = 672;

/// Whether, with the no teammate tackles tweak, a human's controlled player has the ball
/// (upstream `teammate_has_ball`). Faithful to the original: his ball distance is read before
/// the tweak.
fn teammate_has_ball(frame: &Frame<'_>) -> Result<bool, PlayersError> {
    let held = frame.info();
    if held.player_number == 0 {
        return Ok(false);
    }
    let near = match held.controlled_player {
        Pointer::Null => return Ok(false),
        Pointer::Sentinel => return Err(PlayersError::SentinelPlayer),
        Pointer::To(controlled) => {
            frame.state.sprites[controlled]
                .ball_distance
                .cast_unsigned()
                <= ON_THE_BALL
        }
    };
    Ok(near && frame.rules.no_teammate_tackles)
}

/// The player's whole place.
fn place(frame: &Frame<'_>) -> (i16, i16) {
    let sprite = &frame.state.sprites[frame.player];
    (sprite.x.whole(), sprite.y.whole())
}

/// The receiver's section (upstream `receiver_expect_pass_tick`).
pub(super) fn receiver_expect_pass(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let (x, y) = place(frame);
    if !PITCH_X.contains(&x) || !PITCH_Y.contains(&y) {
        let held = frame.info_mut();
        held.passing_to_player = 0;
        held.passing_ball = 0;
        return Ok(Label::SnapDest);
    }
    if frame.info().player_number != 0 {
        meet_the_pass(frame);
    } else {
        kick(frame.state, frame.player, frame.team)?;
    }
    if !in_play(frame.state) {
        return break_control(frame);
    }
    slide_or_take(frame)
}

/// A human's long or spun pass in play: where he meets it (upstream `pass_assist_entry_checks`):
/// where he is when it is still or straight at him, ahead the way it goes, forgotten when it
/// goes away from him.
fn meet_the_pass(frame: &mut Frame<'_>) {
    let held = frame.info();
    let long = held.long_pass != 0 || held.long_spin_pass != 0;
    let spun = long || held.left_spin != 0 || held.right_spin != 0;
    let ball = &frame.state.sprites[SpriteId::Ball];
    if !spun || ball.speed < MEET_SPEED || held.passing_to_player == 0 {
        return;
    }
    let (x, y) = place(frame);
    let ball_direction = ball.full_direction;
    let (dx, dy) = if ball.direction < 0 {
        (0, 0)
    } else {
        let own = frame.state.sprites[frame.player].full_direction;
        let angle = i16::from(ball_direction.to_le_bytes()[0])
            .wrapping_sub(i16::from(own.to_le_bytes()[0]))
            .to_le_bytes()[0];
        if AWAY.contains(&angle) {
            let held = frame.info_mut();
            held.passing_to_player = 0;
            held.passing_ball = 0;
            return;
        }
        if angle <= STRAIGHT || angle >= STRAIGHT.wrapping_neg() {
            (0, 0)
        } else {
            let lead = if long { LONG_LEAD } else { SHORT_LEAD };
            let lead = if angle.cast_signed() >= 0 {
                lead
            } else {
                -lead
            };
            let direction = ball_direction.wrapping_add(lead).wrapping_add(HALF_STEP) & BYTE;
            MEETING_OFFSETS[usize::from((direction >> STEP_SHIFT).cast_unsigned())]
        }
    };
    let held = frame.info_mut();
    held.ball_x = x.wrapping_add(dx);
    held.ball_y = y.wrapping_add(dy);
}

/// Out of play (upstream `breakplay_control_setup_entry`): his restart's team's controls his
/// when the ball is at his feet (a goalkeeper holding it always), facing the camera's way (his
/// own when the camera has none); a throw-in's taker to his place.
fn break_control(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if frame.state.ball.last_team_played_before_break != Pointer::To(frame.team) {
        return Ok(Label::Finalize);
    }
    let holding = game_state(frame.state) == Some(GameState::KeeperHoldsBall) && frame.is_keeper();
    if !holding && frame.state.sprites[frame.player].ball_distance != 0 {
        return follow(frame);
    }
    if frame.state.camera.camera_direction.cast_signed() >= DIRECTIONS {
        frame.state.camera.camera_direction =
            frame.state.sprites[frame.player].direction.cast_unsigned();
    }
    frame.state.sprites[frame.player].direction = frame.state.camera.camera_direction.cast_signed();
    controls_his(frame);
    frame.state.sprites[SpriteId::Ball].speed = 0;
    played_by(frame.state, frame.team, frame.player);
    frame.state.bench.penalty = 0;
    frame.state.ball.player_had_ball = 0;
    update_player_with_ball(frame.state, frame.player)?;
    pass_done(frame);
    if throw_in_state(frame.state) {
        set_throw_in_player_destination(frame.state, frame.player);
        set_player_animation_table(frame.state, AnimTable::AboutToThrowIn, frame.player)?;
        let sprite = &mut frame.state.sprites[frame.player];
        sprite.player_state = u8::from(PlayerState::ThrowIn);
        sprite.player_down_timer = 0;
        frame.state.flow.hide_ball = 1;
    }
    Ok(Label::Finalize)
}

/// The team's controls the receiver's, the pass and the shot over.
fn controls_his(frame: &mut Frame<'_>) {
    let held = frame.info_mut();
    held.controlled_player = held.pass_to_player;
    held.pass_to_player = Pointer::Null;
    held.player_switch_timer = SWITCH_FRAMES;
    held.passing_ball = 0;
    held.passing_to_player = 0;
    held.shooting = 0;
}

/// The pass's kick forgotten.
fn pass_done(frame: &mut Frame<'_>) {
    let held = frame.info_mut();
    held.pass_kick_timer = 0;
    held.passing_kicking_player = Pointer::Null;
    held.field_74 = 0;
}

/// In play (upstream `inplay_try_begin_tackle`, `pass_chase_try_autoswitch`): his slide with
/// fire near a low ball, unless the controlled player is nearer it or a tackle tweak leaves it
/// to him; the ball his once it is low and very close, or close and fast; else his run.
fn slide_or_take(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let held = frame.info();
    let direction = held.current_allowed_direction;
    let fired = !frame.is_keeper()
        && held.fire_this_frame != 0
        && direction >= 0
        && held.pl_not_far_from_ball != 0;
    // Faithful to the original: whether a team-mate has the ball is read only for a slide.
    let left_to_him = fired
        && held.player_number != 0
        && (frame.rules.tackle_controlled_player || teammate_has_ball(frame)?);
    let held = frame.info();
    if fired && !left_to_him && (held.ball_less_equal4 != 0 || held.ball4_to8 != 0) {
        let mine = frame.state.sprites[frame.player].ball_distance;
        let farther = match held.controlled_player {
            Pointer::Null => true,
            Pointer::Sentinel => return Err(PlayersError::SentinelPlayer),
            Pointer::To(controlled) => frame.state.sprites[controlled].ball_distance >= mine,
        };
        if farther {
            let opponents = frame.opponents()?;
            frame.info_mut().header_or_tackle = 1;
            player_begin_tackling(frame.state, direction, frame.player, frame.team)?;
            frame.info_mut().ball_can_be_controlled = 0;
            let them = info_mut(frame.state, opponents);
            them.passing_to_player = 0;
            them.passing_kicking_player = Pointer::Null;
            return Ok(Label::Finalize);
        }
    }
    let held = frame.info();
    if held.ball_less_equal4 == 0 || teammate_has_ball(frame)? {
        return follow(frame);
    }
    let held = frame.info();
    let fast = frame.state.sprites[SpriteId::Ball].speed >= FAST_PASS;
    if !(fast && held.pl_close_to_ball != 0) && held.pl_very_close_to_ball == 0 {
        return follow(frame);
    }
    take(frame)
}

/// The ball his (upstream `autoswitch_commit`): the controls his, he stops; the ball at his
/// feet or in a goalkeeper's hands, a goalkeeper playing it, or claiming it from the opponents.
fn take(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    controls_his(frame);
    let (x, y) = place(frame);
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.dest_x = x;
    sprite.dest_y = y;
    let keeper = frame.is_keeper();
    if keeper {
        update_ball_with_controlling_goalkeeper(frame.state, frame.player)?;
    } else {
        update_controlling_player(frame.state, frame.player)?;
    }
    pass_done(frame);
    if keeper {
        let own = frame.state.ball.last_team_played == Pointer::To(frame.team)
            && frame.state.ball.player_had_ball != 0;
        if own {
            goalkeeper_claimed_the_ball(frame.state, frame.style, frame.player, frame.team)?;
        } else {
            let held = frame.info_mut();
            held.goalkeeper_playing = 1;
            held.goalie_playing_or_out = 1;
            held.ball_out_of_play_or_keeper = 1;
        }
    }
    played_by(frame.state, frame.team, frame.player);
    frame.state.bench.penalty = 0;
    frame.state.ball.player_had_ball = 0;
    Ok(Label::Finalize)
}

/// His run to where he meets the pass (upstream `pass_follow_decide`): supporting from where
/// he is when a team-mate has the ball (the no teammate tackles tweak) or the controlled player
/// is nearer it, close enough; a receiving goalkeeper not out of his area; a receiver stopped at
/// the edge of a box at a goal kick.
fn follow(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let distance = frame.state.sprites[frame.player].ball_distance;
    if teammate_has_ball(frame)? {
        frame.info_mut().passing_ball = 0;
        if distance.cast_unsigned() <= SUPPORT {
            return Ok(Label::SnapDest);
        }
    } else if frame.info().passing_ball == 0 {
        let supported = match frame.info().controlled_player {
            Pointer::Null => false,
            Pointer::Sentinel => return Err(PlayersError::SentinelPlayer),
            Pointer::To(controlled) => {
                let theirs = frame.state.sprites[controlled].ball_distance;
                theirs.cast_unsigned() <= SUPPORT && theirs <= distance
            }
        };
        if supported {
            if distance.cast_unsigned() <= SUPPORT {
                return Ok(Label::SnapDest);
            }
        } else {
            frame.info_mut().passing_ball = 1;
        }
    }
    let held = frame.info();
    let (to_x, to_y) = (held.ball_x, held.ball_y);
    let (x, y) = place(frame);
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.dest_x = to_x;
    sprite.dest_y = to_y;
    if (x, y) == (to_x, to_y) {
        return Ok(Label::Finalize);
    }
    if in_play(frame.state) && frame.is_keeper() && frame.info().goalkeeper_playing == 0 {
        let out = match frame.team {
            TeamSide::Bottom => y < LOWER_KEEPER_AREA,
            TeamSide::Top => y > UPPER_KEEPER_AREA,
        } || !KEEPER_AREA_X.contains(&x);
        if out {
            let held = frame.info_mut();
            held.pass_to_player = Pointer::Null;
            held.passing_ball = 0;
            held.passing_to_player = 0;
            return Ok(Label::SnapDest);
        }
        return Ok(Label::Finalize);
    }
    let at_box =
        GOAL_KICK_BOX_X.contains(&x) && (y <= UPPER_GOAL_KICK_BOX || y >= LOWER_GOAL_KICK_BOX);
    if frame.state.flow.goal_out != 0 && !frame.is_keeper() && at_box {
        return Ok(Label::SnapDest);
    }
    Ok(Label::Finalize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_meeting_offsets_are_upstream_s() {
        assert_eq!(MEETING_OFFSETS[0], (0, -1000));
        assert_eq!(MEETING_OFFSETS[8], (1000, 0));
        assert_eq!(MEETING_OFFSETS[31], (-199, -1000));
    }
}
