//! The ball's physics (upstream src/ball_physics.c). Today its leaves and the placements over
//! them: the teams' spin timers reset, a player's game record, the ball at a player's feet or in
//! a goalkeeper's hands, a player at the ball, a throw-in's taker placed, where the ball lands,
//! where it crosses a goalkeeper's line, a kick's or a pass's aftertouch. What upstream writes
//! outside the match state there (`_strikeDestY`/`Z`, `_ballNextZDeadVar`) nothing reads.

use openswos_game_style::GameStyle;
use openswos_math::Fixed;
use thiserror::Error;

use super::game_types::{GameState, PlayState};
use super::portable::{Pointer, TeamSide};
use super::records::TeamInfo;
use super::sprites::SpriteId;
use super::state::{MatchState, Teams};

mod update;

pub use update::*;

/// A team's spin timer off (`0xFFFF`).
const SPIN_OFF: i16 = -1;

/// A team's game record's players.
const RECORD_PLAYERS: usize = 16;

/// Where the ball sits at a player's feet, by his direction (`_kBallPlOffsets`: x, y).
const BALL_AT_FEET: [(i16, i16); DIRECTIONS] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

/// Where a player stands from the ball he has, by his direction (`_kPlayerWithBallOffsets`).
const PLAYER_AT_BALL: [(i16, i16); DIRECTIONS] = [
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
];

/// The directions a sprite faces.
const DIRECTIONS: usize = 8;

/// The direction bits a turn is measured in (`& 7`).
const DIRECTION_MASK: i16 = 7;

/// A turn of half the compass: no spin, no lift.
const HALF_TURN: i16 = 4;

/// The turns that lift a kick or lengthen a pass: a quarter, either way.
const QUARTER_TURNS: [i16; 2] = [2, 6];

/// The turns that make a kick high or a pass a long spin pass: from 3 to 5 eighths.
const BACK_TURNS: std::ops::RangeInclusive<i16> = 3..=5;

/// The spin timer's frame at which a kick may be lifted.
const LIFT_FRAME: i16 = 4;

/// The spin timer's frames: it runs out at 10.
const SPIN_FRAMES: usize = 10;

/// The spin each frame of the timer multiplies (`_kSpinMultiplierFactor`).
const SPIN_MULTIPLIER: [i16; SPIN_FRAMES] = [5, 4, 3, 2, 2, 2, 2, 1, 1, 1];

/// A kick's spin by its direction and side: left (x, y), right (x, y) (`_kKickSpinFactor`).
const KICK_SPIN: [[i16; 4]; DIRECTIONS] = [
    [-32, 0, 32, 0],
    [0, -23, 23, 0],
    [0, -32, 0, 32],
    [23, 0, 0, 23],
    [32, 0, -32, 0],
    [0, 23, -23, 0],
    [0, 32, 0, -32],
    [-23, 0, 0, -23],
];

/// A pass's spin, as [`KICK_SPIN`] (`_kPassingSpinFactor`).
const PASS_SPIN: [[i16; 4]; DIRECTIONS] = [
    [-16, 0, 16, 0],
    [0, -11, 11, 0],
    [0, -16, 0, 16],
    [11, 0, 0, 11],
    [16, 0, -16, 0],
    [0, 11, -11, 0],
    [0, 16, 0, -16],
    [-11, 0, 0, -11],
];

/// A high kick's vertical speed, 16.16 (`_kHighKickDeltaZ`).
const HIGH_KICK_DELTA_Z: i32 = 0x2_0000;

/// A high kick's speed (`_kHighKickBallSpeed`).
const HIGH_KICK_SPEED: i16 = 0x0A80;

/// A kick's vertical speed, not high (`_kNormalKickDeltaZ`).
const NORMAL_KICK_DELTA_Z: i32 = 0x1_6000;

/// A kick's speed, not high (`_kNormalKickBallSpeed`).
const NORMAL_KICK_SPEED: i16 = 0x0A00;

/// The shift of a speed's quarter.
const QUARTER: u32 = 2;

/// The shift of a speed's eighth.
const EIGHTH: u32 = 3;

/// A throw-in on the pitch's left half: the ball's x below it (the pitch's middle).
const PITCH_MIDDLE_X: u16 = 336;

/// How far a throw-in's taker stands from the ball, sideways.
const THROW_IN_OFFSET: i16 = 3;

/// A velocity of one pixel a frame, 16.16: slower the ball is still, for the predictions.
const ONE_PIXEL: i32 = 0x1_0000;

/// The ball's height (whole) up to which its landing is integrated frame by frame.
const LOW_HEIGHT: u16 = 20;

/// The height up to which it is integrated by two frames.
const MIDDLE_HEIGHT: u16 = 30;

/// The height up to which it is integrated by four frames; above, by eight.
const HIGH_HEIGHT: u16 = 35;

/// The steps' shifts: one frame, two, four, eight.
const STEP_SHIFTS: [u32; 4] = [0, 1, 2, 3];

/// The top goalkeeper's line of not-high balls, 16.16 (135.0).
const TOP_NOT_HIGH_LINE: i32 = 135 << 16;

/// The top goalkeeper's strike line (129.0).
const TOP_STRIKE_LINE: i32 = 129 << 16;

