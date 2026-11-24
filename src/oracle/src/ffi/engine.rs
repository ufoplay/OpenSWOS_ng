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
