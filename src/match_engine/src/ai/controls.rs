//! The computer's controls (upstream src/ai.c `AI_SetControlsDirection`): each frame, a computer
//! side's direction, fire, aftertouch and spin. While the ball is out of play its taker turns
//! and kicks by the restart (a result dismissed when both sides are the computer's); in play
//! its man at the ball shoots, passes or turns by the goal's distance and angle, the
//! opponents' marker and the ticks; with the ball sent on, the spin it is given.
//!
//! The original's branches are its labels; their names are kept in the docs. What the original
//! guards behind `_deadVarAlways0`, always 0 and outside the match state, is left out.

use openswos_common::BugFixes;
use openswos_game_style::{GameStyle, Release};
use openswos_math::{Point, calculate_delta};

use super::super::game_types::GameState;
use super::super::portable::{Pointer, TeamSide};
use super::super::random::rand;
use super::super::rules::MatchRules;
use super::super::sprites::SpriteId;
use super::super::state::MatchState;
use super::{
    AiError, decide_whether_to_trigger_fire, find_closest_player_to_ball_facing, low_byte,
    set_direction_toward_opponents_goal,
};
use crate::directions::{
    DIRECTION_MASK, EIGHTH, NO_DIRECTION, full_of, nearest_eighth, turn_allowed,
};
use crate::pitch::{BOTTOM_GOAL_Y, MIDDLE_X, PITCH_X, PITCH_Y, TOP_GOAL_Y, edge_blocks};

/// A step anticlockwise, as a difference of two directions: -1 within their mask, its bits all
/// set.
const ANTICLOCKWISE: i16 = DIRECTION_MASK;

/// The speed the goal's direction is measured at (`CalculateDeltaXAndY`'s; only the direction is
/// read).
const ANGLE_SPEED: i16 = 256;

/// Half a turn in a full direction's units.
const HALF_TURN: u8 = 128;

/// The bits of the draw that spin a ball being sent on, out of a shoot-out: one in two.
const SPIN_ODDS: u16 = 1;

/// Facing up the pitch.
const UP: i16 = 0;

/// Facing up and right.
const UP_RIGHT: i16 = 1;

/// Facing right.
const RIGHT: i16 = 2;

/// Facing down and right.
const DOWN_RIGHT: i16 = 3;

/// Facing down the pitch.
const DOWN: i16 = 4;

/// Facing down and left.
const DOWN_LEFT: i16 = 5;

/// Facing left.
const LEFT: i16 = 6;

/// Facing up and left.
const UP_LEFT: i16 = 7;

/// The frames the computer waits after a kick before it kicks again (`_aiResumePlayTimer`).
const RESUME_FRAMES: u16 = 15;

/// A team's pass or kick timer from which it waits to kick (`AI_ResumeGameDelay`).
const RESUME_DELAY: i16 = 13;

/// The stoppage's ticks a restart waits before its taker turns: this plus the tick's
/// [`GRACE_TICKS`].
const GRACE: u16 = 100;

/// The game tick's bits added to [`GRACE`].
const GRACE_TICKS: u16 = 0x3F;

/// The stoppage's ticks after a goal before the kick-off's taker kicks.
const KICK_OFF_WAIT: i16 = 150;

/// The bits of the draw that let a goalkeeper or a goal kick's taker kick: one in two.
const KEEPER_ODDS: u16 = 1;

/// The bits of the draw that let a throw-in's taker throw, a foul's taker look for a man: one in
/// 16.
const SIXTEENTH_ODDS: u16 = 0xF;

/// The directions a throw-in's taker throws in, by the throw-in (forward, centre and back on the
/// right, then on the left): the bottom team's in the low nibble, the top team's in the high
/// (upstream `_aiThrowInDirections`).
const THROW_IN_DIRECTIONS: [u8; 6] = [0x03, 0x06, 0x0C, 0x81, 0xC0, 0x60];

/// A nibble's bits: the top team's throw-in directions are the other nibble.
const NIBBLE: u32 = 4;

/// The ball's y from which the top team's man facing sideways does not shoot.
const TOP_DEEP_Y: i16 = 740;

/// The ball's y up to which the bottom team's man facing sideways does not shoot.
const BOTTOM_DEEP_Y: i16 = 158;

/// The goal's distance (squared) past which the computer does not shoot.
const SHOT_RANGE: i32 = 28_800;

/// The goal's distance (squared) from which it shoots one time in four.
const LONG_SHOT: i32 = 12_800;

/// The bits of the draw that let a long shot go: one in four.
const LONG_SHOT_ODDS: u16 = 3;

/// The goal's distance (squared) within which a shot is aimed widely.
const CLOSE_SHOT: i32 = 3200;

/// The turn from the goal (a full direction's units) within which a close shot goes.
const WIDE_AIM: i8 = 0x32;

/// The turn within which a farther one goes.
const NARROW_AIM: i8 = 0x0F;

/// The goal's distance (squared) within which a man not shooting turns without looking.
const TURN_RANGE: i32 = 9800;

/// The opponents' man's ball distance within which he marks closely.
const CLOSE_MARKING: i32 = 800;

/// The opponents' man's ball distance within which he marks loosely.
const LOOSE_MARKING: i32 = 5000;

/// The goal's distance (squared) past which a closely marked man kicks on at once.
const CLOSE_MARKED_KICK: i32 = 180_000;

/// The goal's distance (squared) past which a loosely marked man kicks on at once, when
/// drawn.
const LOOSE_MARKED_KICK: i32 = 48_400;

/// The draws up to which a loosely marked man kicks on at once.
const LOOSE_MARKED_DRAWS: i16 = 8;

/// The game tick's bits that let a loosely marked man look for a team-mate.
const LOOK_TICKS: u16 = 0xC;

/// The frame count's bits of a look's period.
const LOOK_PERIOD: u16 = 0x7F;

/// The frames of a look's period within which a man may look again.
const LOOK_WINDOW: u16 = 0x20;

/// The frames a man keeps looking for a team-mate (`field_84`).
const LOOK_FRAMES: i16 = 4;

/// The game tick's bit that turns a man clockwise, else anticlockwise.
const CLOCKWISE_TICK: u16 = 0x80;

/// An aftertouch: soft.
const SOFT_TOUCH: i16 = 0;

/// An aftertouch: medium; a spun ball's direction left alone.
const MEDIUM_TOUCH: i16 = 1;

/// An aftertouch: strong, the spin tables' last entry.
const STRONG_TOUCH: i16 = 2;

/// The goal's distance (squared) within which an immediate kick's aftertouch is medium.
const MEDIUM_KICK: i32 = 115_600;

/// The goal's distance (squared) within which a restart's aftertouch is soft.
const SOFT_RESTART: i32 = 28_800;

/// The goal's distance (squared) within which a restart's aftertouch is medium.
const MEDIUM_RESTART: i32 = 57_800;

/// The bits of the draw that give a restart a strong aftertouch when none: one in four.
const STRONG_ODDS: u16 = 0x18;

/// The ball's y above which, moving up, an immediate kick's spin is kept.
const UPPER_SPIN_Y: i16 = 342;

/// The ball's y below which, moving down, it is kept.
const LOWER_SPIN_Y: i16 = 555;

/// The game tick's bits of the spin's time bucket.
const SPIN_TICKS: u16 = 0x1C;

/// The shift of [`SPIN_TICKS`] to the bucket.
const SPIN_SHIFT: u32 = 2;

/// The ball's x of the pitch's middle band, its right edge excluded.
const MIDDLE_BAND: std::ops::Range<i16> = 193..478;

/// The ball's x of the wide band around it.
const WIDE_BAND: std::ops::RangeInclusive<i16> = 118..=553;

