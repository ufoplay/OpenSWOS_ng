//! The match's camera (upstream src/move_camera.c, src/camera.c's simulation half, src/display.c
//! `SetCameraCoordinates`): its move each frame, its position set, the origin and height the
//! match's draw-dependent decisions measure from. The render camera and the scroll's counters
//! are the view's.

use openswos_game_style::{GameStyle, Release};
use openswos_math::Fixed;
use thiserror::Error;

use super::game_types::{GameState, PlayState};
use super::portable::{Pointer, TeamSide};
use super::rules::{MatchRules, SCREEN_HEIGHT, SCREEN_WIDTH, SimView};
use super::sprites::SpriteId;
use super::state::{CardShown, MatchState};

/// The pitch's width in pixels (`0x2A0`).
pub(super) const PITCH_WIDTH: i16 = 0x2A0;

/// The pitch's height in pixels.
pub(super) const PITCH_HEIGHT: i32 = 880;

/// How far the camera may pan, against the Amiga's 336-wide buffer whatever the view
/// (`SetCameraCoordinates`: `0x2A0 - SCREEN_WIDTH`).
pub(super) const SCREEN_PAN: i16 = PITCH_WIDTH - SCREEN_WIDTH;

/// The direction a stopped game's camera drifts in, by a direction: x, y signs
/// (`nextCameraDirections`).
const DRIFT: [(i32, i32); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

/// The camera's acceleration a frame.
const ACCELERATION: u16 = 2;

/// The camera's speed, either way, at which it stops accelerating.
const TOP_SPEED: i16 = 40;

/// The camera's most movement a frame, 16.16 (`MAX_CAMERA_MOVEMENT`: 5 pixels).
const MAX_MOVEMENT: i32 = 0x5_0000;

/// A step's fraction of the distance left: a quarter (`asr.w #2`), each unit worth a quarter of a
/// pixel (`0x4000`).
const EASING_SHIFT: u32 = 2;

/// See [`EASING_SHIFT`].
const QUARTER_PIXEL: i32 = 0x4000;

/// The margin the camera keeps from the pitch's sides in play.
const PLAY_MARGIN: i16 = 63;

/// The margin at a set piece, a booking or the bench.
pub(super) const NARROW_MARGIN: i16 = 37;

/// The margin while a substitute waits to go on.
const BENCH_MARGIN: i16 = 51;

/// Where the camera looks during a shoot-out: the penalty spot.
const PENALTY_SPOT: (i16, i16) = (336, 107);

/// Where it looks as the substitutes' menu closes.
pub(super) const LEAVING_BENCH: (i16, i16) = (211, 449);

/// The bench's y, where the camera looks at the bench.
const BENCH_Y: i16 = 0x1C1;

/// Where it looks at full time and other breaks: the centre.
const CENTRE: (i16, i16) = (0x150, 0x1C1);

/// Where it looks at the result after the game.
const RESULT: (i16, i16) = (0x150, 0x81);

/// Where it looks as the teams go to and from the tunnel.
const TUNNEL: (i16, i16) = (0x24E, 0x1C1);

/// How far the bench view may be from the camera's y for the bench view to count as reached.
const BENCH_REACHED: i16 = 10;

/// The camera's y at least (16), at a training match 80.
const MIN_Y: i16 = 0x10;

/// See [`MIN_Y`]: at a training match.
const MIN_Y_TRAINING: i16 = 0x50;

/// The camera's y at most, at a view 200 lines tall (`SIM_CAMERA_MAX_Y`: 664 less the lines past
/// 200).
const MAX_Y_AT_200: i16 = 664;

/// See [`MAX_Y_AT_200`]: at a training match (`SIM_CAMERA_MAX_Y_TRN`).
const MAX_Y_TRAINING_AT_200: i16 = 616;

/// The view's lines the camera's limits are measured from.
const LIMIT_LINES: i16 = 200;

/// The DOS release's view the camera aims with in its code (`SIM_CAM_AIM_*`): its width.
const DOS_AIM_WIDTH: i16 = 320;

/// See [`DOS_AIM_WIDTH`]: its height.
const DOS_AIM_HEIGHT: i16 = 200;

/// Why the camera cannot move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CameraError {
    /// A pointer upstream reads through (the booked player, the last team's controlled player)
    /// is no sprite or team.
    #[error("a pointer the camera reads through points nowhere")]
    NoTarget,
    /// A direction is none of the 8 (upstream reads past its table).
    #[error("direction {0} is none of the 8")]
    NoDirection(i16),
}

