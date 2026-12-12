//! `openswos_core::career::from_record::init_teams` against upstream's src/match_sim.c
//! `InitTeams`: random selected teams (a random count of them), a random club, a loaded career
//! or not, the club staying in its old club or not, a club of none now and then: the career after
//! alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::from_record::init_teams;
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_oracle::Oracle;
use proptest::prelude::*;

/// None (no club).
const NONE: u16 = u16::MAX;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn the_teams_are_readied_as_upstream_readies_them(
        selected in prop::collection::vec(prop::collection::vec(any::<u8>(), RECORD_LEN), 0..8),
        extra in 0..3usize,
        club in prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        (loaded, staying, none) in (any::<bool>(), any::<bool>(), prop::bool::weighted(0.2)),
        number in any::<u16>(),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut records: Vec<[u8; RECORD_LEN]> = selected.into_iter().map(|bytes| bytes.try_into().expect("a record")).collect();
        let counted = u16::try_from(records.len()).expect("few");
        // Records past those counted: left.
        records.extend(std::iter::repeat_n([0xA5; RECORD_LEN], extra));
        let scalars = CareerScalars {
            num_selected_teams_inner: counted,
            sel_team_number: if none { NONE } else { number },
            career_loaded_flag: u16::from(loaded),
            staying_in_old_club: u16::from(staying),
            current_match_players: (0..32).collect(),
            ..CareerScalars::default()
        };
        let club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club");
        let drawn = CareerState {
            scalars,
            club: Box::new(club),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams { selected: records.into(), ..Teams::default() },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut ours = state.clone();
        init_teams(&mut ours, loaded).map_err(|error| TestCaseError::fail(error.to_string()))?;
        oracle.career_init_teams();
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours, "the career after");
    }
}
