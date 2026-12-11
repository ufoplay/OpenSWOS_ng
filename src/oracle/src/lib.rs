#![doc = include_str!("../readme.md")]

#[cfg(not(oracle_unavailable))]
pub mod b_team;

pub mod career;
#[cfg(not(oracle_unavailable))]
pub mod conti;
#[cfg(not(oracle_unavailable))]
pub mod conti_save;
pub mod conti_season;
#[cfg(not(oracle_unavailable))]
pub mod cup;
#[cfg(not(oracle_unavailable))]
pub mod cup_play;
#[cfg(not(oracle_unavailable))]
pub mod cup_record;
#[cfg(not(oracle_unavailable))]
pub mod cups_save;
#[cfg(not(oracle_unavailable))]
pub mod draw;
#[cfg(not(oracle_unavailable))]
pub mod european_knockouts;
#[cfg(not(oracle_unavailable))]
mod ffi;
#[cfg(not(oracle_unavailable))]
pub mod first_season_cup;
#[cfg(not(oracle_unavailable))]
pub mod knockouts;
#[cfg(not(oracle_unavailable))]
pub mod league;
#[cfg(not(oracle_unavailable))]
pub mod league_phase;
#[cfg(not(oracle_unavailable))]
pub mod level_cup;
#[cfg(not(oracle_unavailable))]
pub mod line_up;
#[cfg(not(oracle_unavailable))]
pub mod long_bench;
#[cfg(not(oracle_unavailable))]
pub mod match_call;
#[cfg(not(oracle_unavailable))]
pub mod match_state;
#[cfg(not(oracle_unavailable))]
pub mod math;
#[cfg(not(oracle_unavailable))]
pub mod national_cups;
#[cfg(not(oracle_unavailable))]
pub mod play;
#[cfg(not(oracle_unavailable))]
pub mod play_off_save;
#[cfg(not(oracle_unavailable))]
pub mod played;
#[cfg(not(oracle_unavailable))]
pub mod pools_save;
#[cfg(not(oracle_unavailable))]
pub mod rng;
#[cfg(not(oracle_unavailable))]
pub mod rows_save;
pub mod rules_library;
#[cfg(not(oracle_unavailable))]
pub mod running;
#[cfg(not(oracle_unavailable))]
pub mod season_end;
#[cfg(not(oracle_unavailable))]
pub mod sim;
#[cfg(not(oracle_unavailable))]
pub mod sim_play;
#[cfg(not(oracle_unavailable))]
pub mod sim_result;
#[cfg(not(oracle_unavailable))]
pub mod slot_cups;
#[cfg(not(oracle_unavailable))]
pub mod split;
#[cfg(not(oracle_unavailable))]
pub mod squad_extras;
#[cfg(not(oracle_unavailable))]
pub mod stage;
#[cfg(not(oracle_unavailable))]
pub mod states;
#[cfg(not(oracle_unavailable))]
pub mod style;
#[cfg(not(oracle_unavailable))]
pub mod super_cup;
#[cfg(not(oracle_unavailable))]
pub mod table;
pub mod tables;
#[cfg(not(oracle_unavailable))]
pub mod tournament;
#[cfg(not(oracle_unavailable))]
pub mod uefa_access;
#[cfg(not(oracle_unavailable))]
pub mod uefa_coef;
#[cfg(not(oracle_unavailable))]
pub mod uefa_qual;
#[cfg(not(oracle_unavailable))]
pub mod uefa_save;
pub mod unpack;
#[cfg(not(oracle_unavailable))]
pub mod world_career_save;
#[cfg(not(oracle_unavailable))]
pub mod world_check;
pub mod world_finance;
#[cfg(not(oracle_unavailable))]
pub mod world_playoff;
#[cfg(not(oracle_unavailable))]
pub mod world_playoff_hooks;
pub mod world_playoff_record;
pub mod world_playoff_slot;
#[cfg(not(oracle_unavailable))]
pub mod world_rules;
pub mod world_winners;

#[cfg(not(oracle_unavailable))]
pub use oracle::Oracle;

/// The lock on upstream's globals.
#[cfg(not(oracle_unavailable))]
mod oracle {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use crate::ffi;

    /// One test at a time: upstream's C globals are the process's.
    static LOCK: Mutex<()> = Mutex::new(());

    /// No world's baked install ran in this process ([`INSTALLED`]).
    const NO_INSTALL: u32 = u32::MAX;

    /// The world whose baked install ran in this process (its number, as `World_Current`
    /// answers it), [`NO_INSTALL`] if none: it wrote 96/97's tables for good.
    static INSTALLED: AtomicU32 = AtomicU32::new(NO_INSTALL);

    /// Records that the world played ran its baked install (`tables::world_2627`,
    /// `tables::world_8485`).
    pub(crate) fn mark_world_installed() {
        INSTALLED.store(ffi::stubs::World_Current(), Ordering::SeqCst);
    }

    /// Upstream's C, held: its globals reset when taken, its functions called through it.
    #[derive(Debug)]
    pub struct Oracle {
        _held: MutexGuard<'static, ()>,
    }

    impl Oracle {
        /// Takes the oracle, waiting for another test to let it go, and resets the globals
        /// its units touch to upstream's values.
        ///
        /// # Panics
        ///
        /// When a world's baked install ran in this process (`tables::world_2627`): 96/97's
        /// tables are gone from it, and no reset brings them back.
        #[must_use]
        pub fn lock() -> Self {
            assert!(
                INSTALLED.load(Ordering::SeqCst) == NO_INSTALL,
                "upstream's globals hold a world's baked install: this process serves nothing \
                 else (run it in a process of its own)"
            );
            Self::taken()
        }

        /// Takes the oracle as [`Oracle::lock`] does, in the world whose baked install ran in
        /// this process (`tables::world_8485`): its tables kept, `World_Current` answering it.
        ///
        /// # Panics
        ///
        /// When no world's baked install ran in this process.
        #[must_use]
        pub fn lock_installed() -> Self {
            let world = INSTALLED.load(Ordering::SeqCst);
            assert_ne!(
                world, NO_INSTALL,
                "no world's baked install ran in this process: run it first"
            );
            let oracle = Self::taken();
            ffi::stubs::play_world(world);
            oracle
        }

        /// The lock taken, the globals reset.
        fn taken() -> Self {
            // A test that failed while holding it leaves nothing the reset does not undo.
            let held = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
            ffi::reset();
            Self { _held: held }
        }
    }
}
