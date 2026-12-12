//! `openswos_core::match_engine::keys` and `match_step` against upstream's src/game_loop.c
//! `MainKeysCheck`, src/menu_system.c `GetKey`, src/match_step.c `MatchStep_ApplyInput`,
//! `MatchStep_AdvanceClock` and src/game_utils.c `ReadTimerDelta`, run on a random match state
//! on both sides: every key's command and keys of none, while paused, the user's statistics
//! showing, highlights playing, in the bench's menu, a replay under way, the game's states its
//! guards read; the match left by either game team (a human's or both or none, played or not, the
//! walk-out's goals scored by the session's formations, drawn); the keyboard's queue read (keys
//! of no key passed over); the bench's button pressed, held and deferred, keys pressed and
//! held; the clock while paused or under the statistics, both releases; the frame's ticks.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, tactics, upstream_rules};
use openswos_core::match_engine::game_types::{GameState, PlayState};
use openswos_core::match_engine::input::{Controls, PlayerInput};
use openswos_core::match_engine::keys::{KEYCODES, KeyQueue, KeyRequest, get_key, main_keys_check};
use openswos_core::match_engine::match_step::{advance_clock, apply_input, read_timer_delta};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::sound::Cue;
use openswos_core::match_engine::state::Shape;
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{AudioCall, KeyQueueSetup, MatchFn};
use proptest::prelude::*;

/// The keys whose commands the match runs, and others.
const KEYS: [u16; 13] = [
    0, 0x52, 0x48, 0x88, 0x87, 0x89, 0x10, 0x11, 0x53, 0x57, 0x1B, 0x20, 0x50,
];

/// The game's states the keys' guards read.
const STATES: [u8; 7] = [1, 21, 24, 25, 26, 30, 31];

/// The keyboard's queue's bytes upstream keeps (`_keyBuffer`'s 12).
const BUFFER: usize = 12;

/// The audio's call of a cue.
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

/// The answer upstream's call gives for a key's request.
fn answer(request: KeyRequest) -> i64 {
    match request {
        KeyRequest::None => 0,
        KeyRequest::Highlights => 1,
        KeyRequest::Fade => 2,
    }
}