/// The bottom goalkeeper's line of not-high balls (763.0).
const BOTTOM_NOT_HIGH_LINE: i32 = 763 << 16;

/// The bottom goalkeeper's strike line (769.0).
const BOTTOM_STRIKE_LINE: i32 = 769 << 16;

/// The highest drop the ground's prediction tries first (20.0).
const GROUND_DROP_FIRST: i32 = 20 << 16;

/// The lowest drop it tries (13.0): lower, no prediction.
const GROUND_DROP_LAST: i32 = 13 << 16;

/// No landing predicted (`-1`).
const NO_GROUND: u16 = 0xFFFF;

/// Why the ball's physics cannot be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BallError {
    /// A team pointer (its game record, its opponents) is not a team (upstream reads through
    /// it).
    #[error("a team pointer is not a team")]
    NoTeam,
    /// A direction is none of the 8 (upstream reads past its tables).
    #[error("direction {0} is none of the 8")]
    NoDirection(i16),
    /// The spin timer is past the multipliers (upstream reads past them).
    #[error("spin timer {0} is past the multipliers")]
    SpinPastTable(i16),
    /// A player's ordinal is no place of his team's 16.
    #[error("player ordinal {0} is no place of a team's 16")]
    NoPlace(i16),
}

/// The team of `pointer`.
fn side(pointer: Pointer<TeamSide>) -> Result<TeamSide, BallError> {
    match pointer {
        Pointer::To(side) => Ok(side),
        Pointer::Null | Pointer::Sentinel => Err(BallError::NoTeam),
    }
}

/// The match info of `team`.
fn info(state: &MatchState, team: TeamSide) -> &TeamInfo {
    match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    }
}

/// The match info of `team`, to change.
fn info_mut(teams: &mut Teams, team: TeamSide) -> &mut TeamInfo {
    match team {
        TeamSide::Top => &mut teams.top_team_data,
        TeamSide::Bottom => &mut teams.bottom_team_data,
    }
}

/// The entry of `table` for direction `direction`.
fn by_direction<T: Copy>(table: &[T; DIRECTIONS], direction: i16) -> Result<T, BallError> {
    usize::try_from(direction)
        .ok()
        .and_then(|index| table.get(index))
        .copied()
        .ok_or(BallError::NoDirection(direction))
}

/// Both teams' spin timers off (upstream `ResetBothTeamSpinTimers`).
pub fn reset_both_team_spin_timers(state: &mut MatchState) {
    state.teams.top_team_data.spin_timer = SPIN_OFF;
    state.teams.bottom_team_data.spin_timer = SPIN_OFF;
}

