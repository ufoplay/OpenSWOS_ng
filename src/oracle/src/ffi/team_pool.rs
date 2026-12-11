//! src/team_pool.c's `TeamPool_ApplyToFile`: a team file's load under the pools' states a test
//! writes, its records' loaders the test's (World 2026-27's pools answering).

use super::bindings::team_pool_c as pool;
use super::stubs::{self, COUNT_WORD, TEAM_RECORD};
use crate::season_end::{Applied, ApplySetup, PoolSetup};

/// See [`crate::Oracle::apply_to_file`].
pub(crate) fn apply_to_file(setup: &ApplySetup) -> Applied {
    let count = u16::try_from(setup.records.len()).expect("a file's records");
    let mut buffer = vec![0u8; COUNT_WORD + setup.records.len() * TEAM_RECORD];
    buffer[..COUNT_WORD].copy_from_slice(&count.to_ne_bytes());
    for (at, record) in setup.records.iter().enumerate() {
        let start = COUNT_WORD + at * TEAM_RECORD;
        buffer[start..start + TEAM_RECORD].copy_from_slice(record);
    }
    stubs::set_second_files(&setup.second_files);
    *stubs::WORLD_FILES.lock().expect("the files") = setup.files.clone();
    *stubs::WORLD_ROSTERS.lock().expect("the rosters") = setup.rosters.clone();
    // SAFETY: plain writes to globals the lock's holder owns, then the functions over them: the
    // buffer holds the count word and its records.
    let pools = unsafe {
        write_pools(&setup.pools);
        stubs::_gameType = setup.game;
        stubs::WORLD_2627_TABLES = true;
        stubs::ALLOCATES = true;
        pool::TeamPool_ApplyToFile(setup.file, buffer.as_mut_ptr());
        stubs::ALLOCATES = false;
        stubs::WORLD_2627_TABLES = false;
        stubs::_gameType = 0;
        read_pools()
    };
    Applied {
        records: buffer[COUNT_WORD..].as_chunks::<TEAM_RECORD>().0.to_vec(),
        pools,
    }
}

/// Upstream's pools reset (`TeamPool_Reset`), then the first ones started as `pools`, in their
/// order (each map whole).
///
/// # Safety
///
/// The lock's holder owns the globals.
pub(super) unsafe fn write_pools(pools: &[PoolSetup]) {
    // SAFETY: the caller's.
    unsafe {
        pool::TeamPool_Reset();
        let states = (&raw mut pool::g_teamPool).as_mut().expect("a global");
        for (state, set) in states.iter_mut().zip(pools) {
            state.init = 1;
            state.country = set.country;
            state.queued = u8::try_from(set.queue.len()).expect("a queue");
            state.queue[..set.queue.len()].copy_from_slice(&set.queue);
            state.map.copy_from_slice(&set.map);
        }
    }
}

/// Upstream's started pools, in their order.
///
/// # Safety
///
/// The lock's holder owns the globals.
pub(super) unsafe fn read_pools() -> Vec<PoolSetup> {
    // SAFETY: the caller's.
    let states = unsafe { (&raw const pool::g_teamPool).as_ref().expect("a global") };
    states
        .iter()
        .filter(|state| state.init != 0)
        .map(|state| PoolSetup {
            country: state.country,
            queue: state.queue[..usize::from(state.queued)].to_vec(),
            map: state.map.to_vec(),
        })
        .collect()
}