/// The origin, 16.16, of a view `width` wide over the pitch (upstream `viewOriginX16`): the
/// camera scaled onto the narrower range a wider view pans.
fn view_origin_x(camera: Fixed, width: i32) -> i32 {
    let pan = i32::from(SCREEN_PAN);
    let max = i32::from(PITCH_WIDTH) - width;
    if max <= 0 {
        return 0;
    }
    if max >= pan {
        return camera.raw();
    }
    let scaled = i64::from(camera.raw()) * i64::from(max) / i64::from(pan);
    i32::try_from(scaled.clamp(0, i64::from(max) << u16::BITS)).unwrap_or(0)
}

/// The vertical origin of a view `height` tall (upstream `viewOriginY16`), as
/// [`view_origin_x`] against the simulation view's height.
fn view_origin_y(camera: Fixed, view: SimView, height: i32) -> i32 {
    let pan = PITCH_HEIGHT - i32::from(view.height);
    let max = PITCH_HEIGHT - height;
    if max <= 0 {
        return 0;
    }
    if max >= pan {
        return camera.raw();
    }
    let scaled = i64::from(camera.raw()) * i64::from(max) / i64::from(pan);
    i32::try_from(scaled.clamp(0, i64::from(max) << u16::BITS)).unwrap_or(0)
}

/// The camera's x as the simulation's draw width sees it (upstream `Sim_DrawCameraX`).
#[must_use]
pub fn sim_draw_camera_x(state: &MatchState, view: SimView) -> i16 {
    Fixed::from_raw(view_origin_x(state.camera.camera_x, view.draw_width)).whole()
}

/// The camera's x as the screen sees it (upstream `Render_CameraX`), the screen the view the
/// match is simulated in: the game camera's to a view no wider than the original's, scaled
/// onto a wider one's pan.
#[must_use]
pub(crate) fn render_camera_x(state: &MatchState, view: SimView) -> i16 {
    Fixed::from_raw(view_origin_x(state.camera.camera_x, i32::from(view.width))).whole()
}

/// The camera's y as the screen sees it (upstream `Render_CameraY`), the screen the view the
/// match is simulated in: the game camera's.
#[must_use]
pub(crate) fn render_camera_y(state: &MatchState, view: SimView) -> i16 {
    Fixed::from_raw(view_origin_y(
        state.camera.camera_y,
        view,
        i32::from(view.height),
    ))
    .whole()
}

/// The camera's x centred across the pitch (upstream `SIM_CAMERA_CENTRE_X`: 168 at the original's
/// width).
#[must_use]
pub(super) fn sim_camera_centre_x(view: SimView) -> i16 {
    PITCH_WIDTH.wrapping_sub(view.width) / 2
}

/// The camera's y at most in a match (upstream `SIM_CAMERA_MAX_Y`: 592 at the original's 272
/// lines).
#[must_use]
pub(super) fn sim_camera_max_y(view: SimView) -> i16 {
    MAX_Y_AT_200.wrapping_sub(view.height.wrapping_sub(LIMIT_LINES))
}

/// The height that goes with the simulation's draw width (upstream `Sim_DrawHeight`): the
/// original's 272 lines when it draws wider than the original and the view is shorter, the
/// view's otherwise.
#[must_use]
pub fn sim_draw_height(view: SimView) -> i16 {
    if view.draw_width > i32::from(SCREEN_WIDTH) && view.height < SCREEN_HEIGHT {
        SCREEN_HEIGHT
    } else {
        view.height
    }
}