/// The game record of `player` of `team`: its team and his place in it (upstream
/// `GetPlayerPointerFromShirtNumber`: his ordinal less 1).
///
/// # Errors
///
/// [`BallError::NoTeam`] when the team's game record is not a team's,
/// [`BallError::NoPlace`] when the ordinal is no place of its 16 (upstream points past it).
pub fn player_record(
    state: &MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<(TeamSide, usize), BallError> {
    let record = side(info(state, team).in_game_team)?;
    let ordinal = state.sprites[player].player_ordinal;
    let place = usize::from(ordinal.cast_unsigned().wrapping_sub(1));
    if place < RECORD_PLAYERS {
        Ok((record, place))
    } else {
        Err(BallError::NoPlace(ordinal))
    }
}

/// The ball stopped at the feet of `player`, by his direction; its height's whole part cleared
/// and its vertical speed halved, as the goalkeeper's hands bring it down (`hands`: its
/// height kept, its vertical speed made negative); the spin timers off.
fn ball_at(state: &mut MatchState, player: SpriteId, hands: bool) -> Result<(), BallError> {
    let sprite = &state.sprites[player];
    let (dx, dy) = by_direction(&BALL_AT_FEET, sprite.direction)?;
    let x = sprite.x.whole().wrapping_add(dx);
    let y = sprite.y.whole().wrapping_add(dy);
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.speed = 0;
    ball.x = ball.x.with_whole(x);
    ball.y = ball.y.with_whole(y);
    ball.dest_x = x;
    ball.dest_y = y;
    let halved = ball.delta_z.raw() >> 1;
    if hands {
        ball.delta_z = Fixed::from_raw(if halved >= 0 { -halved } else { halved });
    } else {
        ball.z = ball.z.with_whole(0);
        ball.delta_z = Fixed::from_raw(halved);
    }
    reset_both_team_spin_timers(state);
    Ok(())
}

/// The ball at the feet of `player`, who controls it (upstream `UpdateControllingPlayer`):
/// stopped a pixel ahead of him by his direction, on the ground (its height's fraction kept),
/// its vertical speed halved; the spin timers off.
///
/// # Errors
///
/// [`BallError::NoDirection`] when he faces none of the 8 directions (nothing changed).
pub fn update_controlling_player(
    state: &mut MatchState,
    player: SpriteId,
) -> Result<(), BallError> {
    ball_at(state, player, false)
}

/// The ball in the hands of goalkeeper `player` (upstream
/// `UpdateBallWithControllingGoalkeeper`): as [`update_controlling_player`], its height kept, its
/// vertical speed halved and brought down.
///
/// # Errors
///
/// As [`update_controlling_player`].
pub fn update_ball_with_controlling_goalkeeper(
    state: &mut MatchState,
    player: SpriteId,
) -> Result<(), BallError> {
    ball_at(state, player, true)
}

/// `player` at the ball he has, a pixel behind it by his direction (upstream
/// `UpdatePlayerWithBall`); the spin timers off.
///
/// # Errors
///
/// As [`update_controlling_player`].
pub fn update_player_with_ball(state: &mut MatchState, player: SpriteId) -> Result<(), BallError> {
    let ball = &state.sprites[SpriteId::Ball];
    let (ball_x, ball_y) = (ball.x.whole(), ball.y.whole());
    let sprite = &mut state.sprites[player];
    let (dx, dy) = by_direction(&PLAYER_AT_BALL, sprite.direction)?;
    let x = ball_x.wrapping_add(dx);
    let y = ball_y.wrapping_add(dy);
    sprite.x = sprite.x.with_whole(x);
    sprite.y = sprite.y.with_whole(y);
    sprite.dest_x = x;
    sprite.dest_y = y;
    reset_both_team_spin_timers(state);
    Ok(())
}

/// A throw-in's taker `player` at the ball, 3 pixels outside it (upstream
/// `SetThrowInPlayerDestinationCoordinates`: left of it on the pitch's left half, by the ball's
/// x unsigned).
pub fn set_throw_in_player_destination(state: &mut MatchState, player: SpriteId) {
    let ball = &state.sprites[SpriteId::Ball];
    let (ball_x, ball_y) = (ball.x.whole(), ball.y.whole());
    let x = if ball_x.cast_unsigned() < PITCH_MIDDLE_X {
        ball_x.wrapping_sub(THROW_IN_OFFSET)
    } else {
        ball_x.wrapping_add(THROW_IN_OFFSET)
    };
    let sprite = &mut state.sprites[player];
    sprite.x = sprite.x.with_whole(x);
    sprite.dest_x = x;
    sprite.y = sprite.y.with_whole(ball_y);
    sprite.dest_y = ball_y;
}

/// A value's whole part, 16.16, as its registered word.
const fn whole_word(raw: i32) -> u16 {
    Fixed::from_raw(raw).whole().cast_unsigned()
}

/// Where the ball lands (upstream `CalculateNextBallPosition`): its flight integrated until its
/// height goes below the ground, by a frame while it falls low, by two, four or eight frames
/// higher or rising (its steps and gravity scaled, its height scaled down); its position kept
/// when it is not moving.
pub fn calculate_next_ball_position(state: &mut MatchState, style: &dyn GameStyle) {
    let ball = &state.sprites[SpriteId::Ball];
    let (mut x, mut y, mut z) = (ball.x.raw(), ball.y.raw(), ball.z.raw());
    if ball.speed != 0 {
        let mut dz = ball.delta_z.raw();
        let [one, two, four, eight] = STEP_SHIFTS;
        let height = ball.z.whole().cast_unsigned();
        let shift = if dz > 0 || height > HIGH_HEIGHT {
            eight
        } else if height > MIDDLE_HEIGHT {
            four
        } else if height > LOW_HEIGHT {
            two
        } else {
            one
        };
        let scaled = |value: i32| value.cast_unsigned().wrapping_shl(shift).cast_signed();
        let (dx, dy) = (scaled(ball.delta_x.raw()), scaled(ball.delta_y.raw()));
        let gravity = scaled(style.ball().gravity.cast_signed());
        z >>= shift;
        loop {
            x = x.wrapping_add(dx);
            y = y.wrapping_add(dy);
            dz = dz.wrapping_sub(gravity);
            z = z.wrapping_add(dz);
            if z < 0 {
                break;
            }
        }
    }
    state.ball.ball_next_x = whole_word(x);
    state.ball.ball_next_y = whole_word(y);
}

/// The ball's flight, 16.16, integrated a frame at a time.
#[derive(Debug, Clone, Copy)]
struct Flight {
    /// Its x.
    x: i32,
    /// Its y.
    y: i32,
    /// Its height.
    z: i32,
    /// Its step in x.
    dx: i32,
    /// Its step in y.
    dy: i32,
    /// Its vertical speed.
    dz: i32,
    /// What its vertical speed loses a frame.
    gravity: i32,
}

impl Flight {
    /// A frame flown.
    fn step(&mut self) {
        self.dz = self.dz.wrapping_sub(self.gravity);
        self.z = self.z.wrapping_add(self.dz);
        self.x = self.x.wrapping_add(self.dx);
        self.y = self.y.wrapping_add(self.dy);
    }

    /// Frames flown while `on` holds of the coordinate `coordinate` reads, then the last one
    /// taken back in x and height (its vertical speed kept a frame on).
    fn fly_while(&mut self, coordinate: fn(&Self) -> i32, on: fn(i32) -> bool) {
        loop {
            self.step();
            if !on(coordinate(self)) {
                break;
            }
        }
        self.x = self.x.wrapping_sub(self.dx);
        self.z = self.z.wrapping_sub(self.dz);
    }

    /// Its position's whole parts, its height not below the ground.
    fn place(&self) -> [u16; 3] {
        let height = whole_word(self.z).cast_signed().max(0);
        [
            whole_word(self.x),
            whole_word(self.y),
            height.cast_unsigned(),
        ]
    }
}

/// The ball's predicted places a goalkeeper reads: where it crosses his line, where it crosses
/// the line of not-high balls, where it crosses the strike line.
#[derive(Debug, Clone, Copy)]
struct Predicted {
    /// Where it crosses his line (`_ballDefensive*`).
    defensive: [u16; 3],
    /// Where it crosses the not-high line (`_ballNotHigh*`).
    not_high: [u16; 3],
    /// The x where it crosses the strike line, 0 none (`_strikeDestX`).
    strike_x: u16,
}

/// The ball's course for the predictions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Course {
    /// Towards the top goal.
    Up,
    /// Towards the bottom goal.
    Down,
    /// Leftwards.
    Left,
    /// Rightwards.
    Right,
    /// Too slow to predict.
    Still,
}

