//! The career's state (`openswos_career_save_resource::CareerScalars`, the core's career's
//! scalars) against upstream's globals: random values of every field of upstream's save's scalar
//! table set in upstream's globals, in its order as upstream's loader sets them, and read back
//! (a career whose overlapping fields agree: a competition's name is its context's bytes) make
//! our scalars, which set and read back are themselves. The club's record (`_careerTeam`, its 32
//! players') set and read back is itself.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{fields, load, normalized, random_values, read, scalars_of, table_values};
use openswos_oracle::Oracle;
use openswos_oracle::career::CLUB_RECORD;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_scalars_are_upstream_s_globals(values in random_values(&fields())) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        // A career whose overlapping fields agree: the values set, read back, set again.
        oracle.set_career_scalars(&values).map_err(TestCaseError::fail)?;
        let read = oracle.career_scalars();
        oracle.set_career_scalars(&read).map_err(TestCaseError::fail)?;
        let theirs = oracle.career_scalars();
        let ours = scalars_of(&fields, &theirs).map_err(TestCaseError::fail)?;
        oracle.set_career_scalars(&table_values(&fields, &ours)).map_err(TestCaseError::fail)?;
        let again = oracle.career_scalars();
        for ((name, a), (_, b)) in again.iter().zip(&theirs) {
            prop_assert_eq!(a, b, "{}", name);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_club_is_upstream_s_record(club in prop::collection::vec(any::<u8>(), CLUB_RECORD)) {
        let mut oracle = Oracle::lock();
        let club: [u8; CLUB_RECORD] = club.try_into().expect("the club's bytes");
        oracle.set_career_club(&club);
        prop_assert_eq!(oracle.career_club(), club);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_career_s_state_is_upstream_s(
        (values, club) in (random_values(&fields()), prop::collection::vec(any::<u8>(), CLUB_RECORD)),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let club: [u8; CLUB_RECORD] = club.try_into().expect("the club's bytes");
        let state = normalized(&mut oracle, &fields, (&values, &club)).map_err(TestCaseError::fail)?;
        load(&mut oracle, &fields, &state).map_err(TestCaseError::fail)?;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, state);
    }
}
