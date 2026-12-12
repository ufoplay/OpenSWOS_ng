//! `openswos_core::match_engine::highlight` against upstream's src/highlight.c, run on a random
//! match state on both sides: a sprite's long, a frame's start (any marker but the end's) and
//! end written into the goal ring at its places' edges (its start, its end, unaligned); a scene
//! kept for the .HIL file with none to ten kept and past them, its first frame found or not,
//! the ring random or holding a few frames; the instant replay started (as long as a 4:3
//! view's, in three views), paused or run. The .HIL's scenes are set on both sides and compared
//! after. Cases ours refuses (upstream reads or writes past the ring or the scenes) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_core::match_engine::highlight::{
    HilScenes, Record, handle_instant_replay_state_switch, save_coordinates, save_highlight_scene,
};
use openswos_core::match_engine::portable::{Pointer, RingByte};
use openswos_core::match_engine::rules::{MatchRules, SimView};
use openswos_core::match_engine::state::{GOAL_RING_LEN, MatchState, Shape};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The ring's end: its bytes.
fn ring_end() -> u16 {
    u16::try_from(GOAL_RING_LEN).expect("a word's")
}

/// A long's bytes.
const LONG: u16 = 4;

/// The frame's end's marker (`-2`).
const END_MARKER: i16 = -2;

/// A ring: its base, its end and the next frame's place, mostly the match's own and aligned.
#[derive(Debug, Clone, Copy)]
struct RingAt {
    base: u16,
    next: u16,
    current: u16,
}

fn ring() -> impl Strategy<Value = RingAt> {
    prop_oneof![
        3 => (0u16..ring_end() / LONG).prop_map(|long| RingAt {
            base: 0,
            next: ring_end(),
            current: long * LONG,
        }),
        1 => (prop::sample::select(vec![0u16, 4, 8, ring_end() - 8, ring_end() - 4]))
            .prop_map(|current| RingAt { base: 0, next: ring_end(), current }),
        1 => ((0u16..100), (1u16..200), (0u16..200)).prop_map(|(base, longs, at)| {
            let base = base * LONG;
            RingAt { base, next: base + longs * LONG, current: base + (at % longs) * LONG }
        }),
        1 => (0..=ring_end(), 0..=ring_end(), 0..=ring_end())
            .prop_map(|(base, next, current)| RingAt { base, next, current }),
    ]
}

/// The ring's contents: random, or clear with a few frames (their markers, a sprite or two).
fn contents() -> impl Strategy<Value = Option<Vec<(u16, u32)>>> {
    prop_oneof![
        1 => Just(None),
        2 => prop::collection::vec(
            (
                0u16..ring_end() / LONG,
                prop_oneof![
                    2 => (any::<u16>(), any::<u16>()).prop_map(|(x, y)| 0x8000_0000 | (u32::from(x) << 16) | u32::from(y)),
                    3 => (0u32..0x7FF, 0u32..0x400, 0u32..0x400).prop_map(|(picture, x, y)| (picture << 20) | (x << 10) | y),
                    1 => Just(0xFFFF_FFFFu32),
                ],
            ),
            0..400,
        )
        .prop_map(Some),
    ]
}

/// `state` with the ring `ring` and its contents `contents` (none: as drawn).
fn with_ring(state: &mut MatchState, ring: RingAt, contents: Option<&[(u16, u32)]>) {
    let highlights = &mut state.highlights;
    highlights.goal_base_ptr = Pointer::To(RingByte(ring.base));
    highlights.next_goal_ptr = Pointer::To(RingByte(ring.next));
    highlights.current_hil_ptr = Pointer::To(RingByte(ring.current));
    if let Some(longs) = contents {
        highlights.goal_base.fill(0);
        for &(long, value) in longs {
            let at = usize::from(long * LONG);
            highlights.goal_base[at..at + 4].copy_from_slice(&value.to_be_bytes());
        }
    }
}