/// The two lines a goal's prediction goes on to: the not-high line and the strike line.
#[derive(Debug, Clone, Copy)]
struct Lines {
    /// The ball's y moves towards the goal's while `on` holds of the distance left.
    on: fn(i32) -> bool,
    /// The not-high line.
    not_high: i32,
    /// The strike line.
    strike: i32,
}

/// The predictions of a ball flying towards the goal behind `keeper_y` (its y in 16.16), on to
/// `lines`.
fn towards_goal(flight: &mut Flight, ball: [u16; 3], keeper_y: i32, lines: Lines) -> Predicted {
    flight.y = flight.y.wrapping_sub(keeper_y);
    let defensive = if (lines.on)(flight.y) {
        flight.fly_while(|flight| flight.y, lines.on);
        flight.y = flight.y.wrapping_sub(flight.dy).wrapping_add(keeper_y);
        flight.place()
    } else {
        flight.y = flight.y.wrapping_add(keeper_y);
        ball
    };
    let mut beyond = |line: i32| {
        flight.y = flight.y.wrapping_sub(line);
        if (lines.on)(flight.y) {
            flight.fly_while(|flight| flight.y, lines.on);
            flight.y = line;
            Some(flight.place())
        } else {
            flight.y = flight.y.wrapping_add(line);
            None
        }
    };
    let not_high = beyond(lines.not_high).unwrap_or(defensive);
    let strike_x = beyond(lines.strike).map_or(0, |[x, ..]| x);
    Predicted {
        defensive,
        not_high,
        strike_x,
    }
}

/// The predictions of a ball flying sideways past `keeper_x` (16.16) while `on` holds of the
/// distance left, none when it is already past.
fn sideways(flight: &mut Flight, keeper_x: i32, on: fn(i32) -> bool) -> Option<[u16; 3]> {
    flight.x = flight.x.wrapping_sub(keeper_x);
    if !on(flight.x) {
        return None;
    }
    flight.fly_while(|flight| flight.x, on);
    flight.y = flight.y.wrapping_sub(flight.dy);
    flight.x = flight.x.wrapping_add(keeper_x);
    Some(flight.place())
}

/// Where the ball crosses goalkeeper `keeper`'s lines (upstream `UpdateBallVariables`): flying
/// towards `team`'s goal (by more than a pixel a frame in y), where it crosses his y, the line
/// of not-high balls and the strike line, integrated a frame at a time (each past a line where
/// it is already); flying sideways, where it crosses his x; otherwise where it is. Faithful to
/// the original: a place the ball is already past keeps its height below the ground, a
/// predicted one does not; the integration keeps its vertical speed a frame on past a line.
pub fn update_ball_variables(
    state: &mut MatchState,
    style: &dyn GameStyle,
    keeper: SpriteId,
    team: TeamSide,
) {
    let ball = &state.sprites[SpriteId::Ball];
    let mut flight = Flight {
        x: ball.x.raw(),
        y: ball.y.raw(),
        z: ball.z.raw(),
        dx: ball.delta_x.raw(),
        dy: ball.delta_y.raw(),
        dz: ball.delta_z.raw(),
        gravity: style.ball().gravity.cast_signed(),
    };
    let here = [ball.x, ball.y, ball.z].map(|value| value.whole().cast_unsigned());
    let course = if flight.dy < -ONE_PIXEL {
        Course::Up
    } else if flight.dy > ONE_PIXEL {
        Course::Down
    } else if flight.dx < -ONE_PIXEL {
        Course::Left
    } else if flight.dx > ONE_PIXEL {
        Course::Right
    } else {
        Course::Still
    };
    let keeper = &state.sprites[keeper];
    let (keeper_x, keeper_y) = (keeper.x.raw(), keeper.y.raw());
    let only = |defensive: [u16; 3]| Predicted {
        defensive,
        not_high: defensive,
        strike_x: 0,
    };
    let predicted = match (course, team) {
        (Course::Up, TeamSide::Top) => towards_goal(
            &mut flight,
            here,
            keeper_y,
            Lines {
                on: |distance| distance >= 0,
                not_high: TOP_NOT_HIGH_LINE,
                strike: TOP_STRIKE_LINE,
            },
        ),
        (Course::Down, TeamSide::Bottom) => towards_goal(
            &mut flight,
            here,
            keeper_y,
            Lines {
                on: |distance| distance < 0,
                not_high: BOTTOM_NOT_HIGH_LINE,
                strike: BOTTOM_STRIKE_LINE,
            },
        ),
        (Course::Left, TeamSide::Top | TeamSide::Bottom) => {
            only(sideways(&mut flight, keeper_x, |distance| distance >= 0).unwrap_or(here))
        }
        (Course::Right, TeamSide::Top | TeamSide::Bottom) => {
            only(sideways(&mut flight, keeper_x, |distance| distance < 0).unwrap_or(here))
        }
        (Course::Up, TeamSide::Bottom)
        | (Course::Down, TeamSide::Top)
        | (Course::Still, TeamSide::Top | TeamSide::Bottom) => only(here),
    };
    let book = &mut state.ball;
    [
        book.ball_defensive_x,
        book.ball_defensive_y,
        book.ball_defensive_z,
    ] = predicted.defensive;
    [
        book.ball_not_high_x,
        book.ball_not_high_y,
        book.ball_not_high_z,
    ] = predicted.not_high;
    state.flow.strike_dest_x = predicted.strike_x;
}

