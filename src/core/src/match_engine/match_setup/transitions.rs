//! The match's transitions (upstream src/match_setup.c): the players brought onto the pitch, the
//! match started, each half's and extra time's end and start, half time, the game's end, the
//! kick-off's set-up, the penalty shoot-out's start and its next kick (src/goalkeeper.c's
//! `NextPenalty`). What upstream writes outside the match state there (`_halfNumber`,
//! `_timeVar`, `_cameraMoveToShowerLatch`, `_gameNotInProgressCounterWriteOnly`) nothing reads;
//! the mods' hooks (`ModMatch_*`) do nothing in the original's match.

use openswos_game_style::{GameStyle, Release};
use thiserror::Error;

use super::super::camera::set_camera_coordinates;
use super::super::fade::{FadeError, fade_out_to_black};
use super::super::game_init::init_teams_data;
use super::super::game_types::{GameState, PlayState, PlayerState};
use super::super::ids::AnimTable;
use super::super::player_anim::{AnimError, set_player_animation_table};
use super::super::portable::{Pointer, SpritesTableSlot, TeamSide};
use super::super::random::rand;
use super::super::referee::RefereeError;
use super::super::rules::MatchRules;
use super::super::sound::{DosEvent, dos_score_event, play_penalty_sample};
use super::super::sprites::{SpriteId, TEAM_PLAYERS};
use super::super::state::MatchState;
use super::{
    StopError, remove_referee, reset_both_teams_passing_kicking, set_ball_position,
    stop_all_players,
};

/// Where the ball waits off the pitch at a break: x (past the pitch's right).
const OFF_PITCH_X: i16 = 1672;

/// The pitch's middle's y, where the ball waits at a break and is kicked off.
pub(crate) const MIDDLE_Y: i16 = 449;

/// The pitch's middle's x: the kick-off's spot.
pub(crate) const MIDDLE_X: i16 = 336;

/// The players' starting places, relative to [`STARTING_ORIGIN`]: the team playing up's 11, then
/// the other's (upstream `kTeamsStartingCoordinates`).
const STARTING_PLACES: [(i16, i16); 22] = [
    (0x012C, 0x0045),
    (0x0118, 0x002E),
    (0x0104, 0x0022),
    (0x00F0, 0x0018),
    (0x00DC, 0x0010),
    (0x00C8, 0x0009),
    (0x00B4, 0x0003),
    (0x00A0, -2),
    (0x008C, -8),
    (0x0078, -9),
    (0x0064, -11),
    (0x012C, -65),
    (0x0118, -42),
    (0x0104, -30),
    (0x00F0, -20),
    (0x00DC, -12),
    (0x00C8, -5),
    (0x00B4, 1),
    (0x00A0, 6),
    (0x008C, 12),
    (0x0078, 13),
    (0x0064, 15),
];

/// The origin of [`STARTING_PLACES`]: beside the pitch, at its middle.
const STARTING_ORIGIN: (i16, i16) = (591, MIDDLE_Y);

/// The draw's bits added to a player's starting x.
const STARTING_JITTER: u16 = 7;

/// A sprite's frame and image before its first (`-1`).
const NO_FRAME: i16 = -1;

/// No break camera mode, no camera direction (`0xFFFF`).
const NONE: u16 = 0xFFFF;

/// The stoppage's event timer at the match's start.
const START_EVENT_TIMER: u16 = 100;

/// The stoppage's event timer at a half's end.
const HALF_END_EVENT_TIMER: u16 = 100;

/// The stoppage's event timer at the game's end.
const GAME_END_EVENT_TIMER: u16 = 150;

/// The sound queue's write index after the second half's whistle.
const SECOND_HALF_SFX_INDEX: u16 = 350;

/// The end of a half's write-only mark, when no goal is being celebrated.
const END_OF_HALF_MARK: u16 = 25;

/// The result's timer while a result is up.
const RESULT_UP: u16 = 30_000;

/// `_teamPlayingUp`'s and `_teamStarting`'s sum: one from it is the other team.
const TEAMS_SUM: u16 = 3;

/// The kick-off's facing for the top team (down) and its turns (right, down-right, down,
/// down-left, left).
pub(crate) const TOP_KICK_OFF: (u16, u8) = (4, 0x7C);

/// The kick-off's facing for the bottom team (up) and its turns (right, up-right, up, up-left,
/// left).
pub(crate) const BOTTOM_KICK_OFF: (u16, u8) = (0, 0xC7);

/// The foul's spot the kick-off is taken from: x.
const KICK_OFF_FOUL_X: u16 = 0x150;

/// See [`KICK_OFF_FOUL_X`]: y.
const KICK_OFF_FOUL_Y: u16 = 0x1C1;

