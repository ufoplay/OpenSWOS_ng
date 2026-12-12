//! The game's timers each frame (upstream src/game_timers.c `UpdateGameTimersAndCameraBreakMode`
//! and its helpers): a shoot-out's kicks timed; in play the play's frames counted; out of play
//! the stoppage's, a world's dead-ball ticks, the computer's kick-off after its wait; a break's
//! result dismissed by fire (half time's, full time's, the start's); the break's event timer;
//! then a stopped game's next state, or the break's camera: the ball still, the goal's replay
//! and highlight, the ball placed, the card shown, the players at their places, the ball given
//! to the restart's team and the whistle. What upstream writes outside the match state there
//! (`_timeVar`, `_gameNotInProgressCounterWriteOnly`, `_initialKickWriteOnlyTicks`,
//! `_stoppageAuxFlag`, `_deadCameraBreakVar01` to `04`) nothing reads; a mod's quick restarts
//! (`ModMatch_QuickRestarts`, `ModMatch_ShortStops`) are a mod's; `_injuriesForever` is 0.

use openswos_game_style::GameStyle;
use thiserror::Error;

use super::super::animated_patterns::reset_animated_patterns_for_both_teams;
use super::super::game_types::{GameState, PlayState, PlayerState};
use super::super::goalkeeper::{KeeperError, check_if_goalkeeper_claimed_the_ball};
use super::super::ids::AnimTable;
use super::super::input::{Controls, Player, player_status};
use super::super::match_setup::set_ball_position;
use super::super::match_setup::{
    ShootOutError, TransitionError, first_half_just_ended, game_over, go_to_halftime, next_penalty,
    players_leaving_pitch, prepare_for_initial_kick, set_camera_moving_to_shower_state,
};
use super::super::player_anim::{AnimError, set_player_animation_table};
use super::super::portable::{Pointer, TeamSide};
use super::super::records::TeamInfo;
use super::super::rules::MatchRules;
use super::super::sound::play_referee_whistle_sample;
use super::super::sprites::{SpriteId, TEAM_PLAYERS};
use super::super::state::MatchState;
use super::super::stoppage::dead_ball;

/// The break's camera modes, in their order (upstream's `case` labels; 4 waits for the bench's
/// menu between 2 and 3).
const WAIT_FOR_BALL: u16 = 0;

/// See [`WAIT_FOR_BALL`].
const PLACE_BALL: u16 = 1;

/// See [`WAIT_FOR_BALL`].
const WAIT_FOR_CARD: u16 = 2;

/// See [`WAIT_FOR_BALL`].
const WAIT_FOR_PLAYERS: u16 = 3;

/// See [`WAIT_FOR_BALL`].
const WAIT_FOR_BENCH: u16 = 4;

/// See [`WAIT_FOR_BALL`].
const CLEAR_BOOKING: u16 = 5;

/// See [`WAIT_FOR_BALL`].
const CLEAR_TIMER: u16 = 6;

/// See [`WAIT_FOR_BALL`].
const GIVE_BALL: u16 = 7;

/// See [`WAIT_FOR_BALL`].
const WHISTLE: u16 = 8;

/// The break's event timer after a goal: the goal camera's wait.
const GOAL_CAMERA_WAIT: u16 = 75;

/// A player's destination reached once (`destReachedState`), and settled.
const REACHED_ONCE: i16 = 1;

/// See [`REACHED_ONCE`].
const SETTLED: i16 = 3;

/// The result's timer's start as the ball is given to the restart's team.
const RESULT_SHOWN: u16 = 31_000;

/// The players the break waits for: both teams' (`_teamSpritesTable`'s first 22 slots).
const BOTH_TEAMS: u16 = 2 * TEAM_PLAYERS;