/// Where the ball comes down to the ground (upstream `CalculateBallNextGroundXYPositions`):
/// moving by more than a pixel a frame, from the highest drop of 20 down to 13 its height is
/// above, its flight integrated until it falls below that drop; none (-1) when it is lower or
/// not moving.
pub fn calculate_ball_next_ground(state: &mut MatchState, style: &dyn GameStyle) {
    let ball = &state.sprites[SpriteId::Ball];
    let (dx, dy) = (ball.delta_x.raw(), ball.delta_y.raw());
    let moving = !(-ONE_PIXEL..=ONE_PIXEL).contains(&dy) || !(-ONE_PIXEL..=ONE_PIXEL).contains(&dx);
    let book = &mut state.ball;
    if !moving {
        book.ball_next_ground_x = NO_GROUND;
        return;
    }
    let mut z = ball.z.raw();
    let mut drop = GROUND_DROP_FIRST;
    loop {
        let above = z.wrapping_sub(drop);
        if above >= 0 {
            z = above;
            break;
        }
        if drop == GROUND_DROP_LAST {
            book.ball_next_ground_x = NO_GROUND;
            return;
        }
        drop -= ONE_PIXEL;
    }
    let mut flight = Flight {
        x: ball.x.raw(),
        y: ball.y.raw(),
        z,
        dx,
        dy,
        dz: ball.delta_z.raw(),
        gravity: style.ball().gravity.cast_signed(),
    };
    loop {
        flight.step();
        if flight.z < 0 {
            break;
        }
    }
    book.ball_next_ground_x = whole_word(flight.x);
    book.ball_next_yground_y = whole_word(flight.y);
}

/// The side of a spin, its offset in a spin table's row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spin {
    /// Leftwards: the row's first pair.
    Left,
    /// Rightwards: its second.
    Right,
}

/// The turn of `team`'s controls from its allowed direction to the controlled one, its eighths
/// masked: none when nothing is held (a negative allowed direction), none within when there is
/// no turn.
fn turn(team: &TeamInfo) -> Option<Option<i16>> {
    if team.current_allowed_direction < 0 {
        return None;
    }
    let turn = team
        .controlled_pl_direction
        .wrapping_sub(team.current_allowed_direction);
    Some((turn != 0).then_some(turn & DIRECTION_MASK))
}

