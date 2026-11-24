//! What the match engine's units reference outside the engine and the oracle does not compile:
//! the platform, rendering, audio output, input, netplay, the rigs, mods' hooks and the career's
//! globals the engine reads. A stub function does nothing and answers 0 (on the oracle's x86-64
//! and aarch64 targets, 0 in the return register is any integer's or pointer's 0, and a void
//! function's caller reads nothing); a global is zeroed, as large as upstream's.

/// The highlight ring's bytes (`GOAL_RING_BYTES`, the SDL build's).
const GOAL_RING_BYTES: usize = 38_000;

/// The pitch's tiles (`PITCH_POINTER_COUNT`).
const PITCH_POINTERS: usize = 2310;

/// src/swos_amiga_data_stubs.c `_goalBase`: the highlight ring.
#[unsafe(no_mangle)]
pub(crate) static mut _goalBase: [u8; GOAL_RING_BYTES] = [0; GOAL_RING_BYTES];

/// src/pitch.c `_s_pitchFullPtrs`: the renderer's mirror of the pitch's tiles.
#[unsafe(no_mangle)]
pub(crate) static mut _s_pitchFullPtrs: [*mut u8; PITCH_POINTERS] =
    [std::ptr::null_mut(); PITCH_POINTERS];

/// A world's match rules on (`WRULE_*` bits), as a test sets them.
static mut WORLD_RULES: u32 = 0;

/// `rules` (`WRULE_*` bits) as [`WorldRules_On`] answers them.
pub(crate) fn set_world_rules(rules: u32) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { WORLD_RULES = rules };
}

/// Whether a world's match rule `rule` is on (src/world_rules.c `WorldRules_On`): the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_On(rule: i32) -> i32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    let rules = unsafe { WORLD_RULES };
    u32::try_from(rule)
        .ok()
        .and_then(|rule| rules.checked_shr(rule))
        .map_or(0, |bits| i32::from(bits & 1 != 0))
}

/// A gameplay mod's event (src/mod_match.c `ModMatch_Event`): no mod plays in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_Event() {}

/// A gameplay mod's player index (src/mod_match.c `ModMatch_PlayerIndex`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_PlayerIndex() -> i32 {
    0
}
