//! `openswos_core::match_engine::game_timers`' frame against upstream's src/game_timers.c
//! `UpdateGameTimersAndCameraBreakMode`, and the functions it reaches that had none: the sticks
//! read (src/input.c), the game over (src/match_setup.c), the fans calmed
//! (src/animated_patterns.c); each run on a random match state on both sides, the states and the
//! sound cues alike. The frame: in play, stopped, waiting on the restart's taker (the
//! computer's wait at its edges), a shoot-out's timer at the next kick's edge, the breaks'
//! results dismissed by a team's fire or a stick's, the event timer counted down, every stopped
//! state's next one, every mode of the break's camera (the ball still or not, a goal's replay
//! and highlight, the card, the players settled or not, the wait's edges, the whistle). Cases
//! ours refuses are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state};
use openswos_core::match_engine::animated_patterns::reset_animated_patterns_for_both_teams;
use openswos_core::match_engine::game_timers::update_game_timers_and_camera_break_mode;
use openswos_core::match_engine::game_types::{GameState, PlayState, PlayerState};
use openswos_core::match_engine::input::{Controls, Player, player_status};
use openswos_core::match_engine::match_setup::game_over;
use openswos_core::match_engine::portable::{Pointer, SpritesTableSlot, TeamSide, TileSlot};
use openswos_core::match_engine::records::TeamInfo;
use openswos_core::match_engine::rules::{MatchRules, SimView};
use openswos_core::match_engine::sound::Cue;
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{AudioCall, MatchFn};
use proptest::prelude::*;

/// A player settled at his place (`destReachedState`).
const SETTLED: i16 = 3;

/// The break camera's mode that gives the ball to the restart's team.
const GIVE_BALL_MODE: u16 = 7;

/// The directions a controlled player faces, his animations' frames.
const DIRECTIONS: u8 = 8;

/// The break camera's modes, and one past them.
const BREAK_MODES: u16 = 9;

/// The fan tiles at the calming's edges: none, the first, the animated and still ones, the
/// last, past it.
const FAN_TILES: [u16; 7] = [0, 1, 2, 3, 21, 22, 24];

/// The views the game over centres the camera in.
const VIEW_WIDTHS: [i16; 3] = [336, 320, 480];

/// A cue as the audio's call upstream makes.
fn call(cue: Cue) -> AudioCall {
    match cue {
        Cue::Wave { channel, wave } => AudioCall::Wave { channel, wave },
        Cue::Preset(preset) => AudioCall::Preset(preset),
        Cue::Volume { channel, volume } => AudioCall::Volume { channel, volume },
        Cue::Dos(event, arg) => AudioCall::Dos {
            event: event as u8,
            arg,
        },
    }
}

/// The match info of `team`, to change.
fn info(state: &mut MatchState, team: TeamSide) -> &mut TeamInfo {
    match team {
        TeamSide::Top => &mut state.teams.top_team_data,
        TeamSide::Bottom => &mut state.teams.bottom_team_data,
    }
}

/// `state`'s teams the game's: their tables, opponents, numbers; their players' teams.
fn the_game(state: &mut MatchState) {
    for (team, other, first, number) in [
        (TeamSide::Top, TeamSide::Bottom, 0, 1),
        (TeamSide::Bottom, TeamSide::Top, TEAM_PLAYERS, 2),
    ] {
        let held = info(state, team);
        held.sprites_table = Pointer::To(SpritesTableSlot(first));
        held.opponents_team = Pointer::To(other);
        held.team_number = number;
        for player in SpritesTableSlot(first).players().expect("11 sprites") {
            state.sprites[player].team_number = number;
        }
    }
    state.ball.last_keeper_played = Pointer::Null;
}

