//! The match engine's tests' harness: random match states as upstream's registry lays them out
//! (every run's bytes random, every pointer a random identity of its kind, a fan tile slot a
//! random tile's), and an engine function run on a state on both sides, the states after it
//! compared byte for byte.
#![allow(dead_code)]

use openswos_core::match_engine::ids::FrameArray;
use openswos_core::match_engine::state::{MatchState, Shape, Tiers};
use openswos_game_style::Amiga50Hz;
use openswos_game_style::GameStyle;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{MatchExtra, MatchFn};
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
pub const VIEW: u32 = 0x2;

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
pub const UNKNOWN: u32 = u32::MAX - 1;

/// A tiny generator of the random bytes (xorshift64*): a state is 50 kB, too many for
/// proptest's own.
pub struct Bytes(pub u64);

impl Bytes {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn word(&mut self) -> u32 {
        let [.., a, b, c, d] = self.next().to_be_bytes();
        u32::from_be_bytes([a, b, c, d])
    }
}

/// A random identity of pointer kind `kind`: now and then null or the sentinel.
pub fn identity(kind: u8, random: &mut Bytes) -> u32 {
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
pub fn active(flags: u32, tiers: u32, shape: Shape) -> bool {
    let tier = if flags & VIEW != 0 { 2 } else { 1 };
    (flags & OPTIONAL == 0 || shape.mod_words)
        && (flags & LONG_BENCH == 0 || shape.long_bench)
        && tiers & tier != 0
}

/// Random portable bytes of `regions` for `tiers` and `shape`, and where each pointer's
/// identity is.
pub fn random_bytes(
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

/// A random match state of `shape`: both tiers' random bytes, decoded.
pub fn random_state(oracle: &mut Oracle, seed: u64, shape: Shape) -> MatchState {
    let regions = oracle.sim_regions();
    let mut random = Bytes(seed);
    let (bytes, _) = random_bytes(&regions, 3, shape, &mut random);
    let mut state =
        MatchState::from_portable(&bytes, Tiers::ALL, shape).expect("a random state decodes");
    state.unregistered.overlay_active = u16::try_from(random.word() % 2).expect("a bit");
    state
}

/// `function` run on `state` by upstream and `ours` on ours, the Amiga's game style applied: the
/// states after it alike.
///
/// # Errors
///
/// A test case's failure when upstream refuses the state or the states after differ.
pub fn alike(
    oracle: &mut Oracle,
    state: &MatchState,
    function: MatchFn,
    ours: impl FnOnce(&mut MatchState),
) -> Result<(), TestCaseError> {
    alike_answer(oracle, (state, &Amiga50Hz), function, |state| {
        ours(state);
        0
    })
}

/// `function` run on `state` in game style `style` by upstream and `ours` on ours: the states
/// after it and the answers alike.
///
/// # Errors
///
/// A test case's failure when upstream refuses the state or the states or answers differ.
pub fn alike_answer(
    oracle: &mut Oracle,
    (state, style): (&MatchState, &dyn GameStyle),
    function: MatchFn,
    ours: impl FnOnce(&mut MatchState) -> i64,
) -> Result<(), TestCaseError> {
    let shape = state.shape();
    let extra = MatchExtra {
        overlay_active: state.unregistered.overlay_active,
    };
    let (after, extra, answer) = oracle
        .match_call(
            (&state.to_portable(Tiers::ALL), extra),
            ((shape.long_bench, shape.mod_words), style.code()),
            function,
        )
        .ok_or_else(|| TestCaseError::fail("upstream refuses the state"))?;
    let mut mine = state.clone();
    let mine_answer = ours(&mut mine);
    let mut upstream = MatchState::from_portable(&after, Tiers::ALL, shape)
        .map_err(|error| TestCaseError::fail(format!("upstream's state: {error}")))?;
    upstream.unregistered.overlay_active = extra.overlay_active;
    prop_assert!(mine == upstream, "{function:?}: the states after differ");
    prop_assert_eq!(mine_answer, answer, "{:?}: the answers differ", function);
    Ok(())
}
