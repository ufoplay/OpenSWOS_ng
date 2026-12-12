//! `openswos_core::match_engine::sound` against upstream's src/sfx_crowd.c, each function run on a
//! random match state on both sides, the cues ours sends the audio compared with the calls
//! upstream makes to it (recorded by the oracle's stubs): the crowd's chants (random timers,
//! samples and draws, a recording's fixed value), the sound queue's timers, every sample's
//! trigger (the crowd's reaction window, the audio's gate, training).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_core::match_engine::game_types::GameState;
use openswos_core::match_engine::rules::{MatchRules, StoppageEra};
use openswos_core::match_engine::sound::{
    Cue, crowd_reset_match_state, handle_kick_sample_and_crowd, play_corner_kick_sample,
    play_crowd_chants, play_end_game_whistle_sample, play_enqueued_samples,
    play_foul_whistle_sample, play_game_state_whistle_sample, play_goal_kick_off_sample,
    play_goal_replay_bottom_sample, play_good_pass_sample, play_kick_sample, play_miss_goal_sample,
    play_penalty, play_penalty_sample, play_referee_whistle_sample, play_sample1,
    play_sample1_if_not_training, play_sample2_if_not_training, play_sample3_if_not_training,
    play_sample4_if_not_training, play_sample7_if_not_training, play_sfx_sample16,
    turn_crowd_chants_off, turn_crowd_chants_on,
};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{AudioCall, MatchFn, SOUND_FUNCTIONS};
use proptest::prelude::*;

/// The waves the gate and the reaction window treat apart: the crowd's save and near miss, the
/// end whistle, others.
const WAVES: [u16; 6] = [0x0F, 0x12, 0x16, 0x10, 0x25, 0x31];

/// The audio's gate's bit.
const AUDIO_GATE: u8 = 0x80;

/// The sound function `index` of upstream's list, run on ours.
fn ours(index: u8, state: &mut MatchState, rules: &MatchRules) {
    match index {
        0 => crowd_reset_match_state(state),
        1 => turn_crowd_chants_on(state),
        2 => turn_crowd_chants_off(state),
        3 => play_crowd_chants(state, rules),
        4 => play_enqueued_samples(state, rules),
        5 => play_penalty_sample(state, rules),
        6 => play_sample7_if_not_training(state, rules),
        7 => play_sample1_if_not_training(state, rules),
        8 => play_sample1(state),
        9 => play_sample2_if_not_training(state, rules),
        10 => play_sample4_if_not_training(state, rules),
        11 => play_sample3_if_not_training(state, rules),
        12 => play_sfx_sample16(state),
        13 => play_good_pass_sample(state),
        14 => play_kick_sample(state),
        15 => play_referee_whistle_sample(state),
        16 => play_foul_whistle_sample(state),
        17 => play_end_game_whistle_sample(state),
        18 => play_miss_goal_sample(state, rules),
        19 => play_penalty(state, rules),
        20 => play_game_state_whistle_sample(state, rules),
        21 => play_goal_replay_bottom_sample(state, rules),
        22 => play_goal_kick_off_sample(state, rules),
        23 => play_corner_kick_sample(state, rules),
        _ => panic!("no sound function {index}"),
    }
}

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

/// A timer: off, about to run out, or running.
fn timer() -> impl Strategy<Value = u16> {
    prop_oneof![3 => Just(0u16), 1 => Just(1u16), 1 => 2u16..=600, 1 => any::<u16>()]
}

/// A recording's fixed value: none, the draws' edges (127, 128), or any.
fn fixed() -> impl Strategy<Value = Option<u8>> {
    prop_oneof![
        2 => Just(None),
        2 => prop::sample::select(vec![0x7Fu8, 0x80]).prop_map(Some),
        1 => any::<u8>().prop_map(Some),
    ]
}

/// The crowd's random state: its chants' timers, volume, sample, on; its reaction window and
/// queue; the goal's and the half's timers; the last sample.
type Crowd = ([u16; 5], (u16, bool), [u16; 4], u16);

fn crowd() -> impl Strategy<Value = Crowd> {
    (
        (
            timer(),
            timer(),
            timer(),
            any::<u16>(),
            prop_oneof![Just(0xFFFFu16), Just(0x38u16), any::<u16>()],
        ),
        (
            prop_oneof![2 => Just(0u16), 1 => Just(1u16), 1 => any::<u16>()],
            prop::bool::weighted(0.8),
        ),
        (timer(), timer(), timer(), timer()),
        prop_oneof![prop::sample::select(WAVES.to_vec()), any::<u16>()],
    )
        .prop_map(|((a, b, c, d, e), flags, (f, g, h, i), last)| {
            ([a, b, c, d, e], flags, [f, g, h, i], last)
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_crowd_and_the_sounds_are_upstream_s(
        seed in 1..u64::MAX,
        (crowd, tick, gated) in (crowd(), any::<u16>(), prop::bool::weighted(0.5)),
        (training, fixed) in (prop::bool::weighted(0.2), fixed()),
        (game_state, shoot_out) in (
            prop_oneof![Just(u16::from(u8::from(GameState::Penalty))), any::<u16>()],
            prop_oneof![Just(0xFFFFu16), Just(0u16), any::<u16>()],
        ),
        wave in prop_oneof![prop::sample::select(WAVES.to_vec()), any::<u16>()],
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let ([fade_in, next, fade_out, volume, sample], (flags, on), [queue_count, queue_write, goal, half], last) = crowd;
        let c = &mut state.crowd;
        (c.fade_in_chant_timer, c.next_chant_timer, c.fade_out_chant_timer) = (fade_in, next, fade_out);
        c.crowd_chant_volume = volume;
        c.current_crowd_sample = sample;
        c.crowd_event_flags = flags;
        c.crowd_chants_on = u16::from(on);
        c.sfx_queue_count = queue_count;
        c.sfx_queue_write_idx = queue_write;
        c.goal_counter = goal;
        c.last_kick_sample_tick = last;
        state.flow.end_of_half_write_only = half;
        state.flow.game_state = game_state;
        state.flow.penalties_state = shoot_out;
        state.clock.current_game_tick = tick;
        state.unregistered.audio_flag = if gated { AUDIO_GATE } else { 0 };
        let rules = MatchRules { training, fixed_random: fixed, stoppage: None::<StoppageEra>, ..upstream_rules() };
        let setting = Setting { rules: rules.clone(), ..Setting::default() };
        for index in 0..u8::try_from(SOUND_FUNCTIONS.len()).expect("24") {
            let mut after = alike_answer(&mut oracle, (&state, &setting), MatchFn::Sound(index), |state| {
                ours(index, state, &rules);
                0
            })?;
            let cues: Vec<AudioCall> = after.cues.take().into_iter().map(call).collect();
            prop_assert_eq!(cues, oracle.audio_calls(), "{}'s cues", SOUND_FUNCTIONS[usize::from(index)]);
        }
        let mut after = alike_answer(&mut oracle, (&state, &setting), MatchFn::HandleKickSample(wave), |state| {
            i64::from(!handle_kick_sample_and_crowd(state, wave))
        })?;
        let cues: Vec<AudioCall> = after.cues.take().into_iter().map(call).collect();
        prop_assert_eq!(cues, oracle.audio_calls());
    }
}