/// The ball's aftertouch after `team`'s kick or pass (upstream `ApplyBallAfterTouch`), each frame
/// of its spin timer: a spin to the side the controls turn to (by the controlled direction for a
/// kick, the ball's for a pass, less each frame), a kick lifted or not at its fourth frame by
/// a turn back, a pass made long or a long spin pass by a turn sideways or back; the timer off
/// after 10 frames, or as the opponents' goalkeeper's save is commented or he holds the ball in
/// a break.
///
/// # Errors
///
/// [`BallError`] when the opponents are no team, or a spin's direction or frame is past its
/// tables (nothing changed).
pub fn apply_ball_after_touch(state: &mut MatchState, team: TeamSide) -> Result<(), BallError> {
    let held = info(state, team);
    let opponents = side(held.opponents_team)?;
    let passing = held.pass_in_progress != 0;
    let keeper_holds = PlayState::of_word(state.flow.game_state_pl) != Some(PlayState::InProgress)
        && state.flow.game_state == u16::from(u8::from(GameState::KeeperHoldsBall));
    if info(state, opponents).goalkeeper_saved_comment_timer < 0 || keeper_holds {
        info_mut(&mut state.teams, team).spin_timer = SPIN_OFF;
        return Ok(());
    }
    let timer = held.spin_timer;
    if timer < 0 {
        return Ok(());
    }
    let fresh = timer == 0;
    let (left, right) = if fresh {
        (0, 0)
    } else {
        (held.left_spin, held.right_spin)
    };
    let spin = if left != 0 {
        Some(Spin::Left)
    } else if right != 0 {
        Some(Spin::Right)
    } else {
        match turn(held).flatten() {
            None | Some(HALF_TURN) => None,
            Some(turn) if turn < HALF_TURN => Some(Spin::Left),
            Some(_) => Some(Spin::Right),
        }
    };
    let spun = match spin {
        None => None,
        Some(spin) => {
            let (direction, table) = if passing {
                (state.sprites[SpriteId::Ball].direction, &PASS_SPIN)
            } else {
                (held.controlled_pl_direction, &KICK_SPIN)
            };
            let row = by_direction(table, direction)?;
            let multiplier = usize::try_from(timer)
                .ok()
                .and_then(|frame| SPIN_MULTIPLIER.get(frame))
                .copied()
                .ok_or(BallError::SpinPastTable(timer))?;
            let [x, y] = match spin {
                Spin::Left => [row[0], row[1]],
                Spin::Right => [row[2], row[3]],
            };
            Some((spin, x.wrapping_mul(multiplier), y.wrapping_mul(multiplier)))
        }
    };
    let turned = turn(held);
    let controlled = held.controlled_pl_direction;
    let (long, long_spin) = (held.long_pass, held.long_spin_pass);
    let held = info_mut(&mut state.teams, team);
    if fresh {
        held.left_spin = 0;
        held.right_spin = 0;
        if passing {
            held.long_pass = 0;
            held.long_spin_pass = 0;
        }
    }
    let ball = &mut state.sprites[SpriteId::Ball];
    if let Some((spin, x, y)) = spun {
        match spin {
            Spin::Left => held.left_spin = 1,
            Spin::Right => held.right_spin = 1,
        }
        ball.dest_x = ball.dest_x.wrapping_add(x);
        ball.dest_y = ball.dest_y.wrapping_add(y);
    }
    // A turn sideways (or nothing held), a turn back, or neither.
    let sideways_or_back = match turned {
        None => Some(false),
        Some(None) => None,
        Some(Some(turn)) if QUARTER_TURNS.contains(&turn) => Some(false),
        Some(Some(turn)) if BACK_TURNS.contains(&turn) => Some(true),
        Some(Some(_)) => None,
    };
    let eighth_more =
        |speed: i16| speed.wrapping_add((speed.cast_unsigned() >> EIGHTH).cast_signed());
    let long_already = !fresh && (long != 0 || long_spin != 0);
    if passing {
        if !long_already && let Some(back) = sideways_or_back {
            if back {
                held.long_spin_pass = 1;
            } else {
                held.long_pass = 1;
            }
            ball.speed = eighth_more(ball.speed);
        }
    } else if timer == LIFT_FRAME
        && let Some(high) = sideways_or_back
    {
        let (delta_z, speed) = if high {
            (HIGH_KICK_DELTA_Z, HIGH_KICK_SPEED)
        } else {
            (NORMAL_KICK_DELTA_Z, NORMAL_KICK_SPEED)
        };
        ball.delta_z = Fixed::from_raw(delta_z);
        let quarter_less = speed.wrapping_sub((speed.cast_unsigned() >> QUARTER).cast_signed());
        ball.speed = if controlled == 0 || controlled == HALF_TURN {
            quarter_less
        } else if controlled & 1 != 0 {
            quarter_less.wrapping_add((speed.cast_unsigned() >> EIGHTH).cast_signed())
        } else {
            speed
        };
    }
    let next = timer + 1;
    held.spin_timer = if usize::try_from(next) == Ok(SPIN_FRAMES) {
        SPIN_OFF
    } else {
        next
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_game_style::Amiga50Hz;

    use super::*;

    /// A pixel, 16.16.
    const PIXEL: i32 = ONE_PIXEL;

    /// The ball flying from (`x`, `y`) by (`dx`, `dy`) pixels a frame, on the ground.
    fn flying(x: i16, y: i16, dx: i32, dy: i32) -> MatchState {
        let mut state = MatchState::default();
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.x = Fixed::from_parts(x, 0);
        ball.y = Fixed::from_parts(y, 0);
        ball.delta_x = Fixed::from_raw(dx * PIXEL);
        ball.delta_y = Fixed::from_raw(dy * PIXEL);
        ball.speed = 1;
        state
    }

    /// The predictions kept: defensive, not high, strike x.
    fn predicted(state: &MatchState) -> ([u16; 3], [u16; 3], u16) {
        let book = &state.ball;
        (
            [
                book.ball_defensive_x,
                book.ball_defensive_y,
                book.ball_defensive_z,
            ],
            [
                book.ball_not_high_x,
                book.ball_not_high_y,
                book.ball_not_high_z,
            ],
            state.flow.strike_dest_x,
        )
    }

    #[test]
    fn the_ball_goes_to_a_player_s_feet_or_hands() {
        let mut state = MatchState::default();
        let player = &mut state.sprites[SpriteId::Team1Player5];
        player.x = Fixed::from_parts(100, 7);
        player.y = Fixed::from_parts(50, 0);
        player.direction = 2;
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.z = Fixed::from_parts(9, 3);
        ball.delta_z = Fixed::from_raw(10);
        ball.speed = 40;
        state.teams.top_team_data.spin_timer = 3;
        let mut hands = state.clone();
        assert_eq!(
            update_controlling_player(&mut state, SpriteId::Team1Player5),
            Ok(())
        );
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!((ball.x.whole(), ball.y.whole(), ball.speed), (101, 50, 0));
        assert_eq!((ball.z, ball.delta_z.raw()), (Fixed::from_parts(0, 3), 5));
        assert_eq!(state.teams.top_team_data.spin_timer, SPIN_OFF);
        assert_eq!(
            update_ball_with_controlling_goalkeeper(&mut hands, SpriteId::Team1Player5),
            Ok(())
        );
        let ball = &hands.sprites[SpriteId::Ball];
        assert_eq!(
            (ball.z, ball.delta_z.raw()),
            (Fixed::from_parts(9, 3), -5),
            "brought down"
        );
        hands.sprites[SpriteId::Team1Player5].direction = 8;
        assert_eq!(
            update_controlling_player(&mut hands, SpriteId::Team1Player5),
            Err(BallError::NoDirection(8))
        );
    }

    #[test]
    fn a_player_stands_at_his_ball_and_a_throw_in_s_taker_outside_it() {
        let mut state = flying(300, 200, 0, 0);
        state.sprites[SpriteId::Goalie2].direction = 0;
        assert_eq!(
            update_player_with_ball(&mut state, SpriteId::Goalie2),
            Ok(())
        );
        let player = &state.sprites[SpriteId::Goalie2];
        assert_eq!((player.dest_x, player.dest_y), (300, 201), "behind it");
        set_throw_in_player_destination(&mut state, SpriteId::Goalie2);
        assert_eq!(
            state.sprites[SpriteId::Goalie2].dest_x,
            297,
            "the left half"
        );
        state.sprites[SpriteId::Ball].x = Fixed::from_parts(-5, 0);
        set_throw_in_player_destination(&mut state, SpriteId::Goalie2);
        assert_eq!(
            state.sprites[SpriteId::Goalie2].dest_x,
            -2,
            "unsigned: the right"
        );
    }

    #[test]
    fn a_player_s_record_is_his_ordinal_s_place() {
        let mut state = MatchState::default();
        state.sprites[SpriteId::Goalie1].player_ordinal = 16;
        assert_eq!(
            player_record(&state, SpriteId::Goalie1, TeamSide::Top),
            Err(BallError::NoTeam)
        );
        state.teams.top_team_data.in_game_team = Pointer::To(TeamSide::Bottom);
        assert_eq!(
            player_record(&state, SpriteId::Goalie1, TeamSide::Top),
            Ok((TeamSide::Bottom, 15))
        );
        for ordinal in [0, 17] {
            state.sprites[SpriteId::Goalie1].player_ordinal = ordinal;
            assert_eq!(
                player_record(&state, SpriteId::Goalie1, TeamSide::Top),
                Err(BallError::NoPlace(ordinal))
            );
        }
    }

    #[test]
    fn the_ball_lands_ahead_or_stays() {
        let mut state = flying(10, 20, 3, -1);
        calculate_next_ball_position(&mut state, &Amiga50Hz);
        assert_eq!(
            (state.ball.ball_next_x, state.ball.ball_next_y),
            (13, 19),
            "a frame"
        );
        state.sprites[SpriteId::Ball].speed = 0;
        calculate_next_ball_position(&mut state, &Amiga50Hz);
        assert_eq!((state.ball.ball_next_x, state.ball.ball_next_y), (10, 20));
    }

    #[test]
    fn the_ball_s_crossings_of_the_top_keeper_s_lines_are_predicted() {
        let mut state = flying(50, 200, 0, -2);
        state.sprites[SpriteId::Goalie1].y = Fixed::from_parts(100, 0);
        update_ball_variables(&mut state, &Amiga50Hz, SpriteId::Goalie1, TeamSide::Top);
        assert_eq!(
            predicted(&state),
            ([50, 100, 0], [50, 100, 0], 0),
            "his line, inside the others"
        );
        let mut state = flying(50, 300, 0, -2);
        state.sprites[SpriteId::Goalie1].y = Fixed::from_parts(200, 0);
        update_ball_variables(&mut state, &Amiga50Hz, SpriteId::Goalie1, TeamSide::Top);
        assert_eq!(predicted(&state), ([50, 200, 0], [50, 135, 0], 50));
        update_ball_variables(&mut state, &Amiga50Hz, SpriteId::Goalie1, TeamSide::Bottom);
        assert_eq!(
            predicted(&state),
            ([50, 300, 0], [50, 300, 0], 0),
            "away from the bottom goal: where it is"
        );
    }

    #[test]
    fn a_ball_flying_sideways_or_still_is_predicted_where_it_crosses_or_is() {
        let mut state = flying(300, 400, -2, 0);
        state.sprites[SpriteId::Goalie2].x = Fixed::from_parts(100, 0);
        update_ball_variables(&mut state, &Amiga50Hz, SpriteId::Goalie2, TeamSide::Bottom);
        assert_eq!(predicted(&state), ([100, 400, 0], [100, 400, 0], 0));
        let mut state = flying(300, 400, 0, 0);
        state.sprites[SpriteId::Ball].z = Fixed::from_parts(-1, 0);
        update_ball_variables(&mut state, &Amiga50Hz, SpriteId::Goalie2, TeamSide::Bottom);
        assert_eq!(
            predicted(&state).0,
            [300, 400, 0xFFFF],
            "a place it is at keeps its height below the ground"
        );
    }

    #[test]
    fn the_ball_comes_down_from_a_drop_of_13_to_20() {
        let mut state = flying(10, 20, 2, 0);
        calculate_ball_next_ground(&mut state, &Amiga50Hz);
        assert_eq!(state.ball.ball_next_ground_x, NO_GROUND, "lower than 13");
        state.sprites[SpriteId::Ball].z = Fixed::from_parts(20, 0);
        calculate_ball_next_ground(&mut state, &Amiga50Hz);
        assert_eq!(
            (
                state.ball.ball_next_ground_x,
                state.ball.ball_next_yground_y
            ),
            (12, 20)
        );
        state.sprites[SpriteId::Ball].delta_x = Fixed::default();
        calculate_ball_next_ground(&mut state, &Amiga50Hz);
        assert_eq!(state.ball.ball_next_ground_x, NO_GROUND, "not moving");
    }

    /// A kick of the top team's at spin frame `timer`, its controls turned from `allowed` to
    /// `controlled`.
    fn kicked(timer: i16, allowed: i16, controlled: i16) -> MatchState {
        let mut state = MatchState::default();
        let team = &mut state.teams.top_team_data;
        team.opponents_team = Pointer::To(TeamSide::Bottom);
        team.spin_timer = timer;
        team.current_allowed_direction = allowed;
        team.controlled_pl_direction = controlled;
        state.flow.game_state_pl = PlayState::InProgress.word();
        state
    }

    #[test]
    fn a_kick_spins_to_the_turn_s_side() {
        let mut state = kicked(0, 0, 1);
        state.teams.top_team_data.right_spin = 1;
        assert_eq!(apply_ball_after_touch(&mut state, TeamSide::Top), Ok(()));
        let team = &state.teams.top_team_data;
        assert_eq!(
            (team.left_spin, team.right_spin, team.spin_timer),
            (1, 0, 1)
        );
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!(
            (ball.dest_x, ball.dest_y),
            (0, -23 * 5),
            "the first frame's"
        );
        let mut state = kicked(9, -1, 0);
        assert_eq!(apply_ball_after_touch(&mut state, TeamSide::Top), Ok(()));
        assert_eq!(state.teams.top_team_data.spin_timer, SPIN_OFF, "run out");
    }

    #[test]
    fn a_kick_is_lifted_at_its_fourth_frame() {
        let mut state = kicked(4, 0, 4);
        state.teams.top_team_data.left_spin = 1;
        assert_eq!(apply_ball_after_touch(&mut state, TeamSide::Top), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!(
            (ball.delta_z.raw(), ball.speed),
            (HIGH_KICK_DELTA_Z, HIGH_KICK_SPEED - (HIGH_KICK_SPEED >> 2)),
            "turned back: high, a quarter slower straight ahead"
        );
        let mut state = kicked(4, -1, 3);
        assert_eq!(apply_ball_after_touch(&mut state, TeamSide::Top), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        let speed = NORMAL_KICK_SPEED - (NORMAL_KICK_SPEED >> 2) + (NORMAL_KICK_SPEED >> 3);
        assert_eq!(
            (ball.delta_z.raw(), ball.speed),
            (NORMAL_KICK_DELTA_Z, speed)
        );
    }

    #[test]
    fn a_pass_is_made_long_once() {
        let mut state = kicked(1, -1, 0);
        state.teams.top_team_data.pass_in_progress = 1;
        state.sprites[SpriteId::Ball].speed = 80;
        assert_eq!(apply_ball_after_touch(&mut state, TeamSide::Top), Ok(()));
        assert_eq!(state.teams.top_team_data.long_pass, 1);
        assert_eq!(state.sprites[SpriteId::Ball].speed, 90);
        assert_eq!(apply_ball_after_touch(&mut state, TeamSide::Top), Ok(()));
        assert_eq!(state.sprites[SpriteId::Ball].speed, 90, "already long");
    }

    #[test]
    fn the_timer_stops_at_a_save_or_a_keeper_holding_the_ball() {
        let mut state = kicked(2, 0, 0);
        state.teams.bottom_team_data.goalkeeper_saved_comment_timer = -1;
        assert_eq!(apply_ball_after_touch(&mut state, TeamSide::Top), Ok(()));
        assert_eq!(state.teams.top_team_data.spin_timer, SPIN_OFF);
        let mut state = kicked(2, 0, 0);
        state.flow.game_state_pl = PlayState::Stopped.word();
        state.flow.game_state = u16::from(u8::from(GameState::KeeperHoldsBall));
        assert_eq!(apply_ball_after_touch(&mut state, TeamSide::Top), Ok(()));
        assert_eq!(state.teams.top_team_data.spin_timer, SPIN_OFF);
    }

    #[test]
    fn an_aftertouch_past_its_tables_changes_nothing() {
        let mut state = kicked(10, 0, 1);
        let before = state.clone();
        assert_eq!(
            apply_ball_after_touch(&mut state, TeamSide::Top),
            Err(BallError::SpinPastTable(10))
        );
        assert_eq!(state, before);
        let mut state = kicked(1, 0, 9);
        assert_eq!(
            apply_ball_after_touch(&mut state, TeamSide::Top),
            Err(BallError::NoDirection(9))
        );
        state.teams.top_team_data.opponents_team = Pointer::Null;
        assert_eq!(
            apply_ball_after_touch(&mut state, TeamSide::Top),
            Err(BallError::NoTeam)
        );
    }
}
