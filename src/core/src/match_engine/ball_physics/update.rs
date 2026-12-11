//! The ball's frame (upstream src/ball_physics.c `UpdateBall`): its picture, its move towards its
//! destination at its speed, its friction by the pitch and its height, gravity and its bounces,
//! a held ball's lift; its bounce off the pitch's edges while play is stopped, the goals' nets,
//! posts and crossbars, the woodwork in play; the ball out of play; its shadow, its next place
//! and its quadrant for the tactics. And the ball in a diving goalkeeper's hands
//! (`DoGoalkeeperSprites`). What upstream writes outside the match state there
//! (`_writeOnlyVar04`, `_ballXQuadrantDead`, `_ballYQuadrantDead`) nothing reads.

use openswos_game_style::{GameStyle, Release};
use openswos_math::{Fixed, Point, calculate_delta};
use thiserror::Error;

use super::super::game_timers::{OutOfPlayError, check_if_ball_out_of_play};
use super::super::game_types::{GameState, PlayState};
use super::super::ids::FrameArray;
use super::super::player_anim::{AnimError, word};
use super::super::portable::{FrameRef, Pointer, TeamSide};
use super::super::rules::MatchRules;
use super::super::sound::{DosEvent, dos_event, play_sample3_if_not_training, play_sfx_sample16};
use super::super::sprites::SpriteId;
use super::super::state::MatchState;
use super::{
    BallError, calculate_next_ball_position, reset_both_team_spin_timers,
    update_ball_with_controlling_goalkeeper,
};

/// No picture (`-1`).
const NO_PICTURE: i16 = -1;

/// No direction: the ball not moving (`-1`).
const NO_DIRECTION: i16 = -1;

/// The ball's shadow's picture (`SPR_BALL_SHADOW`).
const SHADOW_PICTURE: i16 = 1069;

/// The shift of the ball's speed to the frames its animation skips.
const ANIMATION_SHIFT: u32 = 9;

/// Half an eighth of a turn, which rounds a full direction to the nearest eighth.
const HALF_EIGHTH: u16 = 16;

/// The shift of a full direction to its eighth.
const EIGHTH_SHIFT: u32 = 5;

/// A full direction's byte.
const FULL_TURN_MASK: u16 = 0xFF;

/// A held ball's height, in the goalkeeper's hands.
const HELD_HEIGHT: i16 = 5;

/// A held ball's lift each frame below [`HELD_HEIGHT`] (16.16), and its drop above it.
const HELD_LIFT: i32 = 0x0002_0004;

/// See [`HELD_LIFT`].
const HELD_DROP: i32 = 0xFFFE_FFFE_u32.cast_signed();

/// The vertical speed (16.16, as unsigned) up to which a bounce stops the ball's bounces.
const LAST_BOUNCE: u32 = 0xA000;

/// The shift of the vertical speed to the bounce's dampening's step.
const BOUNCE_SHIFT: u32 = 8;

/// The ball's x within which it bounces back off the pitch's sides while play is stopped.
const STOPPED_X: std::ops::RangeInclusive<i16> = 53..=618;

/// The ball's y within which it bounces back off the pitch's ends while play is stopped.
const STOPPED_Y: std::ops::RangeInclusive<i16> = 100..=799;

/// The ball's y of the pitch between the goal lines.
const ON_THE_PITCH: std::ops::RangeInclusive<i16> = 129..=769;

/// The upper goal's depth: the ball's y from which it is in or around it, its back, its mouth's
/// low half (the crossbar lower there), behind the bar.
const UPPER_GOAL: std::ops::RangeInclusive<i16> = 113..=128;

/// See [`UPPER_GOAL`]: y up to which it is past the back net.
const UPPER_BACK: i16 = 119;

/// See [`UPPER_GOAL`]: y above which the crossbar is higher.
const UPPER_BAR_STEP: i16 = 123;

/// The lower goal's depth.
const LOWER_GOAL: std::ops::Range<i16> = 770..785;

/// See [`LOWER_GOAL`]: y past which the back net is.
const LOWER_BACK: i16 = 778;

/// The goal's height: above it, over the goal.
const GOAL_TOP: i16 = 19;

/// The crossbar's height.
const CROSSBAR: i16 = 15;

/// The crossbar's height near the upper goal's back.
const LOW_CROSSBAR: i16 = 10;

/// The ball's x, one less, of the goal and its posts.
const GOAL_FRAME: std::ops::RangeInclusive<i16> = 296..=372;

/// The ball's x, one less, of the goal's mouth between the posts.
const GOAL_MOUTH: std::ops::RangeInclusive<i16> = 302..=366;

/// The ball's destination's run past a crossbar it is deflected off.
const BAR_DEFLECTION: i16 = 1000;

/// The ball's speed off a crossbar.
const BAR_SPEED: i16 = 512;

/// The ball's vertical speed against the crossbar (16.16): rising, barely.
const BAR_LIFT: i32 = 1;

/// The ball's speed's shift off the back net and off a side post.
const NET_SHIFT: u32 = 3;

/// See [`NET_SHIFT`].
const POST_SHIFT: u32 = 2;

/// The ball's speed's shift lost to the woodwork in play.
const WOODWORK_SHIFT: u32 = 2;

/// The ball's y near the upper goal line, where the woodwork is.
const UPPER_WOODWORK: std::ops::RangeInclusive<i16> = 129..=132;

/// See [`UPPER_WOODWORK`]: the lower goal line's.
const LOWER_WOODWORK: std::ops::RangeInclusive<i16> = 766..=769;

