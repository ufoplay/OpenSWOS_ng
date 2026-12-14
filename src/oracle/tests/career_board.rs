//! `openswos_core::career::board` against upstream's src/career_status.c: a random career (its
//! league's slot a random competition of the club's, `slot_harness`; its expected rank, its
//! history, its trophies' score and its trophies' flags, its division; a national team's manager
//! now and then, his season finished or not, its review mostly a verdict; the teams' records
//! random, the stubbed loader giving them): the board's confidence (`GetBoardConfidenceScore`),
//! its trophies' score updated (`UpdateBoardConfidenceScore`), its history moved on
//! (`PushBoardConfidenceHistory`): what each returns, the career after and each halt alike.
//! Cases ours refuses (a review past the verdicts, a wild competition's index past its image, a
//! league of no teams: upstream reads past them or divides by zero) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod slot_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::board::{
    BoardError, confidence_score, push_confidence_history, update_confidence_score,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league_phase::PhaseContests;
use openswos_core::competition::place::{PlaceError, Zones};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::career::BoardFn;
use proptest::prelude::*;
use slot_harness::{CLUB_COUNTRY, FIRST, PLAYER, PRICE, RECORD, drawn, loaded, record, searched};

/// The career's board: its expected rank, history, trophies' score and flags, division, a
/// national team's manager's season and review.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop_oneof![10 => 0..30u16, 1 => any::<u16>()],
            prop::array::uniform4(prop_oneof![-100..100i16, any::<i16>()]),
        ),
        (
            prop_oneof![-50..250i16, any::<i16>()],
            prop::array::uniform7(prop_oneof![Just(0u16), Just(1)]),
            0..5u16,
        ),
        (
            prop::bool::weighted(0.3),
            any::<bool>(),
            prop_oneof![10 => 0..5u16, 1 => any::<u16>()],
        ),
        any::<u8>(),
    )
        .prop_map(
            |(
                (expected, history),
                (score, flags, division),
                (national, finished, review),
                ordinal,
            )| {
                let [major, second, first, win, minor, world, continental] = flags;
                CareerScalars {
                    expected_league_rank_index: expected,
                    board_confidence_history: history
                        .iter()
                        .map(|&season| season.cast_unsigned())
                        .collect(),
                    board_confidence_score: score.cast_unsigned(),
                    major_trophy_bonus_active: major,
                    cup_bonus_2_active: second,
                    cup_bonus_1_active: first,
                    play_win_cup_animation: win,
                    minor_trophy_bonus_active: minor,
                    won_world_cup: world,
                    won_continental_cup: continental,
                    current_division_index: division,
                    is_national_selector: u16::from(national),
                    season_finished: u16::from(finished),
                    season_review: review,
                    sel_team_number: u16::from_be_bytes([CLUB_COUNTRY, ordinal]),
                    current_match_players: (0..32).collect(),
                    ..CareerScalars::default()
                }
            },
        )
}

/// A board's function.
fn function() -> impl Strategy<Value = BoardFn> {
    prop_oneof![
        Just(BoardFn::Score),
        Just(BoardFn::UpdateScore),
        Just(BoardFn::PushHistory)
    ]
}

/// Whether ours refuses for a reason upstream reads past or divides by zero for.
fn legitimate(error: BoardError, state: &CareerState, wild: bool) -> bool {
    match error {
        BoardError::Review(review) => review >= 5 && state.scalars.season_review == review,
        BoardError::Place(PlaceError::PastImage) | BoardError::Teams => wild,
        BoardError::History(_)
        | BoardError::Slot(_)
        | BoardError::Place(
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
    fn the_board_s_confidence_is_upstream_s(
        (scalars, club, records) in (scalars(), prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN), prop::collection::vec(record(), slot_harness::MOST_TEAMS)),
        (league, at, function) in (drawn(), 0..24usize, function()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut league = league;
        let place = at % league.numbers.len();
        league.numbers[place] = scalars.sel_team_number.to_be_bytes();
        let (slot, _, _, _) = searched(&league, false);
        let mut scalars = scalars;
        scalars.primary_competition_context = slot.image().to_vec();
        let club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        let drawn_state = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets: Markets::default(), teams: Teams::default(), contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let teams: Vec<([u8; 2], [u8; RECORD])> = league
            .numbers
            .iter()
            .copied()
            .filter(|number| number[0] != CLUB_COUNTRY)
            .zip(records)
            .collect();
        let club_record = state.club.clone();
        let prices = |number: u16| {
            if number.to_be_bytes()[0] == CLUB_COUNTRY {
                Some(std::array::from_fn(|slot| club_record[FIRST + slot * PLAYER + PRICE]))
            } else {
                Some(loaded(&teams, number))
            }
        };
        let mut ours = state.clone();
        let mut split = SplitState::default();
        let zones = Zones { splits: &[], state: &mut split, phases: &PhaseContests::none() };
        let outcome = match function {
            BoardFn::Score => confidence_score(&ours, zones, &prices),
            BoardFn::UpdateScore => Ok(update_confidence_score(&mut ours)),
            BoardFn::PushHistory => push_confidence_history(&mut ours, zones, &prices),
        };
        let expected = match outcome {
            Ok(value) => Ok(value),
            Err(BoardError::Place(PlaceError::Halt(code))) => Err(code),
            Err(error) => {
                prop_assert!(legitimate(error, &state, league.wild), "refused: {}", error);
                return Ok(());
            }
        };
        let theirs = oracle.career_board(function, &teams);
        prop_assert_eq!(theirs, expected, "what it returns");
        if expected.is_ok() {
            prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
        }
    }
}
