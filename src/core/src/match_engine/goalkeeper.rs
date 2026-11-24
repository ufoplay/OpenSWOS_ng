//! The goalkeepers (upstream src/goalkeeper.c): whether a goalkeeper dives, his deflection, his
//! claim of the ball (play stopped, the ball his) and its re-check, his jump. The penalty
//! shoot-out's next kick comes with the teams' set-up (its layer); a gameplay mod's own keeper
//! (`GoalkeeperForceDiveAnim`, `ModMatch_Keeper*`) is the mods'. What upstream writes outside
//! the match state there (`_goalkeeperDiveAttemptCount`, `_gameNotInProgressCounterWriteOnly`)
//! nothing reads.

use openswos_game_style::{GameStyle, KeeperReach, Release};
use thiserror::Error;

use super::ball_physics::{BallError, reset_both_team_spin_timers, update_player_with_ball};
use super::ball_possession::BallDestTable;
use super::game_types::{GameState, PlayState, PlayerState};
use super::ids::AnimTable;
use super::match_setup::{StopError, stop_all_players};
use super::player_anim::{AnimError, set_player_animation_table};
use super::portable::{Pointer, TeamSide};
use super::random::rand;
use super::records::TeamInfo;
use super::rules::MatchRules;
use super::shot_chance::{MEDIUM_DEFLECTION, REACH_FIRST, SHOT_CHANCE_WORDS, STRONG_DEFLECTION};
use super::sound::play_kick_sample;
use super::sprites::SpriteId;
use super::state::MatchState;

/// How far in front of a goalkeeper the ball may be for him to dive.
const IN_FRONT: i16 = -10;

/// A shoot-out's save distance, far (`_kKeeperPenaltySaveDistanceFar`).
const PENALTY_SAVE_FAR: i16 = 0x14;

/// A shoot-out's save distance, near (`_kKeeperPenaltySaveDistanceNear`).
const PENALTY_SAVE_NEAR: i16 = 12;

/// A draw's bits that pick the near distance (`& 0x18`).
const NEAR_DRAW: i16 = 0x18;

/// A pixel, 16.16.
const ONE_PIXEL: u32 = 0x1_0000;

/// The tick's bits the Amiga's goalkeeper picks his reach entry by (`& 0x3C`, `>> 2`).
const AMIGA_REACH_BITS: u16 = 0x3C;

/// See [`AMIGA_REACH_BITS`]: the shift.
const AMIGA_REACH_SHIFT: u32 = 2;

/// The tick's bits the DOS goalkeeper picks his by (`& 0xF`), one entry lower.
const DOS_REACH_BITS: u16 = 0xF;

/// A deflection's direction: out of the bottom team's goal (up) and the top's (down).
const BOTTOM_DEFLECTION: usize = 0;

/// See [`BOTTOM_DEFLECTION`].
const TOP_DEFLECTION: usize = 4;

/// The tick's bits a deflection's scatter is drawn from (`& 0x1F`, `<< 5`, less 512).
const SCATTER_BITS: u16 = 0x1F;

/// See [`SCATTER_BITS`].
const SCATTER_SHIFT: u32 = 5;

/// See [`SCATTER_BITS`].
const SCATTER_SPREAD: i16 = 512;

/// The tick's bits a deflection's speed is skilled by (`& 0x3C`, `>> 2`).
const SKILL_BITS: u16 = 0x3C;

/// A deflection's speed: strong (`_kGoalkeeperStrongDeflectBallSpeed`).
const STRONG_DEFLECT_SPEED: i16 = 0x0600;

/// Medium (`_kGoalkeeperMediumDeflectBallSpeed`).
const MEDIUM_DEFLECT_SPEED: i16 = 0x0400;

/// Weak (`_kGoalkeeperWeakDeflectBallSpeed`).
const WEAK_DEFLECT_SPEED: i16 = 0x0200;

/// The tick's bits a deflection's speed varies by (`& 0x1FF`, less 256).
const SPEED_BITS: u16 = 0x1FF;

