//! A player's moves (upstream `UpdatePlayers`' `tackle_update_state` to `injury_forever_tick`):
//! his slide (its early release, its slowing on the ground, beside the goal and off the pitch;
//! the ball won, or a foul tested), his headers (the standing one's and the jump's, slowed in
//! the air and off the pitch; the ball hit), up from a tackle or from rolling injured.

use super::super::game_types::PlayerState;
use super::super::headers::{
    player_hitting_jump_header, player_hitting_static_header, set_jump_header_hit_anim_table,
    set_static_header_direction,
};
use super::super::ids::AnimTable;
use super::super::player_anim::set_player_animation_table;
use super::super::portable::Pointer;
use super::super::sprites::SpriteId;
use super::super::tackle_foul::{
    player_tackled_the_ball_strong, player_tackled_the_ball_weak, player_tackling_test_foul,
    set_player_downtime_after_tackle,
};
use super::{Frame, Label, PlayersError, in_play, info_mut, played_by};

/// The speed a player loses each frame on the ground (upstream `_kPlayerGroundConstant`), and
/// in the air (`_kPlayerAirConstant`).
const GROUND_SLOWING: i16 = 0x60;

/// See [`GROUND_SLOWING`].
const AIR_SLOWING: i16 = 0x48;

/// A sliding player's tackling timer from which a release makes it -1: a weak tackle.
const WEAK_RELEASE: i16 = -2;

/// A weak tackle's timer.
const WEAK: i16 = -1;

/// The pitch's x within which a player slides on, and a header lands on.
const PITCH_X: std::ops::RangeInclusive<i16> = 73..=598;

/// The pitch's y between the goal lines.
const PITCH_Y: std::ops::RangeInclusive<i16> = 129..=769;

/// The x of a goal's mouth, where a slide past the line stops dead.
const GOAL_MOUTH: std::ops::RangeInclusive<i16> = 275..=396;

/// A slide's shift beside the goal.
const GOAL_STOP_SHIFT: u32 = 4;

/// The y within which a slide past the line goes on, and a header past it.
const BEHIND_LINES: std::ops::RangeInclusive<i16> = 121..=777;

/// The ball distance (squared) within which a slide or a header reaches it.
const REACH: u32 = 64;

/// A slide's speed from which its foul is tested, the ball not won.
const OFF_BALL_SPEED: i16 = 512;

/// A slide's shift at the pitch's edge, and a header's.
const EDGE_SHIFT: u32 = 3;

/// See [`EDGE_SHIFT`].
const HEADER_EDGE_SHIFT: u32 = 2;

/// The frames the pass's kick timer runs after a slide or a header hits the ball.
const HIT_KICK_FRAMES: i16 = 25;

/// The frames the opponents' ball is lost to a slide.
const WON_BALL_FRAMES: i16 = 12;

/// The spin timer off.
const SPIN_OFF: i16 = -1;

/// A standing header's slowing each frame.
const HEADER_SLOWING: i16 = 16;

/// The ball's heights a header reaches.
const HEADER_HEIGHTS: std::ops::RangeInclusive<i16> = 8..=15;

/// A jump's frames left within which it no longer slows in the air: the attempt's, the hit's.
const ATTEMPT_AIR_FRAMES: u8 = 37;

/// See [`ATTEMPT_AIR_FRAMES`].
const HIT_AIR_FRAMES: u8 = 17;

/// A jump's frames left from which it hits the ball.
const JUMP_HIT_FRAMES: u8 = 42;

/// A header's y between the goal lines' near bands, past which it lands beside the goal.
const HEADER_Y: std::ops::RangeInclusive<i16> = 132..=766;

/// The goal's x around its posts, and its mouth between them.
const HEADER_GOAL: std::ops::RangeInclusive<i16> = 296..=375;

/// See [`HEADER_GOAL`].
const HEADER_MOUTH: std::ops::RangeInclusive<i16> = 305..=366;

/// The goal's x behind the line, where a header stops dead.
const BEHIND_GOAL: std::ops::RangeInclusive<i16> = 0x122..=0x17D;

/// The y within which a tackled player goes on sliding, past which by the goal he slows.
const TACKLED_Y: std::ops::RangeInclusive<i16> = 159..=739;

/// See [`TACKLED_Y`]: the goal's x.
const TACKLED_GOAL: std::ops::RangeInclusive<i16> = 265..=406;

/// A tackled player's shift beside the goal.
const TACKLED_SHIFT: u32 = 2;

/// The player standing again.
fn stand(frame: &mut Frame<'_>) -> Result<(), PlayersError> {
    frame.state.sprites[frame.player].player_state = u8::from(PlayerState::Normal);
    set_player_animation_table(frame.state, AnimTable::PlayerNormalStanding, frame.player)?;
    Ok(())
}

/// The player's down timer, counted: whether it ran out.
fn count_down(frame: &mut Frame<'_>) -> bool {
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.player_down_timer = sprite.player_down_timer.wrapping_sub(1);
    sprite.player_down_timer == 0
}

/// The player's whole place.
fn place(frame: &Frame<'_>) -> (i16, i16) {
    let sprite = &frame.state.sprites[frame.player];
    (sprite.x.whole(), sprite.y.whole())
}