/// The camera's y as the simulation's draw height sees it (upstream `Sim_DrawCameraY`).
#[must_use]
pub fn sim_draw_camera_y(state: &MatchState, view: SimView) -> i16 {
    let height = i32::from(sim_draw_height(view));
    Fixed::from_raw(view_origin_y(state.camera.camera_y, view, height)).whole()
}

/// The camera at (`x`, `y`) (upstream `SetCameraCoordinates`): x kept within the Amiga's pan, the
/// fractions kept.
pub fn set_camera_coordinates(state: &mut MatchState, x: i16, y: i16) {
    let camera = &mut state.camera;
    camera.camera_x = camera.camera_x.with_whole(x.clamp(0, SCREEN_PAN));
    camera.camera_y = camera.camera_y.with_whole(y);
}

/// Where the camera aims and how tightly: its target, the margin from the pitch's sides, whether
/// its speed stops.
#[derive(Debug, Clone, Copy)]
struct Aim {
    /// Its target.
    target: (i16, i16),
    /// The margin it keeps from the pitch's sides.
    margin: i16,
    /// Whether its speed stops.
    still: bool,
}

/// A fixed aim, its speed stopped.
const fn fixed(target: (i16, i16), margin: i16) -> Aim {
    Aim {
        target,
        margin,
        still: true,
    }
}

/// The game state `word` is, if any of those listed.
fn is(word: u16, states: &[GameState]) -> bool {
    GameState::of_word(word).is_some_and(|state| states.contains(&state))
}

/// The drift of direction `direction`.
fn drift(direction: i16) -> Result<(i32, i32), CameraError> {
    usize::try_from(direction)
        .ok()
        .and_then(|index| DRIFT.get(index))
        .copied()
        .ok_or(CameraError::NoDirection(direction))
}

/// The direction the camera's speed follows: the ball's, or while stopped the last team's
/// controlled player's, else the camera's own direction's, else none.
fn heading(state: &MatchState) -> Result<(i32, i32), CameraError> {
    let ball = &state.sprites[SpriteId::Ball];
    if PlayState::of_word(state.flow.game_state_pl) == Some(PlayState::InProgress) {
        return Ok((ball.delta_x.raw(), ball.delta_y.raw()));
    }
    let player = match state.ball.last_team_played_before_break {
        Pointer::Null => Pointer::Null,
        Pointer::Sentinel => return Err(CameraError::NoTarget),
        Pointer::To(team) => match team {
            TeamSide::Top => state.teams.top_team_data.controlled_player,
            TeamSide::Bottom => state.teams.bottom_team_data.controlled_player,
        },
    };
    match player {
        Pointer::To(player) => drift(state.sprites[player].direction),
        Pointer::Sentinel => Err(CameraError::NoTarget),
        Pointer::Null => {
            let direction = state.camera.camera_direction.cast_signed();
            if direction >= 0 {
                drift(direction)
            } else {
                Ok((0, 0))
            }
        }
    }
}

/// The camera's speed a frame towards `heading`'s signs, up to its top speed (only an exact
/// top speed stops it).
fn accelerate(speed: u16, heading: i32) -> u16 {
    match heading.signum() {
        1 if speed.cast_signed() != TOP_SPEED => speed.wrapping_add(ACCELERATION),
        -1 if speed.cast_signed() != -TOP_SPEED => speed.wrapping_sub(ACCELERATION),
        _ => speed,
    }
}

