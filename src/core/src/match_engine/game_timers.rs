//! The game's timers and the ball out of play (upstream src/game_timers.c): the frame's timers
//! and the break's camera (`frame`, `UpdateGameTimersAndCameraBreakMode`); the ball out of play
//! (`CheckIfBallOutOfPlay`): a goal, its scorer and its kick-off; a corner, a goal kick, a
//! throw-in, each restart's taker's team, place, facing and turns. What upstream writes outside
//! the match state there (`_teamNumThatScored`, `_gameNotInProgressCounterWriteOnly`) nothing
//! reads; its checks of a team forced to the left (`_forceLeftTeam`, never set) and of a mod's
//! match (`ModMatch_Active`, `ModMatch_KickOffTeam`: its sides without outfielders) are left out.

mod frame;

use openswos_game_style::GameStyle;
use thiserror::Error;

pub use frame::*;

use super::game_types::{GameState, PlayState};
use super::goal_scored::{GoalError, goal_scored};
use super::match_setup::{
    BOTTOM_KICK_OFF, MIDDLE_X, MIDDLE_Y, StopError, TOP_KICK_OFF, stop_all_players,
};
use super::portable::{Pointer, TeamSide};
use super::random::rand;
use super::records::TeamInfo;
use super::rules::MatchRules;
use super::sound::{
    DosEvent, dos_event, dos_score_event, play_goal_kick_off_sample,
    play_goal_replay_bottom_sample, play_referee_whistle_sample,
};
use super::sprites::SpriteId;
use super::state::MatchState;

/// The ball's height up to which it is in the goal.
const GOAL_HEIGHT: i16 = 15;

/// The ball's x, one less, between the posts.
const GOAL_MOUTH: std::ops::RangeInclusive<i16> = 302..=366;

/// The upper goal line's y: the ball past it is out of play.
const TOP_LINE: i16 = 129;

/// The lower goal line's y.
const BOTTOM_LINE: i16 = 769;

/// The ball's speed from which a ball out near the goal is a near miss.
const NEAR_MISS_SPEED: i16 = 768;

/// The ball's x of a near miss.
const NEAR_MISS_X: std::ops::RangeInclusive<i16> = 290..=381;

/// The ball's height, raised by [`NEAR_MISS_LIFT`], up to which it is a near miss.
const NEAR_MISS_HEIGHT: i16 = 25;

/// See [`NEAR_MISS_HEIGHT`].
const NEAR_MISS_LIFT: i16 = 2;

/// The ball's y below which a throw-in is in its third nearer the top.
const UPPER_THIRD: i16 = 342;

/// The ball's y below which it is in the middle third.
const MIDDLE_THIRD: i16 = 556;

/// The turns a computer goalkeeper's goal kick keeps: not left or right.
const COMPUTER_KICK_TURNS: u8 = 0xBB;

/// No break camera mode (`0xFFFF`).
const NO_BREAK_CAMERA: u16 = 0xFFFF;

/// The goal camera's mode after a goal.
const GOAL_CAMERA: u16 = 1;

/// The shoot-out's state while it is played (`_penaltiesState` -1), a goal's DOS event's flag.
const SHOOT_OUT_STATE: u16 = 0xFFFF;

/// The celebration's base after a goal, the draw's half added (a shoot-out's).
const CELEBRATION_BASE: i16 = 100;

/// The celebration after a goal that levels the score or makes a lead two.
const LEVELLED: i16 = 200;

/// The celebration after a goal that breaks a tie.
const LEAD_TAKEN: i16 = 300;

/// The celebration after any other goal.
const OTHER_GOAL: i16 = 100;

/// A lead of one goal, and of two.
const ONE_GOAL: i16 = 1;

/// See [`ONE_GOAL`].
const TWO_GOALS: i16 = 2;

/// A team's statistics' word of its corners won (`cornersWon`).
const CORNERS_WON: usize = 1;