/// The time buckets below which the middle band's spin is kept (0 drops it).
const MIDDLE_KEPT: i16 = 5;

/// The time buckets below which the wide band's spin is dropped (0 inverts it), and the outer
/// band's kept.
const WIDE_DROPPED: i16 = 4;

/// The draw's bits of a corner's spin: below [`CORNER_RIGHT_SPIN`] spun right, below
/// [`CORNER_LEFT_SPIN`] left, else not.
const CORNER_SPIN_DRAW: u16 = 7;

/// See [`CORNER_SPIN_DRAW`].
const CORNER_RIGHT_SPIN: u16 = 3;

/// See [`CORNER_SPIN_DRAW`].
const CORNER_LEFT_SPIN: u16 = 6;

/// The ball's y from which the top team's foul is not spun.
const TOP_FOUL_Y: i16 = 682;

/// The ball's y up to which the bottom team's foul is not spun.
const BOTTOM_FOUL_Y: i16 = 216;

/// The game tick's bits that hold a turn.
const TURN_TICKS: u16 = 0xE;

/// The ball distance's lead of the man passed to from which he takes the controls.
const PASS_LEAD: i32 = 50;

/// The x of the corridor in front of the goals where, deep in a box, a computer man is left
/// unforced (the Amiga's only).
const CORRIDOR: std::ops::RangeInclusive<i16> = 273..=398;

/// The game tick's bits that keep a man's direction when no one is near: else he is turned.
const KEEP_TICKS: u16 = 0x18;

/// The draw's bit that picks the turn of [`RANDOM_ROTATIONS`].
const ROTATION_DRAW: u16 = 2;

/// The turns a man is given when no one is near, in a full direction's units (upstream
/// `_aiRandomRotateTable`).
const RANDOM_ROTATIONS: [i16; 2] = [-32, 32];

/// The turns of a ball spun left, by the aftertouch (upstream `_aiLeftSpinTable`).
const LEFT_SPIN: [i16; 3] = [-1, -2, -3];

/// The turns of a ball spun right, by the aftertouch (upstream `_aiRotateRightTable`).
const RIGHT_SPIN: [i16; 3] = [1, 2, 3];

/// The turns of a ball not spun, by the aftertouch (upstream `_aiLongKickTable`): a medium one's
/// (-999) never read.
const LONG_KICK: [i16; 3] = [0, -999, 4];

/// The moments of the match the controls tell apart (upstream's `_gameState` ranges).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moment {
    /// A goalkeeper holds the ball, or a goal kick.
    KeepersBall,
    /// The players go to their places after a goal.
    AfterGoal,
    /// A corner.
    Corner,
    /// A free kick.
    FreeKick,
    /// A foul.
    Foul,
    /// A penalty.
    Penalty,
    /// A shoot-out's kick.
    ShootOut,
    /// A throw-in, by its index of [`THROW_IN_DIRECTIONS`].
    ThrowIn(usize),
    /// The game starting, a half's or the game's end, a result shown (the half time's and
    /// the game's when `long`).
    Break {
        /// The half time's or the game's result.
        long: bool,
    },
    /// None of the match's states.
    Unknown,
}

impl Moment {
    /// The moment of `_gameState` `word`.
    fn of(word: u16) -> Self {
        let Some(state) = GameState::of_word(word) else {
            return Self::Unknown;
        };
        match state {
            GameState::KeeperHoldsBall | GameState::GoalOutLeft | GameState::GoalOutRight => {
                Self::KeepersBall
            }
            GameState::PlayersToInitialPositions => Self::AfterGoal,
            GameState::CornerLeft | GameState::CornerRight => Self::Corner,
            GameState::FreeKickLeft1
            | GameState::FreeKickLeft2
            | GameState::FreeKickLeft3
            | GameState::FreeKickCenter
            | GameState::FreeKickRight1
            | GameState::FreeKickRight2
            | GameState::FreeKickRight3 => Self::FreeKick,
            GameState::Foul => Self::Foul,
            GameState::Penalty => Self::Penalty,
            GameState::Penalties => Self::ShootOut,
            GameState::ThrowInForwardRight => Self::ThrowIn(0),
            GameState::ThrowInCenterRight => Self::ThrowIn(1),
            GameState::ThrowInBackRight => Self::ThrowIn(2),
            GameState::ThrowInForwardLeft => Self::ThrowIn(3),
            GameState::ThrowInCenterLeft => Self::ThrowIn(4),
            GameState::ThrowInBackLeft => Self::ThrowIn(5),
            GameState::ResultOnHalftime | GameState::ResultAfterTheGame => {
                Self::Break { long: true }
            }
            GameState::StartingGame
            | GameState::CameraGoingToShowers
            | GameState::GoingToHalftime
            | GameState::PlayersGoingToShower
            | GameState::FirstExtraStarting
            | GameState::FirstExtraEnded
            | GameState::FirstHalfEnded
            | GameState::GameEnded => Self::Break { long: false },
        }
    }
}

/// What a frame's controls are decided from: the team, its controlled player and his facing
/// (-1 with none), the ball's distance (squared) to the goal the team attacks and its direction
/// there.
#[derive(Debug, Clone, Copy)]
struct Aim {
    team: TeamSide,
    player: Option<SpriteId>,
    facing: i16,
    goal_distance: i32,
    goal_angle: u8,
}

/// The eighth of a turn full direction `full` rounds to.
fn eighth(full: u8) -> i16 {
    nearest_eighth(u16::from(full))
}

/// The turn from full direction `angle` to direction `facing`, in a full direction's units.
fn turn(facing: i16, angle: u8) -> i8 {
    low_byte(facing.wrapping_mul(EIGHTH))
        .wrapping_sub(angle)
        .cast_signed()
}

/// The spin against turn `turn`: right when it is anticlockwise, else left.
const fn spin_against(turn: i8) -> i16 {
    if turn < 0 { 1 } else { -1 }
}

/// The frame's controls of computer side `team` (upstream `AI_SetControlsDirection`): none
/// with its controls reset; else its counters stepped, a draw, its controls cleared, and none
/// while the bench's menu is up. Out of play the restart's taker of the side that last played
/// turns and kicks; in play its controlled man shoots, kicks on, looks for a team-mate or
/// turns; with a spun ball the spin's turn.
///
/// # Errors
///
/// [`AiError`] when a player it reads through is the -1 sentinel (the controlled player's
/// before anything changed), the opponents are no team, a team's table holds no 11 sprites,
/// the controlled player is none where his direction is read, or the aftertouch is before the
/// spin tables (upstream reads through or past them).
pub fn set_controls_direction(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
    team: TeamSide,
) -> Result<(), AiError> {
    let held = state.teams.info(team);
    if held.reset_controls != 0 {
        return Ok(());
    }
    let player = match held.controlled_player {
        Pointer::Null => None,
        Pointer::To(player) => Some(player),
        Pointer::Sentinel if state.bench.in_substitutes_menu != 0 => None,
        Pointer::Sentinel => return Err(AiError::SentinelPlayer),
    };
    let ai = &mut state.ai;
    ai.ai_counter = ai.ai_counter.saturating_sub(1);
    ai.ai_resume_play_timer = ai.ai_resume_play_timer.saturating_sub(1);
    state.ai.ai_rand = rand(state, rules);
    let held = state.teams.info_mut(team);
    held.ai_timer = held.ai_timer.wrapping_add(1);
    held.current_allowed_direction = NO_DIRECTION;
    held.fire_pressed = 0;
    held.fire_this_frame = 0;
    held.quick_fire = 0;
    held.normal_fire = 0;
    if state.bench.in_substitutes_menu != 0 {
        return Ok(());
    }
    let aim = aim(state, style, team, player);
    if state.in_play() {
        in_play(state, (style, rules), aim)
    } else {
        out_of_play(state, style, rules, aim)
    }
}