/// The player's ball distance, unsigned.
fn distance(frame: &Frame<'_>) -> u32 {
    frame.state.sprites[frame.player]
        .ball_distance
        .cast_unsigned()
}

/// The opponents' pass forgotten after the player hit the ball, the pass's clock started.
fn their_pass_forgotten(frame: &mut Frame<'_>) -> Result<(), PlayersError> {
    let opponents = frame.opponents()?;
    frame.info_mut().pass_kick_timer = HIT_KICK_FRAMES;
    let them = info_mut(frame.state, opponents);
    them.passing_to_player = 0;
    them.passing_kicking_player = Pointer::Null;
    Ok(())
}

/// A slide (upstream `tackle_update_state`): its timer; up once he is down long enough; a
/// human's early release a weak tackle; slowing on the ground, down once stopped; beside the
/// goal past the line stopped dead, at the pitch's edge slowing; in play with the ball low and
/// near, the ball won, else a fast slide's foul tested.
pub(super) fn tackling(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let sprite = &mut frame.state.sprites[frame.player];
    if sprite.tackling_timer >= 0 {
        sprite.tackling_timer = sprite.tackling_timer.wrapping_add(1);
    }
    if count_down(frame) {
        stand(frame)?;
        return Ok(Label::SnapDest);
    }
    let human = frame.info().player_number != 0;
    let released = frame.info().fire_pressed == 0;
    let sprite = &mut frame.state.sprites[frame.player];
    if sprite.tackling_timer >= 0 && human && released {
        sprite.tackling_timer = sprite.tackling_timer.wrapping_neg();
        if sprite.tackling_timer >= WEAK_RELEASE {
            sprite.tackling_timer = WEAK;
        }
    }
    if sprite.speed == 0 {
        return Ok(Label::Finalize);
    }
    sprite.speed = sprite.speed.wrapping_sub(GROUND_SLOWING);
    if sprite.speed <= 0 {
        sprite.speed = 0;
        set_player_downtime_after_tackle(frame.state, frame.player, frame.team)?;
        return Ok(Label::Finalize);
    }
    let (x, y) = place(frame);
    if !PITCH_X.contains(&x) {
        return Ok(edge(frame));
    }
    if !PITCH_Y.contains(&y) {
        if GOAL_MOUTH.contains(&x) {
            let sprite = &mut frame.state.sprites[frame.player];
            sprite.speed = (sprite.speed >> GOAL_STOP_SHIFT) | 1;
            return Ok(Label::Finalize);
        }
        if !BEHIND_LINES.contains(&y) {
            return Ok(edge(frame));
        }
        return Ok(Label::Finalize);
    }
    let held = frame.info();
    let low = held.ball_less_equal4 != 0 || held.ball4_to8 != 0;
    let sprite = &frame.state.sprites[frame.player];
    if in_play(frame.state) && sprite.tackle_state == 0 && distance(frame) <= REACH && low {
        return won_by_tackle(frame);
    }
    if frame.state.sprites[frame.player].speed >= OFF_BALL_SPEED {
        player_tackling_test_foul(
            frame.state,
            (frame.rules, frame.style),
            frame.player,
            frame.team,
        )?;
    }
    Ok(Label::Finalize)
}

/// The ball won by the slide, weak or strong; the opponents' pass forgotten, their ball lost a
/// while.
fn won_by_tackle(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let opponents = frame.opponents()?;
    played_by(frame.state, frame.team, frame.player);
    frame.state.bench.penalty = 0;
    frame.state.ball.player_had_ball =
        u16::from(super::info(frame.state, opponents).player_has_ball != 0);
    if frame.state.sprites[frame.player].tackling_timer == WEAK {
        player_tackled_the_ball_weak(frame.state, frame.player, frame.team)?;
    } else {
        player_tackled_the_ball_strong(frame.state, frame.player, frame.team)?;
    }
    let player = frame.player;
    frame.info_mut().last_heading_tackling_player = Pointer::To(player);
    their_pass_forgotten(frame)?;
    let them = info_mut(frame.state, opponents);
    them.spin_timer = SPIN_OFF;
    them.won_the_ball_timer = WON_BALL_FRAMES;
    Ok(Label::Finalize)
}

/// A slide at the pitch's edge: slowed by an eighth.
fn edge(frame: &mut Frame<'_>) -> Label {
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.speed = sprite.speed.wrapping_sub(sprite.speed >> EDGE_SHIFT);
    Label::Finalize
}

/// A header at the pitch's edge: slowed by a quarter, then by an eighth of what he had.
fn header_edge(frame: &mut Frame<'_>) -> Label {
    let sprite = &mut frame.state.sprites[frame.player];
    let slowing = sprite.speed >> HEADER_EDGE_SHIFT;
    sprite.speed = sprite.speed.wrapping_sub(slowing);
    sprite.speed = sprite.speed.wrapping_sub(slowing >> 1);
    Label::Finalize
}

