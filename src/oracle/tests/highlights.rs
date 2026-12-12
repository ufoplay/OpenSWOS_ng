//! `openswos_core::played::highlights` against upstream's src/highlight.c `SetHilFileHeader` and
//! src/save_format_json.c `SaveJson_WriteHighlights` (docs/PLAN.md M8 #3e): a random match state
//! ended (its in-game teams, its goals, the scenes it kept: 0 to 10), its scenes' slots (frames'
//! starts, sprites, the end word and the bytes past it; now and then a slot of no end, or a sprite
//! before any start), the game's name and round, its pitch, its bench, the game style; upstream's
//! highlights file and ours' (`JsonHilFormat`) alike, byte for byte.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, match_setup, random_state, state_extra, upstream_rules};
use openswos_common::Exporter;
use openswos_core::match_engine::highlight::{HilScenes, MAX_SCENES, SCENE_LEN};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::start::Pitch;
use openswos_core::match_engine::state::{Shape, Tiers};
use openswos_core::played::highlights::highlights;
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_hil_resource::JsonHilFormat;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{GAME_TEXT_LEN, MatchFn};
use proptest::prelude::*;

/// A frame's start's flag, a scene's end.
const FRAME_FLAG: u32 = 0x8000_0000;

/// See [`FRAME_FLAG`].
const SCENE_END: u32 = u32::MAX;

/// The surfaces a pitch is one of.
const SURFACES: u8 = 7;

/// The most scenes a match keeps (`MAX_SCENES`).
const KEPT_MOST: u16 = 10;

/// The most substitutes a bench names.
const BENCH: u16 = 5;

/// A slot of entries drawn from `seed`: mostly frames (a start: camera, score, mood) and their
/// sprites up to an end word at a drawn place, the rest of the slot left drawn; now and then
/// no end (`shape` 0) or a sprite first (`shape` 1).
fn slot(seed: u64, shape: u8) -> [u8; SCENE_LEN] {
    let mut word = seed | 1;
    let mut next = move || {
        word ^= word << 13;
        word ^= word >> 7;
        word ^= word << 17;
        word
    };
    let mut slot = [0; SCENE_LEN];
    for byte in &mut slot {
        *byte = next().to_le_bytes()[0];
    }
    let entries = SCENE_LEN / 4;
    let end = usize::try_from(next() % u64::try_from(entries).expect("entries")).expect("an entry");
    let mut at = 0;
    let put = |slot: &mut [u8; SCENE_LEN], at: usize, long: u32| {
        slot[at * 4..at * 4 + 4].copy_from_slice(&long.to_be_bytes());
    };
    let mut next32 = || {
        let [a, b, c, d, ..] = next().to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    };
    if shape == 1 {
        put(&mut slot, at, next32() & !FRAME_FLAG);
        at += 1;
    }
    while at + 3 < end {
        let low = next32();
        if low.is_multiple_of(4) {
            put(&mut slot, at, FRAME_FLAG | (low >> 1));
            put(&mut slot, at + 1, next32());
            put(&mut slot, at + 2, next32());
            at += 3;
        } else {
            put(&mut slot, at, low & !FRAME_FLAG);
            at += 1;
        }
    }
    if shape != 0 {
        put(&mut slot, at, SCENE_END);
    } else {
        // No end: no entry reads as one.
        for entry in at..entries {
            let long = u32::from_be_bytes(slot[entry * 4..entry * 4 + 4].try_into().expect("4"));
            if long == SCENE_END {
                put(&mut slot, entry, SCENE_END - 1);
            }
        }
    }
    slot
}

/// A game's text: printable letters up to its end, its end now and then past the copied bytes.
fn game_text() -> impl Strategy<Value = [u8; GAME_TEXT_LEN]> {
    prop::collection::vec(b' '..=b'Z', 0..=GAME_TEXT_LEN).prop_map(|text| {
        let mut bytes = [0; GAME_TEXT_LEN];
        bytes[..text.len()].copy_from_slice(&text);
        bytes
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_match_s_highlights_are_upstream_s(
        seed in 1..u64::MAX,
        (kept, slots) in (0..=KEPT_MOST, prop::collection::vec((any::<u64>(), 0..6u8), MAX_SCENES)),
        names in (game_text(), game_text()),
        (surface, bench, dos) in (0..SURFACES, 0..=BENCH, any::<bool>()),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.highlights.num_scenes_in_hil_file = kept;
        let mut scenes = HilScenes::default();
        let mut bytes = Vec::with_capacity(SCENE_LEN * MAX_SCENES);
        for (kept_slot, &(slot_seed, shape)) in scenes.0.iter_mut().zip(&slots) {
            *kept_slot = slot(slot_seed, shape);
            bytes.extend_from_slice(kept_slot);
        }
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        let surface = openswos_core::match_engine::rules::PitchSurface::try_from(surface)
            .expect("a surface");
        let setting = Setting {
            style,
            rules: MatchRules { pitch: surface, ..upstream_rules() },
            ..Setting::default()
        };
        let names = [names.0, names.1];
        let ours = highlights(
            &state,
            (&scenes, style),
            (&names[0], &names[1]),
            (Pitch { picture: 0, surface }, bench),
        );
        let ours = JsonHilFormat::export(&ours).map_err(|error| TestCaseError::fail(error.to_string()))?;
        oracle.set_hil_scenes(&bytes);
        oracle.set_highlights_game(names, bench);
        let setup = match_setup(&state, &setting);
        let (_, _, written) = oracle
            .match_call((&state.to_portable(Tiers::ALL), state_extra(&state)), setup, MatchFn::Highlights)
            .ok_or_else(|| TestCaseError::fail("upstream halts"))?;
        prop_assert_eq!(written, 0, "the writer's result");
        let theirs = oracle.highlights_written();
        if ours != theirs {
            let at = ours.iter().zip(&theirs).position(|(a, b)| a != b).unwrap_or(ours.len().min(theirs.len()));
            let from = at.saturating_sub(120);
            prop_assert!(
                false,
                "the files differ at byte {}:\nours:   {}\ntheirs: {}",
                at,
                String::from_utf8_lossy(&ours[from..(at + 120).min(ours.len())]),
                String::from_utf8_lossy(&theirs[from..(at + 120).min(theirs.len())])
            );
        }
    }
}
