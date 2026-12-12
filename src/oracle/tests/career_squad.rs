//! `openswos_core::career::squad` against upstream's src/career_status.c: a random career (the
//! current and the secondary competitions random ids of upstream's or none, their classes as
//! `comp_identity.h` says; their slots' match started and the club involved or not; a national
//! team's manager now and then, a career's game or not; the club's line-up mostly within its
//! records, its players' statuses random, its unavailable players' list and lookup table random):
//! the major tournament's slot (`IsMajorInternationalTournament`), whether it lets the statuses
//! and the squad change (`IsMajorTournamentAllowingRandomStatus`,
//! `IsMajorTournamentAllowingSquadChanges`, `IsTournamentAllowingSquadChangesIfNotCareer`,
//! `ShouldSetupPlayers`), the unavailable players' list (`BuildCareerTeamUnavailablePlayerList`,
//! the statuses' applying ours, through the oracle's stub) and the status buckets cleared
//! (`ClearCareerMatchPlayerStatusBucket`): what each returns and the career after alike. Cases
//! ours refuses (a line-up's record past the club's, an entry past the lookup table: upstream
//! reads past them) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_common::BugFixes;
use openswos_core::career::squad::{
    MajorSlot, SquadError, allows_random_status, allows_squad_changes,
    allows_squad_changes_outside, applies_random_status, build_unavailable, clear_status_buckets,
    major_tournament, sets_up_players,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::trophies::{Class, Played};
use openswos_core::competition::slot::SLOT_LEN;
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::career::SquadFn;
use proptest::prelude::*;

/// A slot's tournament header's match started (a word at 72) and the club involved (at 74).
const STARTED_AT: usize = 72;

/// See [`STARTED_AT`].
const INVOLVED_AT: usize = 74;

/// The ids drawn (as `career_trophies`'s).
const IDS: [u8; 12] = [3, 4, 5, 13, 18, 19, 20, 21, 23, 31, 35, 46];

/// The lookup table's entries.
const LOOKUP_ENTRIES: usize = 20;

/// Upstream's class of competition `id` (include/comp_identity.h).
fn class_of(id: u8) -> Class {
    match id {
        20 => Class::Friendly,
        19 => Class::Tour,
        18 => Class::Invitation,
        3 => Class::WorldCup,
        21 | 31..=35 => Class::ContinentalCup,
        13 => Class::WorldCupQualifier(3),
        14 => Class::WorldCupQualifier(4),
        15 => Class::WorldCupQualifier(5),
        16 => Class::WorldCupQualifier(2),
        17 | 12 => Class::WorldCupQualifier(1),
        5..=11 => Class::WorldCupQualifier(2),
        30 => Class::ChampionshipQualifier(1),
        23..=29 => Class::ChampionshipQualifier(2),
        _ => Class::Other,
    }
}

/// A slot's image: random, its match started and its club involved or not.
fn slot() -> impl Strategy<Value = Vec<u8>> {
    (
        prop::collection::vec(any::<u8>(), SLOT_LEN),
        any::<(bool, bool)>(),
    )
        .prop_map(|(mut image, (started, involved))| {
            image[STARTED_AT..STARTED_AT + 2].copy_from_slice(&u16::from(started).to_le_bytes());
            image[INVOLVED_AT..INVOLVED_AT + 2].copy_from_slice(&u16::from(involved).to_le_bytes());
            image
        })
}

/// The career's squad.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    let places = u8::try_from(CAREER_LINE_UP).expect("32");
    (
        (prop::bool::weighted(0.5), any::<bool>()),
        (
            prop_oneof![20 => 0..=u16::from(places), 1 => any::<u16>()],
            prop::collection::vec(
                prop_oneof![40 => 0..places, 1 => any::<u8>()],
                CAREER_LINE_UP,
            ),
        ),
        (
            prop::collection::vec(any::<u8>(), 16),
            prop::collection::vec(any::<u8>(), 2 * 2 * LOOKUP_ENTRIES),
        ),
        (slot(), slot()),
    )
        .prop_map(
            |((national, career), (players, line_up), (list, lookup), (primary, secondary))| {
                CareerScalars {
                    is_national_selector: u16::from(national),
                    is_career: u16::from(career),
                    career_num_players: players,
                    current_match_players: line_up,
                    career_unavailable_player_list: list,
                    career_unavailable_player_lookup_table: lookup,
                    primary_competition_context: primary,
                    competition_context: secondary,
                    ..CareerScalars::default()
                }
            },
        )
}

/// A squad's function.
fn function() -> impl Strategy<Value = SquadFn> {
    prop::sample::select(vec![
        SquadFn::Major,
        SquadFn::RandomStatus,
        SquadFn::SquadChanges,
        SquadFn::SquadChangesOutside,
        SquadFn::SetsUpPlayers,
        SquadFn::BuildUnavailable,
        SquadFn::ClearBuckets,
    ])
}

/// Whether ours refuses for a reason upstream reads past its tables for.
fn legitimate(error: SquadError, state: &CareerState) -> bool {
    let scalars = &state.scalars;
    match error {
        SquadError::LineUp(place) => {
            usize::from(scalars.career_num_players) > CAREER_LINE_UP
                || scalars
                    .current_match_players
                    .get(place)
                    .is_some_and(|&record| usize::from(record) >= CAREER_LINE_UP)
        }
        SquadError::Table(place) => place >= LOOKUP_ENTRIES,
        SquadError::Slot(_) | SquadError::State(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_squad_s_statuses_are_upstream_s(
        (scalars, club) in (scalars(), prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN)),
        (ids, function) in (prop::array::uniform2(prop::option::weighted(0.8, prop_oneof![5 => prop::sample::select(IDS.to_vec()), 1 => any::<u8>()])), function()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        let drawn = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets: Markets::default(), teams: Teams::default(), contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let played = Played {
            current: ids[0].map_or(Class::Other, class_of),
            secondary: ids[1].map(class_of),
            tertiary: None,
            european: None,
            conti_tier: None,
            fixes: BugFixes::UPSTREAM_RIGS,
        };
        let mut ours = state.clone();
        let statuses = applies_random_status(&state, &played).map_err(|error| TestCaseError::fail(error.to_string()))?;
        let outcome = match function {
            SquadFn::Major => Ok(match major_tournament(&played) {
                None => 0,
                Some(MajorSlot::Primary) => 1,
                Some(MajorSlot::Secondary) => 2,
            }),
            SquadFn::RandomStatus => allows_random_status(&state, &played).map(u32::from),
            SquadFn::SquadChanges => allows_squad_changes(&state, &played).map(u32::from),
            SquadFn::SquadChangesOutside => allows_squad_changes_outside(&state, &played).map(u32::from),
            SquadFn::SetsUpPlayers => sets_up_players(&state, &played).map(u32::from),
            SquadFn::BuildUnavailable => build_unavailable(&mut ours, &played).map(|()| 0),
            SquadFn::ClearBuckets => clear_status_buckets(&mut ours).map(|()| 0),
        };
        let value = match outcome {
            Ok(value) => value,
            Err(error) => {
                prop_assert!(legitimate(error, &state), "refused: {}", error);
                return Ok(());
            }
        };
        prop_assert_eq!(oracle.career_squad(function, ids, statuses), Ok(value), "what it returns");
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