/// Whether the ball is at a header's height, near the player, in play, his header still to hit.
fn header_reaches(frame: &Frame<'_>) -> bool {
    let height = frame.state.sprites[SpriteId::Ball].z.whole();
    in_play(frame.state)
        && frame.state.sprites[frame.player].heading == 0
        && distance(frame) <= REACH
        && HEADER_HEIGHTS.contains(&height)
}

/// The ball headed: played by him, the opponents' pass forgotten.
fn headed(frame: &mut Frame<'_>, jump: bool) -> Result<Label, PlayersError> {
    played_by(frame.state, frame.team, frame.player);
    frame.state.bench.penalty = 0;
    frame.state.ball.player_had_ball = 1;
    if jump {
        player_hitting_jump_header(frame.state, frame.player, frame.team)?;
    } else {
        player_hitting_static_header(frame.state, frame.player, frame.team)?;
    }
    their_pass_forgotten(frame)?;
    Ok(Label::Finalize)
}

/// A standing header (upstream `player_static_heading`): up once his timer runs out; slowing,
/// turned to where he heads; the ball at a header's height near him, with a direction held,
/// headed.
pub(super) fn static_heading(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if count_down(frame) {
        stand(frame)?;
        return Ok(Label::SnapDest);
    }
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.speed = sprite.speed.wrapping_sub(HEADER_SLOWING).max(0);
    set_static_header_direction(frame.state, frame.style, frame.player, frame.team)?;
    if !header_reaches(frame) || frame.info().current_allowed_direction < 0 {
        return Ok(Label::Finalize);
    }
    headed(frame, false)
}

/// A jump header (upstream `player_jump_heading`): up once his timer runs out; in the air his
/// picture, slowing, halved once landing; off the pitch slowing, beside the goal stopped dead;
/// early in the jump the ball at a header's height near him, headed.
pub(super) fn jump_heading(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if count_down(frame) {
        return idle_again(frame);
    }
    if frame.state.sprites[frame.player].speed != 0 {
        set_jump_header_hit_anim_table(frame.state, frame.player)?;
        let sprite = &mut frame.state.sprites[frame.player];
        let air = if sprite.animation_table == Pointer::To(AnimTable::JumpHeaderAttempt) {
            ATTEMPT_AIR_FRAMES
        } else {
            HIT_AIR_FRAMES
        };
        if sprite.player_down_timer.cast_unsigned() <= air {
            sprite.speed >>= 1;
            return Ok(Label::Finalize);
        }
        sprite.speed = sprite.speed.wrapping_sub(AIR_SLOWING).max(0);
    }
    let (x, y) = place(frame);
    if !PITCH_X.contains(&x) {
        return Ok(header_edge(frame));
    }
    if !HEADER_Y.contains(&y) {
        if HEADER_GOAL.contains(&x) && !HEADER_MOUTH.contains(&x) {
            return stopped_dead(frame);
        }
        if !PITCH_Y.contains(&y) {
            if BEHIND_GOAL.contains(&x) {
                return stopped_dead(frame);
            }
            if !BEHIND_LINES.contains(&y) {
                return Ok(header_edge(frame));
            }
        }
    }
    if frame.state.sprites[frame.player]
        .player_down_timer
        .cast_unsigned()
        < JUMP_HIT_FRAMES
        || !header_reaches(frame)
    {
        return Ok(Label::Finalize);
    }
    headed(frame, true)
}

/// A header stopped dead by the goal: up again.
fn stopped_dead(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.speed = 0;
    sprite.player_down_timer = 0;
    idle_again(frame)
}

/// The player up again, where he is (upstream `heading_reset_to_idle`).
fn idle_again(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    stand(frame)?;
    Ok(Label::SnapDest)
}

/// Rolling injured: up once his timer runs out (upstream `player_injured_recover_tick`).
pub(super) fn rolling_injured(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if !count_down(frame) {
        return Ok(Label::Finalize);
    }
    idle_again(frame)
}

/// Tackled (upstream `player_tackled_state`): once his timer runs out, injured rolling a while,
/// else up; sliding, slowed by the goal past the boxes.
pub(super) fn tackled(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if count_down(frame) {
        let sprite = &mut frame.state.sprites[frame.player];
        if sprite.injury_level != 0 {
            sprite.speed = 0;
            sprite.player_state = u8::from(PlayerState::RollingInjured);
            // Faithful to the original: the level's low byte is the timer.
            sprite.player_down_timer = sprite.injury_level.to_le_bytes()[0].cast_signed();
            set_player_animation_table(frame.state, AnimTable::PlInjured, frame.player)?;
            return Ok(Label::Finalize);
        }
        return idle_again(frame);
    }
    if frame.state.sprites[frame.player].speed == 0 {
        return Ok(Label::Finalize);
    }
    let (x, y) = place(frame);
    let sprite = &mut frame.state.sprites[frame.player];
    if !TACKLED_Y.contains(&y) && TACKLED_GOAL.contains(&x) {
        sprite.speed = sprite.speed.wrapping_sub(sprite.speed >> TACKLED_SHIFT);
    }
    sprite.speed = sprite.speed.wrapping_sub(GROUND_SLOWING).max(0);
    Ok(Label::Finalize)
}