/// The game tick's bits of the woodwork's deflection, a 16th of a pixel each.
const DEFLECTION_TICKS: u16 = 0x1F;

/// The shift of [`DEFLECTION_TICKS`] to the deflection.
const DEFLECTION_SHIFT: u32 = 4;

/// The deflection's centre, subtracted.
const DEFLECTION_CENTRE: i16 = 0x100;

/// The ball's vertical step (16.16) past which it hits the woodwork hard.
const STRONG_STEP: i32 = 0x5000;

/// A pixel, 16.16: the ball nudged along the pitch off the crossbar.
const ONE_PIXEL: i32 = 0x1_0000;

/// The pitch's middle: x.
const MIDDLE_X: i16 = 336;

/// See [`MIDDLE_X`]: y.
const MIDDLE_Y: i16 = 449;

/// The ball's x within which it is in play.
const IN_PLAY_X: std::ops::RangeInclusive<i16> = 81..=590;

/// The shadow's step from the ball: a pixel right and down, its height lower.
const SHADOW_STEP: i16 = 1;

/// The shadow's drop below the ball, and its height.
const SHADOW_DROP: i16 = 10;

/// The ball's x's quadrants' limits, and the first's start (`_ballXQuadrantLimits`, its pad).
const X_QUADRANTS: [u16; 4] = [0xB7, 0x11D, 0x183, 0x1E9];

/// See [`X_QUADRANTS`]: the first's start.
const X_START: i16 = 81;

/// The ball's y's quadrants' limits (`_ballYQuadrantLimits`).
const Y_QUADRANTS: [u16; 6] = [0xDC, 0x138, 0x193, 0x1EF, 0x24A, 0x2A6];

/// The first y quadrant's start: the X limits' last word (`0x0081`), read before the table.
const Y_START: i16 = 129;

/// The offset within an x quadrant's from its start: its margin.
const X_MARGIN: i16 = 51;

/// The offset within a y quadrant's from its start: its margin.
const Y_MARGIN: i16 = 45;

/// A quadrant's offset's scale: five fifteenths.
const OFFSET_SCALE: (i32, i32) = (5, 15);

/// The quadrants' index's step for each y quadrant.
const Y_QUADRANT_STEP: u16 = 5;

/// The goalkeepers' diving pictures' first, by team (the first's, the second's): diving right,
/// and its second set's when the picture is within it.
const DIVE_PICTURES: [(i16, std::ops::Range<i16>); 2] =
    [(0x359, 0x393..0x3AF), (0x3CD, 0x407..0x423)];

/// The ball's height in a diving goalkeeper's hands, by his picture from the first
/// (`_goalkeeperDiveBallHeights`).
const DIVE_HEIGHTS: [i16; 28] = [
    7, 13, 11, 8, 5, 2, 20, 2, 5, 8, 11, 13, 7, 20, 5, 11, 9, 6, 3, 0, 20, 0, 3, 6, 9, 11, 5, 20,
];

/// The ball's height in a goalkeeper's hands diving left, by his frame
/// (`_kGoalKeeperClaimingBallHeight`).
const CLAIM_HEIGHTS: [i16; 7] = [17, 17, 17, 10, 8, 5, 255];

