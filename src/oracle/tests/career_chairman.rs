//! `openswos_core::career::chairman` against upstream's src/career_status.c: a random career (its
//! league's slot a random competition of the club's, `slot_harness`, its warnings on or off, its
//! promotion and relegation places; its secondary and tertiary slots in play or not, finished or
//! not; its warnings' states and cooldowns, its balance, its expected rank, the season's month and
//! the job offers' bias, the wages' divisor, a lost match, a slot updated; a national team's
//! manager now and then; its review, its trophies and qualifications), the generators at random
//! states, the game's tick random: the contract not renewed (`MaybeSackManagerAfterSeasonReview`)
//! and the warnings after a match (`UpdateCareerChairmanWarningsAfterMatch`): the message shown
//! (`ShowChairmanMessage`, the oracle's stub), the career and the generators after alike, each halt
//! alike. Cases ours refuses (a zero wages' divisor, a wild competition's index past its image, a
//! league of no teams: upstream divides by zero or reads past them) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod slot_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::chairman::{
    ChairmanError, Others, maybe_not_renewed, warnings_after_match,
};
use openswos_core::career::state::{CareerState, SeasonTotals};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::place::{PlaceError, Zones};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use slot_harness::{Drawn, RECORD, drawn, loaded, record, searched};

/// The career club's country (the stubbed loader gives the club for it).
const CLUB_COUNTRY: u8 = 0xFF;

/// A tournament state's offsets: its finished flag (`compFinished`), its league's warnings
/// (`leagueWarningsEnabled`).
const FINISHED_AT: usize = 80;

/// See [`FINISHED_AT`].
const WARNINGS_AT: usize = 104;

/// A warning's state: mostly one of the steps, now and then any.
fn warning() -> impl Strategy<Value = u16> {
    prop_oneof![10 => 0..8u16, 1 => any::<u16>()]
}

/// The career's chairman's state.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop::bool::weighted(0.2),
            warning(),
            warning(),
            0..3u16,
            0..3u16,
        ),
        (
            prop_oneof![-500..500i32, any::<i32>()],
            prop_oneof![10 => 0..30u16, 1 => any::<u16>()],
            any::<(u8, u8)>(),
            prop_oneof![20 => 1..20u16, 1 => Just(0), 1 => any::<u16>()],
        ),
        (
            any::<(bool, bool)>(),
            any::<bool>(),
            prop::array::uniform4(any::<bool>()),
            prop_oneof![10 => 0..5u16, 1 => any::<u16>()],
        ),
        any::<u8>(),
    )
        .prop_map(
            |(
                (national, performance, overdraft, performance_cooldown, overdraft_cooldown),
                (balance, expected, (phase, bias), divisor),
                ((lost, updated), staying, flags, review),
                ordinal,
            )| {
                let [world, continental, qualified_world, qualified_championship] = flags;
                CareerScalars {
                    is_national_selector: u16::from(national),
                    performance_warning_state: performance,
                    overdraft_warning_state: overdraft,
                    performance_warning_cooldown: performance_cooldown,
                    overdraft_warning_cooldown: overdraft_cooldown,
                    new_balance: balance,
                    expected_league_rank_index: expected,
                    view_random_phase: phase,
                    career_job_offer_phase_bias: bias,
                    wage_scaling_divisor: divisor,
                    career_team_lost_match: u16::from(lost),
                    competition_slot_updated_flag: u16::from(updated),
                    staying_in_old_club: u16::from(staying),
                    won_world_cup: u16::from(world),
                    won_continental_cup: u16::from(continental),
                    qualifying_stage_1_pending_flag0: u16::from(qualified_world),
                    qualifying_stage_1_pending_flag1: u16::from(qualified_championship),
                    season_review: review,
                    sel_team_number: u16::from_be_bytes([CLUB_COUNTRY, ordinal]),
                    current_match_players: (0..32).collect(),
                    ..CareerScalars::default()
                }
            },
        )
}

/// A slot's image of `drawn`, the club in it, its league's warnings, its places and its
/// finished flag set.
fn slot_with(
    drawn: &mut Drawn,
    at: usize,
    club: u16,
    (warnings, places, finished): (bool, (u16, u16), bool),
) -> Vec<u8> {
    let place = at % drawn.numbers.len();
    drawn.numbers[place] = club.to_be_bytes();
    let (slot, _, _, _) = searched(drawn, false);
    let mut tournament = slot.tournament();
    tournament.set_current_round_index(places.0.cast_signed());
    tournament.set_num_rounds(places.1.cast_signed());
    let mut image = slot.image().to_vec();
    image[..tournament.image().len()].copy_from_slice(tournament.image());
    image[WARNINGS_AT..WARNINGS_AT + 2].copy_from_slice(&u16::from(warnings).to_le_bytes());
    image[FINISHED_AT..FINISHED_AT + 2].copy_from_slice(&u16::from(finished).to_le_bytes());
    image
}