/// `function` run on both sides, ours by `ours` (whether it accepted the state): the states and
/// the cues alike.
fn both(
    oracle: &mut Oracle,
    (state, setting): (&MatchState, &Setting),
    function: MatchFn,
    ours: impl Fn(&mut MatchState) -> bool,
) -> Result<(), TestCaseError> {
    if !ours(&mut state.clone()) {
        return Ok(());
    }
    let mut after = alike_answer(oracle, (state, setting), function, |state| {
        assert!(ours(state));
        0
    })?;
    let cues: Vec<AudioCall> = after.cues.take().into_iter().map(call).collect();
    prop_assert_eq!(cues, oracle.audio_calls(), "{:?}'s cues", function);
    Ok(())
}

/// The game's states, the breaks' most often.
fn game_state() -> impl Strategy<Value = u16> {
    prop_oneof![
        4 => 21u16..=31,
        3 => 0u16..=20,
        1 => any::<u16>(),
    ]
}

/// The play's states: in play, stopped, waiting on the taker, a restart's code copied in, any.
fn play_state() -> impl Strategy<Value = u16> {
    prop_oneof![
        2 => Just(PlayState::InProgress.word()),
        4 => Just(PlayState::Stopped.word()),
        3 => Just(PlayState::WaitingOnPlayer.word()),
        3 => 0u16..=31,
        1 => any::<u16>(),
    ]
}

