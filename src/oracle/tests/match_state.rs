//! `openswos_core::match_engine::state` against upstream's src/sim_state.c: the registry's
//! regions (names, portable sizes, tiers) and its layout hash alike; random states (every run's
//! bytes random, every pointer a random identity of its kind, a fan tile slot a random tile's,
//! a long bench and a mod's words or not, the SIM tier, the VIEW tier or both) loaded and saved
//! back by upstream and decoded and encoded by ours, the bytes and the checksums alike; a state
//! with an identity that resolves to nothing refused by both.
#![cfg(not(oracle_unavailable))]

use openswos_core::match_engine::state::{MatchState, Shape, Tiers, layout_hash, regions};
use openswos_oracle::Oracle;
use proptest::prelude::*;

mod match_harness;

use match_harness::{Bytes, UNKNOWN, VIEW, random_bytes};

fn tiers_of(bits: u32) -> Tiers {
    match bits {
        1 => Tiers::SIM,
        2 => Tiers::VIEW,
        _ => Tiers::ALL,
    }
}

#[test]
fn the_regions_are_upstream_s() {
    let mut oracle = Oracle::lock();
    let upstream = oracle.sim_regions();
    let ours = regions();
    assert_eq!(ours.len(), upstream.len());
    for (&(name, portable, view), region) in ours.iter().zip(&upstream) {
        assert_eq!(name, region.name);
        assert_eq!(portable, region.portable, "{name}");
        assert_eq!(view, region.flags & VIEW != 0, "{name}");
        assert_eq!(region.error, None, "{name}");
    }
    for mod_words in [false, true] {
        assert_eq!(
            layout_hash(mod_words),
            oracle.sim_layout_hash(mod_words),
            "mod words {mod_words}"
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_state_saves_as_upstream_s(
        seed in 1..u64::MAX,
        tiers in 1u32..=3,
        long_bench in any::<bool>(),
        mod_words in any::<bool>(),
    ) {
        let shape = Shape { long_bench, mod_words };
        let mut oracle = Oracle::lock();
        let regions = oracle.sim_regions();
        let (bytes, _) = random_bytes(&regions, tiers, shape, &mut Bytes(seed));
        let (saved, hash) = oracle
            .sim_load_save(&bytes, tiers, (long_bench, mod_words))
            .expect("a state upstream loads");
        let ours = MatchState::from_portable(&bytes, tiers_of(tiers), shape)
            .expect("a state ours loads");
        prop_assert!(ours.to_portable(tiers_of(tiers)) == saved, "the saved bytes differ");
        prop_assert_eq!(ours.hash(tiers_of(tiers)), hash);
        let again = MatchState::from_portable(&saved, tiers_of(tiers), shape)
            .expect("its own save");
        prop_assert_eq!(again, ours);
    }

    #[test]
    fn an_identity_of_nothing_is_refused_by_both(
        seed in 1..u64::MAX,
        pick in any::<usize>(),
        broken in prop_oneof![Just(UNKNOWN), Just(0x7FFF_0001u32), Just(0xFFFF_0000u32)],
    ) {
        let shape = Shape::default();
        let mut oracle = Oracle::lock();
        let regions = oracle.sim_regions();
        let (mut bytes, pointers) = random_bytes(&regions, 3, shape, &mut Bytes(seed));
        let at = pointers[pick % pointers.len()];
        bytes[at..at + 4].copy_from_slice(&broken.to_be_bytes());
        prop_assert_eq!(oracle.sim_load_save(&bytes, 3, (false, false)), None);
        prop_assert!(MatchState::from_portable(&bytes, Tiers::ALL, shape).is_err());
    }
}
