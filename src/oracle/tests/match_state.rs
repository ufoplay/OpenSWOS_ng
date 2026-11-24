//! `openswos_core::match_engine::state` against upstream's src/sim_state.c: the registry's
//! regions (names, portable sizes, tiers) and its layout hash alike; random states (every run's
//! bytes random, every pointer a random identity of its kind, a fan tile slot a random tile's,
//! a long bench and a mod's words or not, the SIM tier, the VIEW tier or both) loaded and saved
//! back by upstream and decoded and encoded by ours, the bytes and the checksums alike; a state
//! with an identity that resolves to nothing refused by both.
#![cfg(not(oracle_unavailable))]

use openswos_core::match_engine::ids::FrameArray;
use openswos_core::match_engine::state::{MatchState, Shape, Tiers, layout_hash, regions};
use openswos_oracle::Oracle;
use openswos_oracle::match_state::SimRegion;
use proptest::prelude::*;

/// `SIM_FIELD_POINTER`.
const POINTER: u8 = 3;

/// `SIM_FIELD_TILE_SLOT`.
const TILE: u8 = 4;

/// A run's bytes per count: bytes, words, longs, (pointer: 4), (tile: 4), local words, local
/// longs.
const WIDTHS: [usize; 7] = [1, 2, 4, 4, 4, 2, 4];

/// `SIM_VIEW`.
const VIEW: u32 = 0x2;

/// `SIM_OPTIONAL`.
const OPTIONAL: u32 = 0x8;

/// `SIM_LONGBENCH`.
const LONG_BENCH: u32 = 0x10;

/// The sprites' table's slots, its sentinel's past them.
const SPRITE_SLOTS: u32 = 104;

/// The highlight ring's bytes.
const RING: u32 = 38_000;

/// The pitch's tiles.
const TILES: u32 = 2310;

/// The tactics records and their bytes.
const TACTICS: (u32, u32) = (19, 370);

/// The shot-chance tables: the outfield players' and 8 goalkeepers'.
const SHOT_CHANCES: u32 = 9;

/// The animation tables.
const ANIM_TABLES: u32 = 33;

/// The null identity, the sentinel's, the unknown's.
const NULL: u32 = 0;

/// See [`NULL`].
const SENTINEL: u32 = u32::MAX;

/// See [`NULL`].
const UNKNOWN: u32 = u32::MAX - 1;

/// A tiny generator of the random bytes (xorshift64*): a state is 50 kB, too many for
/// proptest's own.
struct Bytes(u64);

impl Bytes {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn word(&mut self) -> u32 {
        let [.., a, b, c, d] = self.next().to_be_bytes();
        u32::from_be_bytes([a, b, c, d])
    }
}

/// A random identity of pointer kind `kind`: now and then null or the sentinel.
fn identity(kind: u8, random: &mut Bytes) -> u32 {
    let (pick, object_pick, element_pick) = (random.word(), random.word(), random.word());
    match pick % 16 {
        0 => return NULL,
        1 => return SENTINEL,
        _ => {}
    }
    let (object, element) = match kind {
        1 => (object_pick % SPRITE_SLOTS, 0),
        2..=4 => (object_pick % 2, 0),
        5 => (0, element_pick % (SPRITE_SLOTS + 1)),
        6 => (object_pick % SHOT_CHANCES, 0),
        7 => (object_pick % ANIM_TABLES, 0),
        8 => {
            let arrays = u32::try_from(FrameArray::ALL.len()).expect("268");
            let array = object_pick % arrays;
            let (_, length) = FrameArray::ALL[usize::try_from(array).expect("268")].info();
            (array, element_pick % u32::from(length))
        }
        9 => (0, element_pick % (RING + 1)),
        10 => (object_pick % TACTICS.0, element_pick % TACTICS.1),
        _ => panic!("no kind {kind}"),
    };
    (object << 16 | element) + 1
}

/// Whether region flags `flags` are in a state of `tiers` and `shape`.
fn active(flags: u32, tiers: u32, shape: Shape) -> bool {
    let tier = if flags & VIEW != 0 { 2 } else { 1 };
    (flags & OPTIONAL == 0 || shape.mod_words)
        && (flags & LONG_BENCH == 0 || shape.long_bench)
        && tiers & tier != 0
}

/// Random portable bytes of `regions` for `tiers` and `shape`, and where each pointer's
/// identity is.
fn random_state(
    regions: &[SimRegion],
    tiers: u32,
    shape: Shape,
    random: &mut Bytes,
) -> (Vec<u8>, Vec<usize>) {
    let (mut bytes, mut pointers) = (Vec::new(), Vec::new());
    for region in regions {
        if !active(region.flags, tiers, shape) {
            continue;
        }
        for _ in 0..region.elements {
            for &(kind, count, pointer) in &region.runs {
                match kind {
                    POINTER => {
                        pointers.push(bytes.len());
                        bytes.extend(identity(pointer, random).to_be_bytes());
                    }
                    TILE => bytes.extend((random.word() % (TILES + 1)).to_be_bytes()),
                    _ => {
                        let width = WIDTHS[usize::from(kind)];
                        for _ in 0..usize::from(count) * width {
                            bytes.push(random.word().to_be_bytes()[0]);
                        }
                    }
                }
            }
        }
    }
    (bytes, pointers)
}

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
        let (bytes, _) = random_state(&regions, tiers, shape, &mut Bytes(seed));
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
        let (mut bytes, pointers) = random_state(&regions, 3, shape, &mut Bytes(seed));
        let at = pointers[pick % pointers.len()];
        bytes[at..at + 4].copy_from_slice(&broken.to_be_bytes());
        prop_assert_eq!(oracle.sim_load_save(&bytes, 3, (false, false)), None);
        prop_assert!(MatchState::from_portable(&bytes, Tiers::ALL, shape).is_err());
    }
}