/// The game's first team's number, as a goal's scoring team names it.
const FIRST_TEAM: i16 = 1;

/// The game's second team's.
const SECOND_TEAM: i16 = 2;

/// A restart's place, its taker's facing and the turns he may make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Restart {
    x: u16,
    y: u16,
    direction: u16,
    turns: u8,
}

impl Restart {
    /// A restart at (`x`, `y`) facing `direction` with turns `turns`.
    const fn at(x: u16, y: u16, (direction, turns): (u16, u8)) -> Self {
        Self {
            x,
            y,
            direction,
            turns,
        }
    }
}

/// The corners: the upper left and right flags', then the lower ones' (their x, y, facing,
/// turns and state).
const CORNERS: [(Restart, GameState); 4] = [
    (Restart::at(86, 134, (2, 0x1C)), GameState::CornerLeft),
    (Restart::at(585, 134, (6, 0x70)), GameState::CornerRight),
    (Restart::at(86, 764, (2, 0x07)), GameState::CornerRight),
    (Restart::at(585, 764, (6, 0xC1)), GameState::CornerLeft),
];

/// The goal kicks: the upper goal's left and right of it, then the lower's.
const GOAL_KICKS: [(Restart, GameState); 4] = [
    (Restart::at(276, 154, (4, 0x7C)), GameState::GoalOutRight),
    (Restart::at(396, 154, (4, 0x7C)), GameState::GoalOutLeft),
    (Restart::at(276, 744, (0, 0xC7)), GameState::GoalOutLeft),
    (Restart::at(396, 744, (0, 0xC7)), GameState::GoalOutRight),
];

/// A throw-in's touchline's x, its taker's facing and turns: the right's, then the left's.
const TOUCHLINES: [(u16, u16, u8); 2] = [(590, 6, 0xF1), (81, 2, 0x1F)];

/// The throw-ins' states by the touchline (right, left), whether the top team takes it, and
/// the ball's third (upper, middle, lower).
const THROW_INS: [[[GameState; 3]; 2]; 2] = [
    [
        [
            GameState::ThrowInBackLeft,
            GameState::ThrowInCenterLeft,
            GameState::ThrowInForwardLeft,
        ],
        [
            GameState::ThrowInForwardRight,
            GameState::ThrowInCenterRight,
            GameState::ThrowInBackRight,
        ],
    ],
    [
        [
            GameState::ThrowInBackRight,
            GameState::ThrowInCenterRight,
            GameState::ThrowInForwardRight,
        ],
        [
            GameState::ThrowInForwardLeft,
            GameState::ThrowInCenterLeft,
            GameState::ThrowInBackLeft,
        ],
    ],
];

/// Why the ball out of play cannot be restarted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum OutOfPlayError {
    /// The goal cannot be counted.
    #[error(transparent)]
    Goal(#[from] GoalError),
    /// The players cannot be stopped.
    #[error(transparent)]
    Stop(#[from] StopError),
    /// The team that last played, or a team's statistics, points nowhere (upstream reads
    /// through it).
    #[error("the team that last played or a team's statistics point nowhere")]
    NoTeam,
}

/// The match info of `team`.
fn info(state: &MatchState, team: TeamSide) -> &TeamInfo {
    match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    }
}

/// The restart set (upstream `writeRestartGlobalsAndStopPlayers`): play stopped, its place, its
/// taker's facing and turns, `team` to take it, the stoppage counted from 0, the players and
/// the camera stopped.
fn restart(
    state: &mut MatchState,
    style: &dyn GameStyle,
    team: Pointer<TeamSide>,
    at: Restart,
) -> Result<(), StopError> {
    let flow = &mut state.flow;
    flow.game_state_pl = PlayState::Stopped.word();
    flow.foul_xcoordinate = at.x;
    flow.foul_ycoordinate = at.y;
    flow.stoppage_timer_total = 0;
    flow.stoppage_timer_active = 0;
    state.camera.camera_direction = at.direction;
    state.ball.player_turn_flags = at.turns;
    state.ball.last_team_played_before_break = team;
    stop_all_players(state, style)?;
    state.camera.camera_xvelocity = 0;
    state.camera.camera_yvelocity = 0;
    Ok(())
}