/// Why a frame's timers cannot be run.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TimersError {
    /// The restart's team or a team's table is no team's (upstream reads through it).
    #[error("the restart's team or a team's table is no team's")]
    NoTeam,
    /// The controlled player is the -1 sentinel (upstream reads through it).
    #[error("the controlled player is the -1 sentinel")]
    SentinelPlayer,
    /// The break's camera is in no mode (upstream panics, reason 0x0B).
    #[error("break camera mode {0} (upstream panic 0x0B)")]
    BreakCameraMode(u16),
    /// A transition cannot be made.
    #[error(transparent)]
    Transition(#[from] TransitionError),
    /// The shoot-out's next kick cannot be taken.
    #[error(transparent)]
    ShootOut(#[from] ShootOutError),
    /// A goalkeeper cannot be played.
    #[error(transparent)]
    Keeper(#[from] KeeperError),
    /// An animation cannot be set.
    #[error(transparent)]
    Anim(#[from] AnimError),
}

/// The match info of `team`, to change.
fn info_mut(state: &mut MatchState, team: TeamSide) -> &mut TeamInfo {
    match team {
        TeamSide::Top => &mut state.teams.top_team_data,
        TeamSide::Bottom => &mut state.teams.bottom_team_data,
    }
}

/// The restart's team (`_lastTeamPlayedBeforeBreak`).
fn restart_team(state: &MatchState) -> Result<TeamSide, TimersError> {
    match state.ball.last_team_played_before_break {
        Pointer::To(team) => Ok(team),
        Pointer::Null | Pointer::Sentinel => Err(TimersError::NoTeam),
    }
}

/// The game's state, none for a code of no state.
fn game_state(state: &MatchState) -> Option<GameState> {
    GameState::of_word(state.flow.game_state)
}

/// The word of `play`.
fn play_word(play: PlayState) -> u16 {
    play.word()
}

/// Whether the game's state is `wanted`.
fn is(state: &MatchState, wanted: GameState) -> bool {
    game_state(state) == Some(wanted)
}

/// The result's and the statistics' timers negated (upstream `negateTimers`).
fn negate_timers(state: &mut MatchState) {
    let flow = &mut state.flow;
    flow.result_timer = flow.result_timer.wrapping_neg();
    flow.stats_timer = flow.stats_timer.wrapping_neg();
}

/// The frame's timers and the break's camera (upstream `UpdateGameTimersAndCameraBreakMode`),
/// the players' controls `inputs` read where a break's result waits for fire.
///
/// # Errors
///
/// [`TimersError`] when the state reaches what upstream reads through (the restart's team, a
/// team's table, the controlled player) or a break camera mode of none, and the transitions'
/// errors.
pub fn update_game_timers_and_camera_break_mode(
    state: &mut MatchState,
    (style, rules): (&dyn GameStyle, &MatchRules),
    inputs: [Controls; 2],
) -> Result<(), TimersError> {
    if state.penalties.playing_penalties != 0 && !is(state, GameState::Penalties) {
        let p = &mut state.penalties;
        p.penalties_timer = p.penalties_timer.wrapping_add(1);
        if i32::from(p.penalties_timer) == i32::from(style.timers().penalty_timer) {
            next_penalty(state, style, rules)?;
        }
    }
    let play = state.flow.game_state_pl;
    let ticks = state.clock.last_frame_ticks;
    if play == play_word(PlayState::InProgress) {
        state.clock.in_game_counter = state.clock.in_game_counter.wrapping_add(ticks);
        return Ok(());
    }
    state.flow.stoppage_timer_total = state.flow.stoppage_timer_total.wrapping_add(ticks);
    dead_ball(state, ticks);
    if play == play_word(PlayState::WaitingOnPlayer) {
        let flow = &mut state.flow;
        flow.stoppage_timer_active = flow.stoppage_timer_active.wrapping_add(ticks);
        let team = restart_team(state)?;
        let waited = i32::from(state.flow.stoppage_timer_active)
            >= i32::from(style.timers().kickoff_stoppage);
        if info_mut(state, team).player_number == 0 && waited {
            prepare_for_initial_kick(state, style)?;
        }
        return Ok(());
    }
    if fire_pressed_for_result(state, inputs) && result_dismissed(state, style, rules)? {
        return Ok(());
    }
    let flow = &mut state.flow;
    if flow.stoppage_event_timer != 0 {
        flow.stoppage_event_timer = flow.stoppage_event_timer.wrapping_sub(ticks);
        if flow.stoppage_event_timer.cast_signed() > 0 {
            return Ok(());
        }
        flow.stoppage_event_timer = 0;
    }
    if play == play_word(PlayState::Stopped) {
        return stopped(state, style, rules);
    }
    break_camera(state, style, rules)
}

/// Whether fire dismisses a break's result (upstream `checkFirePressedForEndGame`): in the
/// game's breaks from its start to its end, a team's fire, or a coach's stick's, or at full
/// time either stick's. Faithful to the original: each stick is read as it is asked, again at
/// full time.
fn fire_pressed_for_result(state: &mut MatchState, inputs: [Controls; 2]) -> bool {
    let code = state.flow.game_state;
    let breaks =
        u16::from(u8::from(GameState::StartingGame))..=u16::from(u8::from(GameState::GameEnded));
    if !breaks.contains(&code) {
        return false;
    }
    let teams = &state.teams;
    if teams.top_team_data.fire_pressed != 0 || teams.bottom_team_data.fire_pressed != 0 {
        return true;
    }
    let coaches = [
        teams.top_team_data.player_coach_number,
        teams.bottom_team_data.player_coach_number,
    ];
    for (player, number, input) in [(Player::One, 1, inputs[0]), (Player::Two, 2, inputs[1])] {
        if coaches.contains(&number) && stick_fired(state, player, input) {
            return true;
        }
    }
    is(state, GameState::ResultAfterTheGame)
        && (stick_fired(state, Player::One, inputs[0])
            || stick_fired(state, Player::Two, inputs[1]))
}

/// Whether `player`'s stick, read from `input`, fires.
fn stick_fired(state: &mut MatchState, player: Player, input: Controls) -> bool {
    player_status(state, player, input);
    let fire = match player {
        Player::One => state.controls.pl1_fire,
        Player::Two => state.controls.pl2_fire,
    };
    fire != 0
}

/// A break's result dismissed (upstream `handleEndGameTransmission`): half time's to the
/// showers and the second half's kick-off, full time's ends the game, the start's and the
/// showers' to the kick-off; whether the state was one of those.
fn result_dismissed(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<bool, TimersError> {
    if is(state, GameState::ResultOnHalftime) {
        negate_timers(state);
        set_camera_moving_to_shower_state(state, style, rules)?;
        prepare_for_initial_kick(state, style)?;
    } else if is(state, GameState::ResultAfterTheGame) {
        negate_timers(state);
        state.clock.play_game = 0;
    } else if is(state, GameState::StartingGame) {
        state.animation.show_fans_counter = 0;
        prepare_for_initial_kick(state, style)?;
    } else if is(state, GameState::CameraGoingToShowers) {
        prepare_for_initial_kick(state, style)?;
    } else {
        return Ok(false);
    }
    state.flow.stoppage_event_timer = 0;
    Ok(true)
}

/// A stopped game's next state once its event timer runs out (upstream `handleStoppedState`):
/// the breaks' transitions, else play stopped for the restart of the game's state, the break's
/// camera from its start.
fn stopped(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), TimersError> {
    match game_state(state) {
        Some(GameState::ResultOnHalftime) => {
            negate_timers(state);
            set_camera_moving_to_shower_state(state, style, rules)?;
        }
        Some(GameState::ResultAfterTheGame) => {
            negate_timers(state);
            state.clock.play_game = 0;
        }
        Some(
            GameState::StartingGame
            | GameState::CameraGoingToShowers
            | GameState::FirstExtraStarting
            | GameState::FirstExtraEnded,
        ) => prepare_for_initial_kick(state, style)?,
        Some(GameState::FirstHalfEnded) => first_half_just_ended(state, style)?,
        Some(GameState::GoingToHalftime) => {
            negate_timers(state);
            go_to_halftime(state, style)?;
        }
        Some(GameState::GameEnded) => players_leaving_pitch(state, style)?,
        Some(GameState::PlayersGoingToShower) => game_over(state, style, rules)?,
        Some(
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
            | GameState::Penalties,
        )
        | None => {
            state.flow.game_state_pl = state.flow.game_state;
            state.flow.break_camera_mode = WAIT_FOR_BALL;
        }
    }
    Ok(())
}

/// The break's camera, a mode a frame (upstream `handleBreakCameraMode`), none while the
/// bench's menu is up or a player comes on.
fn break_camera(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), TimersError> {
    if state.bench.in_substitutes_menu != 0 || state.flow.wait_for_player_to_go_in_timer != 0 {
        return Ok(());
    }
    let keeper_holds = is(state, GameState::KeeperHoldsBall);
    match state.flow.break_camera_mode {
        WAIT_FOR_BALL => {
            let ball = &state.sprites[SpriteId::Ball];
            if ball.delta_x.raw() != 0 || ball.delta_y.raw() != 0 {
                return Ok(());
            }
            state.flow.break_camera_mode = PLACE_BALL;
            if keeper_holds {
                return Ok(());
            }
            state.flow.stoppage_event_timer = style.timers().stoppage_event_reload.cast_unsigned();
            if state.camera.goal_camera_mode != 0 {
                state.flow.stoppage_event_timer = GOAL_CAMERA_WAIT;
            }
        }
        PLACE_BALL => place_ball(state, rules, keeper_holds),
        WAIT_FOR_CARD => wait_for_card(state, keeper_holds)?,
        WAIT_FOR_BENCH => {
            if state.bench.in_substitutes_menu == 0 {
                state.flow.break_camera_mode = WAIT_FOR_PLAYERS;
            }
        }
        WAIT_FOR_PLAYERS => wait_for_players(state, rules),
        CLEAR_BOOKING => {
            state.referee.which_card = 0;
            state.referee.booked_player = Pointer::Null;
            state.flow.break_camera_mode = CLEAR_TIMER;
        }
        CLEAR_TIMER => {
            state.flow.ball_out_of_game_timer = 0;
            state.flow.break_camera_mode = GIVE_BALL;
        }
        GIVE_BALL => give_ball(state, style, keeper_holds)?,
        WHISTLE => {
            if !keeper_holds {
                play_referee_whistle_sample(state);
            }
            state.camera.goal_camera_mode = 0;
            waiting_on_player(state);
        }
        mode => return Err(TimersError::BreakCameraMode(mode)),
    }
    Ok(())
}

/// Play waiting on the restart's taker, counted from 0, the break's state the game's.
fn waiting_on_player(state: &mut MatchState) {
    state.flow.game_state_pl = play_word(PlayState::WaitingOnPlayer);
    state.clock.in_game_counter = 0;
    state.flow.break_state = state.flow.game_state;
}

/// The goal's highlight saved and its replay started (the settings', not online), not in a
/// shoot-out or the bench's menu; the scorer forgotten; the ball to the foul's place but while
/// the goalkeeper holds it (in a shoot-out only at its own state).
fn place_ball(state: &mut MatchState, rules: &MatchRules, keeper_holds: bool) {
    let shoot_out = state.penalties.playing_penalties != 0;
    if !shoot_out && state.bench.in_substitutes_menu == 0 && state.camera.goal_camera_mode != 0 {
        if rules.auto_save_highlights {
            state.replay.save_highlight_scene = 1;
        }
        if rules.auto_replays && !rules.online {
            state.replay.user_requested_replay = 0;
            state.replay.instant_replay_flag = 1;
        }
    }
    state.ball.current_scorer = Pointer::Null;
    if shoot_out && !is(state, GameState::Penalties) {
        return;
    }
    if !keeper_holds {
        let flow = &state.flow;
        let (x, y) = (
            flow.foul_xcoordinate.cast_signed(),
            flow.foul_ycoordinate.cast_signed(),
        );
        set_ball_position(state, x, y);
    }
    state.flow.break_camera_mode = WAIT_FOR_CARD;
}

/// Once the card is shown and the camera still: the goal over; the goalkeeper's restart in
/// play waiting on him; each team's players (not while its controls are reset) to reach their
/// places again, the goalkeepers settled while one holds the ball.
fn wait_for_card(state: &mut MatchState, keeper_holds: bool) -> Result<(), TimersError> {
    if state.referee.which_card != 0 || state.camera.camera_coordinates_valid == 0 {
        return Ok(());
    }
    state.flow.goal_scored = 0;
    if keeper_holds {
        waiting_on_player(state);
    }
    for team in [TeamSide::Top, TeamSide::Bottom] {
        let held = info_mut(state, team);
        if held.reset_controls != 0 {
            continue;
        }
        let players = match held.sprites_table {
            Pointer::To(slot) => slot.players().ok_or(TimersError::NoTeam)?,
            Pointer::Null | Pointer::Sentinel => return Err(TimersError::NoTeam),
        };
        for player in players {
            state.sprites[player].dest_reached_state = REACHED_ONCE;
        }
    }
    if keeper_holds {
        state.sprites[SpriteId::Goalie1].dest_reached_state = SETTLED;
        state.sprites[SpriteId::Goalie2].dest_reached_state = SETTLED;
    }
    state.flow.break_camera_mode = WAIT_FOR_BENCH;
    Ok(())
}

/// Once the referee waits and every player on screen (all of them before the kick-off and at a
/// penalty) has settled at his place: the slow walk over, a goal's fans calm again.
fn wait_for_players(state: &mut MatchState, rules: &MatchRules) {
    if state.referee.ref_state != 0 {
        return;
    }
    let all = matches!(
        game_state(state),
        Some(GameState::PlayersToInitialPositions | GameState::Penalty | GameState::Penalties)
    );
    let settled = (0..BOTH_TEAMS).filter_map(SpriteId::at_slot).all(|player| {
        let sprite = &state.sprites[player];
        (!all && sprite.on_screen == 0) || sprite.dest_reached_state == SETTLED
    });
    if !settled {
        return;
    }
    state.flow.run_slower = 0;
    if state.camera.goal_camera_mode != 0 {
        reset_animated_patterns_for_both_teams(state, rules);
    }
    state.flow.break_camera_mode = CLEAR_BOOKING;
}

/// The ball given to the restart's team: in play for it; once its wait runs out, the goalkeeper's
/// claim checked; else its controlled player to his restart's pose, the ball out of play for it,
/// the whistle next, the result shown but for the goalkeeper's restart or the bench's menu.
fn give_ball(
    state: &mut MatchState,
    style: &dyn GameStyle,
    keeper_holds: bool,
) -> Result<(), TimersError> {
    let team = restart_team(state)?;
    info_mut(state, team).ball_in_play = 1;
    let flow = &mut state.flow;
    flow.ball_out_of_game_timer = flow.ball_out_of_game_timer.wrapping_add(1);
    if i32::from(flow.ball_out_of_game_timer) >= i32::from(style.timers().ball_out_of_game_timer) {
        check_if_goalkeeper_claimed_the_ball(state, style)?;
        return Ok(());
    }
    let controlled = match info_mut(state, team).controlled_player {
        Pointer::Null => return Ok(()),
        Pointer::Sentinel => return Err(TimersError::SentinelPlayer),
        Pointer::To(player) => player,
    };
    let table = if state.sprites[controlled].player_state == u8::from(PlayerState::ThrowIn) {
        AnimTable::AboutToThrowIn
    } else {
        AnimTable::PlayerNormalStanding
    };
    set_player_animation_table(state, table, controlled)?;
    info_mut(state, team).ball_out_of_play = 1;
    state.flow.break_camera_mode = WHISTLE;
    if !keeper_holds && state.bench.in_substitutes_menu == 0 {
        state.flow.result_timer = RESULT_SHOWN;
    }
    Ok(())
}