/// Why a transition cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TransitionError {
    /// A team's sprites' table holds no 11 sprites (upstream reads through it).
    #[error(transparent)]
    Stop(#[from] StopError),
    /// The referee's animation cannot be set.
    #[error(transparent)]
    Referee(#[from] RefereeError),
    /// A player's animation cannot be set.
    #[error(transparent)]
    Anim(#[from] AnimError),
    /// The fade cannot be waited for.
    #[error(transparent)]
    Fade(#[from] FadeError),
}

/// The game's first team's 11 sprites, or its second's.
fn team_players(first: bool) -> Vec<SpriteId> {
    let slot = if first { 0 } else { TEAM_PLAYERS };
    SpritesTableSlot(slot)
        .players()
        .expect("both game teams' slots hold 11 sprites")
}

/// The players brought to their places beside the pitch (upstream
/// `InitPlayersBeforeEnteringPitch`): the referee removed; the team playing up's 11, then the
/// other's, each at his starting place with a drawn step right, still, standing, facing up, on
/// screen; at the match's start his cards, sending-off and injury cleared. Faithful to the
/// original: the second team is the game's first only when the second team plays up, so with
/// neither the game's second team is placed twice.
///
/// # Errors
///
/// [`TransitionError`] when the referee's or a player's animation cannot be set.
pub fn init_players_before_entering_pitch(
    state: &mut MatchState,
    rules: &MatchRules,
) -> Result<(), TransitionError> {
    remove_referee(state)?;
    let up = state.flow.team_playing_up;
    let starting = GameState::of_word(state.flow.game_state) == Some(GameState::StartingGame);
    let order = [team_players(up == 1), team_players(up == 2)].concat();
    for (&player, &(x, y)) in order.iter().zip(&STARTING_PLACES) {
        let jitter = (rand(state, rules) & STARTING_JITTER).cast_signed();
        let sprite = &mut state.sprites[player];
        let x = x.wrapping_add(STARTING_ORIGIN.0).wrapping_add(jitter);
        let y = y.wrapping_add(STARTING_ORIGIN.1);
        sprite.x = sprite.x.with_whole(x);
        sprite.y = sprite.y.with_whole(y);
        sprite.dest_x = x;
        sprite.dest_y = y;
        sprite.z = sprite.z.with_whole(0);
        sprite.speed = 0;
        sprite.player_state = u8::from(PlayerState::Normal);
        sprite.player_down_timer = 0;
        sprite.frame_index = NO_FRAME;
        sprite.cycle_frames_timer = 1;
        sprite.image_index = NO_FRAME;
        sprite.direction = 0;
        sprite.on_screen = 1;
        if starting {
            sprite.sent_away = 0;
            sprite.cards = 0;
            sprite.injury_level = 0;
        }
        set_player_animation_table(state, AnimTable::PlayerNormalStanding, player)?;
    }
    Ok(())
}

/// The break `game_state` begun: the ball shown, the stoppage's event timer `event_timer`, no
/// break camera, play stopped (`play`), no camera direction, the top team to restart, the
/// stoppage counted from 0.
fn begin_break(state: &mut MatchState, game_state: GameState, play: u16, event_timer: u16) {
    let flow = &mut state.flow;
    flow.hide_ball = 0;
    flow.stoppage_event_timer = event_timer;
    flow.game_state = u16::from(u8::from(game_state));
    flow.break_camera_mode = NONE;
    flow.game_state_pl = play;
    flow.stoppage_timer_total = 0;
    flow.stoppage_timer_active = 0;
    state.camera.camera_direction = NONE;
    state.ball.last_team_played_before_break = Pointer::To(TeamSide::Top);
}

/// The camera stopped.
fn clear_camera_velocity(state: &mut MatchState) {
    state.camera.camera_xvelocity = 0;
    state.camera.camera_yvelocity = 0;
}

/// The players stopped and the camera with them.
fn stop(state: &mut MatchState, style: &dyn GameStyle) -> Result<(), TransitionError> {
    stop_all_players(state, style)?;
    clear_camera_velocity(state);
    Ok(())
}

/// The other team of `_teamPlayingUp` or `_teamStarting` `team` (upstream `neg` then `add 3`).
const fn other(team: u16) -> u16 {
    TEAMS_SUM.wrapping_sub(team)
}

/// A team drawn for `_teamPlayingUp` or `_teamStarting`: 1 or 2.
fn drawn_team(state: &mut MatchState, rules: &MatchRules) -> u16 {
    (rand(state, rules) & 1) + 1
}

/// The team to restart after extra time's break: the top team when the team starting plays up.
fn restarting(state: &MatchState) -> TeamSide {
    if state.flow.team_starting == state.flow.team_playing_up {
        TeamSide::Top
    } else {
        TeamSide::Bottom
    }
}

/// The match started (upstream `StartingMatch`): the ball off the pitch, the teams' data
/// filled, the start's break, the players stopped and brought beside the pitch.
///
/// # Errors
///
/// [`TransitionError`] when a team's sprites cannot be read or an animation set.
pub fn starting_match(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), TransitionError> {
    set_ball_position(state, OFF_PITCH_X, MIDDLE_Y);
    state.flow.hide_ball = 0;
    init_teams_data(state, rules);
    begin_break(
        state,
        GameState::StartingGame,
        PlayState::Stopped.word(),
        START_EVENT_TIMER,
    );
    stop(state, style)?;
    init_players_before_entering_pitch(state, rules)
}

/// The second half's start (upstream `SetCameraMovingToShowerState`): the teams change ends
/// and kick-off, the ball off the pitch, the teams' data filled, the camera going to the
/// showers' break; the penalty's sample when the game is played, the players stopped and
/// brought beside the pitch.
///
/// # Errors
///
/// As [`starting_match`].
pub fn set_camera_moving_to_shower_state(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), TransitionError> {
    state.flow.team_playing_up = other(state.flow.team_playing_up);
    state.flow.team_starting = other(state.flow.team_starting);
    set_ball_position(state, OFF_PITCH_X, MIDDLE_Y);
    state.flow.hide_ball = 0;
    init_teams_data(state, rules);
    begin_break(
        state,
        GameState::CameraGoingToShowers,
        PlayState::Stopped.word(),
        style.timers().stoppage_shower_pan.cast_unsigned(),
    );
    stop(state, style)?;
    if state.clock.play_game != 0 {
        play_penalty_sample(state, rules);
        state.crowd.sfx_queue_write_idx = SECOND_HALF_SFX_INDEX;
    }
    init_players_before_entering_pitch(state, rules)
}

/// The whistle's mark at a half's or the game's end, when the game is played and no goal is
/// being celebrated.
fn mark_end_of_half(state: &mut MatchState) {
    if state.clock.play_game != 0 && state.crowd.goal_counter == 0 {
        state.flow.end_of_half_write_only = END_OF_HALF_MARK;
    }
}

/// The first half's end (upstream `EndFirstHalf`): its break, the teams' passing reset, the
/// camera stopped, the end's mark.
pub fn end_first_half(state: &mut MatchState) {
    begin_break(
        state,
        GameState::FirstHalfEnded,
        PlayState::Stopped.word(),
        HALF_END_EVENT_TIMER,
    );
    reset_both_teams_passing_kicking(state);
    clear_camera_velocity(state);
    mark_end_of_half(state);
}

/// The first half just ended (upstream `FirstHalfJustEnded`): going to half time's break, the
/// players and the camera stopped.
///
/// # Errors
///
/// [`TransitionError::Stop`] when a team's sprites cannot be read.
pub fn first_half_just_ended(
    state: &mut MatchState,
    style: &dyn GameStyle,
) -> Result<(), TransitionError> {
    begin_break(
        state,
        GameState::GoingToHalftime,
        PlayState::Stopped.word(),
        style.timers().stoppage_half_ended.cast_unsigned(),
    );
    stop(state, style)
}

/// The game's end (upstream `EndOfGame`): its break, the teams' passing reset, the camera
/// stopped, the end's mark.
pub fn end_of_game(state: &mut MatchState) {
    begin_break(
        state,
        GameState::GameEnded,
        PlayState::Stopped.word(),
        GAME_END_EVENT_TIMER,
    );
    reset_both_teams_passing_kicking(state);
    clear_camera_velocity(state);
    mark_end_of_half(state);
}

/// The pitch's width in pixels, the simulated view centred on it at the game's end
/// (`SIM_CAMERA_CENTRE_X`: half of `0x2A0` less the view's width).
const PITCH_WIDTH: i16 = 0x2A0;

/// The camera's y at the game's end: a match's, and a training game's (the DOS release's
/// always).
const GAME_OVER_CAMERA_Y: i16 = 16;

/// See [`GAME_OVER_CAMERA_Y`].
const TRAINING_CAMERA_Y: i16 = 80;

/// The game over (upstream `GameOver`): the screen faded out; the camera centred across, at the
/// top of the pitch (a training game's and the DOS release's lower), scrolled to; the ball off
/// the pitch; the result up while full time's break waits, play stopped; the players and the
/// camera stopped; the final score's DOS event. The buffers' swap is the view's.
///
/// # Errors
///
/// [`TransitionError`] when the fade-out is waited for ever, or a team's sprites' table holds no
/// 11 sprites.
pub fn game_over(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), TransitionError> {
    fade_out_to_black(state)?;
    let x = (PITCH_WIDTH.wrapping_sub(rules.view.width)) / 2;
    let y = if style.release() == Release::Dos || rules.training {
        TRAINING_CAMERA_Y
    } else {
        GAME_OVER_CAMERA_Y
    };
    set_camera_coordinates(state, x, y);
    // The camera's pan scrolls the pitch to it (`ReplayUpdateCameraAndSwapBuffers`'s
    // `ScrollToCurrent`), which leaves the camera's coordinates valid.
    state.camera.camera_coordinates_valid = 1;
    set_ball_position(state, OFF_PITCH_X, MIDDLE_Y);
    let flow = &mut state.flow;
    flow.result_timer = RESULT_UP;
    flow.stoppage_event_timer = style.timers().stoppage_game_over.cast_unsigned();
    flow.game_state = u16::from(u8::from(GameState::ResultAfterTheGame));
    flow.break_camera_mode = NONE;
    flow.game_state_pl = PlayState::Stopped.word();
    flow.stoppage_timer_total = 0;
    flow.stoppage_timer_active = 0;
    state.camera.camera_direction = NONE;
    state.ball.last_team_played_before_break = Pointer::To(TeamSide::Top);
    stop(state, style)?;
    dos_score_event(state, DosEvent::GameOver);
    Ok(())
}

/// The players leave the pitch (upstream `PlayersLeavingPitch`): going to the showers' break,
/// the players and the camera stopped.
///
/// # Errors
///
/// As [`first_half_just_ended`].
pub fn players_leaving_pitch(
    state: &mut MatchState,
    style: &dyn GameStyle,
) -> Result<(), TransitionError> {
    begin_break(
        state,
        GameState::PlayersGoingToShower,
        PlayState::Stopped.word(),
        style.timers().stoppage_half_ended.cast_unsigned(),
    );
    stop(state, style)
}

/// Half time (upstream `GoToHalftime`): the ball off the pitch, the result up, its break, the
/// players and the camera stopped. Faithful to the original: the ball is not shown again.
///
/// # Errors
///
/// As [`first_half_just_ended`].
pub fn go_to_halftime(
    state: &mut MatchState,
    style: &dyn GameStyle,
) -> Result<(), TransitionError> {
    set_ball_position(state, OFF_PITCH_X, MIDDLE_Y);
    state.flow.result_timer = RESULT_UP;
    let hidden = state.flow.hide_ball;
    begin_break(
        state,
        GameState::ResultOnHalftime,
        PlayState::Stopped.word(),
        style.timers().stoppage_halftime.cast_unsigned(),
    );
    state.flow.hide_ball = hidden;
    stop(state, style)
}

/// Extra time's start (upstream `StartFirstExtraTime`): the team playing up and the one
/// starting drawn, the teams' data filled, its break with the starting team to restart, the
/// players and the camera stopped.
///
/// # Errors
///
/// As [`first_half_just_ended`].
pub fn start_first_extra_time(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), TransitionError> {
    state.flow.team_playing_up = drawn_team(state, rules);
    state.flow.team_starting = drawn_team(state, rules);
    state.flow.hide_ball = 0;
    init_teams_data(state, rules);
    begin_extra_time_break(state, style, GameState::FirstExtraStarting);
    stop(state, style)
}

/// Extra time's first half's end (upstream `EndFirstExtraTime`): the teams change ends and
/// kick-off, the teams' data filled, its break with the starting team to restart, the players
/// and the camera stopped.
///
/// # Errors
///
/// As [`first_half_just_ended`].
pub fn end_first_extra_time(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), TransitionError> {
    state.flow.team_playing_up = other(state.flow.team_playing_up);
    state.flow.team_starting = other(state.flow.team_starting);
    state.flow.hide_ball = 0;
    init_teams_data(state, rules);
    begin_extra_time_break(state, style, GameState::FirstExtraEnded);
    stop(state, style)
}

/// Extra time's break `game_state`, the starting team to restart.
fn begin_extra_time_break(state: &mut MatchState, style: &dyn GameStyle, game_state: GameState) {
    begin_break(
        state,
        game_state,
        PlayState::Stopped.word(),
        style.timers().stoppage_shower_pan.cast_unsigned(),
    );
    state.ball.last_team_played_before_break = Pointer::To(restarting(state));
}

/// The kick-off set up (upstream `PrepareForInitialKick`): the ball on the centre spot, the
/// players to their places, the kick-off's team (the top one when the team starting plays up)
/// facing the other half with its turns.
///
/// # Errors
///
/// As [`first_half_just_ended`].
pub fn prepare_for_initial_kick(
    state: &mut MatchState,
    style: &dyn GameStyle,
) -> Result<(), TransitionError> {
    set_ball_position(state, MIDDLE_X, MIDDLE_Y);
    let (team, (direction, turns)) = if state.flow.team_starting == state.flow.team_playing_up {
        (TeamSide::Top, TOP_KICK_OFF)
    } else {
        (TeamSide::Bottom, BOTTOM_KICK_OFF)
    };
    let hidden = state.flow.hide_ball;
    let event = state.flow.stoppage_event_timer;
    begin_break(
        state,
        GameState::PlayersToInitialPositions,
        PlayState::Stopped.word(),
        event,
    );
    state.flow.hide_ball = hidden;
    state.flow.foul_xcoordinate = KICK_OFF_FOUL_X;
    state.flow.foul_ycoordinate = KICK_OFF_FOUL_Y;
    state.camera.camera_direction = direction;
    state.ball.player_turn_flags = turns;
    state.ball.last_team_played_before_break = Pointer::To(team);
    stop(state, style)
}

/// The kicks each team takes before a shoot-out goes to sudden death.
const SHOOT_OUT_KICKS: i16 = 5;

/// The kicks of both teams before sudden death.
const SHOOT_OUT_ROUNDS: i16 = 2 * SHOOT_OUT_KICKS;

/// A shoot-out's kick's facing (up) and its turns (up-left, up, up-right).
const SHOOT_OUT_KICK: (u16, u8) = (0, 0x83);

/// The penalty spot a shoot-out's kicks are taken from: x.
const SHOOT_OUT_SPOT_X: u16 = 336;

/// See [`SHOOT_OUT_SPOT_X`]: y (the upper spot).
const SHOOT_OUT_SPOT_Y: u16 = 187;

/// A shoot-out's takers' index before the first: past the last, the 11th player's.
const BEFORE_FIRST_TAKER: u16 = 11;

/// The taker's index after the 2nd player's: the 11th player's again (the goalkeeper, the 1st,
/// takes none).
const LAST_TAKER: i16 = 10;

/// No shoot-out's state yet (`0xFFFF`).
const NO_PENALTIES_STATE: u16 = 0xFFFF;

/// Why a shoot-out's next kick cannot be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ShootOutError {
    /// A transition cannot be made.
    #[error(transparent)]
    Transition(#[from] TransitionError),
    /// The taker's index reads past the sprites' table (upstream reads past it).
    #[error("the taker's index {0} is past the sprites' table")]
    TakerPastTable(i16),
}

/// Whether the shoot-out is over: after both teams' five kicks, at equal kicks and unequal
/// goals; before, when a team cannot catch up with its kicks left. Faithful to the original:
/// the catching up is compared unsigned.
fn shoot_out_over(state: &MatchState) -> bool {
    let p = &state.penalties;
    let (kicks1, kicks2) = (
        p.team1_penalty_attempts.cast_signed(),
        p.team2_penalty_attempts.cast_signed(),
    );
    let (goals1, goals2) = (p.team1_penalty_goals, p.team2_penalty_goals);
    if kicks1.wrapping_add(kicks2) >= SHOOT_OUT_ROUNDS {
        return kicks1 == kicks2 && goals1 != goals2;
    }
    let reach = |kicks: i16, goals: u16| {
        SHOOT_OUT_KICKS
            .wrapping_sub(kicks)
            .wrapping_add(goals.cast_signed())
            .cast_unsigned()
    };
    reach(kicks1, goals1) < goals2 || reach(kicks2, goals2) < goals1
}

/// A shoot-out's next kick (upstream `NextPenalty`): over, the scores restored and the game's
/// end (the Amiga's names the winner, the DOS release's goes straight to the players leaving);
/// else the teams change ends and kick, the teams' data filled, the kick's break at the upper
/// spot with the bottom team to kick, the players stopped, the bottom team's next taker (back
/// to the 11th after the 2nd) and his kick counted.
///
/// # Errors
///
/// [`ShootOutError`] when the players cannot be stopped or the taker's index is past the
/// sprites' table.
pub fn next_penalty(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), ShootOutError> {
    if shoot_out_over(state) {
        let p = &mut state.penalties;
        p.playing_penalties = 0;
        state.flow.stats_team1_goals = p.saved_team1_goals;
        state.flow.stats_team2_goals = p.saved_team2_goals;
        match style.release() {
            Release::Dos => players_leaving_pitch(state, style)?,
            Release::Amiga => {
                let p = &state.penalties;
                let winner =
                    if p.team1_penalty_goals.cast_signed() > p.team2_penalty_goals.cast_signed() {
                        TeamSide::Top
                    } else {
                        TeamSide::Bottom
                    };
                state.ball.winning_team_ptr = Pointer::To(winner);
                end_of_game(state);
            }
        }
        return Ok(());
    }
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.z = ball.z.with_whole(0);
    state.flow.team_playing_up = other(state.flow.team_playing_up);
    state.flow.team_starting = other(state.flow.team_starting);
    state.flow.hide_ball = 0;
    init_teams_data(state, rules);
    let event = state.flow.stoppage_event_timer;
    begin_break(
        state,
        GameState::Penalties,
        PlayState::Stopped.word(),
        event,
    );
    let (direction, turns) = SHOOT_OUT_KICK;
    state.camera.camera_direction = direction;
    state.ball.player_turn_flags = turns;
    state.flow.foul_xcoordinate = SHOOT_OUT_SPOT_X;
    state.flow.foul_ycoordinate = SHOOT_OUT_SPOT_Y;
    state.ball.last_team_played_before_break = Pointer::To(TeamSide::Bottom);
    stop(state, style)?;
    state.penalties.penalties_timer = 0;
    let kicking = &state.teams.bottom_team_data;
    let first_team = kicking.team_number == 1;
    let table = kicking.sprites_table;
    let p = &mut state.penalties;
    let (index, kicks) = if first_team {
        (
            &mut p.team1_penalty_shooter_index,
            &mut p.team1_penalty_attempts,
        )
    } else {
        (
            &mut p.team2_penalty_shooter_index,
            &mut p.team2_penalty_attempts,
        )
    };
    let mut taker = index.cast_signed().wrapping_sub(1);
    if taker == 0 {
        taker = LAST_TAKER;
    }
    *index = taker.cast_unsigned();
    *kicks = kicks.wrapping_add(1);
    let shooter = match table {
        Pointer::To(SpritesTableSlot(first)) => i32::from(first)
            .checked_add(i32::from(taker))
            .and_then(|slot| u16::try_from(slot).ok())
            .and_then(SpriteId::at_slot),
        Pointer::Null | Pointer::Sentinel => None,
    }
    .ok_or(ShootOutError::TakerPastTable(taker))?;
    state.penalties.penalty_shooter_sprite = Pointer::To(shooter);
    Ok(())
}

/// The penalty shoot-out begun (upstream `StartPenalties`): the score saved and cleared, the
/// team playing up and the one starting drawn, no taker or kick yet, the scorers hidden, both
/// teams' cards and sendings-off cleared; its first kick.
///
/// # Errors
///
/// As [`next_penalty`].
pub fn start_penalties(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), ShootOutError> {
    state.flow.penalties_state = NO_PENALTIES_STATE;
    let flow = &mut state.flow;
    let p = &mut state.penalties;
    p.saved_team1_goals = flow.stats_team1_goals;
    p.saved_team2_goals = flow.stats_team2_goals;
    flow.stats_team1_goals = 0;
    flow.stats_team2_goals = 0;
    p.team1_goals_digit1 = 0;
    p.team1_goals_digit2 = 0;
    p.team2_goals_digit1 = 0;
    p.team2_goals_digit2 = 0;
    p.team1_penalty_goals = 0;
    p.team2_penalty_goals = 0;
    state.flow.team_playing_up = drawn_team(state, rules);
    state.flow.team_starting = drawn_team(state, rules);
    let p = &mut state.penalties;
    p.team1_penalty_shooter_index = BEFORE_FIRST_TAKER;
    p.team2_penalty_shooter_index = BEFORE_FIRST_TAKER;
    p.team1_penalty_attempts = 0;
    p.team2_penalty_attempts = 0;
    p.playing_penalties = 1;
    p.dont_show_scorers = 1;
    for player in [team_players(true), team_players(false)].concat() {
        let sprite = &mut state.sprites[player];
        sprite.cards = 0;
        sprite.sent_away = 0;
    }
    next_penalty(state, style, rules)
}

#[cfg(test)]
mod tests {
    use openswos_game_style::{Amiga50Hz, Dos70Hz};

    use super::*;
    use crate::match_engine::sound::Cue;

    /// The fixed draw `draw`.
    fn drawn(draw: u8) -> MatchRules {
        MatchRules {
            fixed_random: Some(draw),
            ..MatchRules::default()
        }
    }

    /// A state with the teams' tables the game's, the first team playing up and starting.
    fn playing() -> MatchState {
        let mut state = MatchState::default();
        state.flow.team_playing_up = 1;
        state.flow.team_starting = 1;
        init_teams_data(&mut state, &MatchRules::default());
        for (first, number) in [(true, 1), (false, 2)] {
            for player in team_players(first) {
                state.sprites[player].team_number = number;
            }
        }
        state
    }

    #[test]
    fn the_match_starts_with_the_players_beside_the_pitch() {
        let mut state = playing();
        state.sprites[SpriteId::Goalie1].cards = 2;
        assert_eq!(starting_match(&mut state, &Amiga50Hz, &drawn(3)), Ok(()));
        assert_eq!(
            state.flow.game_state,
            u16::from(u8::from(GameState::StartingGame))
        );
        assert_eq!(state.flow.stoppage_event_timer, START_EVENT_TIMER);
        assert_eq!(
            state.ball.last_team_played_before_break,
            Pointer::To(TeamSide::Top)
        );
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!((ball.x.whole(), ball.y.whole()), (OFF_PITCH_X, MIDDLE_Y));
        let first = &state.sprites[SpriteId::Goalie1];
        assert_eq!(
            (first.x.whole(), first.y.whole(), first.cards),
            (0x012C + 591 + 3, 0x0045 + MIDDLE_Y, 0)
        );
        let last = &state.sprites[SpriteId::Team2Player11];
        assert_eq!(
            (last.x.whole(), last.y.whole()),
            (0x0064 + 591 + 3, 15 + MIDDLE_Y)
        );
    }

    #[test]
    fn with_neither_playing_up_the_second_team_is_placed_twice() {
        let mut state = playing();
        state.flow.team_playing_up = 0;
        state.sprites[SpriteId::Goalie1].x = state.sprites[SpriteId::Goalie1].x.with_whole(5);
        assert_eq!(
            init_players_before_entering_pitch(&mut state, &drawn(0)),
            Ok(())
        );
        assert_eq!(state.sprites[SpriteId::Goalie1].x.whole(), 5, "not placed");
        let second = &state.sprites[SpriteId::Goalie2];
        assert_eq!(
            second.y.whole(),
            -65 + MIDDLE_Y,
            "the second team's places last"
        );
    }

    #[test]
    fn the_second_half_changes_ends_and_whistles() {
        let mut state = playing();
        state.flow.team_starting = 2;
        state.clock.play_game = 1;
        let rules = MatchRules::default();
        assert_eq!(
            set_camera_moving_to_shower_state(&mut state, &Amiga50Hz, &rules),
            Ok(())
        );
        assert_eq!(
            (state.flow.team_playing_up, state.flow.team_starting),
            (2, 1)
        );
        assert_eq!(
            state.teams.top_team_data.team_number, 2,
            "the second team up"
        );
        assert_eq!(state.crowd.sfx_queue_write_idx, SECOND_HALF_SFX_INDEX);
        assert!(matches!(state.cues.sent(), [.., Cue::Preset(_)]));
    }

    #[test]
    fn a_half_s_end_marks_the_whistle_unless_a_goal_is_celebrated() {
        let mut state = playing();
        state.clock.play_game = 1;
        end_first_half(&mut state);
        assert_eq!(state.flow.end_of_half_write_only, END_OF_HALF_MARK);
        let mut state = playing();
        state.clock.play_game = 1;
        state.crowd.goal_counter = 1;
        end_of_game(&mut state);
        assert_eq!(state.flow.end_of_half_write_only, 0);
        assert_eq!(state.flow.stoppage_event_timer, GAME_END_EVENT_TIMER);
    }

    #[test]
    fn half_time_keeps_the_ball_hidden() {
        let mut state = playing();
        state.flow.hide_ball = 1;
        assert_eq!(go_to_halftime(&mut state, &Dos70Hz), Ok(()));
        assert_eq!(
            (state.flow.hide_ball, state.flow.result_timer),
            (1, RESULT_UP)
        );
        assert_eq!(
            state.flow.stoppage_event_timer,
            Dos70Hz.timers().stoppage_halftime.cast_unsigned()
        );
        let mut state = playing();
        state.flow.hide_ball = 1;
        assert_eq!(first_half_just_ended(&mut state, &Amiga50Hz), Ok(()));
        assert_eq!(state.flow.hide_ball, 0);
    }

    #[test]
    fn extra_time_draws_its_ends() {
        let mut state = playing();
        assert_eq!(
            start_first_extra_time(&mut state, &Amiga50Hz, &drawn(1)),
            Ok(())
        );
        assert_eq!(
            (state.flow.team_playing_up, state.flow.team_starting),
            (2, 2)
        );
        assert_eq!(
            state.ball.last_team_played_before_break,
            Pointer::To(TeamSide::Top)
        );
        assert_eq!(
            end_first_extra_time(&mut state, &Amiga50Hz, &drawn(1)),
            Ok(())
        );
        assert_eq!(
            (state.flow.team_playing_up, state.flow.team_starting),
            (1, 1)
        );
    }

    #[test]
    fn the_kick_off_is_the_starting_team_s() {
        let mut state = playing();
        state.flow.team_starting = 2;
        state.flow.stoppage_event_timer = 7;
        assert_eq!(prepare_for_initial_kick(&mut state, &Amiga50Hz), Ok(()));
        assert_eq!(
            state.ball.last_team_played_before_break,
            Pointer::To(TeamSide::Bottom)
        );
        assert_eq!(
            (state.camera.camera_direction, state.ball.player_turn_flags),
            BOTTOM_KICK_OFF
        );
        assert_eq!(state.flow.stoppage_event_timer, 7, "kept");
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!((ball.x.whole(), ball.y.whole()), (MIDDLE_X, MIDDLE_Y));
    }

    #[test]
    fn a_shoot_out_ends_when_a_team_cannot_catch_up() {
        let mut state = playing();
        let p = &mut state.penalties;
        (p.team1_penalty_attempts, p.team2_penalty_attempts) = (3, 3);
        (p.team1_penalty_goals, p.team2_penalty_goals) = (0, 3);
        assert!(shoot_out_over(&state));
        state.penalties.team1_penalty_goals = 1;
        assert!(!shoot_out_over(&state), "two kicks left, two goals behind");
        let p = &mut state.penalties;
        (p.team1_penalty_attempts, p.team2_penalty_attempts) = (6, 5);
        assert!(!shoot_out_over(&state), "sudden death's unequal kicks");
        state.penalties.team2_penalty_attempts = 6;
        assert!(shoot_out_over(&state));
    }

    #[test]
    fn the_amiga_names_the_shoot_out_s_winner() {
        let over = || {
            let mut state = playing();
            let p = &mut state.penalties;
            p.playing_penalties = 1;
            (p.team1_penalty_attempts, p.team2_penalty_attempts) = (5, 5);
            (p.team1_penalty_goals, p.team2_penalty_goals) = (4, 3);
            p.saved_team1_goals = 2;
            state
        };
        let mut amiga = over();
        assert_eq!(
            next_penalty(&mut amiga, &Amiga50Hz, &MatchRules::default()),
            Ok(())
        );
        assert_eq!(amiga.ball.winning_team_ptr, Pointer::To(TeamSide::Top));
        assert_eq!(
            amiga.flow.game_state,
            u16::from(u8::from(GameState::GameEnded))
        );
        assert_eq!(
            (
                amiga.penalties.playing_penalties,
                amiga.flow.stats_team1_goals
            ),
            (0, 2)
        );
        let mut dos = over();
        assert_eq!(
            next_penalty(&mut dos, &Dos70Hz, &MatchRules::default()),
            Ok(())
        );
        assert_eq!(dos.ball.winning_team_ptr, Pointer::Null);
        assert_eq!(
            dos.flow.game_state,
            u16::from(u8::from(GameState::PlayersGoingToShower))
        );
    }

    #[test]
    fn the_next_kick_is_the_bottom_team_s_next_taker() {
        let mut state = playing();
        state.penalties.team1_penalty_shooter_index = 1;
        assert_eq!(
            next_penalty(&mut state, &Amiga50Hz, &MatchRules::default()),
            Ok(())
        );
        assert_eq!(state.flow.team_playing_up, 2, "the ends changed");
        assert_eq!(state.teams.bottom_team_data.team_number, 1);
        assert_eq!(state.penalties.team1_penalty_attempts, 1);
        assert_eq!(state.penalties.team1_penalty_shooter_index, 10);
        assert_eq!(
            state.penalties.penalty_shooter_sprite,
            Pointer::To(SpriteId::Team1Player11)
        );
        state.penalties.team2_penalty_shooter_index = 1;
        assert_eq!(
            next_penalty(&mut state, &Amiga50Hz, &MatchRules::default()),
            Ok(())
        );
        assert_eq!(
            state.penalties.team2_penalty_shooter_index,
            LAST_TAKER.cast_unsigned()
        );
        let mut state = playing();
        state.penalties.team2_penalty_shooter_index = 0;
        state.flow.team_playing_up = 2;
        let mut before_the_table = state.clone();
        assert_eq!(
            next_penalty(&mut state, &Amiga50Hz, &MatchRules::default()),
            Ok(()),
            "the second team's taker before its slots: the first team's last"
        );
        assert_eq!(
            state.penalties.penalty_shooter_sprite,
            Pointer::To(SpriteId::Team1Player11)
        );
        before_the_table.flow.team_playing_up = 1;
        before_the_table.penalties.team1_penalty_shooter_index = 0;
        let mut state = before_the_table;
        assert_eq!(
            next_penalty(&mut state, &Amiga50Hz, &MatchRules::default()),
            Err(ShootOutError::TakerPastTable(-1))
        );
    }

    #[test]
    fn a_shoot_out_saves_the_score_and_clears_the_cards() {
        let mut state = playing();
        state.flow.stats_team1_goals = 2;
        state.sprites[SpriteId::Team2Player5].sent_away = 1;
        assert_eq!(start_penalties(&mut state, &Amiga50Hz, &drawn(0)), Ok(()));
        let p = &state.penalties;
        assert_eq!(
            (
                p.saved_team1_goals,
                p.playing_penalties,
                p.dont_show_scorers
            ),
            (2, 1, 1)
        );
        assert_eq!(state.flow.stats_team1_goals, 0);
        assert_eq!(state.sprites[SpriteId::Team2Player5].sent_away, 0);
        assert_eq!(
            state.flow.game_state,
            u16::from(u8::from(GameState::Penalties))
        );
    }
}