/// `team`'s aim with controlled `player`: the goal it attacks measured from the ball.
fn aim(state: &MatchState, style: &dyn GameStyle, team: TeamSide, player: Option<SpriteId>) -> Aim {
    let goal_y = match team {
        TeamSide::Top => BOTTOM_GOAL_Y,
        TeamSide::Bottom => TOP_GOAL_Y,
    };
    let ball = &state.sprites[SpriteId::Ball];
    let at = Point {
        x: ball.x.whole(),
        y: ball.y.whole(),
    };
    let (dx, dy) = (
        i32::from(at.x.wrapping_sub(MIDDLE_X)),
        i32::from(at.y.wrapping_sub(goal_y)),
    );
    let goal = Point {
        x: MIDDLE_X,
        y: goal_y,
    };
    Aim {
        team,
        player,
        facing: player.map_or(NO_DIRECTION, |player| state.sprites[player].direction),
        // Faithful to the original: two distances of 32768 overflow the sum.
        goal_distance: (dx * dx).wrapping_add(dy * dy),
        goal_angle: calculate_delta(at, goal, ANGLE_SPEED, style.delta_scale())
            .direction
            .unwrap_or(0),
    }
}

/// The controls with the ball out of play: only for the side that last played. Both sides the
/// computer's, a break's result dismissed once shown long enough; otherwise, the restart's
/// grace past, its taker's turn by the restart (else only aimed).
fn out_of_play(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
    aim: Aim,
) -> Result<(), AiError> {
    if state.ball.last_team_played_before_break != Pointer::To(aim.team) {
        return Ok(());
    }
    let moment = Moment::of(state.flow.game_state);
    if let Moment::Break { long } = moment
        && rules.team1_computer
        && rules.team2_computer
    {
        let timers = style.timers();
        let shown = if long {
            timers.result_auto_advance
        } else {
            timers.halftime_stoppage
        };
        if state.flow.stoppage_timer_total.cast_signed() >= shown {
            state.teams.info_mut(aim.team).fire_pressed = 1;
        }
        return Ok(());
    }
    let grace = (state.clock.current_game_tick & GRACE_TICKS) + GRACE;
    if i32::from(state.flow.stoppage_timer_active.cast_signed()) < i32::from(grace) {
        set_direction(state, aim, moment);
        return Ok(());
    }
    if state.penalties.playing_penalties != 0 {
        return penalty_kick(state, aim, moment);
    }
    let draw = state.ai.ai_rand;
    match moment {
        Moment::Penalty => penalty_kick(state, aim, moment),
        Moment::KeepersBall => {
            let toward_middle = if state.sprites[SpriteId::Ball].x.whole() <= MIDDLE_X {
                aim.facing == UP_RIGHT || aim.facing == DOWN_RIGHT
            } else {
                aim.facing == DOWN_LEFT || aim.facing == UP_LEFT
            };
            let kicks = draw & KEEPER_ODDS != 0
                && (aim.facing.cast_unsigned() == state.camera.camera_direction || toward_middle);
            if kicks {
                fire_decision(state, aim, moment);
                Ok(())
            } else {
                look_for_team_mate(state, aim)
            }
        }
        Moment::AfterGoal => {
            if state.flow.stoppage_timer_active.cast_signed() >= KICK_OFF_WAIT
                && aim.facing.cast_unsigned() == state.camera.camera_direction
            {
                fire_decision(state, aim, moment);
                Ok(())
            } else {
                look_for_team_mate(state, aim)
            }
        }
        Moment::FreeKick | Moment::Foul => foul(state, aim, moment),
        Moment::ThrowIn(index) => {
            let directions = match aim.team {
                TeamSide::Bottom => THROW_IN_DIRECTIONS[index],
                TeamSide::Top => THROW_IN_DIRECTIONS[index].rotate_right(NIBBLE),
            };
            let throws = draw & SIXTEENTH_ODDS == 0
                && (UP..=UP_LEFT).contains(&aim.facing)
                && directions & (1 << aim.facing) != 0;
            if throws {
                fire_decision(state, aim, moment);
                Ok(())
            } else {
                look_for_team_mate(state, aim)
            }
        }
        Moment::Corner | Moment::ShootOut | Moment::Break { .. } | Moment::Unknown => {
            fire_decision(state, aim, moment);
            Ok(())
        }
    }
}

/// Within the restart's grace (`set_direction`): a goal kick's or a throw-in's taker turning, a
/// foul's or a free kick's facing the goal; none once the result is up.
fn set_direction(state: &mut MatchState, aim: Aim, moment: Moment) {
    if state.flow.result_timer != 0 {
        return;
    }
    match moment {
        Moment::KeepersBall | Moment::ThrowIn(_) => turn_step(state, aim),
        Moment::Foul | Moment::FreeKick => {
            state.teams.info_mut(aim.team).current_allowed_direction = eighth(aim.goal_angle);
        }
        Moment::AfterGoal
        | Moment::Corner
        | Moment::Penalty
        | Moment::ShootOut
        | Moment::Break { .. }
        | Moment::Unknown => {}
    }
}

/// A penalty's or a shoot-out's taker (`penalties_after_the_game`): a drawn direction he may turn
/// to; else, not facing up or down the pitch, the kick.
fn penalty_kick(state: &mut MatchState, aim: Aim, moment: Moment) -> Result<(), AiError> {
    let drawn = state.ai.ai_rand & DIRECTION_MASK.cast_unsigned();
    if state.ball.player_turn_flags & (1 << drawn) != 0 {
        state.teams.info_mut(aim.team).current_allowed_direction = drawn.cast_signed();
        return Ok(());
    }
    let player = aim.player.ok_or(AiError::NoPlayer)?;
    let direction = state.sprites[player].direction;
    if direction != UP && direction != DOWN {
        fire_decision(state, aim, moment);
    }
    Ok(())
}

/// A foul's or a free kick's taker (`foul`): now and then looking for a team-mate; facing the goal,
/// the kick; else turned to it.
fn foul(state: &mut MatchState, aim: Aim, moment: Moment) -> Result<(), AiError> {
    if state.ai.ai_rand & SIXTEENTH_ODDS == 0 {
        return look_for_team_mate(state, aim);
    }
    let toward = eighth(aim.goal_angle);
    if toward == aim.facing {
        fire_decision(state, aim, moment);
    } else {
        state.teams.info_mut(aim.team).current_allowed_direction = toward;
    }
    Ok(())
}