/// See [`SPEED_BITS`].
const SPEED_SPREAD: i16 = 256;

/// A deflection's vertical speed (`_kGoalkeeperDeflectDeltaZ`), and its variation: the tick's
/// bits `& 0x7F`, `<< 8`, less 16384.
const DEFLECT_DELTA_Z: i32 = 0xC000;

/// See [`DEFLECT_DELTA_Z`].
const LIFT_BITS: u16 = 0x7F;

/// See [`DEFLECT_DELTA_Z`].
const LIFT_SHIFT: u32 = 8;

/// See [`DEFLECT_DELTA_Z`].
const LIFT_SPREAD: i32 = 16384;

/// The turn flags as the bottom team's goalkeeper holds the ball (`0xC7`), and the top's
/// (`0x7C`).
const BOTTOM_HOLD_TURNS: u8 = 0xC7;

/// See [`BOTTOM_HOLD_TURNS`].
const TOP_HOLD_TURNS: u8 = 0x7C;

/// The turn flags a computer's goalkeeper keeps: not sideways (`& 0xBB`).
const COMPUTER_HOLD_TURNS: u8 = 0xBB;

/// The camera's direction as the bottom team's goalkeeper holds it (up) and the top's (down).
const BOTTOM_HOLD_CAMERA: u16 = 0;

/// See [`BOTTOM_HOLD_CAMERA`].
const TOP_HOLD_CAMERA: u16 = 4;

/// The break's camera mode as he holds it (`-1`).
const HOLD_BREAK_CAMERA: u16 = 0xFFFF;

/// The ball distance (squared) within which a goalkeeper jumps at his near speed.
const NEAR_JUMP: i32 = 128;

/// A jump's speed, near (`_kGoalkeeperNearJumpSpeed`).
const NEAR_JUMP_SPEED: i16 = 1024;

/// Far (`_kGoalkeeperFarJumpSpeed`).
const FAR_JUMP_SPEED: i16 = 0x0800;

/// Far and slower (`_kGoalkeeperFarJumpSlowerSpeed`).
const FAR_JUMP_SLOWER_SPEED: i16 = 0x0500;

/// The tick's bits a random jump's speed adds (`& 0xFF`).
const JUMP_SPEED_BITS: u16 = 0xFF;

/// The ball's height (`_ballNotHighZ`) above which the jump is a high dive.
const HIGH_DIVE: u16 = 5;

/// How long a jump keeps a goalkeeper down.
const JUMP_DOWN: i8 = 75;

/// The low byte of `field_46` kept by a jump (`&= 0xFF`).
const LOW_BYTE: i16 = 0xFF;