/// Whether ours refuses for a reason upstream divides by zero or reads past for.
fn legitimate(error: ChairmanError, state: &CareerState, wild: bool) -> bool {
    match error {
        ChairmanError::Divisor => state.scalars.wage_scaling_divisor == 0,
        ChairmanError::Place(PlaceError::PastImage) | ChairmanError::Teams => wild,
        ChairmanError::Slot(_)
        | ChairmanError::Place(
            PlaceError::Halt(_)
            | PlaceError::NotLoaded(_)
            | PlaceError::Working
            | PlaceError::Zones(_),
        ) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_chairman_is_upstream_s(
        scalars in scalars(),
        (slots, places, settings) in (prop::collection::vec(drawn(), 3), prop::array::uniform3(0..24usize), prop::array::uniform3((any::<bool>(), (0..4u16, 0..4u16), any::<bool>()))),
        (others, tick, sack) in (any::<(bool, bool)>(), any::<u16>(), prop::bool::weighted(0.3)),
        (rand, rand2) in (any::<(u8, u8, u8)>(), any::<(u8, u8, u8)>()),
        records in prop::collection::vec(record(), 3 * slot_harness::MOST_TEAMS),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let club = scalars.sel_team_number;
        let mut slots = slots;
        let images: Vec<Vec<u8>> = slots.iter_mut().zip(places).zip(settings).map(|((drawn, at), setting)| slot_with(drawn, at, club, setting)).collect();
        let mut scalars = scalars;
        scalars.primary_competition_context = images[0].clone();
        scalars.competition_context = images[1].clone();
        scalars.tertiary_competition_context = images[2].clone();
        let drawn_state = CareerState { scalars, club: Box::new([0; CAREER_RECORD_LEN]), season: SeasonTotals::default() };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        let state_of = |(seed, xor_index, xor_key): (u8, u8, u8)| RandState { seed, xor_index, xor_key };
        oracle.set_rand_state(state_of(rand));
        oracle.set_rand2_state(state_of(rand2));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut numbers: Vec<[u8; 2]> = slots.iter().flat_map(|drawn| drawn.numbers.iter().copied()).filter(|number| number[0] != CLUB_COUNTRY).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let teams: Vec<([u8; 2], [u8; RECORD])> = numbers.into_iter().zip(records).collect();
        let prices = |number: u16| {
            if number.to_be_bytes()[0] == CLUB_COUNTRY {
                Some([0; 16])
            } else {
                Some(loaded(&teams, number))
            }
        };
        let generator = |(seed, xor_index, xor_key): (u8, u8, u8)| Generator { seed, xor_index, xor_key };
        let mut rng = Rng::default();
        rng.primary = generator(rand);
        rng.secondary = generator(rand2);
        let mut ours = state.clone();
        let outcome = if sack {
            Ok(maybe_not_renewed(&mut ours, &mut rng))
        } else {
            let mut split = SplitState::default();
            let others = Others { secondary: others.0, tertiary: others.1 };
            warnings_after_match(&mut ours, (others, tick), &mut rng, Zones { splits: &[], state: &mut split }, &prices)
        };
        let expected = match outcome {
            Ok(message) => Ok(message.map(|message| message.code()).into_iter().collect::<Vec<_>>()),
            Err(ChairmanError::Place(PlaceError::Halt(code))) => Err(code),
            Err(error) => {
                prop_assert!(legitimate(error, &state, slots[0].wild), "refused: {}", error);
                return Ok(());
            }
        };
        let theirs = oracle.career_chairman(sack, ([others.0, others.1], tick), &teams);
        prop_assert_eq!(&theirs, &expected, "the messages shown");
        if expected.is_ok() {
            let Generator { seed, xor_index, xor_key } = rng.secondary;
            ours.scalars.seed_2 = seed;
            ours.scalars.rand_xor_index_2 = xor_index;
            ours.scalars.rand_xor_key_2 = xor_key;
            prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
            let first = oracle.rand_state();
            prop_assert_eq!((first.seed, first.xor_index, first.xor_key), (rng.primary.seed, rng.primary.xor_index, rng.primary.xor_key), "the first generator");
        }
    }
}
