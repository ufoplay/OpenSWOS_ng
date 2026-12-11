//! Upstream's golden national coach's career of Europe 1984-85 (tests/career_golden_careers.txt
//! `ENG8485-NATIONAL`: `SWOS_TEST_NATIONAL_JOB`, `@8485`) on the world's completed package
//! (`just world_complete_8485`: its rosters, its pool, its rules), on ours and on upstream's in
//! the world's baked install, compared at every step ([`golden_harness`]). A file of its own:
//! the install writes 96/97's tables for good, so this test runs in a process of its own (cargo
//! runs each test file apart). Skipped without the package.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod golden_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;

use golden_harness::career::{Run, Went, golden_career};
use golden_harness::{Golden, Lockstep, empty_lists};
use openswos_core::career::job_offers::generate::TestNationalJob;
use openswos_oracle::Oracle;
use openswos_oracle::career::NationalSwitch;
use openswos_oracle::tables::world_8485;
use openswos_test_utils::{require, world_1984_85_completed_path};

/// Upstream's golden national coach's club (`EUROPE/ENGLAND/FIRST DIVISION/LIVERPOOL`): the
/// club whose manager his nation's job is offered.
const NATIONAL: (&str, &[u8]) = ("ENGLAND", b"LIVERPOOL");

/// The seasons the career plays.
const SEASONS: usize = 3;

#[test]
fn the_golden_national_coach_s_career_of_europe_1984_85_is_upstream_s() {
    let package = require!(world_1984_85_completed_path());
    let mut golden = Golden::of_package(&package);
    golden.national_job = Some(TestNationalJob::default());
    world_8485().expect("Europe 1984-85's baked install");
    let mut oracle = Oracle::lock_installed();
    let mut oracle = Lockstep::of(&mut oracle);
    oracle.set_national_switch(NationalSwitch::Waiting);
    let empty = empty_lists(&mut oracle);
    let run = Run {
        sack: None,
        seasons: SEASONS,
        retiring: false,
        national: true,
    };
    let went = golden_career(&mut oracle, &golden, (NATIONAL, 0), (&empty, &run));
    assert_eq!(
        went,
        Went {
            seasons: SEASONS,
            sackings: 0,
            retired: false,
            national: true,
        },
        "{NATIONAL:?}: his nation's coach from the second season, its seasons ended"
    );
}
