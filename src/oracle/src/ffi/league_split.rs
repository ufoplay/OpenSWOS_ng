//! src/league_split.c's state outside the competition: the career league's head-to-head
//! points (`g_leagueSplitH2H`), and its statics through the oracle's accessors of them
//! (`units.toml`'s `statics`, written by build.rs).

use std::ffi::c_void;

use super::bindings::league_split_c as split;
use super::{stubs, tables};
use crate::split::{HEAD_TO_HEAD, SplitStatics};

unsafe extern "C" {
    /// The address of `s_simH2H` (`uint8_t[64]`).
    #[link_name = "oracle_static_league_split_s_simH2H"]
    fn simulated_head_to_head() -> *mut c_void;
    /// The address of `s_pend` (`uint8_t`).
    #[link_name = "oracle_static_league_split_s_pend"]
    fn pending() -> *mut c_void;
    /// The address of `s_end` (`uint8_t`).
    #[link_name = "oracle_static_league_split_s_end"]
    fn ended() -> *mut c_void;
    /// The address of `s_walking` (`uint8_t`).
    #[link_name = "oracle_static_league_split_s_walking"]
    fn walking() -> *mut c_void;
}

/// The statics now.
pub(crate) fn statics() -> SplitStatics {
    // SAFETY: plain reads of globals the lock's holder owns, each of the type its accessor's
    // comment states.
    unsafe {
        SplitStatics {
            career: split::g_leagueSplitH2H,
            simulated: simulated_head_to_head().cast::<[u8; HEAD_TO_HEAD]>().read(),
            pending: pending().cast::<u8>().read(),
            ended: ended().cast::<u8>().read(),
            walking: walking().cast::<u8>().read(),
        }
    }
}

/// The statics set to `statics`.
pub(crate) fn set_statics(statics: &SplitStatics) {
    // SAFETY: plain writes to globals the lock's holder owns, each of the type its accessor's
    // comment states.
    unsafe {
        split::g_leagueSplitH2H = statics.career;
        simulated_head_to_head()
            .cast::<[u8; HEAD_TO_HEAD]>()
            .write(statics.simulated);
        pending().cast::<u8>().write(statics.pending);
        ended().cast::<u8>().write(statics.ended);
        walking().cast::<u8>().write(statics.walking);
    }
}

/// World 2026-27's split divisions' tables, `World_Current` answering World 2026-27 for the
/// read alone.
pub(crate) fn world_2627_tables() -> Vec<(u8, u8, Vec<u8>)> {
    // SAFETY: a plain read of a global the lock's holder owns.
    let world = unsafe { stubs::WORLD };
    // SAFETY: a plain write of it, put back after the read.
    unsafe { stubs::WORLD = stubs::WORLD_2627 };
    let splits = tables::league_splits();
    // SAFETY: the world it had put back.
    unsafe { stubs::WORLD = world };
    splits
        .into_iter()
        .map(|split| (split.country, split.division, split.table))
        .collect()
}

/// The statics at the process's start (all 0).
pub(super) fn reset() {
    set_statics(&SplitStatics::default());
}
