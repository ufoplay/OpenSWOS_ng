//! `openswos_core::career::season_review` against upstream's src/career_season.c: a random career
//! at a season's end (its four slots random competitions of the club's, `slot_harness`; the
//! competitions in play by random ids of upstream's, `comp_identity.h`, or none; a national
//! team's manager now and then; the trophies won, the review, the manager's nationality random;
//! the club's stage titles of a league in zones random), random params of the board's opinion:
//! the season's review (`SeasonFinished_ComputeSeasonReview`), the chairman's opinion
//! (`ShowChairmanOpinionAboutTheSeason`: the message shown) and the last national call
//! (`Career_UpdateLastNationalityCall`, on upstream's national teams) alike, each halt alike, the
//! career after alike. The classes ours takes are the ids' as upstream's classifiers say. Cases
//! ours refuses (a wild competition's index past its image, a competition of no teams: upstream
//! reads past them or divides by zero) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod slot_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::Importer;
use openswos_core::career::national::NationalTeam;
use openswos_core::career::params::CareerParams;
use openswos_core::career::season_review::{
    ReviewError, chairman_opinion, season_review, update_nationality_call,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::trophies::{Class, Played};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::place::{PlaceError, Zones};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::career::ReviewCall;
use proptest::prelude::*;
use slot_harness::{CLUB_COUNTRY, FIRST, PLAYER, PRICE, RECORD, drawn, loaded, record, searched};
use std::path::PathBuf;

/// The ids drawn: upstream's European cups', the World Cup's, its qualifiers', the invitation's,
/// the tour's, the friendly's, the championships', their qualifiers', the continental cups', a
/// league's, a cup's, the Libertadores.
const IDS: [u8; 40] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 46, 118, 162,
];

/// Upstream's class of competition `id` (include/comp_identity.h, and the qualifiers' places
/// `UpdateBoardConfidenceModifiers` gives them).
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

/// A competition's id: upstream's, now and then any.
fn id() -> impl Strategy<Value = u8> {
    prop_oneof![10 => prop::sample::select(IDS.to_vec()), 1 => any::<u8>()]
}

/// The career at a season's end: the manager, his nationality, his trophies won, his review.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop::bool::weighted(0.3),
            any::<u8>(),
            prop_oneof![3 => any::<u8>(), 1 => Just(0xFFu8)],
        ),
        (
            prop_oneof![10 => 0..5u16, 1 => any::<u16>()],
            prop_oneof![Just(0u16), Just(1)],
            prop_oneof![Just(0u16), Just(1)],
        ),
    )
        .prop_map(
            |((national, ordinal, nationality), (review, world, continental))| CareerScalars {
                is_national_selector: u16::from(national),
                sel_team_number: u16::from_be_bytes([CLUB_COUNTRY, ordinal]),
                pl_nationality: nationality,
                season_review: review,
                won_world_cup: world,
                won_continental_cup: continental,
                current_match_players: (0..32).collect(),
                ..CareerScalars::default()
            },
        )
}

/// A drawn competition holding the club, as a slot's image.
fn slot_with(drawn: &mut slot_harness::Drawn, at: usize, club: u16) -> Vec<u8> {
    let place = at % drawn.numbers.len();
    drawn.numbers[place] = club.to_be_bytes();
    let (slot, _, _, _) = searched(drawn, false);
    slot.image().to_vec()
}

/// Random params of the board's opinion: its leads, percentiles and bonuses (their defaults
/// mostly).
fn params() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        3 => Just(b"{}".to_vec()),
        1 => ((0..60i16, -10..20i16, -40..0i16, -80..-20i16), (0..50u16, 50..100u16), (0..4u16, 0..4u16, 0..5u16)).prop_map(
            |((ok, good, poor, terrible), (low, high), (secondary, tertiary, euro))| {
                format!(
                    "{{\"board_ratio_ok\": {ok}, \"board_ratio_good\": {good}, \"board_ratio_poor\": {poor}, \
                     \"board_ratio_terrible\": {terrible}, \"board_percentile_low\": {low}, \
                     \"board_percentile_high\": {high}, \"board_secondary_top2_bonus\": {secondary}, \
                     \"board_tertiary_top2_bonus\": {tertiary}, \"board_euro_top2_bonus\": {euro}}}"
                )
                .into_bytes()
            },
        ),
    ]
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_season_review")
}

