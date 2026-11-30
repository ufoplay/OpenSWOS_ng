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
/// bench and a mod's words or not: none when upstream refuses them.
pub(crate) fn load(bytes: &[u8], tiers: u32, (long_bench, mod_words): (bool, bool)) -> Option<()> {
    set_optional(long_bench, mod_words);
    // SAFETY: the load reads the bytes upstream states for `tiers`, `bytes` holds them.
    unsafe {
        let size = usize::try_from(sim::SimState_PortableSize(tiers)).unwrap_or_default();
        (bytes.len() == size && sim::SimState_LoadPortable(bytes.as_ptr(), tiers) == 0)
            .then_some(())
    }
}

/// The regions of `tiers` saved (`SimState_SavePortable`).
pub(crate) fn save(tiers: u32) -> Vec<u8> {
    // SAFETY: the buffer is the size upstream states for `tiers`, the save writes that many.
    unsafe {
        let size = usize::try_from(sim::SimState_PortableSize(tiers)).unwrap_or_default();
        let mut saved = vec![0; size];
        sim::SimState_SavePortable(saved.as_mut_ptr(), tiers);
        saved
    }
}

/// `bytes` loaded as the regions of `tiers`, then saved back and hashed (`SimState_Hash`):
/// none when upstream refuses them.
pub(crate) fn load_save(bytes: &[u8], tiers: u32, shape: (bool, bool)) -> Option<(Vec<u8>, u64)> {
    load(bytes, tiers, shape)?;
    // SAFETY: a pure read of the globals.
    let hash = unsafe { sim::SimState_Hash(tiers) };
    Some((save(tiers), hash))
}

/// The registry's layout hash (`SimState_LayoutHash`), a mod's words in the state or not.
pub(crate) fn layout_hash(mod_words: bool) -> u64 {
    set_optional(false, mod_words);
    // SAFETY: a pure read of the registry.
    unsafe { sim::SimState_LayoutHash() }
}

// The match state's globals that upstream defines in units the oracle does not compile.

/// A gameplay mod's match words (`MOD_MATCH_WORDS`).
const MOD_MATCH_WORDS: usize = 32;

/// A long bench's places past the game's 16 (`LB_GAME_PLACES`): more, and the match has one.
const LB_GAME_PLACES: i16 = 16;

unsafe extern "C" {
    /// The address of src/long_bench.c's `s_places` (`int16_t`).
    #[link_name = "oracle_static_long_bench_s_places"]
    fn long_bench_places() -> *mut std::ffi::c_void;
}

/// src/mod_hooks.c `g_modMatchWords`.
#[unsafe(no_mangle)]
pub(crate) static mut g_modMatchWords: [u32; MOD_MATCH_WORDS] = [0; MOD_MATCH_WORDS];

/// `g_modKeeperDive`'s words as upstream's initializer sets them (src/mod_match.c): no team, not
/// by hand, no dive, a dive high from height 6 (`KEEPER_HEIGHT_NORMAL`), the game's dives 2 and 6
/// to sides 2 and 6, no stick (-1).
const KEEPER_DIVE_START: [i16; 7] = [0, 0, 0, 6, 2, 6, -1];

/// src/mod_match.c `g_modKeeperDive`: the keeper's dive a player chose in an online shoot-out (a
/// region of the state, its seven words), as upstream's initializer sets it.
#[unsafe(no_mangle)]
pub(crate) static mut g_modKeeperDive: [i16; 7] = KEEPER_DIVE_START;

/// Whether a gameplay mod keeps match words (its region in the state), as a test sets it.
static mut MOD_WORDS: bool = false;

/// src/mod_hooks.c `ModHooks_MatchWordsUsed`: the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_MatchWordsUsed() -> i32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    i32::from(unsafe { MOD_WORDS })
}

/// Whether the match has a long bench (a bench of a place past the game's 16) and a mod's
/// words: the regions they bring.
pub(crate) fn set_optional(long_bench: bool, mod_words: bool) {
    // SAFETY: plain writes of globals the lock's holder owns; the accessor gives `s_places`'s
    // address.
    unsafe {
        long_bench_places()
            .cast::<i16>()
            .write(LB_GAME_PLACES + i16::from(long_bench));
        MOD_WORDS = mod_words;
    }
}