/// The oracle's keyboard queue of `queue`'s scancodes.
fn queue_setup(queue: &KeyQueue) -> KeyQueueSetup {
    let mut buffer = [0; BUFFER];
    buffer[..queue.scancodes().len()].copy_from_slice(queue.scancodes());
    KeyQueueSetup {
        buffer,
        count: u16::try_from(queue.scancodes().len()).expect("ten keys"),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_keys_are_upstream_s(
        seed in 1..u64::MAX,
        key in prop_oneof![6 => prop::sample::select(KEYS.to_vec()), 1 => any::<u16>()],
        (paused, stats, highlights, in_menu, replay) in (
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.2),
        ),
        (game_state, in_play, fade, scenes, timer) in (
            prop::sample::select(STATES.to_vec()),
            any::<bool>(),
            prop::bool::weighted(0.8),
            prop_oneof![Just(0u16), 1u16..=10],
            prop_oneof![Just(0u16), 1u16..=100],
        ),
        (humans, first, playing, played, goals) in (
            ((0i16..=2, 0i16..=2), (0i16..=2, 0i16..=2)),
            any::<bool>(),
            prop::bool::weighted(0.9),
            prop::bool::weighted(0.9),
            (0u16..=12, 0u16..=12),
        ),
        (chosen, fixed) in (
            (prop_oneof![9 => 0u16..18, 1 => any::<u16>()], prop_oneof![9 => 0u16..18, 1 => any::<u16>()]),
            prop_oneof![3 => Just(None), 1 => any::<u8>().prop_map(Some)],
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.replay.paused = u16::from(paused);
        state.bench.showing_user_stats = u16::from(stats);
        state.replay.play_highlight_flag = u16::from(highlights);
        state.bench.in_substitutes_menu = u16::from(in_menu);
        state.replay.replay_state = u16::from(replay).into();
        state.flow.game_state = u16::from(game_state);
        state.flow.game_state_pl = if in_play { PlayState::InProgress.word() } else { PlayState::Stopped.word() };
        state.flow.fade_state = u16::from(fade);
        state.highlights.num_scenes_in_hil_file = scenes;
        state.crowd.crowd_chants_on = u16::from(seed % 2 == 0);
        state.replay.space_replay_timer = timer;
        let ((top_player, top_coach), (bottom_player, bottom_coach)) = humans;
        let teams = &mut state.teams;
        (teams.top_team_data.player_number, teams.top_team_data.player_coach_number) = (top_player, top_coach);
        (teams.bottom_team_data.player_number, teams.bottom_team_data.player_coach_number) = (bottom_player, bottom_coach);
        teams.top_team_data.team_number = if first { 1 } else { 2 };
        teams.bottom_team_data.team_number = if first { 2 } else { 1 };
        (teams.pl1_tactics, teams.pl2_tactics) = chosen;
        state.clock.play_game = u16::from(playing);
        if !played {
            state.clock.game_time = [0; 4];
        }
        (state.result.team1_total_goals, state.result.team2_total_goals) = goals;
        if game_state == 26 {
            state.flow.game_state = u16::from(u8::from(GameState::ResultAfterTheGame));
        }
        let (table, records) = tactics(seed);
        let rules = MatchRules { fixed_random: fixed, ..upstream_rules() };
        if main_keys_check(&mut state.clone(), (&rules, &table), key).is_err() {
            return Ok(());
        }
        let setting = Setting { rules: rules.clone(), tactics: Some(records), ..Setting::default() };
        let mut after = alike_answer(&mut oracle, (&state, &setting), MatchFn::MainKeysCheck(key), |state| {
            answer(main_keys_check(state, (&rules, &table), key).expect("accepted"))
        })?;
        let cues: Vec<AudioCall> = after.cues.take().into_iter().map(call).collect();
        prop_assert_eq!(cues, oracle.audio_calls(), "the cues");
    }

    #[test]
    fn the_key_read_is_upstream_s(
        seed in 1..u64::MAX,
        scancodes in prop::collection::vec(prop_oneof![3 => 0u8..64, 1 => 0u8..128], 0..=10),
    ) {
        let mut oracle = Oracle::lock();
        let state = random_state(&mut oracle, seed, Shape::default());
        let queue = KeyQueue::of_scancodes(&scancodes).expect("within the queue");
        let setting = Setting { keys: Some(queue_setup(&queue)), ..Setting::default() };
        let mut mine = queue.clone();
        alike_answer(&mut oracle, (&state, &setting), MatchFn::GetKey, |state| {
            i64::from(get_key(state, &mut mine))
        })?;
        let theirs = oracle.key_queue();
        let count = usize::from(theirs.count);
        prop_assert_eq!(&theirs.buffer[..count], mine.scancodes(), "the queue after");
    }

    #[test]
    fn the_frame_s_input_and_clock_are_upstream_s(
        seed in 1..u64::MAX,
        (inputs, latch, play, queued) in (
            [
                (prop_oneof![Just(0u8), Just(Controls::BENCH), any::<u8>()], prop_oneof![3 => Just(0u8), 2 => prop::sample::select(KEYCODES.to_vec()), 1 => any::<u8>()]),
                (prop_oneof![Just(0u8), Just(Controls::BENCH), any::<u8>()], prop_oneof![3 => Just(0u8), 2 => prop::sample::select(KEYCODES.to_vec()), 1 => any::<u8>()]),
            ],
            prop::collection::vec(prop_oneof![Just(0u8), Just(1u8), any::<u8>()], 6),
            prop_oneof![Just(0u16), Just(100u16), Just(101u16)],
            prop::collection::vec(0u8..128, 0..=10),
        ),
        (owners, (paused, stats, dos), ticks) in (
            ((0i16..=3, 0i16..=3), (0i16..=3, 0i16..=3)),
            (prop::bool::weighted(0.2), prop::bool::weighted(0.2), any::<bool>()),
            (any::<u16>(), any::<u16>()),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.input.match_input_latch.copy_from_slice(&latch);
        state.flow.game_state_pl = play;
        let ((top_player, top_coach), (bottom_player, bottom_coach)) = owners;
        let teams = &mut state.teams;
        (teams.top_team_data.player_number, teams.top_team_data.player_coach_number) = (top_player, top_coach);
        (teams.bottom_team_data.player_number, teams.bottom_team_data.player_coach_number) = (bottom_player, bottom_coach);
        state.replay.paused = u16::from(paused);
        state.bench.showing_user_stats = u16::from(stats);
        (state.clock.current_game_tick, state.clock.last_game_tick) = ticks;
        let queue = KeyQueue::of_scancodes(&queued).expect("within the queue");
        let players = inputs.map(|(controls, key)| PlayerInput { controls: Controls(controls), key });
        let setting = Setting { keys: Some(queue_setup(&queue)), ..Setting::default() };
        let mut mine = queue.clone();
        alike_answer(&mut oracle, (&state, &setting), MatchFn::ApplyInput(inputs), |state| {
            apply_input(state, players, &mut mine);
            0
        })?;
        let theirs = oracle.key_queue();
        prop_assert_eq!(&theirs.buffer[..usize::from(theirs.count)], mine.scancodes(), "the queue after");
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        let clock = Setting { style, ..Setting::default() };
        alike_answer(&mut oracle, (&state, &clock), MatchFn::AdvanceClock, |state| {
            advance_clock(state, style);
            0
        })?;
        alike_answer(&mut oracle, (&state, &Setting::default()), MatchFn::ReadTimerDelta, |state| {
            i64::from(read_timer_delta(state))
        })?;
    }
}
