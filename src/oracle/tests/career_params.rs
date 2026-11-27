//! `openswos_core::career::params` against upstream's src/save_format_json.c
//! `DataJson_LoadCareerParams` over src/career_params.c's defaults: a random world's
//! `career_params.json` (a random subset of the knobs in a random order, values across their
//! words and at their clamps' edges, a per-division knob of none to six values, notes between
//! them; now and then an empty file, which upstream leaves unread) loaded on both sides, every
//! field after alike; World 1996-97's file, the original's values.
#![cfg(not(oracle_unavailable))]

use openswos_career_params_json_resource::{
    CareerParamsJsonFormat, PerDivisionKnob, SignedKnob, UnsignedKnob,
};
use openswos_common::Importer;
use openswos_core::career::params::{CareerParams, DIVISIONS};
use openswos_oracle::Oracle;
use proptest::prelude::*;
use std::path::PathBuf;

/// Values at the clamps' edges (`CAREER_MAX_SEASONS`, the capacities' original and most, the
/// refill's most, a chance's 256), and either side of them.
const EDGES: [u16; 22] = [
    0, 1, 2, 3, 4, 5, 10, 11, 14, 15, 16, 20, 21, 39, 40, 41, 45, 46, 255, 256, 257, 432,
];

/// The pool capacity's most and either side of it.
const POOL_EDGES: [u16; 4] = [431, 433, 50_000, 50_001];

/// The most values a per-division knob is drawn with.
const MOST_VALUES: usize = 6;

/// A note's key.
const NOTE: &str = "_note";

/// An unsigned value: any, or at an edge.
fn unsigned() -> impl Strategy<Value = u16> {
    prop_oneof![
        2 => any::<u16>(),
        3 => prop::sample::select(EDGES.to_vec()),
        1 => prop::sample::select(POOL_EDGES.to_vec()),
    ]
}

/// A file's members, as their text: each knob set or not, a note now and then.
fn members() -> impl Strategy<Value = Vec<String>> {
    let unsigned_knobs = prop::collection::vec(
        prop::option::weighted(0.5, unsigned()),
        UnsignedKnob::ALL.len(),
    );
    let signed_knobs = prop::collection::vec(
        prop::option::weighted(0.5, any::<i16>()),
        SignedKnob::ALL.len(),
    );
    let division_knobs = prop::collection::vec(
        prop::option::weighted(0.6, prop::collection::vec(unsigned(), 0..=MOST_VALUES)),
        PerDivisionKnob::ALL.len(),
    );
    (unsigned_knobs, signed_knobs, division_knobs, 0..3usize)
        .prop_map(|(unsigned, signed, divisions, notes)| {
            let mut members: Vec<String> = Vec::new();
            for (knob, value) in UnsignedKnob::ALL.iter().zip(unsigned) {
                members.extend(value.map(|value| format!("\"{}\": {value}", knob.key())));
            }
            for (knob, value) in SignedKnob::ALL.iter().zip(signed) {
                members.extend(value.map(|value| format!("\"{}\": {value}", knob.key())));
            }
            for (knob, values) in PerDivisionKnob::ALL.iter().zip(divisions) {
                members.extend(values.map(|values| {
                    let values: Vec<String> = values.iter().map(u16::to_string).collect();
                    format!("\"{}\": [{}]", knob.key(), values.join(", "))
                }));
            }
            members.extend((0..notes).map(|note| format!("\"{NOTE}{note}\": \"a note\"")));
            members
        })
        .prop_shuffle()
}

/// A file's text: its members, or now and then nothing.
fn text() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        20 => members().prop_map(|members| format!("{{\n  {}\n}}\n", members.join(",\n  "))),
        1 => Just(String::new()),
    ]
    .prop_map(String::into_bytes)
}

/// `params`' value of the field `name` (a per-division knob's as `name[division]`).
fn value(params: &CareerParams, name: &str) -> Option<i64> {
    if let Some(knob) = UnsignedKnob::from_key(name) {
        return Some(params.unsigned(knob).into());
    }
    if let Some(knob) = SignedKnob::from_key(name) {
        return Some(params.signed(knob).into());
    }
    let (key, division) = name.strip_suffix(']')?.split_once('[')?;
    let division: usize = division.parse().ok()?;
    let knob = PerDivisionKnob::from_key(key)?;
    params
        .per_division(knob)
        .get(division)
        .map(|&value| value.into())
}

/// The folder the oracle's data files are put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_params")
}

/// Each field of `ours` is upstream's of the same name, and upstream's are every knob of ours.
fn assert_alike(ours: &CareerParams, theirs: &[(&str, i64)]) -> Result<(), TestCaseError> {
    let fields =
        UnsignedKnob::ALL.len() + SignedKnob::ALL.len() + PerDivisionKnob::ALL.len() * DIVISIONS;
    prop_assert_eq!(
        theirs.len(),
        fields,
        "every field of upstream's is a knob of ours"
    );
    for &(name, theirs) in theirs {
        prop_assert_eq!(value(ours, name), Some(theirs), "{}", name);
    }
    Ok(())
}

#[test]
fn world_1996_97_s_params_are_upstream_s_and_the_original_s() {
    let text = std::fs::read(openswos_test_utils::career_params_path()).expect("its params");
    let document = CareerParamsJsonFormat::import(&text).expect("a params file");
    let ours = CareerParams::of(Some(&document));
    assert_eq!(ours, CareerParams::default(), "the original's");
    let theirs = Oracle::lock().load_career_params(&folder(), &text);
    assert_alike(&ours, &theirs).expect("upstream's");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_career_s_params_are_upstream_s(text in text()) {
        let ours = if text.is_empty() {
            CareerParams::of(None)
        } else {
            let document = CareerParamsJsonFormat::import(&text).expect("a params file");
            CareerParams::of(Some(&document))
        };
        let theirs = Oracle::lock().load_career_params(&folder(), &text);
        assert_alike(&ours, &theirs)?;
    }
}