/// The aim at the substitutes' menu: the bench, tighter once reached unless a goal is in sight or
/// a substitute goes on.
fn bench_aim(state: &MatchState, view: SimView) -> Aim {
    let bench_x = state.bench.bench_xlimit.cast_signed();
    let bench_view = BENCH_Y.wrapping_sub(view.height / 2);
    let camera_y = state.camera.camera_y.whole();
    let reached = (bench_view - BENCH_REACHED..=bench_view + BENCH_REACHED).contains(&camera_y);
    let goal_in_sight = [SpriteId::Goal1Top, SpriteId::Goal2Bottom]
        .iter()
        .any(|&goal| {
            let goal = &state.sprites[goal];
            goal.image_index != -1 && goal.on_screen != 0
        });
    let margin = if !reached || goal_in_sight {
        NARROW_MARGIN
    } else if state.bench.substitute_in_progress != 0 {
        BENCH_MARGIN
    } else {
        0
    };
    fixed((bench_x, BENCH_Y), margin)
}

/// Where the camera aims (upstream `MoveCamera`'s priorities), its speed updated where it follows
/// the play.
fn aim(state: &mut MatchState, view: SimView) -> Result<Aim, CameraError> {
    let flow = &state.flow;
    if state.referee.which_card != CardShown::None {
        let Pointer::To(booked) = state.referee.booked_player else {
            return Err(CameraError::NoTarget);
        };
        let booked = &state.sprites[booked];
        return Ok(fixed((booked.x.whole(), booked.y.whole()), NARROW_MARGIN));
    }
    if state.penalties.playing_penalties != 0 {
        return Ok(fixed(PENALTY_SPOT, 0));
    }
    let bench_x = state.bench.bench_xlimit.cast_signed();
    if flow.wait_for_player_to_go_in_timer != 0 {
        return Ok(fixed((bench_x, BENCH_Y), BENCH_MARGIN));
    }
    if state.bench.leaving_subs_menu != 0 {
        return Ok(fixed(LEAVING_BENCH, NARROW_MARGIN));
    }
    if state.bench.in_substitutes_menu != 0 {
        return Ok(bench_aim(state, view));
    }
    let (dx, dy) = heading(state)?;
    let camera = &mut state.camera;
    camera.camera_xvelocity = accelerate(camera.camera_xvelocity, dx);
    camera.camera_yvelocity = accelerate(camera.camera_yvelocity, dy);
    let flow = &state.flow;
    let in_play = PlayState::of_word(flow.game_state_pl) == Some(PlayState::InProgress);
    let set_piece = is(
        flow.game_state,
        &[
            GameState::CornerLeft,
            GameState::CornerRight,
            GameState::ThrowInForwardRight,
            GameState::ThrowInCenterRight,
            GameState::ThrowInBackRight,
            GameState::ThrowInForwardLeft,
            GameState::ThrowInCenterLeft,
            GameState::ThrowInBackLeft,
        ],
    );
    let margin = if !in_play && set_piece {
        NARROW_MARGIN
    } else {
        PLAY_MARGIN
    };
    let ball = &state.sprites[SpriteId::Ball];
    let at_ball = Aim {
        target: (ball.x.whole(), ball.y.whole()),
        margin,
        still: false,
    };
    let Some(game) = GameState::of_word(flow.game_state) else {
        return Ok(at_ball);
    };
    Ok(match game {
        GameState::StartingGame
        | GameState::CameraGoingToShowers
        | GameState::GoingToHalftime
        | GameState::PlayersGoingToShower => fixed(TUNNEL, margin),
        GameState::FirstHalfEnded => at_ball,
        GameState::GameEnded if flow.penalties_state.cast_signed() >= 0 => at_ball,
        GameState::ResultAfterTheGame => fixed(RESULT, margin),
        GameState::GameEnded
        | GameState::ResultOnHalftime
        | GameState::FirstExtraStarting
        | GameState::FirstExtraEnded => fixed(CENTRE, margin),
        GameState::PlayersToInitialPositions
        | GameState::GoalOutLeft
        | GameState::GoalOutRight
        | GameState::KeeperHoldsBall
        | GameState::CornerLeft
        | GameState::CornerRight
        | GameState::FreeKickLeft1
        | GameState::FreeKickLeft2
        | GameState::FreeKickLeft3
        | GameState::FreeKickCenter
        | GameState::FreeKickRight1
        | GameState::FreeKickRight2
        | GameState::FreeKickRight3
        | GameState::Foul
        | GameState::Penalty
        | GameState::ThrowInForwardRight
        | GameState::ThrowInCenterRight
        | GameState::ThrowInBackRight
        | GameState::ThrowInForwardLeft
        | GameState::ThrowInCenterLeft
        | GameState::ThrowInBackLeft
        | GameState::Penalties => at_ball,
    })
}

