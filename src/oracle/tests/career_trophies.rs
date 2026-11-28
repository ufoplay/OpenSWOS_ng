//! `openswos_core::career::trophies` against upstream's src/career_status.c: a random career at
//! a season's end (its four slots random competitions of the club's, `slot_harness`, each won by
//! the club or not; the competitions in play by random ids of upstream's, `comp_identity.h`, or
//! none; a national team's manager now and then, his tournaments' flags and hosts; the European
//! cups' slot index and another confederation's trophy tier, the oracle's stub's; the trophies'
//! flags, the reputations, the review, the expected rank random): the season's trophies and
//! qualifications (`UpdateBoardConfidenceModifiers`) and the reputation
//! (`UpdateCareerReputationBonuses`) alike, each halt alike. The classes ours takes are the ids'
//! as upstream's classifiers say. Cases ours refuses (a review past the verdicts, the club
//! nowhere in a league's places, a wild competition's index past its image, a league of no
//! teams, a price past the steps: upstream reads past them or divides by zero) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod slot_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::trophies::{
    Class, Played, TrophyError, update_modifiers, update_reputation,
};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::place::{PlaceError, Zones};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use proptest::prelude::*;
use slot_harness::{
    CLUB_COUNTRY, Drawn, FIRST, Kind, PLAYER, PRICE, RECORD, VALUED, drawn, loaded, record,
    searched,
};

/// A slot's tournament header's winner (`winnerTeam`, a word at 62).
const WINNER_AT: usize = 62;

/// A league's fewest substitutes (`minSubstitutes`, a word at 104): none, its group stage's
/// flag (`_diyCompHasGroupStage`) for a qualifier's table.
const MIN_SUBSTITUTES_AT: usize = 104;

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

/// The career at a season's end.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop::bool::weighted(0.4),
            any::<u8>(),
            any::<(bool, bool, bool)>(),
            any::<u8>(),
        ),
        (
            prop_oneof![10 => 0..10u16, 1 => any::<u16>()],
            prop_oneof![10 => 0..5u16, 1 => any::<u16>()],
            prop_oneof![10 => -10..60i16, 1 => any::<i16>()],
            any::<i16>(),
        ),
        (
            prop_oneof![10 => 0..30u16, 1 => any::<u16>()],
            prop::array::uniform8(prop_oneof![Just(0u16), Just(1)]),
            any::<[u16; 3]>(),
        ),
    )
        .prop_map(
            |(
                (national, flags, (wc, host, ec), ordinal),
                (slot_index, review, national_points, points),
                (expected, won, counts),
            )| {
                let club = u16::from_be_bytes([CLUB_COUNTRY, ordinal]);
                let host_of = |is: bool| if is { club } else { 0x1234 };
                let [
                    world,
                    continental,
                    invitation,
                    win,
                    minor,
                    title,
                    major,
                    cups,
                ] = won;
                CareerScalars {
                    is_national_selector: u16::from(national),
                    some_team_flags: flags,
                    world_cup_qualifying_team: host_of(wc),
                    world_cup_host_team: host_of(host),
                    euro_championship_qual_team: host_of(ec),
                    euro_cup_slot_index: slot_index,
                    season_review: review,
                    national_selector_reputation_points: national_points.cast_unsigned(),
                    career_reputation_points: points,
                    expected_league_rank_index: expected,
                    won_world_cup: world,
                    won_continental_cup: continental,
                    won_invitation_tournament: invitation,
                    play_win_cup_animation: win,
                    minor_trophy_bonus_active: minor,
                    league_title_bonus_active: title,
                    major_trophy_bonus_active: major,
                    cup_bonus_1_active: cups,
                    cup_bonus_2_active: cups ^ 1,
                    win_cup_bonus_count: counts[0],
                    minor_trophy_bonus_count: counts[1],
                    major_trophy_bonus_count: counts[2],
                    sel_team_number: club,
                    current_match_players: (0..32).collect(),
                    ..CareerScalars::default()
                }
            },
        )
}

/// A drawn competition holding the club, as a slot's image, won by the club or not, its
/// substitutes' fewest none or not.
fn slot_with(drawn: &mut Drawn, at: usize, club: u16, (won, grouped): (bool, bool)) -> Vec<u8> {
    let place = at % drawn.numbers.len();
    drawn.numbers[place] = club.to_be_bytes();
    let (slot, _, _, _) = searched(drawn, false);
    let mut image = slot.image().to_vec();
    if won {
        image[WINNER_AT..WINNER_AT + 2].copy_from_slice(&club.to_le_bytes());
    }
    if grouped {
        image[MIN_SUBSTITUTES_AT..MIN_SUBSTITUTES_AT + 2].fill(0);
    }
    image
}

