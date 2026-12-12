//! The career's state (`openswos_career_save_resource::CareerScalars`, the core's career's
//! scalars) against upstream's globals: random values of every field of upstream's save's scalar
//! table set in upstream's globals, in its order as upstream's loader sets them, and read back
//! (a career whose overlapping fields agree: a competition's name is its context's bytes) make
//! our scalars, which set and read back are themselves. The club's record (`_careerTeam`, its 32
//! players') set and read back is itself.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{fields, load, normalized, random_values, read, scalars_of, table_values};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::state::{
    CareerState, Contests, CupPick, JOB_OFFER_LEN, MARKET_PLAYER_LEN, Markets,
    ORIGINAL_FOREIGN_POOL, ORIGINAL_JOB_OFFERS, POOL_RECORD_LEN, POOL_RECORDS, SeasonTotals,
    TRANSFER_OFFER_LEN, TRANSFER_OFFERS, Teams,
};
use openswos_core::sim::CAREER_RECORD_LEN;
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// The markets' records (a pool of the original's 432 or more, five offers, queues of 5 to
    /// 20, the transfer pool not loaded or its 900 records) set in upstream's globals and read
    /// back as themselves.
    #[test]
    fn the_markets_are_upstream_s_records(
        pool in prop::collection::vec(prop::array::uniform::<_, MARKET_PLAYER_LEN>(any::<u8>()), ORIGINAL_FOREIGN_POOL..ORIGINAL_FOREIGN_POOL + 200),
        offers in prop::collection::vec(prop::collection::vec(any::<u8>(), TRANSFER_OFFER_LEN), TRANSFER_OFFERS),
        (new_jobs, jobs) in (prop::collection::vec(prop::collection::vec(any::<u8>(), JOB_OFFER_LEN), ORIGINAL_JOB_OFFERS..=20), prop::collection::vec(prop::collection::vec(any::<u8>(), JOB_OFFER_LEN), ORIGINAL_JOB_OFFERS..=20)),
        transfer_pool in prop_oneof![Just(Vec::new()), prop::collection::vec(any::<u8>(), POOL_RECORDS * POOL_RECORD_LEN)],
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let record = |bytes: &Vec<u8>| -> [u8; JOB_OFFER_LEN] { bytes.as_slice().try_into().expect("a record") };
        let offers: Vec<[u8; TRANSFER_OFFER_LEN]> = offers.iter().map(|bytes| bytes.as_slice().try_into().expect("a record")).collect();
        let markets = Markets {
            foreign_pool: pool,
            transfer_pool: transfer_pool.chunks(POOL_RECORD_LEN).map(|bytes| bytes.try_into().expect("a record")).collect(),
            transfer_offers: offers.try_into().expect("five offers"),
            new_job_offers: new_jobs.iter().map(record).collect(),
            job_offers: jobs.iter().map(record).collect(),
        };
        let state = CareerState {
            scalars: CareerScalars { current_match_players: (0..32).collect(), ..CareerScalars::default() },
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets,
            teams: Teams::default(),
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &state).map_err(TestCaseError::fail)?;
        let back = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        prop_assert_eq!(back.markets, state.markets);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// The career's contests' copies (each's team list of its template's length, random; the
    /// two copies' team counts) and a national coach's season's competitions (random contests
    /// and marks) set in upstream's globals and read back as themselves.
    #[test]
    fn the_contests_copies_are_upstream_s(
        bytes in prop::collection::vec(any::<u8>(), CONTEST_BYTES),
        dynamic in any::<[u8; 2]>(),
        picks in prop::array::uniform5(prop_oneof![
            Just(CupPick::Empty),
            Just(CupPick::Division),
            Just(CupPick::End),
            (0..CONTESTS).prop_map(CupPick::Contest),
        ]),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut drawn = bytes.into_iter();
        let team_lists: Vec<Vec<u8>> = oracle
            .career_contest_list_lengths()
            .into_iter()
            .map(|len| drawn.by_ref().take(len.unwrap_or_default()).collect())
            .collect();
        prop_assert!(team_lists.iter().any(|list| !list.is_empty()), "some copies hold lists");
        let state = CareerState {
            scalars: CareerScalars { current_match_players: (0..32).collect(), ..CareerScalars::default() },
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests { team_lists: team_lists.into(), dynamic, pick_list: picks }, seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &state).map_err(TestCaseError::fail)?;
        let back = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        prop_assert_eq!(back.contests, state.contests);
    }
}

/// The bytes the contests' copies' team lists are drawn from, at most.
const CONTEST_BYTES: usize = 8192;

/// The career contests' copies (upstream's 34, src/career_comp_copies.c).
const CONTESTS: u8 = 34;