/// Whether ours refuses for a reason upstream reads past or divides by zero for.
fn legitimate(error: ReviewError, wild: bool) -> bool {
    match error {
        ReviewError::Place(PlaceError::PastImage) | ReviewError::Teams => wild,
        ReviewError::Slot(_)
        | ReviewError::Place(
            PlaceError::Halt(_)
            | PlaceError::NotLoaded(_)
            | PlaceError::Working
            | PlaceError::Zones(_),
        ) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_season_s_review_is_upstream_s(
        (scalars, club) in (scalars(), prop::collection::vec(prop_oneof![10 => 0..50u8, 1 => any::<u8>()], CAREER_RECORD_LEN)),
        (slots, places) in (prop::collection::vec(drawn(), 4), prop::array::uniform4(0..24usize)),
        (ids, stage_wins, call) in (prop::array::uniform4(prop::option::weighted(0.8, id())), -1..3i16, 0..3u8),
        (records, text) in (prop::collection::vec(record(), 4 * slot_harness::MOST_TEAMS), params()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let (national, (_, counted), _) = oracle.national_jobs();
        let national: Vec<NationalTeam> = national.into_iter().take(usize::from(counted)).map(|(team, nationality, club_file, skill)| NationalTeam { team, nationality, club_file, skill }).collect();
        let club_number = scalars.sel_team_number;
        let mut slots = slots;
        let images: Vec<Vec<u8>> = slots.iter_mut().zip(places).map(|(drawn, at)| slot_with(drawn, at, club_number)).collect();
        let mut scalars = scalars;
        scalars.primary_competition_context = images[0].clone();
        scalars.competition_context = images[1].clone();
        scalars.tertiary_competition_context = images[2].clone();
        scalars.euro_cups_competition_context = images[3].clone();
        let club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        let drawn_state = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets: Markets::default(), teams: Teams::default(), contests: Contests::default() };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut numbers: Vec<[u8; 2]> = slots.iter().flat_map(|drawn| drawn.numbers.iter().copied()).filter(|number| number[0] != CLUB_COUNTRY).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let teams: Vec<([u8; 2], [u8; RECORD])> = numbers.into_iter().zip(records).collect();
        let club_record = state.club.clone();
        let prices = |number: u16| {
            if number.to_be_bytes()[0] == CLUB_COUNTRY {
                Some(std::array::from_fn(|slot| club_record[FIRST + slot * PLAYER + PRICE]))
            } else {
                Some(loaded(&teams, number))
            }
        };
        let played = Played {
            current: ids[0].map_or(Class::Other, class_of),
            secondary: ids[1].map(class_of),
            tertiary: ids[2].map(class_of),
            european: ids[3].is_some(),
            conti_tier: None,
        };
        let numbering = squad_names::WORLD.team_numbering().clone();
        let mut ours = state.clone();
        let mut split = SplitState::default();
        let zones = Zones { splits: &[], state: &mut split };
        let (call, outcome) = match call {
            0 => (ReviewCall::Review, season_review(&mut ours, &played, zones, &prices).map(|_| (None, Vec::new()))),
            1 => (
                ReviewCall::Opinion,
                chairman_opinion(&ours, (&params, &played, stage_wins), zones, &prices).map(|message| (None, vec![message.code()])),
            ),
            _ => (
                ReviewCall::NationalityCall,
                Ok((Some(update_nationality_call(&mut ours, (&national, &numbering))), Vec::new())),
            ),
        };
        let expected = match outcome {
            Ok(outcome) => Ok(outcome),
            Err(ReviewError::Place(PlaceError::Halt(code))) => Err(code),
            Err(error) => {
                prop_assert!(legitimate(error, slots.iter().any(|drawn| drawn.wild)), "refused: {}", error);
                return Ok(());
            }
        };
        let theirs = oracle.career_review(call, (ids, i32::from(stage_wins)), &teams);
        let ok = expected.is_ok();
        prop_assert_eq!(theirs, expected, "what it returns and says");
        if ok {
            prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
        }
    }
}