/// The restart's kick (`apply_turn_delta_from_angle`, `prep_aftertouch_and_fire_decision`): with
/// a facing, its aftertouch by the restart (or the goal's distance), its direction, fire, and its
/// spin (none for a penalty, drawn for a corner, against the turn from the goal otherwise; none
/// for a foul deep in the attack).
fn fire_decision(state: &mut MatchState, aim: Aim, moment: Moment) {
    if aim.facing < 0 {
        return;
    }
    let turned = turn(aim.facing, aim.goal_angle);
    let flow = &mut state.flow;
    if flow.ai_max_stoppage_time.cast_signed() <= flow.stoppage_timer_active.cast_signed() {
        flow.ai_max_stoppage_time = flow.stoppage_timer_active;
    }
    state.ai.ai_resume_play_timer = RESUME_FRAMES;
    let draw = state.ai.ai_rand;
    let by_distance = if aim.goal_distance < SOFT_RESTART {
        SOFT_TOUCH
    } else if aim.goal_distance < MEDIUM_RESTART {
        MEDIUM_TOUCH
    } else {
        STRONG_TOUCH
    };
    let strength = match moment {
        Moment::Penalty | Moment::ShootOut => SOFT_TOUCH,
        Moment::FreeKick => by_distance,
        Moment::Corner => MEDIUM_TOUCH,
        Moment::KeepersBall
        | Moment::AfterGoal
        | Moment::Foul
        | Moment::ThrowIn(_)
        | Moment::Break { .. }
        | Moment::Unknown => {
            if draw & STRONG_ODDS == 0 {
                STRONG_TOUCH
            } else {
                by_distance
            }
        }
    };
    let ball_y = state.sprites[SpriteId::Ball].y.whole();
    let turn_flags = state.ball.player_turn_flags;
    let spin = match moment {
        Moment::Penalty | Moment::ShootOut => 0,
        Moment::Corner => {
            let drawn = draw & CORNER_SPIN_DRAW;
            let (spin, toward) = if drawn < CORNER_RIGHT_SPIN {
                (1, aim.facing.wrapping_add(1))
            } else if drawn < CORNER_LEFT_SPIN {
                (-1, aim.facing.wrapping_sub(1))
            } else {
                (0, aim.facing)
            };
            if turn_flags & (1 << (toward & DIRECTION_MASK)) == 0 {
                0
            } else {
                spin
            }
        }
        Moment::Foul
            if match aim.team {
                TeamSide::Top => ball_y >= TOP_FOUL_Y,
                TeamSide::Bottom => ball_y <= BOTTOM_FOUL_Y,
            } =>
        {
            0
        }
        Moment::KeepersBall
        | Moment::AfterGoal
        | Moment::FreeKick
        | Moment::Foul
        | Moment::ThrowIn(_)
        | Moment::Break { .. }
        | Moment::Unknown => spin_against(turned),
    };
    let held = state.teams.info_mut(aim.team);
    held.ai_after_touch_strength = strength;
    held.current_allowed_direction = aim.facing;
    held.normal_fire = 1;
    held.ai_ball_spin_direction = spin;
}

/// Whether `found`, the nearest player facing, is of controlled `player`'s team.
fn is_ours(state: &MatchState, player: Option<SpriteId>, found: Option<SpriteId>) -> bool {
    match (player, found) {
        (Some(player), Some(found)) => {
            state.sprites[player].team_number == state.sprites[found].team_number
        }
        (None | Some(_), None) | (None, Some(_)) => false,
    }
}

/// The restart's taker looks for a team-mate he faces (`check_closest_player_facing`): passes to
/// him if he is the nearest player facing, else turns.
fn look_for_team_mate(state: &mut MatchState, aim: Aim) -> Result<(), AiError> {
    let found = find_closest_player_to_ball_facing(state, full_of(aim.facing), aim.team)?;
    if is_ours(state, aim.player, found) {
        pass_to_team_mate(state, aim);
    } else {
        turn_step(state, aim);
    }
    Ok(())
}

/// The nearest player facing is a team-mate (`our_player_closest`): no more looking; the
/// computer not waiting to kick, a quick pass in its direction.
fn pass_to_team_mate(state: &mut MatchState, aim: Aim) {
    let waiting = state.ai.ai_resume_play_timer != 0;
    let held = state.teams.info_mut(aim.team);
    held.field_84 = 0;
    if waiting || held.pass_kick_timer >= RESUME_DELAY {
        return;
    }
    held.current_allowed_direction = aim.facing;
    held.quick_fire = 1;
    state.ai.ai_resume_play_timer = RESUME_FRAMES;
    let flow = &mut state.flow;
    if flow.ai_max_stoppage_time.cast_signed() <= flow.stoppage_timer_active.cast_signed() {
        flow.ai_max_stoppage_time = flow.stoppage_timer_active;
    }
}

/// A turn by a step (`no_player_facing`), on the ticks that allow it: the turn's way
/// (`_aiTurnDirection`) counted down to a step; a direction he may turn to taken, else the way
/// reversed.
fn turn_step(state: &mut MatchState, aim: Aim) {
    if state.clock.current_game_tick & TURN_TICKS != 0 {
        return;
    }
    let ai = &mut state.ai;
    let mut way = ai.ai_turn_direction.cast_signed();
    let back: i16 = if way < 0 {
        if way != -1 {
            way += 1;
            ai.ai_turn_direction = way.cast_unsigned();
            if way != -1 {
                return;
            }
        }
        1
    } else {
        if way != 1 {
            way -= 1;
            ai.ai_turn_direction = way.cast_unsigned();
            if way != 1 {
                return;
            }
        }
        -1
    };
    let toward = aim.facing.wrapping_add(way) & DIRECTION_MASK;
    if state.ball.player_turn_flags & (1 << toward) != 0 {
        state.teams.info_mut(aim.team).current_allowed_direction = toward;
    } else {
        state.ai.ai_turn_direction = back.cast_unsigned();
    }
}

/// The controls in play: a spun ball's turn (in a shoot-out even without a controlled man);
/// the attack's aim kept; with a controlled man, his play by whether a man of his side is near
/// the ball.
fn in_play(
    state: &mut MatchState,
    (style, rules): (&dyn GameStyle, &MatchRules),
    aim: Aim,
) -> Result<(), AiError> {
    let shoot_out = state.penalties.playing_penalties != 0 || state.bench.penalty != 0;
    if shoot_out && state.teams.info(aim.team).spin_timer >= 0 {
        return spin(state, aim.team);
    }
    set_direction_toward_opponents_goal(state, aim.team);
    let Some(player) = aim.player else {
        return Ok(());
    };
    let held = state.teams.info(aim.team);
    if held.spin_timer >= 0 {
        spin(state, aim.team)
    } else if held.pl_very_close_to_ball != 0 || held.pl_close_to_ball != 0 {
        near_the_ball(state, rules, aim, player)
    } else {
        no_one_near(state, style, aim, player)
    }
}

/// A man of the side near the ball (`theres_a_player_near`): his shot, else a kick at the goal
/// within its range and aim (not facing sideways deep in the attack; a long one now and then),
/// the computer not waiting to kick; else the fallback.
fn near_the_ball(
    state: &mut MatchState,
    rules: &MatchRules,
    aim: Aim,
    player: SpriteId,
) -> Result<(), AiError> {
    if decide_whether_to_trigger_fire(state, player, aim.team, aim.facing) {
        return Ok(());
    }
    let direction = state.sprites[player].direction;
    let ball_y = state.sprites[SpriteId::Ball].y.whole();
    let deep = match aim.team {
        TeamSide::Top => ball_y >= TOP_DEEP_Y,
        TeamSide::Bottom => ball_y <= BOTTOM_DEEP_Y,
    };
    let distance = aim.goal_distance;
    let out_of_range =
        distance > SHOT_RANGE || (distance >= LONG_SHOT && state.ai.ai_rand & LONG_SHOT_ODDS != 0);
    let aimed = if distance <= CLOSE_SHOT {
        WIDE_AIM
    } else {
        NARROW_AIM
    };
    let turned = turn(direction, aim.goal_angle);
    // Faithful to the original: a turn exactly on the aim's negative edge misses it.
    let kicks = !((direction == RIGHT || direction == LEFT) && deep)
        && !out_of_range
        && direction >= 0
        && turned <= aimed
        && turned > -aimed;
    if !kicks {
        return fallback(state, rules, aim, player);
    }
    let waiting = state.ai.ai_resume_play_timer != 0;
    let held = state.teams.info_mut(aim.team);
    if waiting || held.pass_kick_timer >= RESUME_DELAY {
        return Ok(());
    }
    held.ai_after_touch_strength = SOFT_TOUCH;
    held.current_allowed_direction = aim.facing;
    held.normal_fire = 1;
    held.ai_ball_spin_direction = spin_against(turned);
    state.ai.ai_resume_play_timer = RESUME_FRAMES;
    Ok(())
}