/// Why a goalkeeper cannot be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum KeeperError {
    /// A team pointer or its shot-chance table is not upstream's.
    #[error("a team pointer or its shot-chance table points nowhere")]
    NoTeam,
    /// A reach entry or a direction is past its table.
    #[error("{0} is past its table")]
    PastTable(i16),
    /// An animation cannot be set.
    #[error(transparent)]
    Anim(#[from] AnimError),
    /// The ball cannot be placed.
    #[error(transparent)]
    Ball(#[from] BallError),
    /// The players cannot be stopped.
    #[error(transparent)]
    Stop(#[from] StopError),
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

/// The words of `team`'s shot-chance table.
fn shot_chance(
    state: &MatchState,
    team: TeamSide,
) -> Result<&'static [i16; SHOT_CHANCE_WORDS], KeeperError> {
    match info(state, team).shot_chance_table {
        Pointer::To(table) => table.words().ok_or(KeeperError::NoTeam),
        Pointer::Null | Pointer::Sentinel => Err(KeeperError::NoTeam),
    }
}

/// The frames a step of `delta` (16.16) takes to cover `distance` pixels (upstream
/// `getFramesNeededToCoverDistance`), 0 for no step: a step under a pixel doubled with its frames
/// until it is one. Faithful to the original: the frames' word wraps, a step of under 2⁻¹⁶ of
/// a pixel counting none.
fn frames_to_cover(delta: i32, distance: i16) -> i16 {
    if delta == 0 {
        return 0;
    }
    let mut speed = delta.unsigned_abs();
    let mut step: i16 = 1;
    while speed < ONE_PIXEL {
        speed <<= 1;
        step = step.wrapping_shl(1);
    }
    let mut left = i32::from(distance)
        .cast_unsigned()
        .wrapping_shl(u16::BITS)
        .cast_signed();
    let mut frames: i16 = 0;
    loop {
        frames = frames.wrapping_add(step);
        left = left.wrapping_sub(speed.cast_signed());
        if left < 0 {
            return frames;
        }
    }
}

/// Whether goalkeeper `keeper` of `team` dives at the ball (upstream `ShouldGoalkeeperDive`):
/// up to 10 pixels in front of him, yes; behind or level, in a shoot-out within its save
/// distance (near by a draw), in play within the style's when his reach (the entry of his
/// skill's table the tick picks, by the release's keepers) cannot cover the ball's x before it
/// reaches him and his walk cannot either.
///
/// # Errors
///
/// [`KeeperError`] when the team's table or its reach entry is not upstream's.
pub fn should_goalkeeper_dive(
    state: &mut MatchState,
    (rules, style): (&MatchRules, &dyn GameStyle),
    keeper: SpriteId,
    team: TeamSide,
) -> Result<bool, KeeperError> {
    let ball = &state.sprites[SpriteId::Ball];
    let sprite = &state.sprites[keeper];
    let mut ahead = ball.y.whole().wrapping_sub(sprite.y.whole());
    if team != TeamSide::Top {
        ahead = ahead.wrapping_neg();
    }
    if ahead < 0 {
        return Ok(ahead >= IN_FRONT);
    }
    if state.penalties.playing_penalties != 0 || state.bench.penalty != 0 {
        let near = rand(state, rules).cast_signed() & NEAR_DRAW != 0;
        let distance = if near {
            PENALTY_SAVE_NEAR
        } else {
            PENALTY_SAVE_FAR
        };
        return Ok(ahead <= distance);
    }
    let save = i16::try_from(style.goalkeeping().save_distance).unwrap_or(i16::MAX);
    if ahead > save {
        return Ok(false);
    }
    let ball = &state.sprites[SpriteId::Ball];
    let sprite = &state.sprites[keeper];
    let to_reach = ball.y.whole().wrapping_sub(sprite.y.whole()).wrapping_abs();
    let ball_frames = frames_to_cover(ball.delta_y.raw(), to_reach);
    if ball_frames == 0 {
        return Ok(false);
    }
    let across = state
        .ball
        .ball_defensive_x
        .cast_signed()
        .wrapping_sub(sprite.x.whole())
        .wrapping_abs();
    let walk_frames = frames_to_cover(sprite.delta_x.raw(), across);
    if walk_frames == 0 || walk_frames.cast_unsigned() <= ball_frames.cast_unsigned() {
        return Ok(false);
    }
    let table = shot_chance(state, team)?;
    let tick = state.clock.current_game_tick;
    let entry = match style.goalkeepers() {
        Release::Dos => table[REACH_FIRST + usize::from(tick & DOS_REACH_BITS)]
            .wrapping_sub(1)
            .max(0),
        Release::Amiga => {
            table[REACH_FIRST + usize::from((tick & AMIGA_REACH_BITS) >> AMIGA_REACH_SHIFT)]
        }
    };
    let reach = if rules.stronger_keepers {
        KeeperReach::Stronger
    } else {
        KeeperReach::Standard
    };
    let dive = usize::try_from(entry)
        .ok()
        .and_then(|entry| style.dive_deltas(reach).get(entry).copied())
        .ok_or(KeeperError::PastTable(entry))?;
    let dive_frames = frames_to_cover(dive.cast_signed(), across);
    Ok(dive_frames != 0 && dive_frames.cast_unsigned() >= ball_frames.cast_unsigned())
}

/// The ball deflected by `team`'s goalkeeper (upstream `GoalkeeperDeflectedBall`): out of his
/// goal, scattered sideways by the tick; strong, medium or weak by his skill's table against
/// the tick, its speed and lift varied by the tick; the spin timers off, a kick's sample.
///
/// # Errors
///
/// [`KeeperError::NoTeam`] when the team's table is not upstream's (nothing changed).
pub fn goalkeeper_deflected_ball(
    state: &mut MatchState,
    team: TeamSide,
) -> Result<(), KeeperError> {
    let table = shot_chance(state, team)?;
    let tick = state.clock.current_game_tick;
    let direction = if team == TeamSide::Bottom {
        BOTTOM_DEFLECTION
    } else {
        TOP_DEFLECTION
    };
    let (dx, dy) = BallDestTable::Default.deltas()[direction];
    let scatter = ((tick & SCATTER_BITS) << SCATTER_SHIFT)
        .cast_signed()
        .wrapping_sub(SCATTER_SPREAD);
    let skill = ((tick & SKILL_BITS) >> AMIGA_REACH_SHIFT).cast_signed();
    let speed = if skill.wrapping_sub(table[STRONG_DEFLECTION]) < 0 {
        STRONG_DEFLECT_SPEED
    } else if skill
        .wrapping_sub(table[STRONG_DEFLECTION])
        .wrapping_sub(table[MEDIUM_DEFLECTION])
        < 0
    {
        MEDIUM_DEFLECT_SPEED
    } else {
        WEAK_DEFLECT_SPEED
    };
    let varied = (tick & SPEED_BITS).cast_signed().wrapping_sub(SPEED_SPREAD);
    let lift = (i32::from(tick & LIFT_BITS) << LIFT_SHIFT) - LIFT_SPREAD;
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.dest_x = ball.x.whole().wrapping_add(dx).wrapping_add(scatter);
    ball.dest_y = ball.y.whole().wrapping_add(dy);
    ball.speed = varied.wrapping_add(speed);
    ball.delta_z = openswos_math::Fixed::from_raw(DEFLECT_DELTA_Z + lift);
    reset_both_team_spin_timers(state);
    play_kick_sample(state);
    Ok(())
}

/// Play stopped for a goalkeeper holding the ball, by `team` (the shared tail of a claim and
/// its re-check): a break, the team the last to play, the players stopped.
fn break_for_the_keeper(
    state: &mut MatchState,
    style: &dyn GameStyle,
    team: Pointer<TeamSide>,
) -> Result<(), KeeperError> {
    let flow = &mut state.flow;
    flow.break_camera_mode = HOLD_BREAK_CAMERA;
    flow.game_state_pl = PlayState::Stopped.word();
    state.ball.last_team_played_before_break = team;
    flow.stoppage_timer_total = 0;
    flow.stoppage_timer_active = 0;
    stop_all_players(state, style)?;
    Ok(())
}

/// The ball claimed by goalkeeper `keeper` of `team` (upstream `GoalkeeperClaimedTheBall`): the
/// last player and team kept, the ball stopped, the camera and the turns towards the pitch (a
/// computer's not sideways), play stopped for him; unless he dives, the ball his, at his feet,
/// the camera still. Faithful to the original: the check of a team forced to the left behind a
/// value never set is left out.
///
/// # Errors
///
/// [`KeeperError`] when the players cannot be stopped or the ball placed.
pub fn goalkeeper_claimed_the_ball(
    state: &mut MatchState,
    style: &dyn GameStyle,
    keeper: SpriteId,
    team: TeamSide,
) -> Result<(), KeeperError> {
    let book = &mut state.ball;
    book.last_player_before_goalkeeper = book.last_player_played;
    book.last_team_scored = book.last_team_played;
    state.sprites[SpriteId::Ball].speed = 0;
    let (camera, mut turns) = match team {
        TeamSide::Bottom => (BOTTOM_HOLD_CAMERA, BOTTOM_HOLD_TURNS),
        TeamSide::Top => (TOP_HOLD_CAMERA, TOP_HOLD_TURNS),
    };
    if info(state, team).player_number == 0 {
        turns &= COMPUTER_HOLD_TURNS;
    }
    state.camera.camera_direction = camera;
    state.ball.player_turn_flags = turns;
    state.flow.game_state = u16::from(u8::from(GameState::KeeperHoldsBall));
    let ball = &state.sprites[SpriteId::Ball];
    state.flow.foul_xcoordinate = ball.x.whole().cast_unsigned();
    state.flow.foul_ycoordinate = ball.y.whole().cast_unsigned();
    break_for_the_keeper(state, style, Pointer::To(team))?;
    let held = info(state, team);
    if held.goalkeeper_diving_right != 0 || held.goalkeeper_diving_left != 0 {
        return Ok(());
    }
    let held = info_mut(state, team);
    held.controlled_player = Pointer::To(keeper);
    held.ball_out_of_play_or_keeper = 1;
    held.goalie_playing_or_out = 1;
    state.sprites[keeper].direction = camera.cast_signed();
    update_player_with_ball(state, keeper)?;
    state.camera.camera_xvelocity = 0;
    state.camera.camera_yvelocity = 0;
    Ok(())
}

/// The goalkeeper's claim checked again at a break (upstream
/// `CheckIfGoalkeeperClaimedTheBall`): while he holds the ball, the claim of the last team's
/// goalkeeper made again; otherwise a plain break.
///
/// # Errors
///
/// [`KeeperError`] when the last team or its table is not upstream's, or the claim fails.
pub fn check_if_goalkeeper_claimed_the_ball(
    state: &mut MatchState,
    style: &dyn GameStyle,
) -> Result<(), KeeperError> {
    if GameState::of_word(state.flow.game_state) == Some(GameState::KeeperHoldsBall) {
        let Pointer::To(team) = state.ball.last_team_played_before_break else {
            return Err(KeeperError::NoTeam);
        };
        let Pointer::To(first) = info(state, team).sprites_table else {
            return Err(KeeperError::NoTeam);
        };
        let keeper = first
            .players()
            .and_then(|players| players.first().copied())
            .ok_or(KeeperError::NoTeam)?;
        return goalkeeper_claimed_the_ball(state, style, keeper, team);
    }
    let team = state.ball.last_team_played_before_break;
    break_for_the_keeper(state, style, team)?;
    state.camera.camera_xvelocity = 0;
    state.camera.camera_yvelocity = 0;
    Ok(())
}

/// Goalkeeper `keeper` of `team` jumping (upstream `GoalkeeperJumping`): at his near speed close
/// to the ball, else his far one (slower, or the near one plus the tick's bits, by
/// `speed_variant`); not diving right; a high dive above the ball's not-high height, a low one
/// otherwise, to his side; down a while, his controls' direction `dive`, towards `dest`.
///
/// # Errors
///
/// [`KeeperError`] when `dest` is none of the 8 directions or his dive has no frames.
pub fn goalkeeper_jumping(
    state: &mut MatchState,
    (dive, speed_variant, dest): (i16, i16, i16),
    keeper: SpriteId,
    team: TeamSide,
) -> Result<(), KeeperError> {
    let (dx, dy) = usize::try_from(dest)
        .ok()
        .and_then(|index| BallDestTable::Default.deltas().get(index).copied())
        .ok_or(KeeperError::PastTable(dest))?;
    let high = state.ball.ball_not_high_z.cast_signed() > HIGH_DIVE.cast_signed();
    let (player_state, table) = match (high, team) {
        (true, TeamSide::Bottom) => (
            PlayerState::GoalieDivingHigh,
            AnimTable::RightGoalieJumpingHigh,
        ),
        (true, TeamSide::Top) => (
            PlayerState::GoalieDivingHigh,
            AnimTable::LeftGoalieJumpingHigh,
        ),
        (false, TeamSide::Bottom) => (
            PlayerState::GoalieDivingLow,
            AnimTable::RightGoalieJumpingLow,
        ),
        (false, TeamSide::Top) => (
            PlayerState::GoalieDivingLow,
            AnimTable::LeftGoalieJumpingLow,
        ),
    };
    set_player_animation_table(state, table, keeper)?;
    let tick = state.clock.current_game_tick;
    let sprite = &mut state.sprites[keeper];
    sprite.speed = if sprite.ball_distance <= NEAR_JUMP {
        NEAR_JUMP_SPEED
    } else {
        match speed_variant {
            0 => FAR_JUMP_SPEED,
            1 => FAR_JUMP_SLOWER_SPEED,
            _ => (tick & JUMP_SPEED_BITS)
                .cast_signed()
                .wrapping_add(NEAR_JUMP_SPEED),
        }
    };
    sprite.player_state = u8::from(player_state);
    sprite.player_down_timer = JUMP_DOWN;
    sprite.dest_x = sprite.x.whole().wrapping_add(dx);
    sprite.dest_y = sprite.y.whole().wrapping_add(dy);
    let held = info_mut(state, team);
    held.field_46 &= LOW_BYTE;
    held.goalkeeper_diving_right = 0;
    held.controlled_pl_direction = dive;
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_game_style::{Amiga50Hz, Dos70Hz};
    use openswos_math::Fixed;

    use super::*;
    use crate::match_engine::portable::{ShotChance, SpritesTableSlot};
    use crate::match_engine::sprites::TEAM_PLAYERS;

    #[test]
    fn frames_to_cover_a_distance_count_up_by_the_step() {
        assert_eq!(frames_to_cover(0, 10), 0);
        assert_eq!(
            frames_to_cover(0x2_0000, 10),
            6,
            "2 pixels a frame, past 10"
        );
        assert_eq!(frames_to_cover(-0x2_0000, 10), 6);
        assert_eq!(
            frames_to_cover(0x8000, 3),
            8,
            "half a pixel: doubled, 2 frames a step"
        );
        assert_eq!(
            frames_to_cover(1, 3),
            0,
            "a step too small: its frames wrap to none"
        );
    }

    /// A state of the top team's goalkeeper at (300, 400), its table skill 3's, in play.
    fn keeper_at_his_line() -> MatchState {
        let mut state = MatchState::default();
        let teams = &mut state.teams;
        teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        teams.top_team_data.shot_chance_table = Pointer::To(ShotChance::Goalie(3));
        let keeper = &mut state.sprites[SpriteId::Goalie1];
        keeper.x = Fixed::from_parts(300, 0);
        keeper.y = Fixed::from_parts(400, 0);
        state.flow.game_state_pl = PlayState::InProgress.word();
        state
    }

    #[test]
    fn a_goalkeeper_dives_at_a_ball_just_in_front() {
        let mut state = keeper_at_his_line();
        let rules = MatchRules::default();
        state.sprites[SpriteId::Ball].y = Fixed::from_parts(390, 0);
        assert_eq!(
            should_goalkeeper_dive(
                &mut state,
                (&rules, &Amiga50Hz),
                SpriteId::Goalie1,
                TeamSide::Top
            ),
            Ok(true)
        );
        state.sprites[SpriteId::Ball].y = Fixed::from_parts(389, 0);
        assert_eq!(
            should_goalkeeper_dive(
                &mut state,
                (&rules, &Amiga50Hz),
                SpriteId::Goalie1,
                TeamSide::Top
            ),
            Ok(false),
            "too far in front"
        );
        state.sprites[SpriteId::Ball].y = Fixed::from_parts(410, 0);
        state.penalties.playing_penalties = 1;
        let near = MatchRules {
            fixed_random: Some(0x18),
            ..rules
        };
        assert_eq!(
            should_goalkeeper_dive(
                &mut state,
                (&near, &Amiga50Hz),
                SpriteId::Goalie1,
                TeamSide::Top
            ),
            Ok(true),
            "a shoot-out's near distance: 12"
        );
    }

    #[test]
    fn a_goalkeeper_dives_when_his_walk_is_too_slow_and_his_reach_is_not() {
        let mut state = keeper_at_his_line();
        let rules = MatchRules::default();
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.y = Fixed::from_parts(410, 0);
        ball.delta_y = Fixed::from_raw(-0x8_0000);
        state.ball.ball_defensive_x = 330;
        state.sprites[SpriteId::Goalie1].delta_x = Fixed::from_raw(0x1_0000);
        assert_eq!(
            should_goalkeeper_dive(
                &mut state,
                (&rules, &Amiga50Hz),
                SpriteId::Goalie1,
                TeamSide::Top
            ),
            Ok(true),
            "the ball in 2 frames, his walk in 31, his dive in more"
        );
        state.sprites[SpriteId::Goalie1].delta_x = Fixed::from_raw(0x10_0000);
        assert_eq!(
            should_goalkeeper_dive(
                &mut state,
                (&rules, &Dos70Hz),
                SpriteId::Goalie1,
                TeamSide::Top
            ),
            Ok(false),
            "he walks there in time"
        );
    }

    #[test]
    fn a_deflection_s_speed_follows_the_keeper_s_skill() {
        let mut state = keeper_at_his_line();
        assert_eq!(goalkeeper_deflected_ball(&mut state, TeamSide::Top), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!(
            ball.speed,
            STRONG_DEFLECT_SPEED - SPEED_SPREAD,
            "tick 0: strong"
        );
        assert_eq!(ball.dest_x, -SCATTER_SPREAD);
        assert_eq!(ball.dest_y, 1000, "out of the top goal");
        state.teams.top_team_data.shot_chance_table = Pointer::Null;
        assert_eq!(
            goalkeeper_deflected_ball(&mut state, TeamSide::Top),
            Err(KeeperError::NoTeam)
        );
    }

    #[test]
    fn a_claim_stops_play_and_gives_the_keeper_the_ball() {
        let mut state = keeper_at_his_line();
        state.teams.top_team_data.player_number = 0;
        assert_eq!(
            goalkeeper_claimed_the_ball(&mut state, &Amiga50Hz, SpriteId::Goalie1, TeamSide::Top),
            Ok(())
        );
        assert_eq!(
            state.flow.game_state,
            u16::from(u8::from(GameState::KeeperHoldsBall))
        );
        assert_eq!(state.flow.game_state_pl, PlayState::Stopped.word());
        assert_eq!(
            state.ball.player_turn_flags,
            TOP_HOLD_TURNS & COMPUTER_HOLD_TURNS
        );
        let team = &state.teams.top_team_data;
        assert_eq!(team.controlled_player, Pointer::To(SpriteId::Goalie1));
        assert_eq!(state.sprites[SpriteId::Goalie1].direction, 4);
        assert_eq!(
            check_if_goalkeeper_claimed_the_ball(&mut state, &Amiga50Hz),
            Ok(())
        );
        assert_eq!(
            state.teams.top_team_data.controlled_player,
            Pointer::To(SpriteId::Goalie1)
        );
    }

    #[test]
    fn a_jump_is_high_above_the_ball_s_not_high_height() {
        let mut state = keeper_at_his_line();
        state.sprites[SpriteId::Goalie1].team_number = 1;
        state.sprites[SpriteId::Goalie1].player_ordinal = 1;
        state.sprites[SpriteId::Goalie1].direction = 2;
        state.ball.ball_not_high_z = 6;
        state.sprites[SpriteId::Goalie1].ball_distance = 129;
        assert_eq!(
            goalkeeper_jumping(&mut state, (2, 1, 2), SpriteId::Goalie1, TeamSide::Top),
            Ok(())
        );
        let keeper = &state.sprites[SpriteId::Goalie1];
        assert_eq!(keeper.player_state, u8::from(PlayerState::GoalieDivingHigh));
        assert_eq!((keeper.speed, keeper.dest_x), (FAR_JUMP_SLOWER_SPEED, 1300));
        assert_eq!(
            goalkeeper_jumping(&mut state, (2, 1, 8), SpriteId::Goalie1, TeamSide::Top),
            Err(KeeperError::PastTable(8))
        );
    }
}
