//! src/sim_state.c: the match state's registry, its regions and their portable encoding.

use std::ffi::CStr;

use super::bindings::sim_state_c as sim;
use crate::match_state::SimRegion;

/// Every region of the registry, in order.
pub(crate) fn regions() -> Vec<SimRegion> {
    // SAFETY: the registry is a static array of `g_simStateRegionCount` regions, each name a
    // static string, each layout a static one of `fieldCount` fields.
    unsafe {
        let count = usize::try_from(sim::g_simStateRegionCount).unwrap_or_default();
        (0..count)
            .map(|index| {
                let region = (&raw const sim::g_simStateRegions)
                    .cast::<sim::SimStateRegion>()
                    .add(index)
                    .read();
                let at = i32::try_from(index).expect("512 regions");
                let error = sim::SimState_LayoutError(at);
                let layout = region.layout.read();
                let runs = std::slice::from_raw_parts(
                    layout.fields,
                    usize::try_from(layout.fieldCount).unwrap_or_default(),
                )
                .iter()
                .map(|field| (field.type_, field.count, field.kind))
                .collect();
                SimRegion {
                    name: CStr::from_ptr(region.name).to_string_lossy().into_owned(),
                    size: region.size,
                    flags: region.flags,
                    portable: sim::SimState_RegionPortableSize(at),
                    error: (!error.is_null())
                        .then(|| CStr::from_ptr(error).to_string_lossy().into_owned()),
                    runs,
                    elements: region.size / layout.stride,
                }
            })
            .collect()
    }
}

/// `bytes` loaded as the regions of `tiers` (`SimState_LoadPortable`), the match having a long
/// bench and a mod's words or not; then saved back (`SimState_SavePortable`) and hashed
/// (`SimState_Hash`): none when upstream refuses them.
pub(crate) fn load_save(
    bytes: &[u8],
    tiers: u32,
    (long_bench, mod_words): (bool, bool),
) -> Option<(Vec<u8>, u64)> {
    set_optional(long_bench, mod_words);
    // SAFETY: the buffers are the sizes upstream states for `tiers`; the load reads that many
    // bytes, the save writes that many.
    unsafe {
        let size = usize::try_from(sim::SimState_PortableSize(tiers)).unwrap_or_default();
        if bytes.len() != size || sim::SimState_LoadPortable(bytes.as_ptr(), tiers) != 0 {
            return None;
        }
        let mut saved = vec![0; size];
        sim::SimState_SavePortable(saved.as_mut_ptr(), tiers);
        Some((saved, sim::SimState_Hash(tiers)))
    }
}

/// The registry's layout hash (`SimState_LayoutHash`), a mod's words in the state or not.
pub(crate) fn layout_hash(mod_words: bool) -> u64 {
    set_optional(false, mod_words);
    // SAFETY: a pure read of the registry.
    unsafe { sim::SimState_LayoutHash() }
}

// The match state's globals that upstream defines in the units the oracle does not compile
// yet (each joins its unit: M6). Their sizes are upstream's; their contents a test's.

/// A long bench's places past the game's 16, a team's (`LB_EXTRA_PLACES`).
const LB_EXTRA_PLACES: usize = 10;

/// A player's in-match record's bytes (`PlayerInfo`).
const PLAYER_INFO: usize = 61;

/// The match input latch's bytes (`MatchInputLatch`: two bench buttons held, two pending, two
/// keys held).
const INPUT_LATCH: usize = 6;

/// A gameplay mod's match words (`MOD_MATCH_WORDS`).
const MOD_MATCH_WORDS: usize = 32;

/// The highlight ring's bytes (`GOAL_RING_BYTES`, the SDL build's).
const GOAL_RING_BYTES: usize = 38_000;

/// The sprites the animation gate keeps (`SPRITE_ANIMVIS_MAX`).
const SPRITE_ANIMVIS_MAX: usize = 128;

/// The crowd animation's random table's bytes.
const ANIM_PATTERNS_RANDOM: usize = 64;

/// A world's stoppage time's bytes, words and longs (src/stoppage.c).
const STOPPAGE_BYTES: usize = 8;

/// See [`STOPPAGE_BYTES`].
const STOPPAGE_WORDS: usize = 2;

/// See [`STOPPAGE_BYTES`].
const STOPPAGE_LONGS: usize = 3;

