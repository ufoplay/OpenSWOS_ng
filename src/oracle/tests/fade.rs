//! `openswos_core::match_engine::fade` against upstream's src/fade.c, run on a random match state
//! on both sides: a vertical blank's fade ticks (`FadeOutTick`, `FadeInTick`, no fade-out under
//! way between frames), and the waits for a fade out, in, and out and in (`FadeOutToBlack`,
//! `FadeIn`, `FadeOutAndIn`), from the screen faded in or out (or any word), a fade-in at each
//! level, asked for, none under way, or any. Upstream's waits run its fade ticks as each vertical
//! blank would (the oracle's `RunInt3HandlerThrottled`). No fade-out is left under way after
//! any; cases ours refuses (upstream waits for ever) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state};
use openswos_core::match_engine::fade::{
    FADE_ASKED, FADE_SENTINEL, FadeError, fade_in, fade_in_tick, fade_out_and_in, fade_out_to_black,
};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// A fade's levels, from none past the full one.
const LEVELS: [u16; 6] = [0, 0x20, 0x40, 0x60, 0x80, 0xA0];

/// Ours of a fade's function, and upstream's.
type Fade = (fn(&mut MatchState) -> Result<(), FadeError>, MatchFn);

/// The functions, in the order the cases draw them.
const FADES: [Fade; 4] = [
    (
        |state| {
            fade_in_tick(state);
            Ok(())
        },
        MatchFn::FadeVBlank,
    ),
    (fade_out_to_black, MatchFn::FadeOutToBlack),
    (fade_in, MatchFn::FadeIn),
    (fade_out_and_in, MatchFn::FadeOutAndIn),
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_fades_are_upstream_s(
        seed in 1..u64::MAX,
        function in 0..FADES.len(),
        fade_state in prop_oneof![3 => 0u16..=1, 1 => any::<u16>()],
        fade_init_flag in prop_oneof![
            3 => Just(FADE_SENTINEL),
            2 => Just(FADE_ASKED),
            3 => prop::sample::select(LEVELS.to_vec()),
            1 => 0x8000u16..=0xFFFF,
            1 => any::<u16>(),
        ],
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.flow.fade_state = fade_state;
        state.flow.fade_init_flag = fade_init_flag;
        let (ours, theirs) = FADES[function];
        if ours(&mut state.clone()).is_err() {
            return Ok(());
        }
        alike_answer(&mut oracle, (&state, &Setting::default()), theirs, |state| {
            ours(state).expect("accepted");
            i64::from(FADE_SENTINEL)
        })?;
    }
}
