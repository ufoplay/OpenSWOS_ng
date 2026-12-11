//! The career loader's checks of a save's world (M8 #6k4; upstream src/save_format_json.c
//! `save_world_ok`, `save_national_ok`): upstream's over a save's bytes in the world a test
//! names, with the national teams' files' numbers it sets.

use crate::Oracle;
use crate::ffi;

/// The national teams' files' first numbers a test sets: TEAM.080's to TEAM.086's (the six
/// files' sizes their differences).
pub const NATIONAL_BASES: usize = 7;

impl Oracle {
    /// Upstream's checks of the career save `bytes` (`save_world_ok`, `save_national_ok`: each
    /// whether it passes) in upstream's world of number `world` (0 World 1996-97, 1 World
    /// 2026-27), the national teams' files' first numbers `bases`.
    #[must_use]
    pub fn check_save_world(
        &mut self,
        bytes: &[u8],
        world: u32,
        bases: [u16; NATIONAL_BASES],
    ) -> (bool, bool) {
        ffi::world_check::check(bytes, world, bases)
    }
}