/// src/animated_patterns.c `_animPatternsRandomTable`.
#[unsafe(no_mangle)]
pub(crate) static mut _animPatternsRandomTable: [u8; ANIM_PATTERNS_RANDOM] =
    [0; ANIM_PATTERNS_RANDOM];

/// src/bench_subs.c `_benchPickTeamCounter`.
#[unsafe(no_mangle)]
pub(crate) static mut _benchPickTeamCounter: u16 = 0;

/// src/long_bench.c `g_lbExtra` (`PlayerInfo[2][LB_EXTRA_PLACES]`).
#[unsafe(no_mangle)]
pub(crate) static mut g_lbExtra: [u8; 2 * LB_EXTRA_PLACES * PLAYER_INFO] =
    [0; 2 * LB_EXTRA_PLACES * PLAYER_INFO];

/// src/long_bench.c `g_lbNameLenCopy`.
#[unsafe(no_mangle)]
pub(crate) static mut g_lbNameLenCopy: [u8; 2 * LB_EXTRA_PLACES] = [0; 2 * LB_EXTRA_PLACES];

/// src/long_bench.c `g_lbOrdinals`.
#[unsafe(no_mangle)]
pub(crate) static mut g_lbOrdinals: [u8; 2 * LB_EXTRA_PLACES] = [0; 2 * LB_EXTRA_PLACES];

/// src/match_step.c `g_matchInputLatch`.
#[unsafe(no_mangle)]
pub(crate) static mut g_matchInputLatch: [u8; INPUT_LATCH] = [0; INPUT_LATCH];

/// src/mod_hooks.c `g_modMatchWords`.
#[unsafe(no_mangle)]
pub(crate) static mut g_modMatchWords: [u32; MOD_MATCH_WORDS] = [0; MOD_MATCH_WORDS];

/// src/highlight.c `_goalBase`.
#[unsafe(no_mangle)]
pub(crate) static mut _goalBase: [u8; GOAL_RING_BYTES] = [0; GOAL_RING_BYTES];

/// src/sprites.c `g_spriteAnimVisible`.
#[unsafe(no_mangle)]
pub(crate) static mut g_spriteAnimVisible: [*const std::ffi::c_void; SPRITE_ANIMVIS_MAX] =
    [std::ptr::null(); SPRITE_ANIMVIS_MAX];

/// src/sprites.c `g_spriteAnimVisibleCount`.
#[unsafe(no_mangle)]
pub(crate) static mut g_spriteAnimVisibleCount: i16 = 0;

/// src/stoppage.c `g_stoppageB`.
#[unsafe(no_mangle)]
pub(crate) static mut g_stoppageB: [u8; STOPPAGE_BYTES] = [0; STOPPAGE_BYTES];

/// src/stoppage.c `g_stoppageW`.
#[unsafe(no_mangle)]
pub(crate) static mut g_stoppageW: [u16; STOPPAGE_WORDS] = [0; STOPPAGE_WORDS];

/// src/stoppage.c `g_stoppageL`.
#[unsafe(no_mangle)]
pub(crate) static mut g_stoppageL: [u32; STOPPAGE_LONGS] = [0; STOPPAGE_LONGS];

/// src/game_state.c `_teamSwitchCounter`.
#[unsafe(no_mangle)]
pub(crate) static mut _teamSwitchCounter: u16 = 0;

/// Whether the match has a long bench (its regions in the state), as a test sets it.
static mut LONG_BENCH: bool = false;

/// Whether a gameplay mod keeps match words (its region in the state), as a test sets it.
static mut MOD_WORDS: bool = false;

/// src/long_bench.c `LongBench_On`: the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LongBench_On() -> i32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    i32::from(unsafe { LONG_BENCH })
}

/// src/mod_hooks.c `ModHooks_MatchWordsUsed`: the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_MatchWordsUsed() -> i32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    i32::from(unsafe { MOD_WORDS })
}

/// Whether the match has a long bench and a mod's words: the regions they bring.
pub(crate) fn set_optional(long_bench: bool, mod_words: bool) {
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        LONG_BENCH = long_bench;
        MOD_WORDS = mod_words;
    }
}

/// src/animated_patterns.c `AnimatedPatterns_SyncTileMirror`: the renderer's mirror of the fan
/// tiles a load rebuilds; the oracle draws nothing.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn AnimatedPatterns_SyncTileMirror(_first: i32, _count: i32) {}
