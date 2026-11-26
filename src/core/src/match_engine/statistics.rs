//! The match's statistics each frame (upstream src/statistics.c `UpdateAndDrawStatistics`' simulation
//! half): the overlay a user asked for held until a fire closes it; outside a shoot-out each
//! frame in play the last team to play's possession counted, a shot towards a goal from the
//! goalkeeper's area counted as an attempt (on target between the posts) once a time; the
//! overlay's timer counted down by the frame's ticks. Drawing the statistics (`DrawStatistics`)
//! is the view's.

use thiserror::Error;

use super::game_state::{STATS_SHOWN, statistics_off};
use super::game_types::PlayState;
use super::input::{Controls, Player, player_status};
use super::portable::{Pointer, TeamSide};
use super::records::TeamInfo;
use super::sprites::SpriteId;
use super::state::MatchState;

/// A team's statistics' word of its possession (`TeamStatisticsData.ballPossession`), frames.
const BALL_POSSESSION: usize = 0;

/// A team's statistics' word of its goal attempts (`TeamStatisticsData.goalAttempts`).
const GOAL_ATTEMPTS: usize = 5;

/// A team's statistics' word of its shots on target (`TeamStatisticsData.onTarget`).
const ON_TARGET: usize = 6;

/// The overlay's timer once it is up (`30000` frames).
const STATS_UP: u16 = 30_000;

/// The pitch's middle line (y): a goal attempt below it is towards the bottom goal.
const MIDDLE_Y: i16 = 449;

/// The strikes an attempt counts for, by where the ball would cross the goal line (x, inclusive):
/// the goal area's width.
const ATTEMPT_XS: std::ops::RangeInclusive<u16> = 240..=431;

/// The strikes on target (x, inclusive): between the posts.
const ON_TARGET_XS: std::ops::RangeInclusive<u16> = 303..=367;

/// Why the statistics' frame cannot be run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum StatisticsError {
    /// A team's statistics' pointer is not a team's (upstream writes through it).
    #[error("a team's statistics point nowhere")]
    NoStats,
}

/// The statistics' frame (upstream `UpdateAndDrawStatistics`), the players' controls `inputs`
/// read while a user's overlay is up.
///
/// # Errors
///
/// [`StatisticsError::NoStats`] when a team whose statistics are counted has none.
pub fn update_statistics(
    state: &mut MatchState,
    inputs: [Controls; 2],
) -> Result<(), StatisticsError> {
    if state.flow.show_stats != 0 {
        state.flow.show_stats = 0;
        state.bench.showing_user_stats = 1;
        state.flow.stats_timer = STATS_SHOWN;
    }
    if state.bench.showing_user_stats != 0 {
        player_status(state, Player::One, inputs[0]);
        player_status(state, Player::Two, inputs[1]);
        if state.controls.pl1_fire != 0 || state.controls.pl2_fire != 0 {
            state.flow.fire_blocked = 1;
            statistics_off(state);
        }
        return Ok(());
    }
    if state.penalties.playing_penalties == 0 {
        count_play(state)?;
    }
    if state.flow.show_stats != 0 {
        state.flow.show_stats = 0;
        state.bench.showing_user_stats = 1;
    }
    count_down(state);
    Ok(())
}

/// The match info of `team`.
fn info(state: &MatchState, team: TeamSide) -> &TeamInfo {
    match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    }
}

/// `word` of the statistics `team`'s match info points at, counted once.
fn count(state: &mut MatchState, team: TeamSide, word: usize) -> Result<(), StatisticsError> {
    let stats = match info(state, team).team_stats {
        Pointer::To(TeamSide::Top) => &mut state.teams.team1_stats_data,
        Pointer::To(TeamSide::Bottom) => &mut state.teams.team2_stats_data,
        Pointer::Null | Pointer::Sentinel => return Err(StatisticsError::NoStats),
    };
    stats[word] = stats[word].wrapping_add(1);
    Ok(())
}