/// Why the ball's frame cannot be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum UpdateBallError {
    /// The ball's frames cannot be read.
    #[error(transparent)]
    Frames(#[from] AnimError),
    /// The held ball cannot follow its goalkeeper.
    #[error(transparent)]
    Ball(#[from] BallError),
    /// The ball out of play cannot be restarted.
    #[error(transparent)]
    OutOfPlay(#[from] OutOfPlayError),
    /// A team pointer is no team (upstream reads through it).
    #[error("a team pointer is no team")]
    NoTeam,
    /// The goalkeeper holding the ball is none (upstream reads through him).
    #[error("the goalkeeper holding the ball is none")]
    NoKeeper,
    /// A diving goalkeeper's picture or frame is past the ball's heights (upstream halts or
    /// reads past them).
    #[error("{0} is past the ball's heights")]
    PastHeights(i16),
}

/// The ball's frame-index array `array` from its start.
const fn frames(array: FrameArray) -> Pointer<FrameRef> {
    Pointer::To(FrameRef { array, element: 0 })
}

/// The ball's picture: its array by whether it moves (restarted when it changes), its frame
/// stepped by its speed, its picture its frame's (back to the first at the array's end).
fn picture(state: &mut MatchState) -> Result<(), AnimError> {
    let ball = &mut state.sprites[SpriteId::Ball];
    let array = if ball.delta_x.raw() != 0 || ball.delta_y.raw() != 0 {
        frames(FrameArray::BallMovingFrameIndices)
    } else {
        frames(FrameArray::BallStaticFrameIndices)
    };
    if ball.frame_indices_table != array {
        ball.frame_indices_table = array;
        ball.frame_index = 0;
    }
    let speed = ball.speed.cast_unsigned();
    let mut stepped = false;
    if speed != 0 {
        let skipped = ((speed >> ANIMATION_SHIFT) + 1).cast_signed();
        ball.cycle_frames_timer = ball.cycle_frames_timer.wrapping_sub(skipped);
        if ball.cycle_frames_timer < 0 {
            ball.frame_index = ball.frame_index.wrapping_add(1);
            ball.cycle_frames_timer = ball.frame_delay;
            stepped = true;
        }
    }
    if !stepped && ball.image_index >= 0 {
        return Ok(());
    }
    let frame = word(ball.frame_indices_table, ball.frame_index)?;
    ball.image_index = if frame >= 0 {
        frame
    } else {
        ball.frame_index = 0;
        word(ball.frame_indices_table, 0)?
    };
    Ok(())
}

/// The ball's whole `raw` (16.16) as upstream reads its whole part.
const fn whole_of(raw: i32) -> i16 {
    (raw >> u16::BITS) as i16
}

/// `destination` reflected about `from`'s whole part (upstream `reverseDestXDirection`).
const fn reflected(destination: i16, from: i32) -> i16 {
    let at = whole_of(from);
    at.wrapping_sub(destination.wrapping_sub(at))
}

/// A held ball's vertical step (upstream's keeper holds ball's arm): none while a substitute of
/// the restarting team without a controlled player comes on (its height cleared); else the ball
/// following its goalkeeper while it moves, and lifted to his hands' height or dropped to it.
fn held_step(state: &mut MatchState) -> Result<Option<i32>, UpdateBallError> {
    let restarting = state.ball.last_team_played_before_break;
    let controlled = |state: &MatchState| match restarting {
        Pointer::To(TeamSide::Top) => Ok(state.teams.top_team_data.controlled_player),
        Pointer::To(TeamSide::Bottom) => Ok(state.teams.bottom_team_data.controlled_player),
        Pointer::Null | Pointer::Sentinel => Err(UpdateBallError::NoTeam),
    };
    if state.bench.substitute_in_progress != 0
        && state.bench.team_that_substitutes == restarting
        && controlled(state)? == Pointer::Null
    {
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.z = ball.z.with_whole(0);
        return Ok(None);
    }
    if state.sprites[SpriteId::Ball].speed != 0 {
        let Pointer::To(keeper) = controlled(state)? else {
            return Err(UpdateBallError::NoKeeper);
        };
        update_ball_with_controlling_goalkeeper(state, keeper)?;
    }
    let z = state.sprites[SpriteId::Ball].z.whole();
    Ok(if z == HELD_HEIGHT {
        None
    } else if z.cast_unsigned() <= HELD_HEIGHT.cast_unsigned() {
        Some(HELD_LIFT)
    } else {
        Some(HELD_DROP)
    })
}

/// The ball's height and vertical speed: a held ball's step, else gravity's while it rises or
/// falls; on the ground its bounce (its speed and its vertical speed lost by the pitch), the
/// bounce's sample, the bounces' end.
fn height(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), UpdateBallError> {
    let dz = state.sprites[SpriteId::Ball].delta_z.raw();
    let step = if GameState::of_word(state.flow.game_state) == Some(GameState::KeeperHoldsBall) {
        held_step(state)?
    } else if dz == 0 {
        return Ok(());
    } else {
        Some(dz.wrapping_sub(style.ball().gravity.cast_signed()) | 1)
    };
    let ball = &mut state.sprites[SpriteId::Ball];
    let Some(mut dz) = step else {
        ball.delta_z = Fixed::from_raw(0);
        return Ok(());
    };
    ball.z = Fixed::from_raw(ball.z.raw().wrapping_add(dz));
    if ball.z.raw() >= 0 {
        ball.delta_z = Fixed::from_raw(dz);
        return Ok(());
    }
    let speed = ball.speed.cast_unsigned();
    let lost = (u32::from(speed) * u32::from(rules.pitch.speed_bounce())) >> BOUNCE_SHIFT;
    ball.speed = speed
        .wrapping_sub(u16::try_from(lost).unwrap_or(u16::MAX))
        .cast_signed();
    ball.z = ball.z.with_whole(0);
    dz = dz.wrapping_neg();
    let [_, _, high, low] = (dz >> BOUNCE_SHIFT).to_be_bytes();
    let dampening = u32::from(u16::from_be_bytes([high, low])) * u32::from(rules.pitch.bounce());
    dz = dz.wrapping_sub(dampening.cast_signed()) | 1;
    if dz.cast_unsigned() <= LAST_BOUNCE {
        ball.delta_z = Fixed::from_raw(0);
        return Ok(());
    }
    ball.delta_z = Fixed::from_raw(dz);
    play_sfx_sample16(state);
    Ok(())
}

/// The ball restored to where it was before its step.
fn restore(state: &mut MatchState, (x, y, z): (i32, i32, i32)) {
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.x = Fixed::from_raw(x);
    ball.y = Fixed::from_raw(y);
    ball.z = Fixed::from_raw(z);
}

/// While play is stopped, the ball back off the pitch's sides and ends: its destination
/// reflected, its speed halved, its step undone.
fn bounce_off_the_edges(state: &mut MatchState, saved: (i32, i32, i32)) {
    if PlayState::of_word(state.flow.game_state_pl) == Some(PlayState::InProgress) {
        return;
    }
    let ball = &mut state.sprites[SpriteId::Ball];
    let x = ball.x.whole();
    if !STOPPED_X.contains(&x) {
        ball.dest_x = x.wrapping_sub(ball.dest_x.wrapping_sub(x));
        ball.speed = (ball.speed.cast_unsigned() >> 1).cast_signed();
        restore(state, saved);
    }
    let ball = &mut state.sprites[SpriteId::Ball];
    let y = ball.y.whole();
    if !STOPPED_Y.contains(&y) {
        ball.dest_y = y.wrapping_sub(ball.dest_y.wrapping_sub(y));
        ball.speed = (ball.speed.cast_unsigned() >> 1).cast_signed();
        restore(state, saved);
    }
}

/// What the ball meets in or around a goal.
enum InTheGoal {
    /// The crossbar of the upper goal, or the lower's.
    Crossbar { upper: bool },
    /// The back net.
    BackNet,
    /// A side post or net.
    SidePost,
}

/// What the ball at (`x` one less, `y`, `z`) meets in or around a goal, none.
fn in_the_goal(x: i16, y: i16, z: i16) -> Option<InTheGoal> {
    if ON_THE_PITCH.contains(&y) || z > GOAL_TOP || !GOAL_FRAME.contains(&x) {
        return None;
    }
    let upper = y < *ON_THE_PITCH.start();
    let (inside, under_the_bar, past_the_back) = if upper {
        if !UPPER_GOAL.contains(&y) {
            return None;
        }
        let bar = if y > UPPER_BAR_STEP {
            CROSSBAR
        } else {
            LOW_CROSSBAR
        };
        (true, z <= bar, y < UPPER_BACK)
    } else {
        (LOWER_GOAL.contains(&y), z <= CROSSBAR, y > LOWER_BACK)
    };
    if !inside {
        return None;
    }
    if !under_the_bar {
        return Some(InTheGoal::Crossbar { upper });
    }
    if !GOAL_MOUTH.contains(&x) {
        return Some(InTheGoal::SidePost);
    }
    past_the_back.then_some(InTheGoal::BackNet)
}

/// The ball off a goal's net, post or crossbar: a crossbar stops it under the bar's height,
/// else deflects it up the pitch; the back net and a post reflect its destination, stop the
/// spins and slow it (an eighth, a quarter).
fn off_the_goal(state: &mut MatchState, saved: (i32, i32, i32)) {
    let ball = &state.sprites[SpriteId::Ball];
    let Some(meets) = in_the_goal(
        ball.x.whole().wrapping_sub(1),
        ball.y.whole(),
        ball.z.whole(),
    ) else {
        return;
    };
    let (x, y, z) = saved;
    match meets {
        InTheGoal::Crossbar { upper } => {
            let ball = &mut state.sprites[SpriteId::Ball];
            ball.delta_z = Fixed::from_raw(BAR_LIFT);
            // The height before this frame's move (D7 in the PC game's UpdateBall, the Xbox
            // 360 game's too): a ball that only now went above the bar stops on it.
            if Fixed::from_raw(z).whole() <= CROSSBAR {
                ball.speed = 0;
                restore(state, saved);
            } else {
                let run = if upper {
                    -BAR_DEFLECTION
                } else {
                    BAR_DEFLECTION
                };
                ball.dest_y = ball.y.whole().wrapping_add(run);
                ball.speed = BAR_SPEED;
                ball.z = Fixed::from_raw(z);
            }
        }
        InTheGoal::BackNet => {
            let ball = &mut state.sprites[SpriteId::Ball];
            ball.dest_y = reflected(ball.dest_y, y);
            reset_both_team_spin_timers(state);
            let ball = &mut state.sprites[SpriteId::Ball];
            ball.speed = (ball.speed.cast_unsigned() >> NET_SHIFT).cast_signed();
            ball.x = Fixed::from_raw(x);
            ball.y = Fixed::from_raw(y);
        }
        InTheGoal::SidePost => {
            let ball = &mut state.sprites[SpriteId::Ball];
            ball.dest_x = reflected(ball.dest_x, x);
            reset_both_team_spin_timers(state);
            let ball = &mut state.sprites[SpriteId::Ball];
            ball.speed = (ball.speed.cast_unsigned() >> POST_SHIFT).cast_signed();
            ball.x = Fixed::from_raw(x);
            ball.y = Fixed::from_raw(y);
        }
    }
}

/// In play, the ball off the woodwork near a goal line: off the crossbar (a weak vertical step,
/// above the posts) back down and a pixel along; off a post's side (a weak step, outside the
/// mouth) its destination reflected and deflected along the pitch by the tick; a strong step
/// into the goal line reflected and deflected across. Each slows it a quarter, with the miss's
/// samples.
fn off_the_woodwork(state: &mut MatchState, rules: &MatchRules, saved: (i32, i32, i32)) {
    if PlayState::of_word(state.flow.game_state_pl) != Some(PlayState::InProgress) {
        return;
    }
    let ball = &state.sprites[SpriteId::Ball];
    let (x, y, z) = (
        ball.x.whole().wrapping_sub(1),
        ball.y.whole(),
        ball.z.whole(),
    );
    if !(UPPER_WOODWORK.contains(&y) || LOWER_WOODWORK.contains(&y))
        || z > GOAL_TOP
        || !GOAL_FRAME.contains(&x)
    {
        return;
    }
    let above = z > CROSSBAR;
    if !above && GOAL_MOUTH.contains(&x) {
        return;
    }
    let ticks = (state.clock.current_game_tick & DEFLECTION_TICKS).cast_signed();
    let deflection = (ticks << DEFLECTION_SHIFT).wrapping_sub(DEFLECTION_CENTRE);
    let step = ball.delta_y.raw();
    let (saved_x, mut saved_y, saved_z) = saved;
    if (-STRONG_STEP..=STRONG_STEP).contains(&step) {
        let ball = &mut state.sprites[SpriteId::Ball];
        if above {
            ball.delta_z = Fixed::from_raw(ball.delta_z.raw().wrapping_neg());
            ball.z = Fixed::from_raw(saved_z);
            saved_y = saved_y.wrapping_add(ONE_PIXEL);
        } else {
            ball.dest_y = reflected(ball.dest_y, saved_y);
            reset_both_team_spin_timers(state);
            let ball = &mut state.sprites[SpriteId::Ball];
            ball.dest_y = ball.dest_y.wrapping_add(deflection);
        }
    } else {
        let into_the_line = if y <= MIDDLE_Y { step < 0 } else { step >= 0 };
        if !into_the_line {
            return;
        }
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.dest_y = reflected(ball.dest_y, saved_y);
        reset_both_team_spin_timers(state);
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.dest_x = ball.dest_x.wrapping_add(deflection);
    }
    dos_event(state, DosEvent::Woodwork, !above);
    dos_event(state, DosEvent::MissCrowd, false);
    play_sample3_if_not_training(state, rules);
    let ball = &mut state.sprites[SpriteId::Ball];
    let speed = ball.speed.cast_unsigned();
    ball.speed = speed.wrapping_sub(speed >> WOODWORK_SHIFT).cast_signed();
    ball.x = Fixed::from_raw(saved_x);
    ball.y = Fixed::from_raw(saved_y);
}

/// The ball's quadrant for the tactics, from its next place in play (and at a half's or the
/// game's end), else from the restart's place (the middle for a goalkeeper's ball): its index,
/// and its offset within its quadrant.
fn quadrant(state: &mut MatchState) {
    let flow = &state.flow;
    let game_state = GameState::of_word(flow.game_state);
    let ball = &state.ball;
    let (x, y) = if PlayState::of_word(flow.game_state_pl) == Some(PlayState::InProgress)
        || matches!(
            game_state,
            Some(GameState::FirstHalfEnded | GameState::GameEnded)
        ) {
        (
            ball.ball_next_x.cast_signed(),
            ball.ball_next_y.cast_signed(),
        )
    } else if matches!(
        game_state,
        Some(GameState::KeeperHoldsBall | GameState::GoalOutLeft | GameState::GoalOutRight)
    ) {
        (MIDDLE_X, MIDDLE_Y)
    } else {
        (
            flow.foul_xcoordinate.cast_signed(),
            flow.foul_ycoordinate.cast_signed(),
        )
    };
    let band = |at: i16, limits: &[u16], start: i16| {
        let passed = limits
            .iter()
            .take_while(|&&limit| at.cast_unsigned() >= limit)
            .count();
        let from = passed
            .checked_sub(1)
            .map_or(start, |last| limits[last].cast_signed());
        (u16::try_from(passed).expect("a few limits"), from)
    };
    let offset = |at: i16, from: i16, margin: i16| {
        let (times, per) = OFFSET_SCALE;
        let scaled = i32::from(at.wrapping_sub(from).wrapping_sub(margin)) * times / per;
        i16::try_from(scaled)
            .expect("a fifth's third of a word")
            .cast_unsigned()
    };
    let (x_band, x_from) = band(x, &X_QUADRANTS, X_START);
    let (y_band, y_from) = band(y, &Y_QUADRANTS, Y_START);
    let ball = &mut state.ball;
    ball.player_xquadrant_offset = offset(x, x_from, X_MARGIN);
    ball.player_yquadrant_offset = offset(y, y_from, Y_MARGIN);
    ball.ball_quadrant_index = x_band + y_band * Y_QUADRANT_STEP;
}

/// The ball's frame (upstream `UpdateBall`): its picture (none when hidden, its shadow's
/// shown); its direction and step towards its destination at its speed; its friction (the
/// pitch's while no one has it, the air's off the ground); its height; the pitch's edges while
/// play is stopped; a goal's net, posts and crossbar; the woodwork and the ball out of play in
/// play; its shadow below it, its next place, its quadrant.
///
/// # Errors
///
/// [`UpdateBallError`] when its frames cannot be read, a held ball's team or goalkeeper is
/// none, or the ball out of play cannot be restarted.
pub fn update_ball(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), UpdateBallError> {
    if state.flow.hide_ball == 0 {
        state.sprites[SpriteId::BallShadow].image_index = SHADOW_PICTURE;
        picture(state)?;
    } else {
        state.sprites[SpriteId::Ball].image_index = NO_PICTURE;
        state.sprites[SpriteId::BallShadow].image_index = NO_PICTURE;
    }
    let ball = &mut state.sprites[SpriteId::Ball];
    let saved = (ball.x.raw(), ball.y.raw(), ball.z.raw());
    let delta = calculate_delta(
        Point {
            x: ball.x.whole(),
            y: ball.y.whole(),
        },
        Point {
            x: ball.dest_x,
            y: ball.dest_y,
        },
        ball.speed,
        style.delta_scale(),
    );
    ball.delta_x = Fixed::from_raw(delta.x);
    ball.delta_y = Fixed::from_raw(delta.y);
    ball.direction = match delta.direction {
        Some(full) => {
            ball.full_direction = i16::from(full);
            ((u16::from(full) + HALF_EIGHTH) & FULL_TURN_MASK).cast_signed() >> EIGHTH_SHIFT
        }
        None => NO_DIRECTION,
    };
    let physics = style.ball();
    let mut friction = physics.ground_friction.cast_signed();
    if state.teams.top_team_data.player_has_ball == 0
        && state.teams.bottom_team_data.player_has_ball == 0
    {
        friction = friction.wrapping_add(physics.pitch_friction[rules.pitch.index()]);
    }
    let ball = &mut state.sprites[SpriteId::Ball];
    if ball.z.whole() != 0 {
        friction = physics.air_friction.cast_signed();
    }
    ball.speed = ball.speed.wrapping_sub(friction).max(0);
    ball.x = Fixed::from_raw(ball.x.raw().wrapping_add(ball.delta_x.raw()));
    ball.y = Fixed::from_raw(ball.y.raw().wrapping_add(ball.delta_y.raw()));
    height(state, style, rules)?;
    bounce_off_the_edges(state, saved);
    off_the_goal(state, saved);
    off_the_woodwork(state, rules, saved);
    let ball = &state.sprites[SpriteId::Ball];
    let (x, y) = (ball.x.whole(), ball.y.whole());
    if PlayState::of_word(state.flow.game_state_pl) == Some(PlayState::InProgress)
        && (!IN_PLAY_X.contains(&x) || !ON_THE_PITCH.contains(&y))
    {
        check_if_ball_out_of_play(state, style, rules)?;
    }
    let ball = &state.sprites[SpriteId::Ball];
    let (x, y, z) = (ball.x.whole(), ball.y.whole(), ball.z.whole());
    let half = (z.cast_unsigned() >> 1).cast_signed();
    let quarter = half >> 1;
    let shadow = &mut state.sprites[SpriteId::BallShadow];
    shadow.x = shadow
        .x
        .with_whole(x.wrapping_add(half).wrapping_add(SHADOW_STEP));
    shadow.y = shadow.y.with_whole(
        y.wrapping_add(quarter)
            .wrapping_add(SHADOW_STEP)
            .wrapping_sub(SHADOW_DROP),
    );
    shadow.z = shadow.z.with_whole(-SHADOW_DROP);
    calculate_next_ball_position(state, style);
    quadrant(state);
    Ok(())
}

/// The ball in diving goalkeeper `keeper`'s hands, `y` from him: the DOS release's keeper's x
/// whole and y fraction, the Amiga's x whole and fraction; on the ground, still.
fn on_the_diving_keeper(state: &mut MatchState, style: &dyn GameStyle, keeper: SpriteId, y: i16) {
    let gk = &state.sprites[keeper];
    let (gk_x, gk_y) = (gk.x, gk.y);
    let ball = &mut state.sprites[SpriteId::Ball];
    match style.goalkeepers() {
        Release::Dos => {
            ball.x = ball.x.with_whole(gk_x.whole());
            ball.y = ball.y.with_fraction(gk_y.fraction());
        }
        Release::Amiga => ball.x = gk_x,
    }
    ball.y = ball.y.with_whole(gk_y.whole().wrapping_add(y));
    ball.z = ball.z.with_whole(0);
    ball.delta_z = Fixed::from_raw(0);
    ball.speed = 0;
}

/// The ball in a diving goalkeeper's hands (upstream `DoGoalkeeperSprites`): the top team's
/// goalkeeper's, else the bottom's (his team's first or second goalkeeper by its number); at
/// the height of his dive's picture diving right, of his frame diving left.
///
/// # Errors
///
/// [`UpdateBallError::PastHeights`] when his picture or frame is past the heights (upstream
/// halts or reads past them).
pub fn do_goalkeeper_sprites(
    state: &mut MatchState,
    style: &dyn GameStyle,
) -> Result<(), UpdateBallError> {
    let teams = &state.teams;
    let diving = [(&teams.top_team_data, 1), (&teams.bottom_team_data, -1)]
        .into_iter()
        .find_map(|(team, y)| {
            if team.goalkeeper_diving_right != 0 {
                Some((team.team_number, true, y))
            } else if team.goalkeeper_diving_left != 0 {
                Some((team.team_number, false, y))
            } else {
                None
            }
        });
    let Some((number, right, y)) = diving else {
        return Ok(());
    };
    let (keeper, (first, second)) = if number == 1 {
        (SpriteId::Goalie1, DIVE_PICTURES[0].clone())
    } else {
        (SpriteId::Goalie2, DIVE_PICTURES[1].clone())
    };
    on_the_diving_keeper(state, style, keeper, y);
    let gk = &state.sprites[keeper];
    let height = if right {
        let base = if second.contains(&gk.image_index) {
            second.start
        } else {
            first
        };
        let frame = gk.image_index.wrapping_sub(base);
        usize::try_from(frame)
            .ok()
            .and_then(|frame| DIVE_HEIGHTS.get(frame))
            .ok_or(UpdateBallError::PastHeights(frame))?
    } else {
        let frame = gk.frame_switch_counter;
        usize::try_from(frame)
            .ok()
            .and_then(|frame| CLAIM_HEIGHTS.get(frame))
            .ok_or(UpdateBallError::PastHeights(frame))?
    };
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.z = ball.z.with_whole(*height);
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_game_style::{Amiga50Hz, Dos70Hz};

    use super::*;
    use crate::match_engine::rules::PitchSurface;
    use crate::match_engine::sound::Cue;

    /// A state with the ball at (`x`, `y`) on the ground, play stopped.
    fn ball_at(x: i16, y: i16) -> MatchState {
        let mut state = MatchState::default();
        state.flow.game_state_pl = PlayState::Stopped.word();
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.x = Fixed::from_parts(x, 0);
        ball.y = Fixed::from_parts(y, 0);
        ball.dest_x = x;
        ball.dest_y = y;
        state
    }

    fn update(state: &mut MatchState) -> Result<(), UpdateBallError> {
        update_ball(state, &Amiga50Hz, &MatchRules::default())
    }

    #[test]
    fn a_moving_ball_plays_its_moving_frames_by_its_speed() {
        let mut state = ball_at(MIDDLE_X, MIDDLE_Y);
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.dest_x = MIDDLE_X + 100;
        ball.speed = 0x0400;
        ball.delta_x = Fixed::from_raw(1);
        ball.cycle_frames_timer = 2;
        ball.frame_delay = 4;
        assert_eq!(update(&mut state), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!(
            ball.frame_indices_table,
            frames(FrameArray::BallMovingFrameIndices)
        );
        assert_eq!(
            (ball.frame_index, ball.cycle_frames_timer),
            (1, 4),
            "3 frames skipped"
        );
        assert_eq!(
            ball.image_index,
            FrameArray::BallMovingFrameIndices.words()[1]
        );
        assert_eq!(
            state.sprites[SpriteId::BallShadow].image_index,
            SHADOW_PICTURE
        );
        assert_eq!((ball.direction, ball.full_direction), (2, 64), "right");
    }

    #[test]
    fn a_hidden_ball_has_no_picture() {
        let mut state = ball_at(MIDDLE_X, MIDDLE_Y);
        state.flow.hide_ball = 1;
        state.sprites[SpriteId::Ball].image_index = 7;
        assert_eq!(update(&mut state), Ok(()));
        assert_eq!(state.sprites[SpriteId::Ball].image_index, NO_PICTURE);
        assert_eq!(state.sprites[SpriteId::BallShadow].image_index, NO_PICTURE);
        assert_eq!(
            state.sprites[SpriteId::Ball].direction,
            NO_DIRECTION,
            "still"
        );
    }

    #[test]
    fn the_pitch_slows_a_free_ball_and_the_air_a_high_one() {
        let physics = Amiga50Hz.ball();
        let rules = MatchRules {
            pitch: PitchSurface::Muddy,
            ..MatchRules::default()
        };
        let mut state = ball_at(MIDDLE_X, MIDDLE_Y);
        state.sprites[SpriteId::Ball].speed = 100;
        assert_eq!(update_ball(&mut state, &Amiga50Hz, &rules), Ok(()));
        let free = physics.ground_friction.cast_signed() + physics.pitch_friction[1];
        assert_eq!(state.sprites[SpriteId::Ball].speed, 100 - free);
        let mut state = ball_at(MIDDLE_X, MIDDLE_Y);
        state.teams.top_team_data.player_has_ball = 1;
        state.sprites[SpriteId::Ball].speed = 100;
        state.sprites[SpriteId::Ball].z = Fixed::from_parts(3, 0);
        assert_eq!(update_ball(&mut state, &Amiga50Hz, &rules), Ok(()));
        assert_eq!(
            state.sprites[SpriteId::Ball].speed,
            100 - physics.air_friction.cast_signed()
        );
        state.sprites[SpriteId::Ball].speed = 1;
        assert_eq!(update_ball(&mut state, &Amiga50Hz, &rules), Ok(()));
        assert_eq!(state.sprites[SpriteId::Ball].speed, 0, "not below 0");
    }

    #[test]
    fn a_ball_hitting_the_ground_bounces_by_the_pitch() {
        let mut state = ball_at(MIDDLE_X, MIDDLE_Y);
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.z = Fixed::from_raw(0x8000);
        ball.delta_z = Fixed::from_raw(-0x4_0000);
        assert_eq!(update(&mut state), Ok(()));
        let gravity = Amiga50Hz.ball().gravity.cast_signed();
        let falling = (-0x4_0000 - gravity) | 1;
        let rising = falling.wrapping_neg();
        let dampened = (rising - ((rising >> 8) & 0xFFFF) * 96) | 1;
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!((ball.z.whole(), ball.delta_z.raw()), (0, dampened));
        assert!(state.cues.sent().contains(&Cue::Dos(DosEvent::Bounce, 0)));
        let mut state = ball_at(MIDDLE_X, MIDDLE_Y);
        state.sprites[SpriteId::Ball].delta_z = Fixed::from_raw(-0x8000);
        assert_eq!(update(&mut state), Ok(()));
        assert_eq!(
            state.sprites[SpriteId::Ball].delta_z.raw(),
            0,
            "the last bounce"
        );
    }

    #[test]
    fn a_held_ball_rises_to_its_goalkeeper_s_hands() {
        let mut state = ball_at(MIDDLE_X, MIDDLE_Y);
        state.flow.game_state = u16::from(u8::from(GameState::KeeperHoldsBall));
        state.ball.last_team_played_before_break = Pointer::To(TeamSide::Top);
        assert_eq!(update(&mut state), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!((ball.z.raw(), ball.delta_z.raw()), (HELD_LIFT, HELD_LIFT));
        state.sprites[SpriteId::Ball].z = Fixed::from_parts(HELD_HEIGHT, 0);
        assert_eq!(update(&mut state), Ok(()));
        assert_eq!(state.sprites[SpriteId::Ball].delta_z.raw(), 0, "held");
        state.sprites[SpriteId::Ball].speed = 100;
        assert_eq!(update(&mut state), Err(UpdateBallError::NoKeeper));
    }

    #[test]
    fn while_stopped_the_ball_bounces_back_off_the_pitch_s_edges() {
        let mut state = ball_at(*STOPPED_X.end(), MIDDLE_Y);
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.dest_x = *STOPPED_X.end() + 50;
        ball.speed = 0x0800;
        assert_eq!(update(&mut state), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!(ball.x.whole(), *STOPPED_X.end(), "the step undone");
        assert!(ball.dest_x < *STOPPED_X.end(), "reflected");
        let friction = Amiga50Hz.ball().ground_friction.cast_signed();
        assert_eq!(ball.speed, (0x0800 - friction) / 2);
    }

    #[test]
    fn the_back_net_and_the_posts_stop_the_ball() {
        let mut state = ball_at(MIDDLE_X, 115);
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.speed = 0x0100;
        ball.dest_y = 60;
        assert_eq!(update(&mut state), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        assert!(ball.dest_y > 115, "reflected off the back");
        let friction = Amiga50Hz.ball().ground_friction.cast_signed();
        assert_eq!(ball.speed, (0x0100 - friction) >> NET_SHIFT);
        let mut state = ball_at(*GOAL_MOUTH.start(), 125);
        state.sprites[SpriteId::Ball].dest_x = 200;
        state.sprites[SpriteId::Ball].speed = 0x0100;
        assert_eq!(update(&mut state), Ok(()));
        assert!(
            state.sprites[SpriteId::Ball].dest_x > 250,
            "reflected off the post"
        );
    }

    #[test]
    fn a_high_ball_over_the_crossbar_runs_on() {
        let mut state = ball_at(MIDDLE_X, 125);
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.z = Fixed::from_parts(CROSSBAR + 2, 0);
        ball.delta_z = Fixed::from_raw(1);
        assert_eq!(update(&mut state), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!((ball.speed, ball.dest_y), (BAR_SPEED, 125 - BAR_DEFLECTION));
    }

    #[test]
    fn a_ball_rising_past_the_crossbar_in_the_goal_stops_on_its_height_before_the_move() {
        let mut state = ball_at(MIDDLE_X, 125);
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.z = Fixed::from_parts(CROSSBAR, 0);
        ball.delta_z = Fixed::from_parts(2, 0);
        ball.speed = BAR_SPEED;
        assert_eq!(update(&mut state), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!(ball.speed, 0, "stopped, not deflected");
        assert_eq!(ball.z.whole(), CROSSBAR, "back where it was");
    }

    #[test]
    fn in_play_the_woodwork_deflects_the_ball() {
        let mut state = ball_at(*GOAL_FRAME.start() + 1, 130);
        state.flow.game_state_pl = PlayState::InProgress.word();
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.dest_y = 100;
        ball.speed = 0x0080;
        state.clock.current_game_tick = 16;
        assert_eq!(update(&mut state), Ok(()));
        assert_eq!(
            state.sprites[SpriteId::Ball].dest_y,
            160,
            "reflected about 130, deflected by 0 on the tick"
        );
        assert!(
            state.cues.sent().contains(&Cue::Dos(DosEvent::Woodwork, 1)),
            "a post's side"
        );
    }

    #[test]
    fn the_ball_s_quadrant_is_its_next_place_s_in_play() {
        let mut state = ball_at(MIDDLE_X, MIDDLE_Y);
        state.flow.game_state = u16::from(u8::from(GameState::KeeperHoldsBall));
        state.ball.last_team_played_before_break = Pointer::To(TeamSide::Top);
        assert_eq!(update(&mut state), Ok(()));
        // The middle: x past 2 limits (0x11D), y past 3 (0x193).
        assert_eq!(state.ball.ball_quadrant_index, 2 + 3 * Y_QUADRANT_STEP);
        let x_offset = ((MIDDLE_X - 0x11D - X_MARGIN) * 5 / 15).cast_unsigned();
        assert_eq!(state.ball.player_xquadrant_offset, x_offset);
        let mut state = ball_at(MIDDLE_X, MIDDLE_Y);
        state.flow.foul_xcoordinate = 10;
        state.flow.foul_ycoordinate = 10;
        assert_eq!(update(&mut state), Ok(()));
        assert_eq!(state.ball.ball_quadrant_index, 0, "the restart's place");
        assert_eq!(
            state.ball.player_yquadrant_offset,
            ((10 - Y_START - Y_MARGIN) * 5 / 15).cast_unsigned()
        );
    }

    #[test]
    fn a_diving_goalkeeper_holds_the_ball_at_his_dive_s_height() {
        let mut state = MatchState::default();
        state.teams.bottom_team_data.goalkeeper_diving_right = 1;
        state.teams.bottom_team_data.team_number = 2;
        let keeper = &mut state.sprites[SpriteId::Goalie2];
        keeper.x = Fixed::from_parts(300, 0x8000);
        keeper.y = Fixed::from_parts(700, 0x4000);
        keeper.image_index = 0x3CD + 1;
        assert_eq!(do_goalkeeper_sprites(&mut state, &Amiga50Hz), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!(
            (ball.x, ball.y.whole(), ball.z.whole()),
            (Fixed::from_parts(300, 0x8000), 699, 13)
        );
        assert_eq!(ball.y.fraction(), 0, "the Amiga's: its own");
        assert_eq!(do_goalkeeper_sprites(&mut state, &Dos70Hz), Ok(()));
        assert_eq!(
            state.sprites[SpriteId::Ball].y.fraction(),
            0x4000,
            "the DOS release's"
        );
        state.sprites[SpriteId::Goalie2].image_index = 0x3CD + 28;
        assert_eq!(
            do_goalkeeper_sprites(&mut state, &Amiga50Hz),
            Err(UpdateBallError::PastHeights(28))
        );
        let mut state = MatchState::default();
        state.teams.top_team_data.goalkeeper_diving_left = 1;
        state.teams.top_team_data.team_number = 1;
        state.sprites[SpriteId::Goalie1].frame_switch_counter = 3;
        assert_eq!(do_goalkeeper_sprites(&mut state, &Amiga50Hz), Ok(()));
        assert_eq!(state.sprites[SpriteId::Ball].z.whole(), 10);
    }
}