/// A goal into `team`'s attacked goal, counted for the game's team `scoring` (upstream
/// `handleGoalScored`): its scorer the last player who played (the goalkeeper who last had it
/// when it was a goalkeeper), the goal counted, the goal camera, the scoring team noted, the
/// crowd's celebration drawn by the score, the other team's kick-off.
fn goal(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
    team: TeamSide,
    scoring: i16,
) -> Result<(), OutOfPlayError> {
    let ball = &state.ball;
    let last = ball.last_player_played;
    let scorer = match last {
        Pointer::To(SpriteId::Goalie1 | SpriteId::Goalie2)
            if ball.last_keeper_played != Pointer::Null =>
        {
            ball.last_keeper_played
        }
        Pointer::Null | Pointer::Sentinel | Pointer::To(_) => last,
    };
    let flow = &mut state.flow;
    flow.stats_team1_goals_copy2 = flow.stats_team1_goals;
    flow.stats_team2_goals_copy2 = flow.stats_team2_goals;
    goal_scored(state, rules, scoring, scorer)?;
    state.camera.goal_camera_mode = GOAL_CAMERA;
    state.ball.team_scored_data_ptr = Pointer::To(team);
    state.ball.team_scored_game_ptr = info(state, team).in_game_team;
    let opponents = info(state, team).opponents_team;
    let kick_off = if opponents == Pointer::To(TeamSide::Top) {
        TOP_KICK_OFF
    } else {
        BOTTOM_KICK_OFF
    };
    let Pointer::To(scorer) = scorer else {
        return Err(GoalError::NoScorer.into());
    };
    let own = state.sprites[scorer].team_number != scoring;
    let shoot_out = state.flow.penalties_state == SHOOT_OUT_STATE;
    let event = if own {
        DosEvent::OwnGoal
    } else {
        DosEvent::Goal
    };
    dos_event(state, event, shoot_out);
    dos_event(state, DosEvent::GoalCrowd, false);
    dos_score_event(state, DosEvent::Score);
    play_goal_replay_bottom_sample(state, rules);
    state.flow.play_referee_whistle = 0;
    let half = (rand(state, rules) >> 1).cast_signed();
    let mut celebration = half.wrapping_add(CELEBRATION_BASE);
    if state.penalties.playing_penalties == 0 {
        let flow = &state.flow;
        let lead = |one: u16, two: u16| one.cast_signed().wrapping_sub(two.cast_signed());
        let after = lead(flow.stats_team1_goals, flow.stats_team2_goals);
        let before = lead(flow.stats_team1_goals_copy2, flow.stats_team2_goals_copy2);
        celebration = if after == 0 {
            LEVELLED
        } else if before == 0 {
            LEAD_TAKEN
        } else if (before == ONE_GOAL || before == -ONE_GOAL)
            && (after == TWO_GOALS || after == -TWO_GOALS)
        {
            LEVELLED
        } else {
            OTHER_GOAL
        };
        celebration = celebration.wrapping_add(rand(state, rules).cast_signed());
    }
    state.crowd.goal_counter = celebration.cast_unsigned();
    state.animation.patterns_goal_counter = 1;
    state.flow.game_state = u16::from(u8::from(GameState::PlayersToInitialPositions));
    state.flow.break_camera_mode = NO_BREAK_CAMERA;
    let middle = (MIDDLE_X.cast_unsigned(), MIDDLE_Y.cast_unsigned());
    restart(
        state,
        style,
        opponents,
        Restart::at(middle.0, middle.1, kick_off),
    )?;
    Ok(())
}

/// The kick-off whistle when it is still to blow.
fn whistle(state: &mut MatchState) {
    if state.flow.play_referee_whistle != 0 {
        play_referee_whistle_sample(state);
    }
}