/// How closely the opponents' man marks: within [`CLOSE_MARKING`], within [`LOOSE_MARKING`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marking {
    /// Closely.
    Close,
    /// Loosely.
    Loose,
}

/// How player `pointer` marks: none when there is none or he is farther.
///
/// # Errors
///
/// [`AiError::SentinelPlayer`] when he is the -1 sentinel.
fn marking(state: &MatchState, pointer: Pointer<SpriteId>) -> Result<Option<Marking>, AiError> {
    match pointer {
        Pointer::Null => Ok(None),
        Pointer::Sentinel => Err(AiError::SentinelPlayer),
        Pointer::To(marker) => {
            let distance = state.sprites[marker].ball_distance;
            Ok(if distance < CLOSE_MARKING {
                Some(Marking::Close)
            } else if distance < LOOSE_MARKING {
                Some(Marking::Loose)
            } else {
                None
            })
        }
    }
}

/// The man near the ball does not kick (`no_fire_fallback_flow`): still looking, the look's
/// next frame; near the goal, a turn; else by the opponents' marking (their controlled man,
/// else the one they pass to): a look for a team-mate or a kick on.
fn fallback(
    state: &mut MatchState,
    rules: &MatchRules,
    aim: Aim,
    player: SpriteId,
) -> Result<(), AiError> {
    let held = state.teams.info_mut(aim.team);
    if held.field_84 != 0 {
        held.field_84 = held.field_84.wrapping_sub(1);
        let found = find_closest_player_to_ball_facing(state, full_of(aim.facing), aim.team)?;
        if is_ours(state, Some(player), found) {
            pass_to_team_mate(state, aim);
        } else {
            turn_off_the_ball(state, aim, player);
        }
        return Ok(());
    }
    if aim.goal_distance < TURN_RANGE {
        turn_to_goal(state, aim, player);
        return Ok(());
    }
    let Pointer::To(opponents) = state.teams.info(aim.team).opponents_team else {
        return Err(AiError::NoTeam);
    };
    let them = state.teams.info(opponents);
    let (controlled, passed_to) = (them.controlled_player, them.pass_to_player);
    let marked = match marking(state, controlled)? {
        Some(marked) => Some(marked),
        None => marking(state, passed_to)?,
    };
    match marked {
        None => {
            turn_to_goal(state, aim, player);
            return Ok(());
        }
        Some(Marking::Close) => {
            if aim.goal_distance > CLOSE_MARKED_KICK {
                kick_on_or_look(state, rules, aim, player);
                return Ok(());
            }
        }
        Some(Marking::Loose) => {
            if state.ai.ai_rand.cast_signed() <= LOOSE_MARKED_DRAWS
                && aim.goal_distance > LOOSE_MARKED_KICK
            {
                kick_on_or_look(state, rules, aim, player);
                return Ok(());
            }
            if state.clock.current_game_tick & LOOK_TICKS != 0 {
                turn_to_goal(state, aim, player);
                return Ok(());
            }
        }
    }
    let found = find_closest_player_to_ball_facing(state, full_of(aim.facing), aim.team)?;
    if is_ours(state, Some(player), found) {
        pass_to_team_mate(state, aim);
    } else {
        start_looking(state, aim, player);
    }
    Ok(())
}

/// No team-mate faced (`gate_field84_cooldown_and_set`): not looking already, within the look's
/// window, a look begun and a turn; else a turn to the goal.
fn start_looking(state: &mut MatchState, aim: Aim, player: SpriteId) {
    let frame = state.clock.frame_count;
    let held = state.teams.info_mut(aim.team);
    if held.field_84 != 0 || frame & LOOK_PERIOD >= LOOK_WINDOW {
        turn_to_goal(state, aim, player);
        return;
    }
    held.field_84 = LOOK_FRAMES;
    turn_off_the_ball(state, aim, player);
}

/// The way a man near the ball but not very near it runs (`copy_current_direction_as_allowed`):
/// his direction kept. Past the pitch's edge and facing out of it, the edge holds him where he
/// is ([`edge_blocks`]): he turns back to the ball.
///
/// Not the original's: it keeps his direction there too, and with a man of each side held so,
/// both with the ball, neither moves again, and a half's last minute, played on with the ball
/// near a goal, has no end (docs/PLAN.md §5.5; the oracle's C is corrected alike).
fn run_on(state: &mut MatchState, aim: Aim, player: SpriteId) {
    let sprite = &state.sprites[player];
    let direction = sprite.direction;
    let blocked = edge_blocks(sprite.x.whole(), sprite.y.whole());
    if turn_allowed(blocked, direction) {
        by_full_direction(state, aim, player);
    } else {
        state.teams.info_mut(aim.team).current_allowed_direction = direction;
    }
}

/// A turn while looking (`closest_facing_player_not_ours`): very near the ball, a step clockwise
/// or anticlockwise by the tick; else his run on ([`run_on`]).
fn turn_off_the_ball(state: &mut MatchState, aim: Aim, player: SpriteId) {
    if state.teams.info(aim.team).pl_very_close_to_ball == 0 {
        run_on(state, aim, player);
        return;
    }
    let direction = state.sprites[player].direction;
    let clockwise = state.clock.current_game_tick & CLOCKWISE_TICK != 0;
    state.teams.info_mut(aim.team).current_allowed_direction = if clockwise {
        direction.wrapping_add(1) & DIRECTION_MASK
    } else {
        direction.wrapping_sub(1) & DIRECTION_MASK
    };
}

/// A turn to the goal (`choose_dir_when_not_very_close`): very near the ball, its direction;
/// else his run on ([`run_on`]).
fn turn_to_goal(state: &mut MatchState, aim: Aim, player: SpriteId) {
    if state.teams.info(aim.team).pl_very_close_to_ball == 0 {
        run_on(state, aim, player);
        return;
    }
    state.teams.info_mut(aim.team).current_allowed_direction = eighth(aim.goal_angle);
}

/// A kick on at once (`decide_immediate_turn_or_gate`) when the goal is at his facing or a step
/// to either side of it: else a look begun. The original takes only the step clockwise: its
/// test of the other, against -1, follows the mask and is never met
/// ([`BugFixes::AI_KICK_ON`]).
fn kick_on_or_look(state: &mut MatchState, rules: &MatchRules, aim: Aim, player: SpriteId) {
    let off = eighth(aim.goal_angle).wrapping_sub(aim.facing) & DIRECTION_MASK;
    let anticlockwise = off == ANTICLOCKWISE && rules.fixes.contains(BugFixes::AI_KICK_ON);
    if off == 0 || off == 1 || anticlockwise {
        kick_on(state, aim);
    } else {
        start_looking(state, aim, player);
    }
}

/// The kick on (`setup_resume_play_and_turn_bias`): its aftertouch by the goal's distance, its
/// direction, fire; its spin against the turn from the goal, kept when the ball moves into
/// either end, else by the ball's band across the pitch and the tick: kept, dropped or
/// inverted.
fn kick_on(state: &mut MatchState, aim: Aim) {
    let spin = spin_against(turn(aim.facing, aim.goal_angle));
    let ball = &state.sprites[SpriteId::Ball];
    let (x, y) = (ball.x.whole(), ball.y.whole());
    let into_an_end = if ball.delta_y.raw() < 0 {
        y < UPPER_SPIN_Y
    } else {
        y > LOWER_SPIN_Y
    };
    let bucket = ((state.clock.current_game_tick & SPIN_TICKS) >> SPIN_SHIFT).cast_signed();
    let spin = if into_an_end {
        spin
    } else if MIDDLE_BAND.contains(&x) {
        if bucket == 0 {
            0
        } else if bucket < MIDDLE_KEPT {
            spin
        } else {
            -spin
        }
    } else if WIDE_BAND.contains(&x) {
        if bucket == 0 {
            -spin
        } else if bucket < WIDE_DROPPED {
            0
        } else {
            spin
        }
    } else if bucket < WIDE_DROPPED {
        spin
    } else {
        0
    };
    let held = state.teams.info_mut(aim.team);
    held.ai_after_touch_strength = if aim.goal_distance <= MEDIUM_KICK {
        MEDIUM_TOUCH
    } else {
        STRONG_TOUCH
    };
    held.current_allowed_direction = aim.facing;
    held.normal_fire = 1;
    held.ai_ball_spin_direction = spin;
    state.ai.ai_resume_play_timer = RESUME_FRAMES;
}

