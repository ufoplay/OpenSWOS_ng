//! src/league_split.c's state outside the competition: the career league's head-to-head
//! points (`g_leagueSplitH2H`), and its statics through the oracle's accessors of them
//! (`units.toml`'s `statics`, written by build.rs).

use std::ffi::c_void;

use super::bindings::diy_competition_c as diy;
use super::bindings::league_split_c as split;
use super::play::write_competition;
use super::running::IMAGE_LEN;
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
    /// The address of `s_zone` ([`ZoneStatic`]).
    #[link_name = "oracle_static_league_split_s_zone"]
    fn zone() -> *mut c_void;
}

/// `s_zone`'s layout: whether the last zone place found gave one, its place, its scaled place.
#[repr(C)]
struct ZoneStatic {
    /// `ok`.
    ok: u8,
    /// `place`.
    place: u16,
    /// `scaled`.
    scaled: u16,
}

/// What the freeze's `calendar` reads besides the calendar's buffer: its entries' count
/// (`_teamSelectionKeyCacheCount`), the selected teams' controls by ordinal and the career
/// club's (`teamControls`).
pub(crate) fn set_calendar_reads(count: u16, selected: &[u8], career: u8) {
    let set_controls = |team: *mut diy::TeamFileEx, controls: u8| {
        // SAFETY: a plain write to a team record of a global the lock's holder owns.
        unsafe { (*team).team.teamControls = controls };
    };
    for (ordinal, &controls) in selected.iter().enumerate() {
        set_controls(super::draw::loaded(ordinal), controls);
    }
    set_controls((&raw mut diy::_careerTeam).cast(), career);
    // SAFETY: a plain write to a global the stubs own.
    unsafe { stubs::_teamSelectionKeyCacheCount = count };
}

/// The last zone place found: its place and its scaled place, none unless it gave one.
pub(crate) fn zone_state() -> Option<(u16, u16)> {
    // SAFETY: a plain read of a global the lock's holder owns, of `s_zone`'s layout.
    let zone = unsafe { zone().cast::<ZoneStatic>().read() };
    (zone.ok != 0).then_some((zone.place, zone.scaled))
}

/// `LeagueSplit_ZoneFind` of `image` (as `_diyCompetitionStart`), place `place`.
pub(crate) fn zone_find(image: &[u8; IMAGE_LEN], place: u16) -> u16 {
    write_competition(image);
    // SAFETY: the function reads the global just written and the world's splits.
    unsafe { split::LeagueSplit_ZoneFind((&raw const diy::_diyCompetitionStart).cast(), place) }
}

/// `LeagueSplit_ZoneOfTeam` of `image` (as `_diyCompetitionStart`), team `team`: its row and
/// the zones, when it is in zones.
pub(crate) fn zone_of_team(image: &[u8; IMAGE_LEN], team: u16) -> Option<(i32, Vec<u8>)> {
    write_competition(image);
    let mut zones: *const u8 = std::ptr::null();
    let mut count: i32 = 0;
    // SAFETY: the function reads the global just written and the world's splits, and writes
    // the two outputs, read after it: the zones a split table's `count` bytes.
    unsafe {
        let row = split::LeagueSplit_ZoneOfTeam(
            (&raw const diy::_diyCompetitionStart).cast(),
            team,
            &raw mut zones,
            &raw mut count,
        );
        (row >= 0).then(|| {
            let count = usize::try_from(count).expect("a few clubs");
            (row, std::slice::from_raw_parts(zones, count).to_vec())
        })
    }
}

/// `LeagueSplit_ZoneScale` of `zones`, row `row`, count `count`.
pub(crate) fn zone_scale(zones: &[u8], row: i32, count: u16) -> u16 {
    let clubs = i32::try_from(zones.len()).expect("a few clubs");
    assert!((0..clubs).contains(&row), "a row of the zones");
    // SAFETY: the function reads `zones`' bytes, the row among them.
    unsafe { split::LeagueSplit_ZoneScale(zones.as_ptr(), clubs, row, count) }
}

/// `LeagueSplit_ZoneRecord` of code `code`.
pub(crate) fn zone_record(code: i8) -> i8 {
    // SAFETY: the function reads a static the lock's holder owns.
    unsafe { split::LeagueSplit_ZoneRecord(code) }
}

/// `LeagueSplit_InZones` of `image` (as `_diyCompetitionStart`).
pub(crate) fn in_zones(image: &[u8; IMAGE_LEN]) -> bool {
    write_competition(image);
    // SAFETY: the function reads the global just written and the world's splits.
    unsafe { split::LeagueSplit_InZones((&raw const diy::_diyCompetitionStart).cast()) != 0 }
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
        zone().cast::<ZoneStatic>().write(ZoneStatic {
            ok: 0,
            place: 0,
            scaled: 0,
        });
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