/// The camera's move this frame (upstream `MoveCamera`): unless the fans are shown, aimed (at
/// the booked player, the penalty spot, the bench, the tunnel, the centre or the result, or
/// following the play: its speed towards the ball's course, or while stopped the last team's
/// controlled player's direction) and centred by the view the release aims with, its speed added,
/// kept from the pitch's sides by the aim's margin and within its height; then eased a quarter
/// of the way, at most 5 pixels a frame, within the pitch, its coordinates no longer valid.
///
/// # Errors
///
/// [`CameraError`] when a pointer it reads through points nowhere, or a direction is none of
/// the 8 (nothing changed).
pub fn move_camera(
    state: &mut MatchState,
    rules: &MatchRules,
    style: &dyn GameStyle,
) -> Result<(), CameraError> {
    if state.animation.show_fans_counter != 0 {
        return Ok(());
    }
    let view = rules.view;
    let aim = aim(state, view)?;
    let camera = &mut state.camera;
    if aim.still {
        camera.camera_xvelocity = 0;
        camera.camera_yvelocity = 0;
    }
    let (aim_width, aim_height) = match style.release() {
        Release::Dos => (DOS_AIM_WIDTH, DOS_AIM_HEIGHT),
        Release::Amiga => (view.width, view.height),
    };
    let (target_x, target_y) = aim.target;
    let target_x = target_x
        .wrapping_sub(aim_width / 2)
        .wrapping_add(camera.camera_xvelocity.cast_signed());
    let target_y = target_y
        .wrapping_sub(aim_height / 2)
        .wrapping_add(camera.camera_yvelocity.cast_signed());
    let pan = PITCH_WIDTH.wrapping_sub(view.width);
    let x_max = pan.wrapping_sub(aim.margin);
    let target_x = if x_max <= aim.margin {
        pan / 2
    } else {
        target_x.max(aim.margin).min(x_max)
    };
    let lines_past = view.height.wrapping_sub(LIMIT_LINES);
    let (min_y, max_y) = if rules.training {
        (
            MIN_Y_TRAINING,
            MAX_Y_TRAINING_AT_200.wrapping_sub(lines_past),
        )
    } else {
        (MIN_Y, sim_camera_max_y(view))
    };
    let target_y = target_y.max(min_y).min(max_y);
    let dx = target_x.wrapping_sub(camera.camera_x.whole());
    let dy = target_y.wrapping_sub(camera.camera_y.whole());
    if dx == 0 && dy == 0 {
        return Ok(());
    }
    let eased = |delta: i16| {
        (QUARTER_PIXEL * i32::from(delta >> EASING_SHIFT)).clamp(-MAX_MOVEMENT, MAX_MOVEMENT)
    };
    let new_x = eased(dx).wrapping_add(camera.camera_x.raw());
    let new_y = eased(dy).wrapping_add(camera.camera_y.raw());
    let (new_x, new_y) = (Fixed::from_raw(new_x), Fixed::from_raw(new_y));
    camera.camera_x = camera.camera_x.with_fraction(new_x.fraction());
    camera.camera_y = camera.camera_y.with_fraction(new_y.fraction());
    let position_max_y = i16::try_from(PITCH_HEIGHT)
        .unwrap_or(i16::MAX)
        .wrapping_sub(view.height);
    let x = new_x.whole().max(0).min(pan);
    let y = new_y.whole().max(MIN_Y).min(position_max_y);
    set_camera_coordinates(state, x, y);
    state.camera.camera_coordinates_valid = 0;
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_game_style::{Amiga50Hz, Dos70Hz};

    use super::*;

    /// A state in play, the camera at (`x`, `y`), the ball at (`ball_x`, `ball_y`).
    fn in_play(x: i16, y: i16, ball_x: i16, ball_y: i16) -> MatchState {
        let mut state = MatchState::default();
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.flow.game_state = 0xFF;
        state.camera.camera_x = Fixed::from_parts(x, 0);
        state.camera.camera_y = Fixed::from_parts(y, 0);
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.x = Fixed::from_parts(ball_x, 0);
        ball.y = Fixed::from_parts(ball_y, 0);
        state
    }

    #[test]
    fn the_camera_eases_a_sixteenth_of_the_way_at_most_5_pixels_a_frame() {
        let rules = MatchRules::default();
        let mut state = in_play(100, 300, 300, 448);
        assert_eq!(move_camera(&mut state, &rules, &Amiga50Hz), Ok(()));
        let camera = &state.camera;
        assert_eq!(
            (camera.camera_x, camera.camera_y),
            (Fixed::from_parts(102, 0), Fixed::from_parts(300, 0xC000)),
            "x: 32 away; y: 12 away"
        );
        let mut far = in_play(0, 300, 500, 448);
        assert_eq!(move_camera(&mut far, &rules, &Amiga50Hz), Ok(()));
        assert_eq!(far.camera.camera_x.whole(), 5, "273 away, at most 5");
        assert_eq!(camera.camera_coordinates_valid, 0);
        let mut still = state.clone();
        still.sprites[SpriteId::Ball].x = Fixed::from_parts(102 + 168, 0);
        still.sprites[SpriteId::Ball].y = Fixed::from_parts(300 + 136, 0);
        still.camera.camera_coordinates_valid = 1;
        assert_eq!(move_camera(&mut still, &rules, &Amiga50Hz), Ok(()));
        assert_eq!(
            still.camera.camera_coordinates_valid, 1,
            "on target: untouched"
        );
    }

    #[test]
    fn the_camera_s_speed_follows_the_ball_to_40() {
        let rules = MatchRules::default();
        let mut state = in_play(100, 300, 268, 436);
        state.sprites[SpriteId::Ball].delta_x = Fixed::from_raw(1);
        state.sprites[SpriteId::Ball].delta_y = Fixed::from_raw(-1);
        state.camera.camera_xvelocity = 38;
        assert_eq!(move_camera(&mut state, &rules, &Amiga50Hz), Ok(()));
        assert_eq!(
            (state.camera.camera_xvelocity, state.camera.camera_yvelocity),
            (40, 2u16.wrapping_neg())
        );
        assert_eq!(move_camera(&mut state, &rules, &Amiga50Hz), Ok(()));
        assert_eq!(state.camera.camera_xvelocity, 40, "held at the top speed");
    }

    #[test]
    fn the_dos_release_aims_with_its_own_view() {
        let rules = MatchRules::default();
        let mut amiga = in_play(100, 300, 268, 436);
        let mut dos = amiga.clone();
        assert_eq!(move_camera(&mut amiga, &rules, &Amiga50Hz), Ok(()));
        assert_eq!(move_camera(&mut dos, &rules, &Dos70Hz), Ok(()));
        assert_eq!(amiga.camera.camera_x.whole(), 100, "aimed at already");
        assert_eq!(
            (dos.camera.camera_x, dos.camera.camera_y),
            (
                Fixed::from_parts(100, 0x8000),
                Fixed::from_parts(302, 0x4000)
            ),
            "the ball held 160 from the left, 100 lines from the top"
        );
    }

    #[test]
    fn a_booking_or_a_shoot_out_holds_the_camera() {
        let rules = MatchRules::default();
        let mut state = in_play(100, 300, 0, 0);
        state.camera.camera_xvelocity = 9;
        state.referee.which_card = CardShown::Yellow;
        assert_eq!(
            move_camera(&mut state, &rules, &Amiga50Hz),
            Err(CameraError::NoTarget)
        );
        state.referee.booked_player = Pointer::To(SpriteId::Team1Player4);
        assert_eq!(move_camera(&mut state, &rules, &Amiga50Hz), Ok(()));
        assert_eq!(state.camera.camera_xvelocity, 0);
        assert_eq!(state.camera.camera_x.whole(), 96, "towards the margin, 37");
        state.referee.which_card = CardShown::None;
        state.penalties.playing_penalties = 1;
        state.animation.show_fans_counter = 1;
        assert_eq!(move_camera(&mut state, &rules, &Amiga50Hz), Ok(()));
        assert_eq!(state.camera.camera_x.whole(), 96, "the fans shown");
    }

    #[test]
    fn a_stopped_game_drifts_by_the_last_team_s_player() {
        let rules = MatchRules::default();
        let mut state = in_play(100, 300, 268, 436);
        state.flow.game_state_pl = PlayState::Stopped.word();
        state.ball.last_team_played_before_break = Pointer::To(TeamSide::Bottom);
        state.teams.bottom_team_data.controlled_player = Pointer::To(SpriteId::Goalie2);
        state.sprites[SpriteId::Goalie2].direction = 9;
        assert_eq!(
            move_camera(&mut state, &rules, &Amiga50Hz),
            Err(CameraError::NoDirection(9))
        );
        state.sprites[SpriteId::Goalie2].direction = 5;
        assert_eq!(move_camera(&mut state, &rules, &Amiga50Hz), Ok(()));
        assert_eq!(
            (state.camera.camera_xvelocity, state.camera.camera_yvelocity),
            (2u16.wrapping_neg(), 2)
        );
    }

    #[test]
    fn the_breaks_aim_at_their_places() {
        let rules = MatchRules {
            training: true,
            ..MatchRules::default()
        };
        let mut state = in_play(200, 300, 0, 0);
        state.flow.game_state_pl = PlayState::Stopped.word();
        state.camera.camera_direction = u16::MAX;
        state.flow.game_state = u16::from(u8::from(GameState::ResultAfterTheGame));
        assert_eq!(move_camera(&mut state, &rules, &Amiga50Hz), Ok(()));
        assert_eq!(
            (state.camera.camera_x.whole(), state.camera.camera_y.whole()),
            (198, 295),
            "towards 80, training's least"
        );
        state.flow.game_state = u16::from(u8::from(GameState::GameEnded));
        state.flow.penalties_state = u16::MAX;
        assert_eq!(move_camera(&mut state, &rules, &Amiga50Hz), Ok(()));
        assert_eq!(state.camera.camera_x.whole(), 196, "towards the centre");
    }

    #[test]
    fn the_draw_origin_scales_onto_a_wider_view() {
        let mut state = MatchState::default();
        state.camera.camera_x = Fixed::from_parts(336, 0);
        state.camera.camera_y = Fixed::from_parts(680, 0);
        let original = SimView::default();
        assert_eq!(sim_draw_camera_x(&state, original), 336, "the identity");
        let wide = SimView {
            draw_width: 484,
            ..original
        };
        assert_eq!(sim_draw_camera_x(&state, wide), 188, "its whole range");
        let whole = SimView {
            draw_width: 700,
            ..original
        };
        assert_eq!(sim_draw_camera_x(&state, whole), 0);
        let dos = SimView {
            width: 320,
            height: 200,
            draw_width: 484,
        };
        assert_eq!(
            sim_draw_height(dos),
            SCREEN_HEIGHT,
            "taller with the margin drawn"
        );
        assert_eq!(sim_draw_height(original), SCREEN_HEIGHT);
        assert_eq!(sim_draw_camera_y(&state, dos), 608, "680 of 680 onto 608");
        set_camera_coordinates(&mut state, 400, -3);
        assert_eq!(
            (state.camera.camera_x.whole(), state.camera.camera_y.whole()),
            (336, -3)
        );
    }
}