/// The play's statistics: in play the possession, then an attempt under way ended or a new one
/// counted; out of play none under way.
fn count_play(state: &mut MatchState) -> Result<(), StatisticsError> {
    if state.flow.game_state_pl != PlayState::InProgress.word() {
        state.flow.is_goal_attempt = 0;
        return Ok(());
    }
    let last = state.ball.last_team_played;
    if let Pointer::To(team) = last {
        count(state, team, BALL_POSSESSION)?;
    }
    let ball = &state.sprites[SpriteId::Ball];
    let (y, delta_y) = (ball.y.whole(), ball.delta_y.raw());
    if state.flow.is_goal_attempt != 0 {
        // The team the ball goes away from: the top's above the middle line (the line its own).
        let (defending, towards) = if y >= MIDDLE_Y {
            (TeamSide::Bottom, delta_y.wrapping_neg())
        } else {
            (TeamSide::Top, delta_y)
        };
        if last == Pointer::To(defending) || towards >= 0 {
            state.flow.is_goal_attempt = 0;
        }
        return Ok(());
    }
    if state.ball.ball_in_goalkeeper_area == 0 {
        return Ok(());
    }
    // The attacking team: the top's below the middle line (the line the bottom's).
    let (attacking, towards) = if y > MIDDLE_Y {
        (TeamSide::Top, delta_y)
    } else {
        (TeamSide::Bottom, delta_y.wrapping_neg())
    };
    let strike = state.flow.strike_dest_x;
    if towards > 0
        && last == Pointer::To(attacking)
        && info(state, attacking).player_has_ball == 0
        && ATTEMPT_XS.contains(&strike)
    {
        if ON_TARGET_XS.contains(&strike) {
            count(state, attacking, ON_TARGET)?;
        }
        count(state, attacking, GOAL_ATTEMPTS)?;
        state.flow.is_goal_attempt = 1;
    }
    Ok(())
}