/// Whether ours refuses for a reason upstream reads past or divides by zero for.
fn legitimate(error: TrophyError, state: &CareerState, primary: &Drawn) -> bool {
    match error {
        TrophyError::Review(review) => review >= 5 && state.scalars.season_review == review,
        TrophyError::Standing => primary.kind != Kind::League || primary.wild,
        TrophyError::Place(PlaceError::PastImage) | TrophyError::Teams => primary.wild,
        TrophyError::Gate(_) => {
            let total: u16 = (0..VALUED)
                .map(|slot| u16::from(state.club[FIRST + slot * PLAYER + PRICE]))
                .sum();
            total / 16 >= 0x80
        }
        TrophyError::Slot(_)
        | TrophyError::State(_)
        | TrophyError::Place(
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
    fn the_season_s_trophies_and_reputation_are_upstream_s(
        (scalars, club) in (scalars(), prop::collection::vec(prop_oneof![10 => 0..50u8, 1 => any::<u8>()], CAREER_RECORD_LEN)),
        (slots, places, won) in (prop::collection::vec(drawn(), 4), prop::array::uniform4(0..24usize), prop::array::uniform4(any::<(bool, bool)>())),
        (ids, tier) in (prop::array::uniform4(prop::option::weighted(0.8, id())), prop_oneof![Just(-1i32), 0..4i32]),
        records in prop::collection::vec(record(), 4 * slot_harness::MOST_TEAMS),
        reputation in any::<bool>(),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let club_number = scalars.sel_team_number;
        let mut slots = slots;
        let images: Vec<Vec<u8>> = slots
            .iter_mut()
            .zip(places)
            .zip(won)
            .map(|((drawn, at), won)| slot_with(drawn, at, club_number, won))
            .collect();
        let mut scalars = scalars;
        scalars.primary_competition_context = images[0].clone();
        scalars.competition_context = images[1].clone();
        scalars.tertiary_competition_context = images[2].clone();
        scalars.euro_cups_competition_context = images[3].clone();
        let club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        let drawn_state = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets: Markets::default(), teams: Teams::default(), contests: Contests::default() };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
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
            conti_tier: u16::try_from(tier).ok(),
        };
        let mut ours = state.clone();
        let outcome = if reputation {
            update_reputation(&mut ours, &played)
        } else {
            let mut split = SplitState::default();
            update_modifiers(&mut ours, &played, Zones { splits: &[], state: &mut split }, &prices)
        };
        let halt = match outcome {
            Ok(()) => None,
            Err(TrophyError::Place(PlaceError::Halt(code))) => Some(code),
            Err(error) => {
                prop_assert!(legitimate(error, &state, &slots[0]), "refused: {}", error);
                return Ok(());
            }
        };
        let theirs = oracle.career_trophies(reputation, (ids, tier), &teams);
        prop_assert_eq!(theirs.err(), halt, "the halt");
        if halt.is_none() {
            prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
        }
    }
}

/// A qualifier's id: the World Cup's or the European Championship's.
fn qualifier() -> impl Strategy<Value = u8> {
    prop_oneof![5..=17u8, 23..=30u8]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// A national team's manager in a qualifier's table (a grouped league), the club placed
    /// about its qualifying places: qualified, or past the stage, as upstream says.
    #[test]
    fn a_qualifier_s_places_are_upstream_s(
        (scalars, standing, league) in (scalars(), 0..7usize, drawn().prop_filter("a league", |drawn| drawn.kind == Kind::League && !drawn.wild)),
        (id, records) in (qualifier(), prop::collection::vec(record(), slot_harness::MOST_TEAMS)),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut scalars = scalars;
        scalars.is_national_selector = 1;
        scalars.some_team_flags = 0x41;
        scalars.world_cup_qualifying_team = 0x1234;
        scalars.world_cup_host_team = 0x1234;
        scalars.euro_championship_qual_team = 0x1234;
        let club_number = scalars.sel_team_number;
        let mut league = league;
        let row = usize::from(league.order[standing % league.order.len()]);
        let teams_count = league.numbers.len();
        league.numbers[row % teams_count] = club_number.to_be_bytes();
        let (slot, _, _, _) = searched(&league, false);
        let mut image = slot.image().to_vec();
        image[MIN_SUBSTITUTES_AT..MIN_SUBSTITUTES_AT + 2].fill(0);
        scalars.primary_competition_context = image;
        let drawn_state = CareerState { scalars, club: Box::new([0; CAREER_RECORD_LEN]), season: SeasonTotals::default(), markets: Markets::default(), teams: Teams::default(), contests: Contests::default() };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let teams: Vec<([u8; 2], [u8; RECORD])> = league.numbers.iter().copied().filter(|number| number[0] != CLUB_COUNTRY).zip(records).collect();
        let prices = |number: u16| Some(loaded(&teams, number));
        let played = Played { current: class_of(id), secondary: None, tertiary: None, european: false, conti_tier: None };
        let mut ours = state.clone();
        let mut split = SplitState::default();
        update_modifiers(&mut ours, &played, Zones { splits: &[], state: &mut split }, &prices).map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(oracle.career_trophies(false, ([Some(id), None, None, None], -1), &teams), Ok(()));
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