/// A timer near `edge`: just before, at, just after, or any.
fn near(edge: u16) -> impl Strategy<Value = u16> {
    prop_oneof![
        3 => edge.saturating_sub(2)..=edge.saturating_add(1),
        1 => 0u16..=3,
        1 => any::<u16>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_sticks_are_read_as_upstream(
        seed in 1..u64::MAX,
        (second, controls) in (any::<bool>(), any::<[u8; 2]>()),
    ) {
        let mut oracle = Oracle::lock();
        let state = random_state(&mut oracle, seed, Shape::default());
        let player = if second { Player::Two } else { Player::One };
        let input = Controls(controls[usize::from(second)]);
        both(
            &mut oracle,
            (&state, &Setting::default()),
            MatchFn::PlayerStatus(u8::from(second), controls),
            |state| {
                player_status(state, player, input);
                true
            },
        )?;
    }

    #[test]
    fn the_fans_calm_as_upstream(
        seed in 1..u64::MAX,
        (training, tiles) in (
            prop::bool::weighted(0.2),
            prop::collection::vec(
                prop_oneof![Just(None), prop::sample::select(FAN_TILES.to_vec()).prop_map(Some)],
                16,
            ),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let animation = &mut state.animation;
        for (slot, tile) in animation
            .pitch_dat_buffer_top_fans
            .iter_mut()
            .step_by(8)
            .chain(animation.pitch_dat_buffer_bottom_fans.iter_mut().step_by(16))
            .zip(tiles)
        {
            *slot = TileSlot(tile);
        }
        let rules = MatchRules { training, ..MatchRules::default() };
        let setting = Setting { rules, ..Setting::default() };
        both(&mut oracle, (&state, &setting), MatchFn::ResetAnimatedPatterns, |state| {
            reset_animated_patterns_for_both_teams(state, &rules);
            true
        })?;
    }

    #[test]
    fn the_game_over_is_upstream_s(
        seed in 1..u64::MAX,
        (dos, training, width) in (
            any::<bool>(),
            any::<bool>(),
            prop::sample::select(VIEW_WIDTHS.to_vec()),
        ),
        (goals, tables) in (any::<(u16, u16)>(), prop::bool::weighted(0.9)),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        if tables {
            the_game(&mut state);
        }
        (state.flow.stats_team1_goals, state.flow.stats_team2_goals) = goals;
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        let view = SimView { width, ..SimView::default() };
        let rules = MatchRules { training, view, ..MatchRules::default() };
        let setting = Setting { style, rules, ..Setting::default() };
        both(&mut oracle, (&state, &setting), MatchFn::GameOver, |state| {
            game_over(state, style, &rules).is_ok()
        })?;
    }
}

/// A frame's case: the seed, the style, the inputs; the play, the game's state, the break's
/// camera mode, the event timer, the frame's ticks; the shoot-out; the restart's team, its
/// controlled player and his throw-in; the fires and coaches; the waits; the goal's settings;
/// the break's flags; the players settled.
type Case = (
    (u64, bool, [u8; 2]),
    (u16, u16, u16, u16, u16),
    (bool, u16, bool),
    (Option<bool>, Option<u16>, bool, (bool, bool)),
    ((bool, bool), (i16, i16), (u16, u16)),
    (u16, u16, u16, bool),
    (bool, (bool, bool, bool), (bool, bool, bool)),
    (u16, bool, (bool, bool), u64, u64),
    (bool, GameState, u8),
);

fn case() -> impl Strategy<Value = Case> {
    (
        (1..u64::MAX, any::<bool>(), any::<[u8; 2]>()),
        (
            play_state(),
            game_state(),
            prop_oneof![4 => 0..=BREAK_MODES, 2 => Just(GIVE_BALL_MODE), 1 => any::<u16>()],
            prop_oneof![3 => Just(0u16), 2 => 1u16..=3, 1 => any::<u16>()],
            prop_oneof![3 => 1u16..=3, 1 => any::<u16>()],
        ),
        (
            prop::bool::weighted(0.2),
            prop_oneof![near(100), near(110)],
            any::<bool>(),
        ),
        (
            prop_oneof![1 => Just(None), 4 => any::<bool>().prop_map(Some)],
            prop_oneof![1 => Just(None), 3 => (0u16..TEAM_PLAYERS).prop_map(Some)],
            any::<bool>(),
            (any::<bool>(), any::<bool>()),
        ),
        (
            (prop::bool::weighted(0.2), prop::bool::weighted(0.2)),
            (
                prop_oneof![3 => 0i16..=3, 1 => any::<i16>()],
                prop_oneof![3 => 0i16..=3, 1 => any::<i16>()],
            ),
            (
                prop_oneof![near(750), near(825)],
                prop_oneof![3 => 0u16..=3, 1 => near(500), 1 => near(550)],
            ),
        ),
        (
            prop_oneof![4 => Just(0u16), 1 => any::<u16>()],
            prop_oneof![4 => Just(0u16), 1 => any::<u16>()],
            prop_oneof![3 => Just(0u16), 1 => any::<u16>()],
            prop::bool::weighted(0.8),
        ),
        (
            any::<bool>(),
            (any::<bool>(), any::<bool>(), prop::bool::weighted(0.1)),
            (prop::bool::weighted(0.8), any::<bool>(), any::<bool>()),
        ),
        (
            prop_oneof![3 => Just(0u16), 1 => any::<u16>()],
            prop::bool::weighted(0.8),
            (prop::bool::weighted(0.9), prop::bool::weighted(0.9)),
            prop_oneof![3 => Just(0u64), 1 => any::<u64>()],
            prop_oneof![3 => Just(0u64), 1 => any::<u64>()],
        ),
        (
            prop::bool::weighted(0.4),
            prop_oneof![
                2 => Just(GameState::KeeperHoldsBall),
                3 => Just(GameState::GoalOutLeft),
                1 => Just(GameState::ThrowInBackLeft),
                1 => Just(GameState::PlayersToInitialPositions),
                1 => Just(GameState::Penalty),
            ],
            0u8..4,
        ),
    )
}

/// Case `case` run on both sides.
fn check(case: Case) -> Result<(), TestCaseError> {
    let (
        (seed, dos, inputs),
        (play, game, mode, event_timer, ticks),
        (shoot_out, penalties_timer, opponents_kept),
        (restart, controlled, throw_in, humans),
        (fires, coaches, (active, out_of_game)),
        (menu, coming_in, card, camera_still),
        (goal_camera, (save, replays, online), (still, settled_all, on_screen_all)),
        (ref_state, tables, resets, unsettled, off_screen),
        (restart_break, restart_state, moving),
    ) = case;
    let mut oracle = Oracle::lock();
    let mut state = random_state(&mut oracle, seed, Shape::default());
    let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
    if tables {
        the_game(&mut state);
    }
    // Upstream's 64-bit build clears only this pointer's low half (a 32-bit declaration in
    // src/game_init.c, reached by the shoot-out's next kick); none, it is cleared whole on both
    // sides.
    state.ball.last_keeper_played = Pointer::Null;
    if !opponents_kept {
        state.teams.top_team_data.opponents_team = Pointer::Null;
    }
    let flow = &mut state.flow;
    flow.game_state_pl = play;
    flow.game_state = game;
    flow.break_camera_mode = mode;
    flow.stoppage_event_timer = event_timer;
    flow.stoppage_timer_active = active;
    flow.ball_out_of_game_timer = out_of_game;
    flow.wait_for_player_to_go_in_timer = coming_in;
    state.clock.last_frame_ticks = ticks;
    state.penalties.playing_penalties = u16::from(shoot_out);
    state.penalties.penalties_timer = penalties_timer;
    let team = restart.map(|top| if top { TeamSide::Top } else { TeamSide::Bottom });
    state.ball.last_team_played_before_break = team.map_or(Pointer::Null, Pointer::To);
    if let Some(team) = team {
        let first = match team {
            TeamSide::Top => 0,
            TeamSide::Bottom => TEAM_PLAYERS,
        };
        let player = controlled.and_then(|place| SpriteId::at_slot(first + place));
        info(&mut state, team).controlled_player = player.map_or(Pointer::Null, Pointer::To);
        if let Some(player) = player {
            let sprite = &mut state.sprites[player];
            sprite.direction = i16::from(inputs[0] % DIRECTIONS);
            if throw_in {
                sprite.player_state = u8::from(PlayerState::ThrowIn);
            }
        }
    }
    for (team, human, fire, coach, reset) in [
        (TeamSide::Top, humans.0, fires.0, coaches.0, resets.0),
        (TeamSide::Bottom, humans.1, fires.1, coaches.1, resets.1),
    ] {
        let held = info(&mut state, team);
        held.player_number = i16::from(human);
        held.fire_pressed = i8::from(fire);
        held.player_coach_number = coach;
        held.reset_controls = i16::from(!reset);
    }
    state.bench.in_substitutes_menu = menu;
    state.referee.which_card = card;
    state.referee.ref_state = ref_state;
    state.camera.camera_coordinates_valid = u16::from(camera_still);
    state.camera.goal_camera_mode = u16::from(goal_camera);
    if still {
        let ball = &mut state.sprites[SpriteId::Ball];
        // Still, or moving along one axis only.
        if moving & 1 == 0 {
            ball.delta_x = Fixed::from_raw(0);
        }
        if moving & 2 == 0 {
            ball.delta_y = Fixed::from_raw(0);
        }
    }
    if restart_break {
        // A restart's break: the play's state the game's, as a stopped game's next one sets it.
        let code = u16::from(u8::from(restart_state));
        state.flow.game_state = code;
        state.flow.game_state_pl = code;
    }
    for slot in 0..2 * TEAM_PLAYERS {
        let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
        let bit = 1u64 << slot;
        if settled_all && unsettled & bit == 0 {
            sprite.dest_reached_state = SETTLED;
        }
        if on_screen_all && off_screen & bit == 0 {
            sprite.on_screen = 1;
        }
    }
    let rules = MatchRules {
        auto_save_highlights: save,
        auto_replays: replays,
        online,
        ..MatchRules::default()
    };
    let setting = Setting {
        style,
        rules,
        ..Setting::default()
    };
    let controls = inputs.map(Controls);
    both(
        &mut oracle,
        (&state, &setting),
        MatchFn::GameTimers(inputs),
        |state| update_game_timers_and_camera_break_mode(state, (style, &rules), controls).is_ok(),
    )?;
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8192))]

    #[test]
    fn the_frame_s_timers_are_upstream_s(case in case()) {
        check(case)?;
    }
}
