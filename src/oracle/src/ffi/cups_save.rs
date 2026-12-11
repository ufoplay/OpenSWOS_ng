//! src/save_format_json.c's cups' sections (M8 #6k2: `world_cups`, `world_cupd`,
//! `world_supercup`, `cup_record`, `euro_title_holders`, `ic2026`): upstream's career save
//! writer over the oracle's career globals with the parts a test writes (src/world_cups.c's
//! `g_worldCups`, src/world_cupd.c's `g_worldCupD`, the oracle's `g_worldSuperCup`,
//! `g_cupRecord` and `g_ic2026`, the European title holders), in World 2026-27 (`World_Current`
//! answering it, `World_SuperCups` and `World_CupD` the test's), and its loader's parts read back;
//! the parts zero before and after (the loader's resets, stubbed but for `WorldCups_Reset`, as
//! they leave them).

use super::bindings::cup_record_c as record;
use super::bindings::ic2026_c as ic;
use super::bindings::uefa_coef_c as glue;
use super::bindings::world_cupd_c as cupd;
use super::bindings::world_cups_c as cups;
use super::bindings::world_supercup_c as sc;
use super::{cup_record, first_season_cup, level_cup, national_cups, save, season_start};
use super::{stubs, super_cup};
use crate::cups_save::CupsParts;

/// The parts zero, upstream's own copies of the Super Cups', summary's and first season's cup's
/// states too.
fn clear() {
    // SAFETY: plain writes of globals the lock's holder owns; integers-only records, all 0 a
    // valid value of each.
    unsafe {
        cups::g_worldCups = std::mem::zeroed();
        cupd::g_worldCupD = std::mem::zeroed();
        save::g_worldSuperCup = std::mem::zeroed();
        sc::upstream_g_worldSuperCup = std::mem::zeroed();
        save::g_cupRecord = std::mem::zeroed();
        record::upstream_g_cupRecord = std::mem::zeroed();
        season_start::g_ic2026 = std::mem::zeroed();
        ic::upstream_g_ic2026 = std::mem::zeroed();
        glue::_euroCupTitleHolderTeamId = 0;
        glue::_cupWinnersCupTitleHolderTeamId = 0;
        glue::_uefaCupTitleHolderTeamId = 0;
    }
}

/// `parts` written: through the components' writers into upstream's own copies, then into the
/// save's.
fn set(parts: &CupsParts) {
    national_cups::write_state(&parts.cups);
    level_cup::write_cup(&parts.level_cup);
    super_cup::write_state(&parts.super_cups);
    first_season_cup::write_state(&parts.first_season_cup);
    // SAFETY: the lock's holder owns the summary's copy; plain copies and writes of globals it
    // owns.
    unsafe {
        cup_record::write(&parts.summary);
        save::g_worldSuperCup = sc::upstream_g_worldSuperCup;
        save::g_cupRecord = record::upstream_g_cupRecord;
        season_start::g_ic2026 = ic::upstream_g_ic2026;
        [
            glue::_euroCupTitleHolderTeamId,
            glue::_cupWinnersCupTitleHolderTeamId,
            glue::_uefaCupTitleHolderTeamId,
        ] = parts.holders;
    }
}

/// The parts now: the save's copies through upstream's own into the components' readers.
fn read() -> CupsParts {
    // SAFETY: plain copies and reads of globals the lock's holder owns.
    unsafe {
        sc::upstream_g_worldSuperCup = save::g_worldSuperCup;
        record::upstream_g_cupRecord = save::g_cupRecord;
        ic::upstream_g_ic2026 = season_start::g_ic2026;
        CupsParts {
            cups: national_cups::read_state(),
            level_cup: level_cup::read_cup(),
            super_cups: super_cup::read_state(),
            summary: cup_record::read(),
            holders: [
                glue::_euroCupTitleHolderTeamId,
                glue::_cupWinnersCupTitleHolderTeamId,
                glue::_uefaCupTitleHolderTeamId,
            ],
            first_season_cup: first_season_cup::read_state(),
        }
    }
}

/// See [`crate::Oracle::write_cups_save`].
pub(crate) fn write(parts: &CupsParts, super_cups: i32, level: bool) -> Result<Vec<u8>, i16> {
    clear();
    set(parts);
    // SAFETY: a plain read and write of a global the lock's holder owns, put back after.
    let world = unsafe { stubs::WORLD };
    // SAFETY: as above.
    unsafe { stubs::WORLD = stubs::WORLD_2627 };
    *save::SAVED_CUPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((super_cups, level));
    let bytes = save::write_career();
    *save::SAVED_CUPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    // SAFETY: as above.
    unsafe { stubs::WORLD = world };
    clear();
    bytes
}

/// See [`crate::Oracle::load_cups_save`].
pub(crate) fn load(bytes: &[u8]) -> Result<(i16, CupsParts), u16> {
    clear();
    let result = save::load_career(bytes);
    let parts = read();
    clear();
    result.map(|result| (result, parts))
}
