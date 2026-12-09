//! src/world_rules.c, the SWOS 96/97 Mod's rules in a world (M8 #6b), compiled with its hooks
//! renamed `upstream_*`: whether a world is played and its rules on are the stubs' answers
//! (`WorldRules_World`, `WorldRules_On`: the test's); the stubs of the hooks' names run
//! upstream's while a test plays a world ([`enter_world`]: a simulated result's line-ups and
//! keepers, a match's end's keepers); a calendar day's countdowns of the computer's selected
//! clubs (`upstream_WorldRules_CpuDay`).

use super::bindings::diy_competition_c as diy;
use super::bindings::swos_amiga_data_imports_c as data;
use super::bindings::tackle_foul_c as tackle;
use super::bindings::world_rules_c as rules;
use super::engine;
use super::stubs::{self, TEAM_RECORD};
use crate::world_rules::{DaySetup, KeeperWorld};

/// A world's first year the stubs answer while its rules play (World 2026-27's: any other than
/// 1996-97's game).
const WORLD_YEAR: u16 = 2026;

/// Whether a test plays a world: the hooks' stubs run upstream's.
static mut PLAYING: bool = false;

/// The keepers' generator's state the last world left ([`leave_world`]).
static mut LEFT_SEED: u32 = 0;

/// Whether a test plays a world ([`enter_world`]).
pub(super) fn playing() -> bool {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { PLAYING }
}

/// `world`'s rules played until [`leave_world`]: the world answered, its rules' bits on,
/// upstream's hooks run, its keepers' generator at `world`'s state.
pub(crate) fn enter_world(world: KeeperWorld) {
    engine::set_world(Some(WORLD_YEAR));
    engine::set_world_rules(world.rules);
    // SAFETY: plain writes to globals the lock's holder owns.
    unsafe {
        PLAYING = true;
        rules::g_gkInjurySeed = world.seed;
    }
}

/// The world left: 1996-97's game answered again, the keepers' generator's state as the world
/// left it kept ([`left_seed`]) and cleared.
pub(crate) fn leave_world() {
    engine::set_world(None);
    engine::set_world_rules(0);
    // SAFETY: plain reads and writes of globals the lock's holder owns.
    unsafe {
        PLAYING = false;
        LEFT_SEED = rules::g_gkInjurySeed;
        rules::g_gkInjurySeed = 0;
    }
}

/// The keepers' generator's state the last world left.
pub(crate) fn left_seed() -> u32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { LEFT_SEED }
}

/// No world played, the keepers' generator unseeded: the lock's start.
pub(crate) fn reset() {
    // SAFETY: plain writes to globals the lock's holder owns.
    unsafe {
        PLAYING = false;
        LEFT_SEED = 0;
        rules::g_gkInjurySeed = 0;
    }
}

/// The elements of the array `_array` points at.
const fn elements<T, const N: usize>(_array: *const [T; N]) -> usize {
    N
}

/// See [`crate::Oracle::computer_day`].
pub(crate) fn computer_day(setup: &DaySetup) -> Vec<[u8; TEAM_RECORD]> {
    let teams = (&raw mut diy::_selectedTeams).cast::<u8>();
    assert!(
        setup.selected.len() <= elements(&raw const diy::_selectedTeams),
        "within the selected teams"
    );
    assert_eq!(
        size_of::<diy::TeamFileEx>(),
        TEAM_RECORD,
        "a selected team's record"
    );
    // SAFETY: plain writes to globals the lock's holder owns, the records within the selected
    // teams' storage (asserted); then upstream's day over them.
    unsafe {
        for (at, record) in setup.selected.iter().enumerate() {
            teams
                .add(at * TEAM_RECORD)
                .copy_from_nonoverlapping(record.as_ptr(), TEAM_RECORD);
        }
        stubs::_numSelectedTeams = setup.count;
        tackle::_plgD3Param = setup.mode.cast_signed();
        data::_trainingGame = [u16::from(setup.training)];
        enter_world(KeeperWorld {
            rules: setup.rules,
            seed: 0,
        });
        rules::upstream_WorldRules_CpuDay();
        leave_world();
    }
    (0..setup.selected.len())
        .map(|at| {
            let mut record = [0; TEAM_RECORD];
            // SAFETY: a plain read of a record written above.
            unsafe {
                teams
                    .add(at * TEAM_RECORD)
                    .copy_to_nonoverlapping(record.as_mut_ptr(), TEAM_RECORD);
            }
            record
        })
        .collect()
}