/// No man of the side near the ball (`noone_near`): his shot; else the man passed to, well
/// ahead of him, given the controls; with none passed to or a human's side in the match, his
/// direction by his full direction; both sides the computer's, left unforced in a box's
/// corridor (the Amiga's), his direction kept, or now and then turned. In the corridor with the
/// ball lying still and the man passed to off the pitch, his direction by his full direction.
///
/// Not the original's: its man stands there then too, and off the pitch the man passed to stands
/// as well, at the ball or not (`update_players::receiver`): with both sides so, nobody plays the
/// ball again (docs/PLAN.md §5.5; the oracle's C is corrected alike).
fn no_one_near(
    state: &mut MatchState,
    style: &dyn GameStyle,
    aim: Aim,
    player: SpriteId,
) -> Result<(), AiError> {
    if decide_whether_to_trigger_fire(state, player, aim.team, aim.facing) {
        return Ok(());
    }
    let held = state.teams.info(aim.team);
    let mate = match held.pass_to_player {
        Pointer::Null => {
            by_full_direction(state, aim, player);
            return Ok(());
        }
        Pointer::Sentinel => return Err(AiError::SentinelPlayer),
        Pointer::To(mate) => mate,
    };
    let lead = state.sprites[mate]
        .ball_distance
        .wrapping_sub(state.sprites[player].ball_distance);
    if lead >= PASS_LEAD {
        let held = state.teams.info_mut(aim.team);
        std::mem::swap(&mut held.pass_to_player, &mut held.controlled_player);
        return Ok(());
    }
    let teams = &state.teams;
    if teams.top_team_data.player_number != 0 || teams.bottom_team_data.player_number != 0 {
        by_full_direction(state, aim, player);
        return Ok(());
    }
    let sprite = &state.sprites[player];
    let (x, y) = (sprite.x.whole(), sprite.y.whole());
    let in_a_box = CORRIDOR.contains(&x) && (y <= BOTTOM_DEEP_Y || y >= TOP_DEEP_Y);
    let unforced = match style.release() {
        Release::Amiga => in_a_box,
        Release::Dos => false,
    };
    let still = state.sprites[SpriteId::Ball].speed == 0;
    let mate = &state.sprites[mate];
    let mate_off = !PITCH_X.contains(&mate.x.whole()) || !PITCH_Y.contains(&mate.y.whole());
    if unforced && still && mate_off {
        by_full_direction(state, aim, player);
        return Ok(());
    }
    let rotation = RANDOM_ROTATIONS[usize::from(state.ai.ai_rand & ROTATION_DRAW != 0)];
    let rotated = low_byte(sprite.full_direction.wrapping_add(rotation)).wrapping_add(HALF_TURN);
    let direction = if unforced {
        NO_DIRECTION
    } else if state.clock.current_game_tick & KEEP_TICKS != 0 {
        aim.facing
    } else {
        eighth(rotated)
    };
    state.teams.info_mut(aim.team).current_allowed_direction = direction;
    Ok(())
}

/// His direction by his full direction (`derive_allowed_dir_from_full_angle`): turned the half
/// turn and rounded; his own kept when that differs, away from the ball, on the ticks that hold
/// a turn.
fn by_full_direction(state: &mut MatchState, aim: Aim, player: SpriteId) {
    let sprite = &state.sprites[player];
    let rounded = eighth(low_byte(sprite.full_direction).wrapping_add(HALF_TURN));
    let keeps = rounded != sprite.direction
        && sprite.ball_distance >= CLOSE_MARKING
        && state.clock.current_game_tick & TURN_TICKS != 0;
    let direction = if keeps { sprite.direction } else { rounded };
    state.teams.info_mut(aim.team).current_allowed_direction = direction;
}