/// The overlay's timer: up at its start, counted down by the frame's ticks, off once run out.
fn count_down(state: &mut MatchState) {
    let timer = state.flow.stats_timer;
    if timer == 0 {
        return;
    }
    if timer.cast_signed() < 0 {
        statistics_off(state);
        return;
    }
    if timer == STATS_SHOWN {
        state.flow.stats_timer = STATS_UP;
        state.unregistered.overlay_active = 1;
        return;
    }
    let left = timer.wrapping_sub(state.clock.last_frame_ticks);
    state.flow.stats_timer = left;
    if left.cast_signed() <= 0 {
        statistics_off(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_math::Fixed;

    /// A ball's speed down the pitch (raw 16.16).
    const DOWN: i32 = 0x1_0000;

    /// A state in play, both teams' statistics their own, the top team the last to play.
    fn in_play() -> MatchState {
        let mut state = MatchState::default();
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.teams.top_team_data.team_stats = Pointer::To(TeamSide::Top);
        state.teams.bottom_team_data.team_stats = Pointer::To(TeamSide::Bottom);
        state.ball.last_team_played = Pointer::To(TeamSide::Top);
        state
    }

    /// `state`'s ball at `y`, moving by `delta_y` (raw).
    fn ball(state: &mut MatchState, y: i16, delta_y: i32) {
        let sprite = &mut state.sprites[SpriteId::Ball];
        sprite.y = Fixed::from_parts(y, 0);
        sprite.delta_y = Fixed::from_raw(delta_y);
    }

    #[test]
    fn the_last_team_to_play_has_the_possession() {
        let mut state = in_play();
        update_statistics(&mut state, [Controls(0); 2]).expect("its statistics");
        assert_eq!(state.teams.team1_stats_data[BALL_POSSESSION], 1);
        state.ball.last_team_played = Pointer::Null;
        update_statistics(&mut state, [Controls(0); 2]).expect("none counted");
        assert_eq!(state.teams.team1_stats_data[BALL_POSSESSION], 1);
        state.ball.last_team_played = Pointer::To(TeamSide::Top);
        state.teams.top_team_data.team_stats = Pointer::Null;
        assert_eq!(
            update_statistics(&mut state, [Controls(0); 2]),
            Err(StatisticsError::NoStats)
        );
    }

    #[test]
    fn a_shot_from_the_keeper_s_area_is_an_attempt() {
        for (strike, on_target) in [
            (*ATTEMPT_XS.start(), false),
            (*ON_TARGET_XS.start(), true),
            (*ON_TARGET_XS.end(), true),
            (*ATTEMPT_XS.end(), false),
        ] {
            let mut state = in_play();
            state.ball.ball_in_goalkeeper_area = 1;
            state.flow.strike_dest_x = strike;
            ball(&mut state, MIDDLE_Y + 1, DOWN);
            update_statistics(&mut state, [Controls(0); 2]).expect("its statistics");
            let stats = state.teams.team1_stats_data;
            assert_eq!(stats[GOAL_ATTEMPTS], 1, "strike {strike}");
            assert_eq!(stats[ON_TARGET], u16::from(on_target), "strike {strike}");
            assert_eq!(state.flow.is_goal_attempt, 1);
        }
    }

    #[test]
    fn no_attempt_wide_back_or_with_the_ball() {
        let attempt = |strike: u16, (y, delta_y): (i16, i32), has_ball: i16| {
            let mut state = in_play();
            state.ball.ball_in_goalkeeper_area = 1;
            state.flow.strike_dest_x = strike;
            state.teams.top_team_data.player_has_ball = has_ball;
            ball(&mut state, y, delta_y);
            update_statistics(&mut state, [Controls(0); 2]).expect("its statistics");
            state.flow.is_goal_attempt
        };
        let on_target = *ON_TARGET_XS.start();
        assert_eq!(attempt(on_target, (MIDDLE_Y + 1, DOWN), 0), 1);
        assert_eq!(attempt(*ATTEMPT_XS.start() - 1, (MIDDLE_Y + 1, DOWN), 0), 0);
        assert_eq!(attempt(*ATTEMPT_XS.end() + 1, (MIDDLE_Y + 1, DOWN), 0), 0);
        assert_eq!(attempt(on_target, (MIDDLE_Y + 1, 0), 0), 0);
        assert_eq!(attempt(on_target, (MIDDLE_Y + 1, DOWN), 1), 0);
        assert_eq!(attempt(on_target, (MIDDLE_Y, DOWN), 0), 0);
        assert_eq!(attempt(on_target, (MIDDLE_Y, -DOWN), 0), 0);
    }

    #[test]
    fn an_attempt_ends_when_the_ball_comes_back() {
        let under_way = |y: i16, delta_y: i32, last: TeamSide| {
            let mut state = in_play();
            state.flow.is_goal_attempt = 1;
            state.ball.last_team_played = Pointer::To(last);
            ball(&mut state, y, delta_y);
            update_statistics(&mut state, [Controls(0); 2]).expect("its statistics");
            state.flow.is_goal_attempt
        };
        assert_eq!(under_way(MIDDLE_Y - 1, -DOWN, TeamSide::Bottom), 1);
        assert_eq!(under_way(MIDDLE_Y - 1, 0, TeamSide::Bottom), 0);
        assert_eq!(under_way(MIDDLE_Y - 1, -DOWN, TeamSide::Top), 0);
        assert_eq!(under_way(MIDDLE_Y, DOWN, TeamSide::Top), 1);
        assert_eq!(under_way(MIDDLE_Y, DOWN, TeamSide::Bottom), 0);
    }

    #[test]
    fn out_of_play_or_in_a_shoot_out_no_play_is_counted() {
        let mut state = in_play();
        state.flow.is_goal_attempt = 1;
        state.flow.game_state_pl = PlayState::Stopped.word();
        update_statistics(&mut state, [Controls(0); 2]).expect("none counted");
        assert_eq!(state.flow.is_goal_attempt, 0);
        let mut state = in_play();
        state.penalties.playing_penalties = 1;
        state.flow.is_goal_attempt = 1;
        update_statistics(&mut state, [Controls(0); 2]).expect("none counted");
        assert_eq!(state.flow.is_goal_attempt, 1);
        assert_eq!(state.teams.team1_stats_data[BALL_POSSESSION], 0);
    }

    #[test]
    fn a_user_s_overlay_waits_for_a_fire() {
        let mut state = in_play();
        state.flow.show_stats = 1;
        update_statistics(&mut state, [Controls(0); 2]).expect("held");
        assert_eq!(state.bench.showing_user_stats, 1);
        assert_eq!(state.flow.stats_timer, STATS_SHOWN);
        assert_eq!(state.teams.team1_stats_data[BALL_POSSESSION], 0);
        update_statistics(&mut state, [Controls(0), Controls(Controls::FIRE)]).expect("closed");
        assert_eq!(state.bench.showing_user_stats, 0);
        assert_eq!(state.flow.fire_blocked, 1);
        assert_eq!(state.flow.stats_timer, 0);
    }

    #[test]
    fn the_overlay_s_timer_runs_down() {
        let mut state = MatchState::default();
        state.flow.stats_timer = STATS_SHOWN;
        update_statistics(&mut state, [Controls(0); 2]).expect("up");
        assert_eq!(state.flow.stats_timer, STATS_UP);
        assert_eq!(state.unregistered.overlay_active, 1);
        state.clock.last_frame_ticks = 2;
        update_statistics(&mut state, [Controls(0); 2]).expect("down");
        assert_eq!(state.flow.stats_timer, STATS_UP - 2);
        state.flow.stats_timer = 2;
        update_statistics(&mut state, [Controls(0); 2]).expect("off");
        assert_eq!(
            (state.flow.stats_timer, state.unregistered.overlay_active),
            (0, 0)
        );
        state.flow.stats_timer = 3;
        state.unregistered.overlay_active = 1;
        update_statistics(&mut state, [Controls(0); 2]).expect("left");
        assert_eq!(state.flow.stats_timer, 1);
        state.flow.stats_timer = 1u16.wrapping_neg();
        update_statistics(&mut state, [Controls(0); 2]).expect("off");
        assert_eq!(
            (state.flow.stats_timer, state.unregistered.overlay_active),
            (0, 0)
        );
    }
}
