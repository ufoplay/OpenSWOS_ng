//! `openswos_core::career::state::CareerState::park_selected` and `restore_selected` against
//! upstream's src/career_teams.c `SaveSelectedTeams` and `RestoreSelectedTeams`: random
//! selected and parked teams, random counts (past the selection's now and then): the career
//! after alike, each halt alike. And `openswos_core::competition::slot::SlotBuffer::load` and
//! `store` against `Career_LoadCompetitionSlotStateFromBuffer` and
//! `Career_StoreCompetitionSlotStateToBuffer`: random slots of each type (a league's, a cup's, a
//! tournament's, another), random competitions and tournaments' states: the slot, the
//! competition and the state after alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::state::{
    CareerState, CareerStateError, Contests, Markets, Parked, SeasonTotals, Teams,
};
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::tournament::{STATE_LEN, TournamentState};
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_oracle::Oracle;
use proptest::prelude::*;

/// The selection's teams (`SELECTED_TEAMS_MAX`).
const SELECTED: usize = 160;

/// A random record's bytes, its first `RECORD_LEN`.
fn record() -> impl Strategy<Value = [u8; RECORD_LEN]> {
    prop::collection::vec(any::<u8>(), RECORD_LEN)
        .prop_map(|bytes| bytes.try_into().expect("a record"))
}

/// A count: within the selection mostly, past it now and then.
fn count() -> impl Strategy<Value = u16> {
    prop_oneof![9 => 0..=u16::try_from(SELECTED).expect("a word"), 1 => any::<u16>()]
}

/// A slot's image, its type word one of the types.
fn slot() -> impl Strategy<Value = [u8; SLOT_LEN]> {
    (
        prop::collection::vec(any::<u8>(), SLOT_LEN),
        prop_oneof![Just(0u16), Just(1), Just(2), any::<u16>()],
    )
        .prop_map(|(bytes, kind)| {
            let mut image: [u8; SLOT_LEN] = bytes.try_into().expect("a slot");
            image[..2].copy_from_slice(&kind.to_le_bytes());
            image
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn the_selection_is_parked_and_put_back_as_upstreams(
        (selected, parked, counts) in (
            prop::collection::vec(record(), 0..6),
            prop::collection::vec(record(), 0..6),
            (count(), count()),
        ),
        restore in any::<bool>(),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let (counted, parked_count) = counts;
        // The whole selection's records, as a career holds them (past these, none's).
        let whole = |mut records: Vec<[u8; RECORD_LEN]>| {
            records.resize(SELECTED, [0; RECORD_LEN]);
            records
        };
        let (selected, parked) = (whole(selected), whole(parked));
        let drawn = CareerState {
            scalars: CareerScalars {
                num_selected_teams_inner: counted,
                current_match_players: (0..32).collect(),
                ..CareerScalars::default()
            },
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams {
                selected: selected.into(),
                parked: Parked { count: parked_count, records: parked.into() },
                ..Teams::default()
            },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let mut ours = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let outcome = if restore {
            ours.restore_selected()
        } else {
            ours.park_selected();
            Ok(())
        };
        let theirs = oracle.park_selected_teams(restore);
        match outcome {
            Ok(()) => {
                prop_assert!(theirs.is_ok(), "upstream halts: {:?}", theirs.err());
                prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
            }
            Err(CareerStateError::SelectedPastTeams(_)) => prop_assert!(theirs.is_err(), "upstream halts"),
            Err(error) => prop_assert!(false, "refused: {}", error),
        }
    }

    #[test]
    fn a_slot_loads_and_stores_as_upstreams(
        slot in slot(),
        (image, state) in (
            prop::collection::vec(any::<u8>(), IMAGE_LEN),
            prop::collection::vec(any::<u8>(), STATE_LEN),
        ),
        store in any::<bool>(),
    ) {
        let mut oracle = Oracle::lock();
        let image: [u8; IMAGE_LEN] = image.try_into().expect("an image");
        let state: [u8; STATE_LEN] = state.try_into().expect("a state");
        let mut ours = SlotBuffer::from_image(&slot);
        let mut competition = RunningCompetition::from_image(&image);
        let mut tournament = TournamentState::from_image(&state);
        if store {
            ours.store(&competition, &tournament);
        } else {
            ours.load(&mut competition, &mut tournament);
        }
        let (their_slot, their_image, their_state) = oracle.slot_call(store, &slot, (&image, &state));
        prop_assert_eq!(&ours.image()[..], &their_slot[..], "the slot");
        prop_assert_eq!(&competition.image()[..], &their_image[..], "the competition");
        prop_assert_eq!(&tournament.image()[..], &their_state[..], "the tournament's state");
    }
}
