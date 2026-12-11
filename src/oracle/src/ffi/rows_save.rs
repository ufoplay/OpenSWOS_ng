//! src/save_format_json.c's calendar and record rows (M8 #6k3e: `retired_rows`,
//! `season_extra_lines`): upstream's career save writer over the oracle's career globals with the
//! rows a test adds (src/career_teams.c's `RetiredRows_Add`; src/season_extra.c's
//! `SeasonExtra_Add`, `SeasonExtra_Freeze`, renamed `upstream_*`), its stubs of those reaching
//! upstream's meanwhile ([`season_start::LIVE_EXTRAS`]), and its loader's rows read back; none
//! before and after.

use std::ffi::{CStr, CString, c_char};
use std::sync::atomic::Ordering;

use super::bindings::career_teams_c as teams;
use super::bindings::season_extra_c as extra;
use super::{first_season_cup, save, season_start};
use crate::rows_save::{RetiredRaw, RowsLoaded, RowsParts};

/// A name as a C string, cut at its first zero byte.
fn c_name(name: &[u8]) -> CString {
    let name = name.split(|&byte| byte == 0).next().unwrap_or_default();
    CString::new(name).expect("no zero byte")
}

/// No rows, the stubs their own.
fn clear() {
    season_start::LIVE_EXTRAS.store(false, Ordering::Relaxed);
    // SAFETY: upstream's resets of globals the lock's holder owns.
    unsafe {
        teams::RetiredRows_Reset();
        extra::upstream_SeasonExtra_Reset();
    }
}

/// No retired rows.
pub(crate) fn reset_retired() {
    // SAFETY: upstream's reset of a global the lock's holder owns.
    unsafe { teams::RetiredRows_Reset() };
}

/// `parts`' rows added in turn.
fn add(parts: &RowsParts) {
    for row in &parts.retired {
        let long = c_name(&row.long);
        let short = row.short.as_deref().map(c_name);
        // SAFETY: upstream's add over a global the lock's holder owns; the names are C strings
        // (a null short one upstream's none).
        unsafe {
            teams::RetiredRows_Add(
                row.slot,
                row.season,
                row.key,
                long.as_ptr(),
                short
                    .as_ref()
                    .map_or(std::ptr::null(), |short| short.as_ptr()),
            );
        }
    }
    for line in &parts.extras {
        let name = c_name(&line.name);
        // SAFETY: upstream's adds over a global the lock's holder owns; the name a C string.
        unsafe {
            if line.freeze {
                extra::upstream_SeasonExtra_Freeze(line.season, name.as_ptr(), line.code);
            } else {
                extra::upstream_SeasonExtra_Add(line.season, name.as_ptr(), line.code);
            }
        }
    }
}

/// A C string's bytes.
///
/// # Safety
///
/// `text` is a C string.
unsafe fn bytes_of(text: *const c_char) -> Vec<u8> {
    // SAFETY: the caller's.
    unsafe { CStr::from_ptr(text) }.to_bytes().to_vec()
}

/// The retired rows read, oldest first.
pub(crate) fn read_retired() -> Vec<RetiredRaw> {
    // SAFETY: upstream's reads of a global the lock's holder owns; each row's names its C strings.
    unsafe {
        (0..teams::RetiredRows_Count())
            .filter_map(|at| {
                let (mut slot, mut season, mut key) = (0, 0, 0);
                let (mut long, mut short) = (std::ptr::null(), std::ptr::null());
                (teams::RetiredRows_At(at, &mut slot, &mut season, &mut key, &mut long, &mut short)
                    != 0)
                    .then(|| RetiredRaw {
                        slot,
                        season,
                        key,
                        long: bytes_of(long),
                        short: bytes_of(short),
                    })
            })
            .collect()
    }
}

/// See [`crate::Oracle::write_rows_save`].
pub(crate) fn write(parts: &RowsParts) -> Result<Vec<u8>, i16> {
    clear();
    add(parts);
    season_start::LIVE_EXTRAS.store(true, Ordering::Relaxed);
    let bytes = save::write_career();
    clear();
    bytes
}

/// See [`crate::Oracle::load_rows_save`].
pub(crate) fn load(bytes: &[u8]) -> Result<(i16, RowsLoaded), u16> {
    clear();
    season_start::LIVE_EXTRAS.store(true, Ordering::Relaxed);
    let result = save::load_career(bytes);
    let loaded = RowsLoaded {
        retired: read_retired(),
        lines: first_season_cup::read_lines(),
    };
    clear();
    result.map(|result| (result, loaded))
}