/// A corner won by `team`: its statistics' corners counted.
fn corner_won(state: &mut MatchState, team: TeamSide) -> Result<(), OutOfPlayError> {
    let stats = match info(state, team).team_stats {
        Pointer::To(TeamSide::Top) => &mut state.teams.team1_stats_data,
        Pointer::To(TeamSide::Bottom) => &mut state.teams.team2_stats_data,
        Pointer::Null | Pointer::Sentinel => return Err(OutOfPlayError::NoTeam),
    };
    stats[CORNERS_WON] = stats[CORNERS_WON].wrapping_add(1);
    dos_event(state, DosEvent::Corner, false);
    Ok(())
}

/// The ball past an end line (`upper`'s or the lower's) at `x`: a corner for the attacking team
/// when the defending team last played it, else the defending team's goal kick (a computer
/// keeper's without turns left or right).
fn over_the_line(
    state: &mut MatchState,
    style: &dyn GameStyle,
    upper: bool,
    x: i16,
) -> Result<(), OutOfPlayError> {
    let (defending, attacking) = if upper {
        (TeamSide::Top, TeamSide::Bottom)
    } else {
        (TeamSide::Bottom, TeamSide::Top)
    };
    let flag = usize::from(!upper) * 2 + usize::from(x >= MIDDLE_X);
    let (team, (at, game_state)) = if state.ball.last_team_played == Pointer::To(defending) {
        corner_won(state, attacking)?;
        (attacking, CORNERS[flag])
    } else {
        state.flow.goal_out = 1;
        let (mut at, game_state) = GOAL_KICKS[flag];
        if info(state, defending).player_number == 0 {
            at.turns &= COMPUTER_KICK_TURNS;
        }
        (defending, (at, game_state))
    };
    state.flow.game_state = u16::from(u8::from(game_state));
    state.flow.break_camera_mode = NO_BREAK_CAMERA;
    restart(state, style, Pointer::To(team), at)?;
    Ok(())
}

/// The ball over a touchline at (`x`, `y`): the throw-in of the team that did not last play it,
/// at the touchline by the ball, its state by the touchline, the team and the ball's third.
fn over_the_touchline(
    state: &mut MatchState,
    style: &dyn GameStyle,
    (x, y): (i16, i16),
) -> Result<(), OutOfPlayError> {
    let Pointer::To(played) = state.ball.last_team_played else {
        return Err(OutOfPlayError::NoTeam);
    };
    let taker = info(state, played).opponents_team;
    let side = usize::from(x < MIDDLE_X);
    let (line, direction, turns) = TOUCHLINES[side];
    let third = if y < UPPER_THIRD {
        0
    } else if y < MIDDLE_THIRD {
        1
    } else {
        2
    };
    let top_takes = usize::from(taker == Pointer::To(TeamSide::Top));
    state.flow.game_state = u16::from(u8::from(THROW_INS[side][top_takes][third]));
    state.flow.break_camera_mode = NO_BREAK_CAMERA;
    dos_event(state, DosEvent::ThrowIn, false);
    let at = Restart::at(line, y.cast_unsigned(), (direction, turns));
    restart(state, style, taker, at)?;
    Ok(())
}

