//! src/save_format_json.c's checks of a career save's world (M8 #6k4: `save_world_ok`,
//! `save_national_ok`, static functions called through their addresses): upstream's over a
//! save's bytes in the world a test names (`World_Current` answering it), the national teams'
//! files' first numbers the test's (`_teamsCountryNumbers`' TEAM.080 to TEAM.086); both put back
//! after.

use std::ffi::{c_int, c_void};

use super::bindings::swos_amiga_data_imports_c as imports;
use super::stubs;
use super::tables::TEAM_FILES;
use crate::world_check::NATIONAL_BASES;

unsafe extern "C" {
    /// The address of `save_world_ok` (`int (const uint8_t *, uint32_t)`, static).
    #[link_name = "oracle_static_save_format_json_save_world_ok"]
    fn world_ok() -> *const c_void;
    /// The address of `save_national_ok` (`int (const uint8_t *, uint32_t)`, static).
    #[link_name = "oracle_static_save_format_json_save_national_ok"]
    fn national_ok() -> *const c_void;
}

/// The first of the national teams' files (`CN_EUROPE`, TEAM.080).
const FIRST_NATIONAL_FILE: usize = 80;

/// A check's function.
type Check = unsafe extern "C" fn(*const u8, u32) -> c_int;

/// See [`crate::Oracle::check_save_world`].
pub(crate) fn check(bytes: &[u8], world: u32, bases: [u16; NATIONAL_BASES]) -> (bool, bool) {
    let size = u32::try_from(bytes.len()).expect("a save's size");
    // SAFETY: plain reads and writes of globals the lock's holder owns, put back after; the
    // statics' addresses are the checks' functions, called over the bytes and their size.
    unsafe {
        let numbers = (&raw mut imports::_teamsCountryNumbers).cast::<[u16; TEAM_FILES]>();
        let kept = numbers.read();
        let mut set = kept;
        set[FIRST_NATIONAL_FILE..FIRST_NATIONAL_FILE + NATIONAL_BASES].copy_from_slice(&bases);
        numbers.write(set);
        let was = stubs::WORLD;
        stubs::WORLD = world;
        let world_ok: Check = std::mem::transmute(world_ok());
        let national_ok: Check = std::mem::transmute(national_ok());
        let answer = (
            world_ok(bytes.as_ptr(), size) != 0,
            national_ok(bytes.as_ptr(), size) != 0,
        );
        stubs::WORLD = was;
        numbers.write(kept);
        answer
    }
}