/// A record and the marker upstream takes for it.
fn record() -> impl Strategy<Value = (Record, i16)> {
    prop_oneof![
        3 => (0u16..=0x7FFF, any::<u16>(), any::<u16>()).prop_map(|(picture, x, y)| (
            Record::Sprite { picture, x, y },
            i16::try_from(picture).expect("15 bits")
        )),
        2 => (any::<u16>(), any::<u16>(), prop_oneof![Just(-1i16), i16::MIN..=-3])
            .prop_map(|(x, y, marker)| (Record::FrameStart { x, y }, marker)),
        1 => Just((Record::FrameEnd, END_MARKER)),
    ]
}

/// The views a replay is measured in: the Amiga's, the DOS release's, a wider one.
fn view() -> impl Strategy<Value = SimView> {
    prop_oneof![
        Just(SimView::default()),
        Just(SimView {
            width: 320,
            height: 200,
            draw_width: 320
        }),
        Just(SimView {
            width: 480,
            height: 272,
            draw_width: 480
        }),
    ]
}

/// The .HIL's scenes, random by `seed`.
fn scenes(seed: u64) -> HilScenes {
    let mut scenes = HilScenes::default();
    let mut value = seed;
    for scene in scenes.0.iter_mut() {
        for byte in scene.iter_mut().step_by(97) {
            value = value
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            *byte = value.to_be_bytes()[0];
        }
    }
    scenes
}

/// `scenes`' bytes, one after another.
fn bytes(scenes: &HilScenes) -> Vec<u8> {
    scenes
        .0
        .iter()
        .flat_map(|scene| scene.iter().copied())
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_recording_is_upstream_s(
        seed in 1..u64::MAX,
        ring in ring(),
        (record, marker) in record(),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        with_ring(&mut state, ring, None);
        if save_coordinates(&mut state.clone(), record).is_err() {
            return Ok(());
        }
        let function = MatchFn::SaveCoordinates(
            marker,
            match record { Record::Sprite { x, .. } | Record::FrameStart { x, .. } => x, Record::FrameEnd => 0 },
            match record { Record::Sprite { y, .. } | Record::FrameStart { y, .. } => y, Record::FrameEnd => 0 },
        );
        alike_answer(&mut oracle, (&state, &Setting::default()), function, |state| {
            save_coordinates(state, record).expect("accepted");
            0
        })?;
    }

    #[test]
    fn a_scene_kept_is_upstream_s(
        seed in 1..u64::MAX,
        ring in ring(),
        contents in contents(),
        count in prop_oneof![4 => 0u16..=10, 1 => 11u16..=12],
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        with_ring(&mut state, ring, contents.as_deref());
        state.highlights.num_scenes_in_hil_file = count;
        let before = scenes(seed);
        let mut mine = before.clone();
        if save_highlight_scene(&mut state.clone(), &mut mine).is_err() {
            return Ok(());
        }
        oracle.set_hil_scenes(&bytes(&before));
        alike_answer(&mut oracle, (&state, &Setting::default()), MatchFn::SaveHighlightScene, |state| {
            save_highlight_scene(state, &mut before.clone()).expect("accepted");
            0
        })?;
        prop_assert!(oracle.hil_scenes() == bytes(&mine), "the scenes after differ");
    }

    #[test]
    fn the_replay_switch_is_upstream_s(
        seed in 1..u64::MAX,
        ring in ring(),
        contents in contents(),
        replay in prop_oneof![3 => Just(0u16), 1 => 1u16..=4],
        view in view(),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        with_ring(&mut state, ring, contents.as_deref());
        state.replay.replay_state = replay.into();
        let rules = MatchRules { view, ..upstream_rules() };
        if handle_instant_replay_state_switch(&mut state.clone(), &rules).is_err() {
            return Ok(());
        }
        let setting = Setting { rules: rules.clone(), ..Setting::default() };
        alike_answer(&mut oracle, (&state, &setting), MatchFn::ReplaySwitch, |state| {
            handle_instant_replay_state_switch(state, &rules).expect("accepted");
            0
        })?;
    }
}