/// The ball out of play, each frame in play (upstream `CheckIfBallOutOfPlay`): in the goal
/// (low, between the posts), the goal of the team attacking it; else a near miss's sample; past
/// an end line a corner or a goal kick, past a touchline a throw-in; the kick-off whistle
/// unless a goal or a near miss stopped it.
///
/// # Errors
///
/// [`OutOfPlayError`] when the goal cannot be counted, the players cannot be stopped, or the
/// team that last played or a team's statistics point nowhere.
pub fn check_if_ball_out_of_play(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), OutOfPlayError> {
    state.flow.play_referee_whistle = 0;
    if state.flow.game_state_pl == PlayState::Stopped.word() {
        return Ok(());
    }
    state.flow.play_referee_whistle = 1;
    let ball = &state.sprites[SpriteId::Ball];
    let (x, y, z, speed) = (ball.x.whole(), ball.y.whole(), ball.z.whole(), ball.speed);
    if z <= GOAL_HEIGHT && GOAL_MOUTH.contains(&x.wrapping_sub(1)) {
        let (team, scoring) = if y <= MIDDLE_Y {
            let first = state.teams.bottom_team_data.team_number == FIRST_TEAM;
            (
                TeamSide::Bottom,
                if first { FIRST_TEAM } else { SECOND_TEAM },
            )
        } else {
            let second = state.teams.top_team_data.team_number == SECOND_TEAM;
            (TeamSide::Top, if second { SECOND_TEAM } else { FIRST_TEAM })
        };
        goal(state, style, rules, team, scoring)?;
        whistle(state);
        return Ok(());
    }
    if speed >= NEAR_MISS_SPEED
        && NEAR_MISS_X.contains(&x)
        && z.wrapping_add(NEAR_MISS_LIFT) <= NEAR_MISS_HEIGHT
    {
        play_goal_kick_off_sample(state, rules);
        state.flow.play_referee_whistle = 0;
    }
    if y < TOP_LINE {
        over_the_line(state, style, true, x)?;
    } else if y > BOTTOM_LINE {
        over_the_line(state, style, false, x)?;
    } else {
        over_the_touchline(state, style, (x, y))?;
    }
    whistle(state);
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_game_style::Amiga50Hz;
    use openswos_math::Fixed;

    use super::*;
    use crate::match_engine::portable::SpritesTableSlot;
    use crate::match_engine::sound::Cue;
    use crate::match_engine::sprites::TEAM_PLAYERS;

    /// A state in play, the teams' tables and opponents the game's, the ball at (`x`, `y`).
    fn in_play(x: i16, y: i16) -> MatchState {
        let mut state = MatchState::default();
        state.flow.game_state_pl = PlayState::InProgress.word();
        let teams = &mut state.teams;
        teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        teams.top_team_data.opponents_team = Pointer::To(TeamSide::Bottom);
        teams.bottom_team_data.opponents_team = Pointer::To(TeamSide::Top);
        teams.top_team_data.team_stats = Pointer::To(TeamSide::Top);
        teams.bottom_team_data.team_stats = Pointer::To(TeamSide::Bottom);
        teams.top_team_data.team_number = 1;
        teams.bottom_team_data.team_number = 2;
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.x = Fixed::from_parts(x, 0);
        ball.y = Fixed::from_parts(y, 0);
        ball.z = Fixed::from_parts(GOAL_HEIGHT + 1, 0);
        state
    }

    fn check(state: &mut MatchState) -> Result<(), OutOfPlayError> {
        check_if_ball_out_of_play(state, &Amiga50Hz, &MatchRules::default())
    }

    fn game_state(state: &MatchState) -> Option<GameState> {
        GameState::of_word(state.flow.game_state)
    }

    #[test]
    fn nothing_happens_while_play_is_stopped() {
        let mut state = in_play(0, 0);
        state.flow.game_state_pl = PlayState::Stopped.word();
        state.flow.play_referee_whistle = 1;
        assert_eq!(check(&mut state), Ok(()));
        assert_eq!(state.flow.play_referee_whistle, 0);
        assert_eq!(state.flow.foul_xcoordinate, 0);
    }

    #[test]
    fn a_goal_is_scored_and_the_other_team_kicks_off() {
        let mut state = in_play(MIDDLE_X, TOP_LINE - 1);
        state.sprites[SpriteId::Ball].z = Fixed::from_parts(GOAL_HEIGHT, 0);
        state.teams.bottom_team_data.team_number = 1;
        state.teams.top_team_data.team_number = 2;
        state.ball.last_player_played = Pointer::To(SpriteId::Team2Player9);
        let scorer = &mut state.sprites[SpriteId::Team2Player9];
        scorer.team_number = 1;
        scorer.player_ordinal = 9;
        let rules = MatchRules {
            fixed_random: Some(10),
            ..MatchRules::default()
        };
        assert_eq!(
            check_if_ball_out_of_play(&mut state, &Amiga50Hz, &rules),
            Ok(())
        );
        assert_eq!(state.result.team1_total_goals, 1, "the first team's");
        assert_eq!(
            game_state(&state),
            Some(GameState::PlayersToInitialPositions)
        );
        assert_eq!(
            state.ball.last_team_played_before_break,
            Pointer::To(TeamSide::Top)
        );
        assert_eq!(
            (state.camera.camera_direction, state.ball.player_turn_flags),
            TOP_KICK_OFF
        );
        assert_eq!(state.crowd.goal_counter, 310, "a lead taken and the draw");
        assert_eq!(
            state.ball.team_scored_data_ptr,
            Pointer::To(TeamSide::Bottom)
        );
        assert!(
            !state.cues.sent().contains(&Cue::Dos(DosEvent::Whistle, 0)),
            "no whistle after a goal"
        );
    }

    #[test]
    fn the_ball_over_the_line_off_the_defender_is_a_corner() {
        let mut state = in_play(MIDDLE_X - 1, TOP_LINE - 1);
        state.ball.last_team_played = Pointer::To(TeamSide::Top);
        assert_eq!(check(&mut state), Ok(()));
        assert_eq!(game_state(&state), Some(GameState::CornerLeft));
        assert_eq!(
            (state.flow.foul_xcoordinate, state.flow.foul_ycoordinate),
            (86, 134)
        );
        assert_eq!(state.teams.team2_stats_data[CORNERS_WON], 1);
        assert_eq!(
            state.ball.last_team_played_before_break,
            Pointer::To(TeamSide::Bottom)
        );
    }

    #[test]
    fn else_it_is_a_goal_kick_the_computer_s_keeper_kept_straight() {
        let mut state = in_play(MIDDLE_X, BOTTOM_LINE + 1);
        state.ball.last_team_played = Pointer::To(TeamSide::Top);
        assert_eq!(check(&mut state), Ok(()));
        assert_eq!(game_state(&state), Some(GameState::GoalOutRight));
        assert_eq!(state.flow.goal_out, 1);
        assert_eq!(state.ball.player_turn_flags, 0xC7 & COMPUTER_KICK_TURNS);
        assert_eq!(
            state.ball.last_team_played_before_break,
            Pointer::To(TeamSide::Bottom)
        );
    }

    #[test]
    fn over_a_touchline_the_other_team_throws_in() {
        let mut state = in_play(600, 400);
        state.ball.last_team_played = Pointer::To(TeamSide::Top);
        assert_eq!(check(&mut state), Ok(()));
        assert_eq!(game_state(&state), Some(GameState::ThrowInCenterLeft));
        assert_eq!(
            (state.flow.foul_xcoordinate, state.flow.foul_ycoordinate),
            (590, 400)
        );
        assert!(state.cues.sent().contains(&Cue::Dos(DosEvent::Whistle, 0)));
        let mut state = in_play(600, 400);
        assert_eq!(check(&mut state), Err(OutOfPlayError::NoTeam));
    }

    #[test]
    fn a_near_miss_silences_the_whistle() {
        let mut state = in_play(NEAR_MISS_X.start() + 1, TOP_LINE - 1);
        state.sprites[SpriteId::Ball].speed = NEAR_MISS_SPEED;
        state.sprites[SpriteId::Ball].z = Fixed::from_parts(0, 0);
        assert_eq!(check(&mut state), Ok(()));
        assert_eq!(game_state(&state), Some(GameState::GoalOutRight));
        assert!(!state.cues.sent().contains(&Cue::Dos(DosEvent::Whistle, 0)));
    }
}