/// The turn of a ball being spun (`we_have_ball_spin`), from the controlled player's direction:
/// out of a shoot-out and drawn, spun left or right by the aftertouch; else a medium aftertouch's
/// direction left alone, or the long kick's turn.
///
/// # Errors
///
/// [`AiError::TouchPastTables`] when the aftertouch is negative (upstream reads before the
/// tables).
fn spin(state: &mut MatchState, team: TeamSide) -> Result<(), AiError> {
    let shoot_out = state.penalties.playing_penalties != 0 || state.bench.penalty != 0;
    let draw = state.ai.ai_rand;
    let held = state.teams.info_mut(team);
    let (from, strength) = (held.controlled_pl_direction, held.ai_after_touch_strength);
    let by_touch = |table: &[i16; 3]| {
        usize::try_from(strength.min(STRONG_TOUCH))
            .map(|entry| from.wrapping_add(table[entry]) & DIRECTION_MASK)
            .map_err(|_| AiError::TouchPastTables(strength))
    };
    let spun = (!shoot_out && draw & SPIN_ODDS != 0).then_some(held.ai_ball_spin_direction);
    held.current_allowed_direction = match spun {
        Some(i16::MIN..=-1) => by_touch(&LEFT_SPIN)?,
        Some(1..=i16::MAX) => by_touch(&RIGHT_SPIN)?,
        Some(0) | None if strength == MEDIUM_TOUCH => NO_DIRECTION,
        Some(0) | None => by_touch(&LONG_KICK)?,
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_game_style::{Amiga50Hz, Dos70Hz};
    use openswos_math::Fixed;

    use super::*;
    use crate::game_types::PlayState;
    use crate::game_types::PlayerState;
    use crate::portable::SpritesTableSlot;
    use crate::sprites::TEAM_PLAYERS;

    /// A state out of play, the top team's: its man `Team1Player9` controlled facing `facing`,
    /// the restart's grace past, `moment`'s game state.
    fn restart(game_state: GameState, facing: i16) -> MatchState {
        let mut state = MatchState::default();
        state.flow.game_state_pl = PlayState::Stopped.word();
        state.flow.game_state = u16::from(u8::from(game_state));
        state.flow.stoppage_timer_active = GRACE + GRACE_TICKS + 1;
        state.ball.last_team_played_before_break = Pointer::To(TeamSide::Top);
        state.teams.top_team_data.controlled_player = Pointer::To(SpriteId::Team1Player9);
        state.sprites[SpriteId::Team1Player9].direction = facing;
        state
    }

    /// A state in play, the top team's man `Team1Player9` controlled, its ball not spun.
    fn playing() -> MatchState {
        let mut state = MatchState::default();
        state.flow.game_state_pl = PlayState::InProgress.word();
        let team = &mut state.teams.top_team_data;
        team.controlled_player = Pointer::To(SpriteId::Team1Player9);
        team.spin_timer = -1;
        state
    }

    /// The fixed draw `draw`.
    fn drawn(draw: u8) -> MatchRules {
        MatchRules {
            fixed_random: Some(draw),
            ..MatchRules::default()
        }
    }

    fn controls(state: &mut MatchState, rules: &MatchRules) -> Result<(), AiError> {
        set_controls_direction(state, &Amiga50Hz, rules, TeamSide::Top)
    }

    #[test]
    fn the_moments_are_upstream_s_ranges() {
        let word = |state: GameState| u16::from(u8::from(state));
        assert_eq!(
            Moment::of(word(GameState::GoalOutRight)),
            Moment::KeepersBall
        );
        assert_eq!(
            Moment::of(word(GameState::FreeKickRight3)),
            Moment::FreeKick
        );
        assert_eq!(
            Moment::of(word(GameState::ThrowInBackLeft)),
            Moment::ThrowIn(5)
        );
        assert_eq!(
            Moment::of(word(GameState::ResultAfterTheGame)),
            Moment::Break { long: true }
        );
        assert_eq!(
            Moment::of(word(GameState::GameEnded)),
            Moment::Break { long: false }
        );
        assert_eq!(Moment::of(word(GameState::Penalties)), Moment::ShootOut);
        assert_eq!(Moment::of(0x100), Moment::Unknown);
    }

    #[test]
    fn the_helpers_round_and_turn() {
        assert_eq!((eighth(15), eighth(16), eighth(0xF0)), (0, 1, 0));
        assert_eq!(turn(1, 0x10), 0x10);
        assert_eq!(turn(0, 0x10), -0x10);
        assert_eq!((spin_against(-1), spin_against(0)), (1, -1));
        assert_eq!(full_of(3), 0x60);
    }

    #[test]
    fn reset_controls_or_the_bench_leave_them() {
        let mut state = restart(GameState::CornerLeft, DOWN);
        state.teams.top_team_data.reset_controls = 1;
        state.teams.top_team_data.controlled_player = Pointer::Sentinel;
        let before = state.clone();
        assert_eq!(controls(&mut state, &MatchRules::default()), Ok(()));
        assert_eq!(state, before, "untouched");
        state.teams.top_team_data.reset_controls = 0;
        assert_eq!(
            controls(&mut state, &MatchRules::default()),
            Err(AiError::SentinelPlayer)
        );
        state.bench.in_substitutes_menu = 1;
        state.ai.ai_counter = 2;
        state.teams.top_team_data.normal_fire = 1;
        assert_eq!(controls(&mut state, &MatchRules::default()), Ok(()));
        let team = &state.teams.top_team_data;
        assert_eq!(
            (
                state.ai.ai_counter,
                team.ai_timer,
                team.normal_fire,
                team.current_allowed_direction
            ),
            (1, 1, 0, NO_DIRECTION),
            "stepped and cleared"
        );
    }

    #[test]
    fn a_corner_is_kicked_with_a_drawn_spin() {
        let mut state = restart(GameState::CornerLeft, DOWN);
        state.ball.player_turn_flags = 1 << DOWN_LEFT;
        assert_eq!(controls(&mut state, &drawn(0)), Ok(()));
        let team = &state.teams.top_team_data;
        assert_eq!(
            (
                team.current_allowed_direction,
                team.normal_fire,
                team.ai_after_touch_strength,
                team.ai_ball_spin_direction
            ),
            (DOWN, 1, MEDIUM_TOUCH, 1),
            "spun towards the direction he may turn to"
        );
        assert_eq!(state.ai.ai_resume_play_timer, RESUME_FRAMES);
        let mut state = restart(GameState::CornerLeft, DOWN);
        assert_eq!(controls(&mut state, &drawn(0)), Ok(()));
        assert_eq!(state.teams.top_team_data.ai_ball_spin_direction, 0);
    }

    #[test]
    fn within_the_grace_a_free_kick_faces_the_goal() {
        let mut state = restart(GameState::FreeKickCenter, UP);
        state.flow.stoppage_timer_active = GRACE - 1;
        state.sprites[SpriteId::Ball].x = Fixed::from_parts(MIDDLE_X, 0);
        state.sprites[SpriteId::Ball].y = Fixed::from_parts(BOTTOM_GOAL_Y - 100, 0);
        assert_eq!(controls(&mut state, &drawn(1)), Ok(()));
        assert_eq!(state.teams.top_team_data.current_allowed_direction, DOWN);
        state.flow.result_timer = 1;
        assert_eq!(controls(&mut state, &drawn(1)), Ok(()));
        assert_eq!(
            state.teams.top_team_data.current_allowed_direction,
            NO_DIRECTION
        );
    }

    #[test]
    fn both_computer_sides_dismiss_a_result() {
        let mut state = restart(GameState::ResultOnHalftime, DOWN);
        let rules = MatchRules {
            team1_computer: true,
            team2_computer: true,
            ..MatchRules::default()
        };
        let shown = Amiga50Hz.timers().result_auto_advance;
        state.flow.stoppage_timer_total = (shown - 1).cast_unsigned();
        assert_eq!(controls(&mut state, &rules), Ok(()));
        assert_eq!(state.teams.top_team_data.fire_pressed, 0);
        state.flow.stoppage_timer_total = shown.cast_unsigned();
        assert_eq!(controls(&mut state, &rules), Ok(()));
        assert_eq!(state.teams.top_team_data.fire_pressed, 1);
    }

    #[test]
    fn a_penalty_s_taker_needs_a_controlled_man() {
        let mut state = restart(GameState::Penalty, LEFT);
        state.teams.top_team_data.controlled_player = Pointer::Null;
        assert_eq!(controls(&mut state, &drawn(1)), Err(AiError::NoPlayer));
        state.ball.player_turn_flags = 1 << 1;
        assert_eq!(controls(&mut state, &drawn(1)), Ok(()));
        assert_eq!(state.teams.top_team_data.current_allowed_direction, 1);
    }

    #[test]
    fn a_throw_in_s_taker_turns_a_step_on_the_ticks() {
        let mut state = restart(GameState::ThrowInForwardRight, DOWN);
        state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        state.ai.ai_turn_direction = 1;
        state.ball.player_turn_flags = 1 << DOWN_LEFT;
        assert_eq!(controls(&mut state, &drawn(1)), Ok(()));
        assert_eq!(
            state.teams.top_team_data.current_allowed_direction,
            DOWN_LEFT
        );
        state.ball.player_turn_flags = 0;
        assert_eq!(controls(&mut state, &drawn(1)), Ok(()));
        assert_eq!(
            state.ai.ai_turn_direction,
            (-1i16).cast_unsigned(),
            "the way reversed"
        );
        state.ai.ai_turn_direction = 3;
        assert_eq!(controls(&mut state, &drawn(1)), Ok(()));
        assert_eq!(state.ai.ai_turn_direction, 2, "counted down");
    }

    #[test]
    fn in_play_a_spun_ball_turns_by_the_aftertouch() {
        let mut state = playing();
        let team = &mut state.teams.top_team_data;
        team.spin_timer = 0;
        team.controlled_pl_direction = 6;
        team.ai_ball_spin_direction = -1;
        team.ai_after_touch_strength = 5;
        assert_eq!(controls(&mut state, &drawn(1)), Ok(()));
        assert_eq!(state.teams.top_team_data.current_allowed_direction, 3);
        state.teams.top_team_data.ai_after_touch_strength = MEDIUM_TOUCH;
        assert_eq!(controls(&mut state, &drawn(0)), Ok(()));
        assert_eq!(
            state.teams.top_team_data.current_allowed_direction,
            NO_DIRECTION
        );
        state.teams.top_team_data.ai_after_touch_strength = -1;
        assert_eq!(
            controls(&mut state, &drawn(0)),
            Err(AiError::TouchPastTables(-1))
        );
    }

    #[test]
    fn a_man_near_the_ball_kicks_at_the_goal() {
        let mut state = playing();
        state.teams.top_team_data.pl_close_to_ball = 1;
        state.sprites[SpriteId::Team1Player9].direction = DOWN;
        state.sprites[SpriteId::Team1Player9].ball_distance = i32::MAX;
        state.sprites[SpriteId::Ball].x = Fixed::from_parts(MIDDLE_X, 0);
        state.sprites[SpriteId::Ball].y = Fixed::from_parts(BOTTOM_GOAL_Y - 50, 0);
        assert_eq!(controls(&mut state, &drawn(0)), Ok(()));
        let team = &state.teams.top_team_data;
        assert_eq!(
            (
                team.current_allowed_direction,
                team.normal_fire,
                team.ai_ball_spin_direction
            ),
            (DOWN, 1, -1)
        );
    }

    #[test]
    fn a_man_alone_gives_the_controls_to_the_man_ahead() {
        let mut state = playing();
        state.teams.top_team_data.pass_to_player = Pointer::To(SpriteId::Team1Player10);
        state.sprites[SpriteId::Team1Player10].ball_distance = PASS_LEAD;
        assert_eq!(controls(&mut state, &drawn(0)), Ok(()));
        let team = &state.teams.top_team_data;
        assert_eq!(
            (team.controlled_player, team.pass_to_player),
            (
                Pointer::To(SpriteId::Team1Player10),
                Pointer::To(SpriteId::Team1Player9)
            )
        );
    }

    #[test]
    fn only_the_amiga_leaves_a_man_in_a_box_unforced() {
        let alone = || {
            let mut state = playing();
            state.teams.top_team_data.pass_to_player = Pointer::To(SpriteId::Team1Player10);
            let man = &mut state.sprites[SpriteId::Team1Player9];
            man.x = Fixed::from_parts(MIDDLE_X, 0);
            man.y = Fixed::from_parts(TOP_DEEP_Y, 0);
            man.direction = DOWN;
            state.clock.current_game_tick = KEEP_TICKS;
            state.sprites[SpriteId::Ball].speed = 1;
            state
        };
        let mut amiga = alone();
        assert_eq!(controls(&mut amiga, &drawn(0)), Ok(()));
        assert_eq!(
            amiga.teams.top_team_data.current_allowed_direction,
            NO_DIRECTION
        );
        let mut dos = alone();
        assert_eq!(
            set_controls_direction(&mut dos, &Dos70Hz, &drawn(0), TeamSide::Top),
            Ok(())
        );
        assert_eq!(dos.teams.top_team_data.current_allowed_direction, DOWN);
    }

    #[test]
    fn the_amiga_s_man_in_a_box_goes_to_a_still_ball_his_mate_off_the_pitch_leaves() {
        // The direction of the man in the lower box's corridor, the ball left of him at `speed`,
        // the man passed to at `mate_y` on the middle line.
        let held = |speed: i16, mate_y: i16| {
            let mut state = playing();
            state.teams.top_team_data.pass_to_player = Pointer::To(SpriteId::Team1Player10);
            let man = &mut state.sprites[SpriteId::Team1Player9];
            man.x = Fixed::from_parts(MIDDLE_X, 0);
            man.y = Fixed::from_parts(TOP_DEEP_Y, 0);
            man.direction = DOWN;
            man.full_direction = RIGHT * EIGHTH;
            let mate = &mut state.sprites[SpriteId::Team1Player10];
            mate.x = Fixed::from_parts(MIDDLE_X, 0);
            mate.y = Fixed::from_parts(mate_y, 0);
            state.sprites[SpriteId::Ball].speed = speed;
            assert_eq!(controls(&mut state, &drawn(0)), Ok(()));
            state.teams.top_team_data.current_allowed_direction
        };
        let (last, past) = (*PITCH_Y.end(), *PITCH_Y.end() + 1);
        assert_eq!(held(0, past), LEFT);
        assert_eq!(held(1, past), NO_DIRECTION, "the ball moving");
        assert_eq!(
            held(0, last),
            NO_DIRECTION,
            "the man passed to on the pitch"
        );
    }

    #[test]
    fn a_man_held_by_the_pitch_s_edge_turns_back_to_the_ball() {
        /// A lower goal line's y a man is held past.
        const PAST: i16 = BOTTOM_GOAL_Y + 3;
        // The directions a man at `y` facing `facing`, near the ball above him but not very
        // near it, is given turning to the goal and turning off the ball.
        let given = |y: i16, facing: i16| {
            let player = SpriteId::Team1Player9;
            let aim = Aim {
                team: TeamSide::Top,
                player: Some(player),
                facing,
                goal_distance: 0,
                goal_angle: 0,
            };
            [turn_to_goal, turn_off_the_ball].map(|turns| {
                let mut state = playing();
                let man = &mut state.sprites[player];
                man.x = Fixed::from_parts(MIDDLE_X, 0);
                man.y = Fixed::from_parts(y, 0);
                man.direction = facing;
                man.full_direction = DOWN * EIGHTH;
                turns(&mut state, aim, player);
                state.teams.top_team_data.current_allowed_direction
            })
        };
        for out in [DOWN_RIGHT, DOWN, DOWN_LEFT] {
            assert_eq!(given(PAST, out), [UP; 2], "held, facing {out}");
            assert_eq!(given(BOTTOM_GOAL_Y, out), [out; 2], "on the pitch");
        }
        assert_eq!(given(PAST, LEFT), [LEFT; 2], "along the edge");
    }

    #[test]
    fn a_man_looking_passes_to_a_team_mate_faced() {
        let mut state = playing();
        state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        let team = &mut state.teams.top_team_data;
        team.pl_very_close_to_ball = 1;
        team.field_84 = 2;
        state.sprites[SpriteId::Team1Player9].direction = LEFT;
        state.sprites[SpriteId::Team1Player9].ball_distance = i32::MAX;
        let mate = &mut state.sprites[SpriteId::Team1Player10];
        mate.full_direction = LEFT * EIGHTH;
        mate.player_state = u8::from(PlayerState::Normal);
        for slot in 0..TEAM_PLAYERS * 2 {
            state.sprites[SpriteId::at_slot(slot).expect("a player")].ball_distance = i32::MAX;
        }
        state.sprites[SpriteId::Team1Player10].ball_distance = 1;
        assert_eq!(controls(&mut state, &drawn(0)), Ok(()));
        let team = &state.teams.top_team_data;
        assert_eq!(
            (
                team.field_84,
                team.quick_fire,
                team.current_allowed_direction
            ),
            (0, 1, LEFT)
        );
    }

    #[test]
    fn a_man_kicks_on_with_the_goal_a_step_to_either_side_of_him() {
        // Whether the man facing `facing` kicks on, the goal dead right of him, under `fixes`.
        let kicks = |facing: i16, fixes: BugFixes| {
            let mut state = playing();
            let aim = Aim {
                team: TeamSide::Top,
                player: Some(SpriteId::Team1Player9),
                facing,
                goal_distance: i32::MAX,
                goal_angle: full_of(RIGHT).to_le_bytes()[0],
            };
            let rules = MatchRules {
                fixes,
                ..MatchRules::default()
            };
            kick_on_or_look(&mut state, &rules, aim, SpriteId::Team1Player9);
            state.teams.top_team_data.normal_fire != 0
        };
        for fixes in [BugFixes::default(), BugFixes::empty()] {
            assert!(kicks(RIGHT, fixes), "at his facing");
            assert!(kicks(UP_RIGHT, fixes), "a step clockwise");
            for far in [UP, DOWN, DOWN_LEFT, LEFT, UP_LEFT] {
                assert!(!kicks(far, fixes), "{far}");
            }
        }
        assert!(
            kicks(DOWN_RIGHT, BugFixes::default()),
            "a step anticlockwise"
        );
        assert!(
            !kicks(DOWN_RIGHT, BugFixes::all() - BugFixes::AI_KICK_ON),
            "the original never takes it"
        );
    }
}
